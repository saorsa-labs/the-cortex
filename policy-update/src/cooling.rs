//! Cooling after a Watch removal (spec §8 "Cooling"; `DEFAULTS-USED.md` Q6).
//!
//! Cooling is keyed by the decision point only, never by the proposer.
//! [`Cooling::on_removal`] blocks, at that point, the removed policy's
//! behaviour fingerprint and every table within L1 distance
//! [`COOLING_L1_RADIUS`] of it. The block lasts 7 ticks for the point's
//! first removal, then 14, then 28, doubling with each repeat removal at
//! the same point, capped at 180 ([`cooling_ticks`]). One tick is one day
//! in the design; here it is just the caller's clock, passed in explicitly.
//!
//! A table is blocked at tick `t` while `t < until`; at `t == until` it is
//! free again.
//!
//! The removal count of a point never goes down: there is no earn-back in
//! this build (see [`crate::budget`]).
//!
//! ## The L1 radius
//!
//! Distance is the sum of absolute differences over the 43 steps. The base
//! is ignored, because adding a constant to every score changes no pick.
//! [`COOLING_L1_RADIUS`] is four primary quanta (`4 × QUANT = 400`):
//! it covers changing one primary step by up to four quanta (twice
//! mechanism A's default largest step change), a few one-quantum edits, or
//! any edit of the tie steps alone (each is bounded by the checker at 16).
//! Rescaling a table is caught by the fingerprint instead, since a rescale
//! keeps the order and so the fingerprint. The radius is a choice that
//! needs simulation; nothing here shows it is the right size.

use std::collections::BTreeMap;

use policy_poc::{Feature, PointsTable, QUANT};

use crate::hash::Hash32;

/// L1 radius (over the 43 steps, base ignored) of the neighbourhood that a
/// removal blocks.
pub const COOLING_L1_RADIUS: u64 = 4 * QUANT as u64;

/// Block length for a point's first removal, in ticks.
pub const COOLING_FIRST_TICKS: u64 = 7;

/// Longest block, in ticks.
pub const COOLING_CAP_TICKS: u64 = 180;

/// Block length after `prior_removals` earlier removals at the same point:
/// 7, 14, 28, 56, 112, then 180 for ever.
#[must_use]
pub fn cooling_ticks(prior_removals: u32) -> u64 {
    let mut ticks = COOLING_FIRST_TICKS;
    for _ in 0..prior_removals {
        ticks = ticks.saturating_mul(2);
        if ticks >= COOLING_CAP_TICKS {
            return COOLING_CAP_TICKS;
        }
    }
    ticks
}

/// The 43 steps in feature order (the STEPS44 body without its base).
fn steps_of(table: &PointsTable) -> Vec<i64> {
    let mut out = Vec::with_capacity(43);
    for feature in Feature::ALL {
        out.extend_from_slice(table.steps.of(feature));
    }
    out
}

/// L1 distance over the steps, saturating.
fn l1(a: &[i64], b: &[i64]) -> u64 {
    a.iter()
        .zip(b)
        .fold(0u64, |acc, (x, y)| acc.saturating_add(x.abs_diff(*y)))
}

#[derive(Debug, Clone)]
struct Block {
    fingerprint: Hash32,
    steps: Vec<i64>,
    until: u64,
}

#[derive(Debug, Clone, Default)]
struct PointCooling {
    removals: u32,
    blocks: Vec<Block>,
}

/// Cooling state for every decision point.
#[derive(Debug, Clone, Default)]
pub struct Cooling {
    points: BTreeMap<u16, PointCooling>,
}

impl Cooling {
    /// No point is cooling.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a Watch removal at `point` at `tick`, and return the tick at
    /// which the new block ends. Expired blocks at the point are dropped.
    pub fn on_removal(
        &mut self,
        point: u16,
        tick: u64,
        fingerprint: Hash32,
        table: &PointsTable,
    ) -> u64 {
        let state = self.points.entry(point).or_default();
        let until = tick.saturating_add(cooling_ticks(state.removals));
        state.removals = state.removals.saturating_add(1);
        state.blocks.retain(|b| tick < b.until);
        state.blocks.push(Block {
            fingerprint,
            steps: steps_of(table),
            until,
        });
        until
    }

    /// The latest tick until which `fingerprint` or `table` is blocked at
    /// `point`, if it is blocked at `tick`.
    #[must_use]
    pub fn blocked_until(
        &self,
        point: u16,
        tick: u64,
        fingerprint: &Hash32,
        table: &PointsTable,
    ) -> Option<u64> {
        let state = self.points.get(&point)?;
        let steps = steps_of(table);
        state
            .blocks
            .iter()
            .filter(|b| tick < b.until)
            .filter(|b| b.fingerprint == *fingerprint || l1(&b.steps, &steps) <= COOLING_L1_RADIUS)
            .map(|b| b.until)
            .max()
    }

    /// Whether `fingerprint` or `table` is blocked at `point` at `tick`.
    #[must_use]
    pub fn is_blocked(
        &self,
        point: u16,
        tick: u64,
        fingerprint: &Hash32,
        table: &PointsTable,
    ) -> bool {
        self.blocked_until(point, tick, fingerprint, table)
            .is_some()
    }

