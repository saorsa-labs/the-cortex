//! Test harness. Prints the fixed rule's points table, every input, hostile
//! tables, and three other scorers. This is a test, not a proof.

use policy_poc::features::{Feature, Features, INPUT_SPACE};
use policy_poc::rng::SplitMix64;
use policy_poc::rule::{FixedRule, FnScorer, Scorer};
use policy_poc::table::PointsTable;

fn push_i64(out: &mut String, n: i64) {
    out.push_str(&n.to_string());
    out.push(' ');
}

fn push_table(out: &mut String, table: &PointsTable) {
    push_i64(out, table.base);
    for step in table.steps.rtt {
        push_i64(out, step);
    }
    for step in table.steps.loss {
        push_i64(out, step);
    }
    for step in table.steps.delivery {
        push_i64(out, step);
    }
    for step in table.steps.age {
        push_i64(out, step);
    }
    for step in table.steps.balance {
        push_i64(out, step);
    }
}

fn fill_table(base: i64, step: i64) -> PointsTable {
    let mut table = PointsTable::zero();
    table.base = base;
    for feature in Feature::ALL {
        for slot in table.steps.of_mut(feature) {
            *slot = step;
        }
    }
    table
}

fn random_table(rng: &mut SplitMix64) -> PointsTable {
    let mut table = PointsTable::zero();
    table.base = rng.next_u64() as i64;
    for feature in Feature::ALL {
        for slot in table.steps.of_mut(feature) {
            *slot = rng.next_u64() as i64;
        }
    }
    table
}

const EDGE_INDEXES: [usize; 8] = [0, 1, 7, 8, 15, 4095, 4096, 65535];

fn push_scores(out: &mut String, table: &PointsTable, indexes: &[usize]) {
    push_i64(out, indexes.len() as i64);
    for index in indexes {
        let features = Features::from_index(*index).expect("index in range");
        push_i64(out, *index as i64);
        push_i64(out, table.score(features));
    }
}

/// Additive curves, each zero at level 0, with small weights.
struct CurveScorer {
    base: i64,
    rtt: [i64; 16],
    loss: [i64; 8],
    delivery: [i64; 8],
    age: [i64; 8],
    balance: [i64; 8],
}

impl Scorer for CurveScorer {
    fn score(&self, features: Features) -> i64 {
        self.base
            + self.rtt[features.rtt() as usize]
            + self.loss[features.loss() as usize]
            + self.delivery[features.delivery() as usize]
            + self.age[features.age() as usize]
            + self.balance[features.balance() as usize]
    }
}

fn random_curve(rng: &mut SplitMix64) -> CurveScorer {
    let draw = |rng: &mut SplitMix64| (rng.below(1000) as i64) - 500;
    let mut curve = CurveScorer {
        base: draw(rng),
        rtt: [0; 16],
        loss: [0; 8],
        delivery: [0; 8],
        age: [0; 8],
        balance: [0; 8],
    };
    for slot in curve.rtt.iter_mut().skip(1) {
        *slot = draw(rng);
    }
    for slot in curve.loss.iter_mut().skip(1) {
        *slot = draw(rng);
    }
    for slot in curve.delivery.iter_mut().skip(1) {
        *slot = draw(rng);
    }
    for slot in curve.age.iter_mut().skip(1) {
        *slot = draw(rng);
    }
    for slot in curve.balance.iter_mut().skip(1) {
        *slot = draw(rng);
    }
    curve
}

fn emit_scorer(out: &mut String, scorer: &impl Scorer) {
    let table = PointsTable::from_scorer(scorer);
    let mismatches = Features::enumerate_all()
        .filter(|features| table.score(*features) != scorer.score(*features))
        .count();
    push_i64(out, mismatches as i64);
    push_table(out, &table);
    for index in 0..INPUT_SPACE {
        let features = Features::from_index(index).expect("index in range");
        push_i64(out, scorer.score(features));
    }
}

fn main() {
    let mut out = String::new();
    let fixed = PointsTable::from_scorer(&FixedRule);
    push_table(&mut out, &fixed);
    for index in 0..INPUT_SPACE {
        let features = Features::from_index(index).expect("index in range");
        push_i64(&mut out, index as i64);
        push_i64(&mut out, i64::from(features.rtt()));
        push_i64(&mut out, i64::from(features.loss()));
        push_i64(&mut out, i64::from(features.delivery()));
        push_i64(&mut out, i64::from(features.age()));
        push_i64(&mut out, i64::from(features.balance()));
        push_i64(&mut out, FixedRule.score(features));
        push_i64(&mut out, fixed.score(features));
    }

    let mut rng = SplitMix64::new(0xBEEF);
    let mut tables = vec![
        fill_table(i64::MAX, i64::MAX),
        fill_table(i64::MIN, i64::MIN),
        fill_table(1, -1),
        fill_table(0, 100),
    ];
    for _ in 0..16 {
        tables.push(random_table(&mut rng));
    }
    push_i64(&mut out, tables.len() as i64);
    let mut hostile: u64 = 0;
    for (nth, table) in tables.iter().enumerate() {
        let indexes: Vec<usize> = if nth < 4 {
            EDGE_INDEXES.to_vec()
        } else {
            (0..8)
                .map(|_| rng.below(INPUT_SPACE as u64) as usize)
                .collect()
        };
        push_table(&mut out, table);
        push_scores(&mut out, table, &indexes);
        hostile += indexes.len() as u64;
    }

    push_i64(&mut out, 3);
    let additive = random_curve(&mut SplitMix64::new(41));
    emit_scorer(&mut out, &additive);
    emit_scorer(
        &mut out,
        &FnScorer(|features: Features| {
            i64::from(features.rtt()) * i64::from(features.loss()) * 1000
        }),
    );
    emit_scorer(
        &mut out,
        &FnScorer(|features: Features| {
            let index = features.index() as i64;
            if features.index() % 2 == 0 {
                i64::MAX.saturating_sub(index)
            } else {
                i64::MIN.saturating_add(index)
            }
        }),
    );

    print!("{out}");
    eprintln!("dumped inputs 65536 hostile {hostile} scorers 3");
}
