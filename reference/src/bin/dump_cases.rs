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

fn emit(out: &mut String, margin: i64, policy: Option<&impl Scorer>, cands: &[Candidate]) {
    let result = band_pick(&FixedRule, policy, cands, margin);
    out.push_str(&format!("{} {} {}\n", margin, u8::from(policy.is_some()), cands.len()));
    for c in cands {
        let rule = FixedRule.score(c.features);
        let pol = policy.map(|p| p.score(c.features)).unwrap_or(0);
        out.push_str(&format!("{} {} {}\n", c.id, rule, pol));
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
        emit(&mut out, margin, Some(&policy), &cands);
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
        emit(&mut out, margin, Some(&policy), &cands);
        count += 1;
        let worst = FnScorer(|f: Features| -FixedRule.score(f));
        emit(&mut out, margin, Some(&worst), &cands);
        count += 1;
    }
    let mut rng = SplitMix64::new(42);
    for _ in 0..5_000 {
        let cands = random_candidates(&mut rng);
        emit(&mut out, 1_000, None::<&PointsTable>, &cands);
        count += 1;
        let flat = FnScorer(|_f: Features| 7);
        emit(&mut out, i64::MAX, Some(&flat), &cands);
        count += 1;
    }
    print!("{out}");
    eprintln!("dumped {count}");
}
