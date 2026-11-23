//! Test harness. Replays the random cases from `tests/band_property.rs`
//! through `band_pick` and prints each input together with every output field.
//! This is a test, not a proof.

use policy_poc::rng::SplitMix64;
use policy_poc::{band_pick, Candidate, Feature, Features, FixedRule, FnScorer, PointsTable, Scorer, INPUT_SPACE};

fn random_features(rng: &mut SplitMix64) -> Features {
    Features::from_index(rng.below(INPUT_SPACE as u64) as usize).unwrap()
}

fn random_candidates(rng: &mut SplitMix64) -> Vec<Candidate> {
    let n = 1 + rng.below(8) as usize;
    (0..n)
        .map(|_| Candidate {
            id: rng.below(4) as u32,
            features: random_features(rng),
        })
        .collect()
}

fn random_table(rng: &mut SplitMix64) -> PointsTable {
    let mut t = PointsTable::zero();
    t.base = rng.next_u64() as i64;
    for feature in Feature::ALL {
        for s in t.steps.of_mut(feature) {
            *s = (rng.next_u64() as i64) >> rng.below(64);
        }
    }
    t
}

fn random_margin(rng: &mut SplitMix64) -> i64 {
    match rng.below(4) {
        0 => 0,
        1 => -(rng.below(10_000) as i64),
        2 => rng.below(10_000) as i64,
        _ => rng.next_u64() as i64,
    }
}

fn opt_index(v: Option<usize>) -> String {
    v.map(|i| i.to_string()).unwrap_or_else(|| "-1".to_string())
}

fn emit(
    out: &mut String,
    margin: i64,
    rule: &impl Scorer,
    policy: Option<&impl Scorer>,
    cands: &[Candidate],
) {
    let result = band_pick(rule, policy, cands, margin);
    out.push_str(&format!("{} {} {}\n", margin, u8::from(policy.is_some()), cands.len()));
    for c in cands {
        let rule_score = rule.score(c.features);
        let pol = policy.map(|p| p.score(c.features)).unwrap_or(0);
        out.push_str(&format!("{} {} {}\n", c.id, rule_score, pol));
    }
    out.push_str(&format!(
        "{} {} {} {} {}\n",
        opt_index(result.chosen),
        opt_index(result.rule_choice),
        result.rule_best_score,
        result.chosen_rule_score,
        result.eligible
    ));
}

fn main() {
    let mut out = String::new();
    let mut count: u64 = 0;
    let mut rng = SplitMix64::new(0xBA5E);
    for _ in 0..20_000 {
        let cands = random_candidates(&mut rng);
        let policy = random_table(&mut rng);
        let margin = random_margin(&mut rng);
        emit(&mut out, margin, &FixedRule, Some(&policy), &cands);
        count += 1;
    }
    let mut rng = SplitMix64::new(0xC105E);
    for round in 0..20_000u64 {
        let cands = random_candidates(&mut rng);
        let margin = random_margin(&mut rng);
        let salt = rng.next_u64();
        let policy = FnScorer(move |f: Features| {
            let mut h = SplitMix64::new(salt ^ f.index() as u64 ^ round);
            h.next_u64() as i64
        });
        emit(&mut out, margin, &FixedRule, Some(&policy), &cands);
        count += 1;
        let worst = FnScorer(|f: Features| -FixedRule.score(f));
        emit(&mut out, margin, &FixedRule, Some(&worst), &cands);
        count += 1;
    }
    let mut rng = SplitMix64::new(42);
    for _ in 0..5_000 {
        let cands = random_candidates(&mut rng);
        emit(&mut out, 1_000, &FixedRule, None::<&PointsTable>, &cands);
        count += 1;
        let flat = FnScorer(|_f: Features| 7);
        emit(&mut out, i64::MAX, &FixedRule, Some(&flat), &cands);
        count += 1;
    }
    // Fixed cases, not part of the random property loops. Empty lists, and
    // rule scores at the i64 limits. The random loops only use the fixed rule.
    let zero = Features::from_index(0).unwrap();
    let one = Features::from_index(1).unwrap();
    let low = Candidate { id: 2, features: zero };
    let high = Candidate { id: 1, features: one };
    let alone = [Candidate { id: 0, features: zero }];
    let pair = [low, high];
    let min_rule = FnScorer(|_: Features| i64::MIN);
    let max_rule = FnScorer(|_: Features| i64::MAX);
    let span = FnScorer(|f: Features| if f.index() == 0 { i64::MIN } else { i64::MAX });
    let near_max = FnScorer(|f: Features| if f.index() == 0 { i64::MAX } else { i64::MAX - 1 });
    let near_min = FnScorer(|f: Features| if f.index() == 0 { i64::MIN } else { i64::MIN + 1 });
    let prefer_second = FnScorer(|f: Features| if f.index() == 0 { 0 } else { 1 });
    let flat0 = FnScorer(|_: Features| 0);
    let flat7 = FnScorer(|_: Features| 7);
    emit(&mut out, 0, &FixedRule, None::<&PointsTable>, &[]);
    emit(&mut out, i64::MAX, &FixedRule, None::<&PointsTable>, &[]);
    emit(&mut out, i64::MIN, &FixedRule, None::<&PointsTable>, &[]);
    emit(&mut out, 0, &FixedRule, Some(&flat0), &[]);
    emit(&mut out, 0, &min_rule, None::<&PointsTable>, &alone);
    emit(&mut out, 0, &max_rule, None::<&PointsTable>, &alone);
    emit(&mut out, 0, &span, None::<&PointsTable>, &pair);
    emit(&mut out, i64::MAX, &span, None::<&PointsTable>, &pair);
    emit(&mut out, i64::MAX, &near_max, Some(&prefer_second), &pair);
    emit(&mut out, i64::MAX, &near_min, None::<&PointsTable>, &pair);
    emit(&mut out, i64::MAX, &min_rule, Some(&flat7), &alone);
    count += 11;
    print!("{out}");
    eprintln!("dumped {count}");
}