    /// Removals recorded at `point`.
    #[must_use]
    pub fn removals(&self, point: u16) -> u32 {
        self.points.get(&point).map_or(0, |s| s.removals)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::sha256;
    use crate::steps44::Steps44;
    use policy_poc::rng::SplitMix64;

    fn rule() -> PointsTable {
        Steps44::fixed_rule().table
    }

    fn far_table() -> PointsTable {
        let mut t = rule();
        for s in t.steps.of_mut(Feature::Rtt) {
            *s += 10 * QUANT;
        }
        t
    }

    #[test]
    fn schedule_doubles_and_caps() {
        let got: Vec<u64> = (0..8).map(cooling_ticks).collect();
        assert_eq!(got, [7, 14, 28, 56, 112, 180, 180, 180]);
        assert_eq!(cooling_ticks(u32::MAX), 180);
    }

    #[test]
    fn one_entry_change_within_radius_stays_blocked() {
        let mut c = Cooling::new();
        let fp = sha256(b"removed");
        c.on_removal(1, 100, fp, &rule());
        let other_fp = sha256(b"other");
        let mut t = rule();
        t.steps.of_mut(Feature::Loss)[2] += 4 * QUANT;
        assert!(c.is_blocked(1, 100, &other_fp, &t));
        // The base is ignored.
        t.base += 1_000_000;
        assert!(c.is_blocked(1, 100, &other_fp, &t));
    }

    #[test]
    fn outside_radius_not_blocked() {
        let mut c = Cooling::new();
        c.on_removal(1, 100, sha256(b"removed"), &rule());
        let mut t = rule();
        t.steps.of_mut(Feature::Loss)[2] += 4 * QUANT + 1;
        assert!(!c.is_blocked(1, 100, &sha256(b"other"), &t));
        assert!(!c.is_blocked(1, 100, &sha256(b"other"), &far_table()));
    }

    #[test]
    fn same_fingerprint_blocked_whatever_the_table() {
        let mut c = Cooling::new();
        let fp = sha256(b"removed");
        c.on_removal(1, 0, fp, &rule());
        assert!(c.is_blocked(1, 0, &fp, &far_table()));
    }

    #[test]
    fn doubling_per_repeat_removal_and_cap() {
        let mut c = Cooling::new();
        let mut tick = 0;
        for want in [7, 14, 28, 56, 112, 180, 180] {
            let until = c.on_removal(3, tick, sha256(&tick.to_be_bytes()), &rule());
            assert_eq!(until - tick, want);
            tick = until + 1;
        }
        assert_eq!(c.removals(3), 7);
    }

    #[test]
    fn expiry_exactly_at_the_boundary() {
        let mut c = Cooling::new();
        let fp = sha256(b"removed");
        let until = c.on_removal(1, 10, fp, &rule());
        assert_eq!(until, 17);
        assert!(c.is_blocked(1, 16, &fp, &rule()));
        assert_eq!(c.blocked_until(1, 16, &fp, &rule()), Some(17));
        assert!(!c.is_blocked(1, 17, &fp, &rule()));
    }

    #[test]
    fn point_isolation() {
        let mut c = Cooling::new();
        let fp = sha256(b"removed");
        c.on_removal(1, 0, fp, &rule());
        assert!(!c.is_blocked(2, 0, &fp, &rule()));
        assert_eq!(c.removals(2), 0);
        // A removal at point 2 does not lengthen point 1's next block.
        c.on_removal(2, 0, fp, &rule());
        assert_eq!(c.on_removal(1, 50, fp, &rule()), 50 + 14);
    }

    #[test]
    fn no_overflow_at_extremes() {
        let mut c = Cooling::new();
        let mut t = rule();
        for s in t.steps.of_mut(Feature::Rtt) {
            *s = i64::MAX;
        }
        let mut u = rule();
        for s in u.steps.of_mut(Feature::Rtt) {
            *s = i64::MIN;
        }
        assert_eq!(c.on_removal(1, u64::MAX - 1, sha256(b"x"), &t), u64::MAX);
        assert!(c.is_blocked(1, u64::MAX - 1, &sha256(b"y"), &t));
        assert!(!c.is_blocked(1, u64::MAX - 1, &sha256(b"y"), &u));
    }

    /// Property (tested): after random removals, an exactly matching
    /// fingerprint with a far table is blocked at tick t exactly when
    /// t < the latest `until` returned for it.
    #[test]
    fn property_blocks_exactly_until_expiry() {
        let mut rng = SplitMix64::new(0xC001);
        let fps: Vec<Hash32> = (0u8..4).map(|i| sha256(&[i])).collect();
        for _ in 0..200 {
            let mut c = Cooling::new();
            let mut until: BTreeMap<(u16, Hash32), u64> = BTreeMap::new();
            let mut tick = 0u64;
            for _ in 0..20 {
                tick += rng.below(60);
                let point = rng.below(3) as u16;
                let fp = fps[rng.below(4) as usize];
                let u = c.on_removal(point, tick, fp, &rule());
                let e = until.entry((point, fp)).or_insert(0);
                *e = (*e).max(u);
                for ((p, f), u) in &until {
                    // `far_table` is outside every block's radius, so only
                    // the fingerprint can block it. Ticks before `tick`
                    // are in the past and not asked about.
                    for t in [tick, u.saturating_sub(1), *u, u + 1] {
                        if t >= tick {
                            assert_eq!(c.is_blocked(*p, t, f, &far_table()), t < *u);
                        }
                    }
                }
            }
        }
    }
}
