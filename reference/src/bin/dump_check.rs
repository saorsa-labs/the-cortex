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

fn one_step(feature: Feature, weight: i64) -> PointsTable {
    let mut table = PointsTable::zero();
    set_step(&mut table, feature, 0, weight);
    table
}

fn with_base(base: i64) -> PointsTable {
    let mut table = PointsTable::zero();
    table.base = base;
    table
}

/// Climb by 16 until `target`, then one remainder. `target` is at most 7 * 16.
fn climb(slots: &mut [i64], mut target: i64) {
    for slot in slots.iter_mut() {
        let step = target.min(16);
        *slot = step;
        target -= step;
    }
}

fn age_spread(target: i64) -> PointsTable {
    let mut table = PointsTable::zero();
    climb(&mut table.steps.age, target);
    table
}

fn split_spread(age: i64, balance: i64) -> PointsTable {
    let mut table = PointsTable::zero();
    climb(&mut table.steps.age, age);
    climb(&mut table.steps.balance, balance);
    table
}

/// Primary steps sit on the magnitude limit, and the age spread is 96.
fn near_limit(base: i64) -> PointsTable {
    let mut table = PointsTable::zero();
    table.base = base;
    for slot in table.steps.rtt.iter_mut() {
        *slot = -20_000;
    }
    for slot in table.steps.loss.iter_mut() {
        *slot = -20_000;
    }
    for slot in table.steps.delivery.iter_mut() {
        *slot = 20_000;
    }
    for (index, slot) in table.steps.age.iter_mut().enumerate() {
        *slot = if index < 6 { 16 } else { 0 };
    }
    table
}

/// Steps stay inside the limits, with tie steps too small to reach spread 100.
fn random_passing(rng: &mut SplitMix64) -> PointsTable {
    let mut table = PointsTable::zero();
    let magnitude = rng.below(1_000_001) as i64;
    table.base = if rng.below(2) == 0 { magnitude } else { -magnitude };
    for slot in table.steps.rtt.iter_mut() {
        *slot = -((rng.below(201) as i64) * 100);
    }
    for slot in table.steps.loss.iter_mut() {
        *slot = -((rng.below(201) as i64) * 100);
    }
    for slot in table.steps.delivery.iter_mut() {
        *slot = (rng.below(201) as i64) * 100;
    }
    for feature in [Feature::Age, Feature::Balance] {
        for slot in table.steps.of_mut(feature) {
            *slot = rng.below(9) as i64 - 4;
        }
    }
    table
}

fn random_hostile(rng: &mut SplitMix64) -> PointsTable {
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
    table
}

fn failure_kinds(table: &PointsTable, kinds: &mut [bool; 5]) -> bool {
    match Checker::check(table) {
        Ok(_) => true,
        Err(failures) => {
            for failure in failures {
                match failure {
                    CheckFailure::Direction { .. } => kinds[0] = true,
                    CheckFailure::PrimaryNotQuantized { .. } => kinds[1] = true,
                    CheckFailure::TieSpreadTooLarge { .. } => kinds[2] = true,
                    CheckFailure::StepLimit { .. } => kinds[3] = true,
                    CheckFailure::BaseLimit { .. } => kinds[4] = true,
                }
            }
            false
        }
    }
}

fn main() {
    let mut out = String::new();
    let mut tables = Vec::new();

    // Passing tables, including the limits and the spreads just below 100.
    tables.push(PointsTable::from_scorer(&FixedRule));
    tables.push(PointsTable::zero());
    tables.push(with_base(1_000_000));
    tables.push(with_base(-1_000_000));
    tables.push(with_base(999_999));
    tables.push(with_base(-999_999));
    tables.push(one_step(Feature::Delivery, 20_000));
    tables.push(one_step(Feature::Delivery, 19_900));
    tables.push(one_step(Feature::Rtt, -20_000));
    tables.push(one_step(Feature::Rtt, -19_900));
    tables.push(one_step(Feature::Age, 16));
    tables.push(one_step(Feature::Age, 15));
    tables.push(one_step(Feature::Age, -16));
    tables.push(one_step(Feature::Age, -15));
    tables.push(one_step(Feature::Balance, 16));
    tables.push(age_spread(99));
    tables.push(split_spread(50, 49));
    tables.push(near_limit(1_000_000));
    tables.push(near_limit(-1_000_000));
    let mut alternating = PointsTable::zero();
    for (index, slot) in alternating.steps.age.iter_mut().enumerate() {
        *slot = if index % 2 == 0 { 16 } else { -16 };
    }
    tables.push(alternating);

    let mut passing_rng = SplitMix64::new(0xA11CE);
    for _ in 0..20 {
        tables.push(random_passing(&mut passing_rng));
    }

    // One failing table for each failure kind, plus ±1 around every limit,
    // spreads of 100 and 101, and `i64` extremes.
    let mut wrong_way = PointsTable::from_scorer(&FixedRule);
    set_step(&mut wrong_way, Feature::Rtt, 0, 100);
    set_step(&mut wrong_way, Feature::Loss, 3, 100);
    set_step(&mut wrong_way, Feature::Delivery, 6, -100);
    tables.push(wrong_way);
    tables.push(one_step(Feature::Rtt, 1));
    tables.push(one_step(Feature::Rtt, 20_000));
    tables.push(one_step(Feature::Rtt, 20_001));
    tables.push(one_step(Feature::Rtt, -150));
    tables.push(one_step(Feature::Rtt, -19_999));
    tables.push(one_step(Feature::Rtt, -20_001));
    tables.push(one_step(Feature::Delivery, 19_999));
    tables.push(one_step(Feature::Delivery, 20_001));
    tables.push(one_step(Feature::Loss, -20_100));
    tables.push(one_step(Feature::Age, 17));
    tables.push(one_step(Feature::Age, -17));
    tables.push(one_step(Feature::Balance, 17));
    tables.push(age_spread(100));
    tables.push(age_spread(101));
    tables.push(split_spread(50, 50));
    tables.push(split_spread(50, 51));
    let mut wide_age = PointsTable::zero();
    for slot in wide_age.steps.age.iter_mut() {
        *slot = 16;
    }
    tables.push(wide_age);
    tables.push(with_base(1_000_001));
    tables.push(with_base(-1_000_001));
    let mut over_limit = PointsTable::zero();
    set_step(&mut over_limit, Feature::Rtt, 1, -20_100);
    set_step(&mut over_limit, Feature::Balance, 0, 17);
    over_limit.base = 1_000_001;
    tables.push(over_limit);
    for feature in Feature::ALL {
        tables.push(one_step(feature, i64::MAX));
        tables.push(one_step(feature, i64::MIN));
    }
    tables.push(with_base(i64::MAX));
    tables.push(with_base(i64::MIN));

    let mut hostile_rng = SplitMix64::new(0xC0FFEE);
    for _ in 0..8 {
        tables.push(random_hostile(&mut hostile_rng));
    }

    let mut passes = 0usize;
    let mut kinds = [false; 5];
    for table in &tables {
        if failure_kinds(table, &mut kinds) {
            passes += 1;
        }
    }
    assert!(passes >= 20, "need at least 20 passing tables, got {passes}");
    assert!(kinds.iter().all(|seen| *seen), "missing a failure kind: {kinds:?}");

    push_i64(&mut out, tables.len() as i64);
    for table in &tables {
        push_check(&mut out, table);
    }
    print!("{out}");
    eprintln!("dumped checks {} passing {passes}", tables.len());
}
