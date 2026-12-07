//! Off-kernel repair: project any table onto the step checker's constraints
//! (spec §6, "Repair"). The kernel never repairs; proposers do.
//!
//! Steps, in order:
//!
//! 1. `base := 0` (the canonical form).
//! 2. Primary steps: force the declared direction by clamping the sign
//!    (rtt and loss to ≤ 0, delivery to ≥ 0), clamp to ±[`MAX_STEP`], then
//!    round toward zero to a multiple of [`QUANT`].
//! 3. Tie steps: clamp to ±[`MAX_TIE_STEP`], then, while the combined tie
//!    spread is at least `QUANT`, halve every tie step (toward zero). Two
//!    halvings always suffice: after them every |tie step| ≤ 4, so the
//!    spread is at most 2 × 7 × 4 = 56.
//!
//! Tested, not proved: the output always passes [`check_steps`], repair is
//! idempotent, and a valid canonical table is returned unchanged.
//!
//! [`check_steps`]: crate::checker::check_steps

use policy_poc::{Feature, PointsTable, QUANT};

use crate::checker::{tie_spread, MAX_STEP, MAX_TIE_STEP};

/// Upper bound on halving rounds; two always suffice (see module docs).
const MAX_HALVINGS: usize = 4;

/// Project `table` onto the step checker's constraints (see module docs).
#[must_use]
pub fn repair(table: &PointsTable) -> PointsTable {
    let mut out = *table;
    out.base = 0;
    for feature in [Feature::Rtt, Feature::Loss, Feature::Delivery] {
        for s in out.steps.of_mut(feature) {
            *s = repair_primary(feature, *s);
        }
    }
    for feature in [Feature::Age, Feature::Balance] {
        for s in out.steps.of_mut(feature) {
            *s = (*s).clamp(-MAX_TIE_STEP, MAX_TIE_STEP);
        }
    }
    let mut rounds = 0;
    while tie_spread(&out) >= QUANT && rounds < MAX_HALVINGS {
        for feature in [Feature::Age, Feature::Balance] {
            for s in out.steps.of_mut(feature) {
                *s /= 2;
            }
        }
        rounds += 1;
    }
    out
}

fn repair_primary(feature: Feature, weight: i64) -> i64 {
    let directed = if feature == Feature::Delivery {
        weight.max(0)
    } else {
        weight.min(0)
    };
    let clamped = directed.clamp(-MAX_STEP, MAX_STEP);
    // Integer division truncates toward zero, so the result keeps its sign
    // and stays inside the limit (MAX_STEP is a multiple of QUANT).
    clamped / QUANT * QUANT
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checker::check_steps;
    use crate::steps44::Steps44;
    use policy_poc::rng::SplitMix64;

    fn hostile_value(rng: &mut SplitMix64) -> i64 {
        match rng.below(6) {
            0 => i64::MIN,
            1 => i64::MAX,
            2 => rng.next_u64() as i64,
            3 => (rng.next_u64() as i64) >> rng.below(64),
            4 => rng.below(41) as i64 - 20,
            _ => rng.below(2 * MAX_STEP as u64 + 1) as i64 - MAX_STEP,
        }
    }

    fn hostile_table(rng: &mut SplitMix64) -> PointsTable {
        let mut t = PointsTable::zero();
        t.base = hostile_value(rng);
        for feature in Feature::ALL {
            for s in t.steps.of_mut(feature) {
                *s = hostile_value(rng);
            }
        }
        t
    }

    #[test]
    fn repair_output_always_passes_and_is_idempotent() {
        let mut rng = SplitMix64::new(0x5E9A);
        for _ in 0..100_000 {
            let t = hostile_table(&mut rng);
            let r = repair(&t);
            assert!(check_steps(&r).is_ok(), "{t:?} -> {r:?}");
            assert_eq!(r.base, 0);
            assert_eq!(repair(&r), r);
        }
    }

    #[test]
    fn repair_of_valid_canonical_table_is_identity() {
        let rule = Steps44::fixed_rule().canonical().table;
        assert!(check_steps(&rule).is_ok());
        assert_eq!(repair(&rule), rule);
        let mut t = rule;
        t.steps.age = [16, -16, 16, -16, 16, -16, 16];
        assert_eq!(repair(&t), t);
    }

    #[test]
    fn repair_examples() {
        let mut t = PointsTable::zero();
        t.base = 77;
        t.steps.rtt[0] = 250; // wrong way -> 0
        t.steps.rtt[1] = -250; // rounds toward zero -> -200
        t.steps.delivery[0] = i64::MAX; // clamped -> MAX_STEP
        t.steps.age = [16; 7]; // spread 112 -> halved to 8s: 56
        let r = repair(&t);
        assert_eq!(r.base, 0);
        assert_eq!(r.steps.rtt[0], 0);
        assert_eq!(r.steps.rtt[1], -200);
        assert_eq!(r.steps.delivery[0], MAX_STEP);
        assert_eq!(r.steps.age, [8; 7]);
    }
}
