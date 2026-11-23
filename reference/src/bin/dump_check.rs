//! Test harness for `Checker::check`. This is a test, not a proof.

use policy_poc::features::Feature;
use policy_poc::rng::SplitMix64;
use policy_poc::rule::FixedRule;
use policy_poc::table::PointsTable;
use policy_poc::{CheckFailure, Checker};

fn push_i64(out: &mut String, n: i64) {
    out.push_str(&n.to_string());
    out.push(' ');
}

fn feature_code(feature: Feature) -> i64 {
    match feature {
        Feature::Rtt => 0,
        Feature::Loss => 1,
        Feature::Delivery => 2,
        Feature::Age => 3,
        Feature::Balance => 4,
    }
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

fn push_failure(out: &mut String, failure: &CheckFailure) {
    match failure {
        CheckFailure::Direction { feature, step, weight } => {
            push_i64(out, 0);
            push_i64(out, feature_code(*feature));
            push_i64(out, *step as i64);
            push_i64(out, *weight);
            push_i64(out, 0);
        }
        CheckFailure::PrimaryNotQuantized { feature, step, weight } => {
            push_i64(out, 1);
            push_i64(out, feature_code(*feature));
            push_i64(out, *step as i64);
            push_i64(out, *weight);
            push_i64(out, 0);
        }
        CheckFailure::TieSpreadTooLarge { spread } => {
            push_i64(out, 2);
            push_i64(out, 0);
            push_i64(out, 0);
            push_i64(out, *spread);
            push_i64(out, 0);
        }
        CheckFailure::StepLimit { feature, step, weight, limit } => {
            push_i64(out, 3);
            push_i64(out, feature_code(*feature));
            push_i64(out, *step as i64);
            push_i64(out, *weight);
            push_i64(out, *limit);
        }
        CheckFailure::BaseLimit { base } => {
            push_i64(out, 4);
            push_i64(out, 0);
            push_i64(out, 0);
            push_i64(out, *base);
            push_i64(out, 0);
        }
    }
}

fn push_check(out: &mut String, table: &PointsTable) {
    push_table(out, table);
    match Checker::check(table) {
        Ok(report) => {
            push_i64(out, 0);
            push_i64(out, report.tie_spread);
            push_i64(out, report.max_primary_step);
            push_i64(out, report.max_tie_step);
        }
        Err(failures) => {
            push_i64(out, 1);
            push_i64(out, failures.len() as i64);
            for failure in &failures {
                push_failure(out, failure);
            }
        }
    }
}

fn set_step(table: &mut PointsTable, feature: Feature, index: usize, weight: i64) {
    table.steps.of_mut(feature)[index] = weight;
}

fn main() {
    let mut out = String::new();
    let mut tables = Vec::new();
    tables.push(PointsTable::from_scorer(&FixedRule));

    let mut wrong_way = PointsTable::from_scorer(&FixedRule);
    set_step(&mut wrong_way, Feature::Rtt, 0, 100);
    set_step(&mut wrong_way, Feature::Loss, 3, 100);
    set_step(&mut wrong_way, Feature::Delivery, 6, -100);
    tables.push(wrong_way);

    let mut off_quant = PointsTable::from_scorer(&FixedRule);
    set_step(&mut off_quant, Feature::Rtt, 2, -150);
    tables.push(off_quant);

    let mut wide_age = PointsTable::from_scorer(&FixedRule);
    for slot in wide_age.steps.age.iter_mut() {
        *slot = 16;
    }
    tables.push(wide_age);

    let mut alternating = PointsTable::from_scorer(&FixedRule);
    for (index, slot) in alternating.steps.age.iter_mut().enumerate() {
        *slot = if index % 2 == 0 { 16 } else { -16 };
    }
    tables.push(alternating);

    let mut over_limit = PointsTable::from_scorer(&FixedRule);
    set_step(&mut over_limit, Feature::Rtt, 1, -20100);
    set_step(&mut over_limit, Feature::Balance, 0, 17);
    over_limit.base = 1_000_001;
    tables.push(over_limit);

    let mut rng = SplitMix64::new(0xC0FFEE);
    for _ in 0..24 {
        let mut table = PointsTable::zero();
        table.base = (rng.next_u64() as i64) >> rng.below(40);
        for feature in Feature::ALL {
            for slot in table.steps.of_mut(feature) {
                let magnitude = rng.below(30_000) as i64;
                let sign = if rng.below(2) == 0 { 1 } else { -1 };
                *slot = sign * magnitude;
                if feature.is_primary() && rng.below(2) == 0 {
                    *slot -= *slot % 100;
                }
            }
        }
        tables.push(table);
    }

    push_i64(&mut out, tables.len() as i64);
    for table in &tables {
        push_check(&mut out, table);
    }
    print!("{out}");
    eprintln!("dumped checks {}", tables.len());
}
