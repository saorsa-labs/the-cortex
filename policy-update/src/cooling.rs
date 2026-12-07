//! Cooling after a Watch removal (spec §8 "Cooling"; `DEFAULTS-USED.md` D6),
//! and the live-only re-entry rule (spec §1, V5 spec R5).
//!
//! Cooling is keyed by the decision point only, never by the proposer.
//! [`Cooling::on_removal`] takes the removed [`AdmittedPolicy`] (so its id,
//! fingerprint, point and table cannot be mixed up) and records three things
//! at its point:
//!
//! * **Point cooling.** The whole point is blocked for
//!   [`COOLING_POINT_TICKS`]: no trial of any policy starts there (spec §8
//!   "cooling applies to the decision point"; V5 spec R1 "removal puts the
//!   point into cooling").
//! * **Table block.** The removed policy's behaviour fingerprint, and every
//!   table within L1 distance [`COOLING_L1_RADIUS`] of it, stay blocked for
//!   longer: 7 ticks for the point's first removal, then 14, then 28,
//!   doubling with each repeat removal at the same point, capped at 180
//!   ([`cooling_ticks`]). The table block is never shorter than the point
//!   block, and is longer from the second removal on. The doubling counts
//!   every removal at the point, of any table, and never decays: stricter
//!   than spec §8's "each repeat removal", and a choice that needs
//!   simulation.
//! * **Removed-policy history.** The removed policy's id and fingerprint,
//!   for ever. A policy the Watch removed may come back only through a live
//!   trial, never a trial on copies (spec §1 "re-entry only by a fresh live
//!   Trial"; V5 spec R5 `pointStep_reentry_live`, `removedEver`).
//!   [`Cooling::requires_live`] is true for a policy whose id *or*
//!   fingerprint was removed at its point. The history is bounded: at most
//!   [`COOLING_MAX_REMOVED_PER_POINT`] entries per point. On overflow the
//!   point fails closed: the list is dropped and *every* later trial at the
//!   point must be live. Near tables (within the L1 radius) with another id
//!   and fingerprint are not in the history; they are covered by the table
//!   block only while it lasts.
//!
//! One tick is one day in the design; here it is just the caller's clock,
//! passed in explicitly. A block covers tick `t` while
//! `start ≤ t < start + ticks` ([`CoolingSpan::covers`]); the end is never
//! computed in `u64`, so no block is shortened by saturation near
//! `u64::MAX`.
//!
//! **Ticks only move forward.** [`Cooling`] keeps the newest tick it has
//! seen. A check at an older tick is refused ([`CoolingError::StaleTick`]),
//! so an out-of-order tick cannot step back past a block. A removal at an
//! older tick is recorded as if at the newest tick, which can only make the
//! block end later. The tick must come from the node's own clock: one
//! far-future tick (say `u64::MAX`) makes every later check `stale_tick`
//! until the state is rebuilt, so a bad clock wedges cooling closed (it
//! fails closed, never open).
//!
//! **Bounded state and work.** A point keeps at most
//! [`COOLING_MAX_BLOCKS_PER_POINT`] table blocks. Expired blocks are dropped
//! at each removal, and a repeat removal of the same table (same
//! fingerprint and steps) extends its block instead of adding one. When a
//! new block does not fit, the block that ends first (ties: smaller
//! fingerprint, then smaller steps) is evicted, and the point block is
//! extended to at least that block's end: the evicted table stays blocked
//! for as long as before, along with every other table at the point. So
//! eviction never shortens a block; it widens point cooling instead. A
//! check is O(log P) for the point block (P points in the map, at most one
//! entry per `u16` point), at most [`COOLING_MAX_REMOVED_PER_POINT`] hash
//! comparisons for the history, and at most
//! [`COOLING_MAX_BLOCKS_PER_POINT`] × 43 step comparisons for the table
//! blocks.
//!
//! The removal count of a point never goes down: there is no earn-back in
//! this build (see [`crate::budget`]).
//!
//! ## The L1 radius
//!
//! Distance is the sum of absolute differences over the 43 steps. The base
//! is ignored, because adding a constant to every score changes no pick.
//! [`COOLING_L1_RADIUS`] is four primary quanta (`4 × QUANT = 400`). It
//! covers changing one primary step by up to four quanta (twice mechanism
//! A's default largest step change), a few one-quantum edits, or tie-step
//! edits with a total change of at most 400. It does not cover every
//! tie-only edit: there are 14 tie steps, each in `[−16, 16]`, so two valid
//! tables can differ by up to 448 in the tie steps alone.
//!
//! **Known gap.** A rescale of the primary steps keeps the order, and so
//! the fingerprint, but moves far in L1. Combined with a one-unit tie edit
//! that changes the fingerprint, it evades the table block. The point block
//! still applies for its length. Normalising scale before measuring L1 is
//! not built. The radius is a choice that needs simulation; nothing here
//! shows it is the right size.

use std::collections::BTreeMap;

use policy_poc::{Feature, FeatureSteps, PointsTable, QUANT};

use crate::band_guard::AdmittedPolicy;
use crate::hash::Hash32;

/// L1 radius (over the 43 steps, base ignored) of the neighbourhood that a
/// removal blocks.
pub const COOLING_L1_RADIUS: u64 = 4 * QUANT as u64;

/// How long a removal blocks the whole point, in ticks.
pub const COOLING_POINT_TICKS: u64 = 7;

/// Table block length for a point's first removal, in ticks.
pub const COOLING_FIRST_TICKS: u64 = 7;

/// Longest table block, in ticks.
pub const COOLING_CAP_TICKS: u64 = 180;

/// Most table blocks kept per point.
pub const COOLING_MAX_BLOCKS_PER_POINT: usize = 8;

/// Most removed policies remembered per point for the live-only re-entry
/// rule. Past this, every later trial at the point must be live.
pub const COOLING_MAX_REMOVED_PER_POINT: usize = 32;

const STEP_COUNT: usize = FeatureSteps::COUNT;

/// Table block length after `prior_removals` earlier removals at the same
/// point: 7, 14, 28, 56, 112, then 180 for ever.
#[must_use]
pub fn cooling_ticks(prior_removals: u32) -> u64 {
    let mut ticks = COOLING_FIRST_TICKS;
    for _ in 0..prior_removals {
        ticks *= 2;
        if ticks >= COOLING_CAP_TICKS {
            return COOLING_CAP_TICKS;
        }
    }
    ticks
}

/// A block: from tick `start` for `ticks` ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoolingSpan {
    start: u64,
    ticks: u64,
}

impl CoolingSpan {
    /// First blocked tick.
    #[must_use]
    pub const fn start(&self) -> u64 {
        self.start
    }

    /// Length in ticks.
    #[must_use]
    pub const fn ticks(&self) -> u64 {
        self.ticks
    }

    /// The first free tick, or `None` if that is past `u64::MAX` (the
    /// block then covers every later tick).
    #[must_use]
    pub const fn until(&self) -> Option<u64> {
        self.start.checked_add(self.ticks)
    }

    /// Whether the block covers `tick`.
    #[must_use]
    pub const fn covers(&self, tick: u64) -> bool {
        tick >= self.start && tick - self.start < self.ticks
    }

    fn end(&self) -> u128 {
        u128::from(self.start) + u128::from(self.ticks)
    }

    /// Whichever of the two ends later (`self` on a tie).
    fn later(self, other: CoolingSpan) -> CoolingSpan {
        if other.end() > self.end() {
            other
        } else {
            self
        }
    }
}

/// The two blocks a removal set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Removal {
    /// The point block in force after the removal.
    pub point: CoolingSpan,
    /// The table block in force for the removed table after the removal.
    pub table: CoolingSpan,
}

/// Why a cooling check was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoolingError {
    /// The tick is older than the newest tick seen.
    StaleTick {
        /// Tick asked for.
        tick: u64,
        /// Newest tick seen.
        newest: u64,
    },
}

impl CoolingError {
    /// A stable machine-readable reason code.
    #[must_use]
    pub const fn reason_code(&self) -> &'static str {
        match self {
            CoolingError::StaleTick { .. } => "stale_tick",
        }
    }
}

impl std::fmt::Display for CoolingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.reason_code())
    }
}

impl std::error::Error for CoolingError {}

/// The 43 steps in feature order (the STEPS44 body without its base).
fn steps_of(table: &PointsTable) -> [i64; STEP_COUNT] {
    let mut out = [0i64; STEP_COUNT];
    let all = Feature::ALL.iter().flat_map(|f| table.steps.of(*f).iter());
    for (slot, v) in out.iter_mut().zip(all) {
        *slot = *v;
    }
    out
}

/// Whether the L1 distance over the steps is within the radius. Summed in
/// u128, so nothing overflows or saturates.
fn within_radius(a: &[i64; STEP_COUNT], b: &[i64; STEP_COUNT]) -> bool {
    let d: u128 = a
        .iter()
        .zip(b)
        .map(|(x, y)| u128::from(x.abs_diff(*y)))
        .sum();
    d <= u128::from(COOLING_L1_RADIUS)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Block {
    fingerprint: Hash32,
    steps: [i64; STEP_COUNT],
    span: CoolingSpan,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct PointCooling {
    removals: u32,
    evictions: u32,
    point: Option<CoolingSpan>,
    blocks: Vec<Block>,
    /// `(id, fingerprint)` of every policy removed here, unless `all_live`.
    removed: Vec<(Hash32, Hash32)>,
    /// The history overflowed: every trial here must be live.
    all_live: bool,
}

impl PointCooling {
    fn extend_point(&mut self, span: CoolingSpan) {
        self.point = Some(self.point.map_or(span, |p| p.later(span)));
    }

    /// Add or extend the block for one removed table, evicting the block
    /// that ends first if the point is full.
    fn add_block(&mut self, fingerprint: Hash32, steps: [i64; STEP_COUNT], span: CoolingSpan) {
        let same = |b: &&mut Block| b.fingerprint == fingerprint && b.steps == steps;
        if let Some(b) = self.blocks.iter_mut().find(same) {
            b.span = b.span.later(span);
            return;
        }
        if self.blocks.len() >= COOLING_MAX_BLOCKS_PER_POINT {
            let first = self
                .blocks
                .iter()
                .enumerate()
                .min_by_key(|(_, b)| (b.span.end(), b.fingerprint, b.steps))
                .map(|(i, _)| i);
            if let Some(i) = first {
                let evicted = self.blocks.swap_remove(i);
                self.extend_point(evicted.span);
                self.evictions = self.evictions.saturating_add(1);
            }
        }
        self.blocks.push(Block {
            fingerprint,
            steps,
            span,
        });
    }

    /// Remember a removed policy; on overflow, make the point live-only.
    fn note_removed(&mut self, id: Hash32, fingerprint: Hash32) {
        if self.all_live || self.removed.contains(&(id, fingerprint)) {
            return;
        }
        if self.removed.len() >= COOLING_MAX_REMOVED_PER_POINT {
            self.all_live = true;
            self.removed = Vec::new();
            return;
        }
        self.removed.push((id, fingerprint));
    }

    fn requires_live(&self, id: &Hash32, fingerprint: &Hash32) -> bool {
        self.all_live
            || self
                .removed
                .iter()
                .any(|(i, f)| i == id || f == fingerprint)
    }
}

/// Cooling state for every decision point. Not `Clone`: a copy restored
/// later would undo removals. Owned by
/// [`crate::lifecycle_gate::NodeTrialState`] for the gate.
#[derive(Debug, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(Clone))]
pub struct Cooling {
    newest_tick: Option<u64>,
    points: BTreeMap<u16, PointCooling>,
}

impl Cooling {
    /// No point is cooling.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The newest tick seen, if any.
    #[must_use]
    pub const fn newest_tick(&self) -> Option<u64> {
        self.newest_tick
    }

    fn check_tick(&self, tick: u64) -> Result<(), CoolingError> {
        match self.newest_tick {
            Some(newest) if tick < newest => Err(CoolingError::StaleTick { tick, newest }),
            _ => Ok(()),
        }
    }

    /// Record `tick` as seen.
    ///
    /// # Errors
    /// [`CoolingError::StaleTick`] for a tick older than the newest seen;
    /// nothing changes.
    pub fn observe_tick(&mut self, tick: u64) -> Result<(), CoolingError> {
        self.check_tick(tick)?;
        self.newest_tick = Some(tick);
        Ok(())
    }

    /// Record `tick` as seen if it is newer; never moves the clock back.
    pub(crate) fn advance_tick(&mut self, tick: u64) {
        self.newest_tick = Some(self.newest_tick.map_or(tick, |n| n.max(tick)));
    }

    /// Record a Watch removal of `policy` at its point. A `tick` older than
    /// the newest seen is raised to the newest. Returns the point and table
    /// blocks now in force. The policy is also remembered for the live-only
    /// re-entry rule ([`Self::requires_live`]).
    pub fn on_removal(&mut self, tick: u64, policy: &AdmittedPolicy) -> Removal {
        self.record_removal(
            policy.point(),
            tick,
            policy.id(),
            policy.fingerprint(),
            policy.table(),
        )
    }

    /// [`Self::on_removal`] from the raw parts (crate-private, so callers
    /// cannot pass an id where a fingerprint belongs).
    pub(crate) fn record_removal(
        &mut self,
        point: u16,
        tick: u64,
        id: Hash32,
        fingerprint: Hash32,
        table: &PointsTable,
    ) -> Removal {
        let tick = self.newest_tick.map_or(tick, |n| n.max(tick));
        self.newest_tick = Some(tick);
        let state = self.points.entry(point).or_default();
        let table_span = CoolingSpan {
            start: tick,
            ticks: cooling_ticks(state.removals),
        };
        state.removals = state.removals.saturating_add(1);
        state.note_removed(id, fingerprint);
        state.extend_point(CoolingSpan {
            start: tick,
            ticks: COOLING_POINT_TICKS,
        });
        state.blocks.retain(|b| b.span.covers(tick));
        let steps = steps_of(table);
        state.add_block(fingerprint, steps, table_span);
        let table = state
            .blocks
            .iter()
            .find(|b| b.fingerprint == fingerprint && b.steps == steps)
            .map_or(table_span, |b| b.span);
        let point = state.point.unwrap_or(table_span);
        Removal { point, table }
    }

    /// The point block covering `tick` at `point`, if any. O(log P).
    ///
    /// # Errors
    /// [`CoolingError::StaleTick`] for a tick older than the newest seen.
    pub fn point_blocked(
        &self,
        point: u16,
        tick: u64,
    ) -> Result<Option<CoolingSpan>, CoolingError> {
        self.check_tick(tick)?;
        Ok(self
            .points
            .get(&point)
            .and_then(|s| s.point)
            .filter(|p| p.covers(tick)))
    }

    /// The latest-ending table block at the policy's point covering `tick`
    /// that matches its fingerprint or has its table within the L1 radius,
    /// if any. At most [`COOLING_MAX_BLOCKS_PER_POINT`] blocks are compared.
    ///
    /// This is the table check only. An evicted table block is moved into
    /// the point block, so a caller must also check [`Self::point_blocked`]
    /// (or use [`Self::blocked`] or [`Self::is_blocked`]).
    ///
    /// # Errors
    /// [`CoolingError::StaleTick`] for a tick older than the newest seen.
    pub fn table_blocked(
        &self,
        tick: u64,
        policy: &AdmittedPolicy,
    ) -> Result<Option<CoolingSpan>, CoolingError> {
        let fp = policy.fingerprint();
        self.table_blocked_by(policy.point(), tick, &fp, policy.table())
    }

    pub(crate) fn table_blocked_by(
        &self,
        point: u16,
        tick: u64,
        fingerprint: &Hash32,
        table: &PointsTable,
    ) -> Result<Option<CoolingSpan>, CoolingError> {
        self.check_tick(tick)?;
        let Some(state) = self.points.get(&point) else {
            return Ok(None);
        };
        let steps = steps_of(table);
        Ok(state
            .blocks
            .iter()
            .filter(|b| b.span.covers(tick))
            .filter(|b| b.fingerprint == *fingerprint || within_radius(&b.steps, &steps))
            .map(|b| b.span)
            .max_by_key(CoolingSpan::end))
    }

    /// The point block if one covers `tick`, else the table block.
    ///
    /// # Errors
    /// [`CoolingError::StaleTick`] for a tick older than the newest seen.
    pub fn blocked(
        &self,
        tick: u64,
        policy: &AdmittedPolicy,
    ) -> Result<Option<CoolingSpan>, CoolingError> {
        let fp = policy.fingerprint();
        self.blocked_by(policy.point(), tick, &fp, policy.table())
    }

    pub(crate) fn blocked_by(
        &self,
        point: u16,
        tick: u64,
        fingerprint: &Hash32,
        table: &PointsTable,
    ) -> Result<Option<CoolingSpan>, CoolingError> {
        match self.point_blocked(point, tick)? {
            Some(span) => Ok(Some(span)),
            None => self.table_blocked_by(point, tick, fingerprint, table),
        }
    }

    /// Whether a trial of `policy` at its point at `tick` is refused:
    /// blocked, or the tick is stale (fails closed).
    #[must_use]
    pub fn is_blocked(&self, tick: u64, policy: &AdmittedPolicy) -> bool {
        let fp = policy.fingerprint();
        self.is_blocked_by(policy.point(), tick, &fp, policy.table())
    }

    pub(crate) fn is_blocked_by(
        &self,
        point: u16,
        tick: u64,
        fingerprint: &Hash32,
        table: &PointsTable,
    ) -> bool {
        !matches!(self.blocked_by(point, tick, fingerprint, table), Ok(None))
    }

    /// Whether `policy` may re-enter its point only through a live trial:
    /// its id or fingerprint was removed there, or the point's history
    /// overflowed. Never expires.
    #[must_use]
    pub fn requires_live(&self, policy: &AdmittedPolicy) -> bool {
        self.requires_live_by(policy.point(), &policy.id(), &policy.fingerprint())
    }

    pub(crate) fn requires_live_by(&self, point: u16, id: &Hash32, fingerprint: &Hash32) -> bool {
        self.points
            .get(&point)
            .is_some_and(|s| s.requires_live(id, fingerprint))
    }

    /// Removals recorded at `point`.
    #[must_use]
    pub fn removals(&self, point: u16) -> u32 {
        self.points.get(&point).map_or(0, |s| s.removals)
    }

    /// Table blocks held for `point` (expired ones included until the next
    /// removal there).
    #[must_use]
    pub fn blocks_held(&self, point: u16) -> usize {
        self.points.get(&point).map_or(0, |s| s.blocks.len())
    }

    /// Table blocks evicted at `point` (each moved into point cooling).
    #[must_use]
    pub fn evictions(&self, point: u16) -> u32 {
        self.points.get(&point).map_or(0, |s| s.evictions)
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

    /// A table `k` quanta away from the rule on one RTT step: tables for
    /// different `k ≥ 5` are outside each other's radius.
    fn spaced(k: i64) -> PointsTable {
        let mut t = rule();
        t.steps.of_mut(Feature::Rtt)[0] += 5 * k * QUANT;
        t
    }

    /// A removal whose id is its fingerprint (the tests that need distinct
    /// ids call `record_removal` directly).
    fn rm(c: &mut Cooling, point: u16, tick: u64, fp: Hash32, table: &PointsTable) -> Removal {
        c.record_removal(point, tick, fp, fp, table)
    }

    #[test]
    fn schedule_doubles_and_caps() {
        let got: Vec<u64> = (0..8).map(cooling_ticks).collect();
        assert_eq!(got, [7, 14, 28, 56, 112, 180, 180, 180]);
        assert_eq!(cooling_ticks(u32::MAX), 180);
        assert!((0..40).all(|k| cooling_ticks(k) >= COOLING_POINT_TICKS));
    }

    #[test]
    fn removal_cools_the_whole_point_then_only_the_table() {
        let mut c = Cooling::new();
        let fp = sha256(b"removed");
        let r = rm(&mut c, 1, 100, fp, &rule());
        assert_eq!(r.point.until(), Some(100 + COOLING_POINT_TICKS));
        // Any table at the point, however far, is blocked by point cooling.
        let other = sha256(b"other");
        for t in 100..100 + COOLING_POINT_TICKS {
            assert_eq!(c.point_blocked(1, t), Ok(Some(r.point)));
            assert!(c.is_blocked_by(1, t, &other, &far_table()));
        }
        assert!(!c.is_blocked_by(1, 107, &other, &far_table()));
        // A second removal: the point cools for 7 more ticks, the removed
        // table for 14.
        let r2 = rm(&mut c, 1, 200, fp, &rule());
        assert_eq!(r2.point.until(), Some(207));
        assert_eq!(r2.table.until(), Some(214));
        assert!(c.is_blocked_by(1, 206, &other, &far_table()));
        assert!(!c.is_blocked_by(1, 207, &other, &far_table()));
        assert!(c.is_blocked_by(1, 213, &fp, &rule()));
        assert!(c.is_blocked_by(1, 213, &other, &rule()));
        assert_eq!(c.blocked_by(1, 213, &fp, &rule()), Ok(Some(r2.table)));
        assert!(!c.is_blocked_by(1, 214, &fp, &rule()));
    }

    #[test]
    fn one_entry_change_within_radius_stays_blocked() {
        let mut c = Cooling::new();
        let fp = sha256(b"removed");
        rm(&mut c, 1, 100, fp, &rule());
        let other_fp = sha256(b"other");
        let mut t = rule();
        t.steps.of_mut(Feature::Loss)[2] += 4 * QUANT;
        assert!(c.table_blocked_by(1, 100, &other_fp, &t).unwrap().is_some());
        // The base is ignored.
        t.base += 1_000_000;
        assert!(c.table_blocked_by(1, 100, &other_fp, &t).unwrap().is_some());
    }

    #[test]
    fn outside_radius_not_table_blocked() {
        let mut c = Cooling::new();
        rm(&mut c, 1, 100, sha256(b"removed"), &rule());
        let mut t = rule();
        t.steps.of_mut(Feature::Loss)[2] += 4 * QUANT + 1;
        let other = sha256(b"other");
        assert_eq!(c.table_blocked_by(1, 100, &other, &t), Ok(None));
        assert_eq!(c.table_blocked_by(1, 100, &other, &far_table()), Ok(None));
        // ... but the point block still refuses it on the removal tick.
        assert!(c.is_blocked_by(1, 100, &other, &t));
    }

    #[test]
    fn same_fingerprint_blocked_whatever_the_table() {
        let mut c = Cooling::new();
        let fp = sha256(b"removed");
        rm(&mut c, 1, 0, fp, &rule());
        assert!(c
            .table_blocked_by(1, 0, &fp, &far_table())
            .unwrap()
            .is_some());
    }

    #[test]
    fn doubling_per_repeat_removal_and_cap() {
        let mut c = Cooling::new();
        let mut tick = 0;
        for want in [7, 14, 28, 56, 112, 180, 180] {
            let r = rm(&mut c, 3, tick, sha256(&tick.to_be_bytes()), &rule());
            assert_eq!(r.table.start(), tick);
            assert_eq!(r.table.ticks(), want);
            tick = r.table.until().unwrap() + 1;
        }
        assert_eq!(c.removals(3), 7);
    }

    #[test]
    fn expiry_exactly_at_the_boundary() {
        let mut c = Cooling::new();
        let fp = sha256(b"removed");
        let r = rm(&mut c, 1, 10, fp, &rule());
        assert_eq!(r.table.until(), Some(17));
        assert!(c.is_blocked_by(1, 16, &fp, &rule()));
        assert_eq!(c.blocked_by(1, 16, &fp, &rule()), Ok(Some(r.point)));
        assert!(!c.is_blocked_by(1, 17, &fp, &rule()));
    }

    #[test]
    fn point_isolation() {
        let mut c = Cooling::new();
        let fp = sha256(b"removed");
        rm(&mut c, 1, 0, fp, &rule());
        assert!(!c.is_blocked_by(2, 0, &fp, &rule()));
        assert_eq!(c.removals(2), 0);
        assert!(!c.requires_live_by(2, &fp, &fp));
        // A removal at point 2 does not lengthen point 1's next block.
        rm(&mut c, 2, 0, fp, &rule());
        assert_eq!(rm(&mut c, 1, 50, fp, &rule()).table.until(), Some(64));
    }

    #[test]
    fn stale_ticks_are_refused_and_removals_never_end_earlier() {
        let mut c = Cooling::new();
        let fp = sha256(b"removed");
        rm(&mut c, 1, 100, fp, &rule());
        let stale = CoolingError::StaleTick {
            tick: 99,
            newest: 100,
        };
        assert_eq!(c.point_blocked(1, 99), Err(stale));
        assert_eq!(c.blocked_by(1, 99, &fp, &rule()), Err(stale));
        assert_eq!(stale.reason_code(), "stale_tick");
        assert!(c.is_blocked_by(2, 99, &fp, &far_table()));
        assert_eq!(c.observe_tick(99), Err(stale));
        c.observe_tick(150).unwrap();
        assert_eq!(c.newest_tick(), Some(150));
        // A removal reported at an older tick runs from the newest tick.
        let r = rm(&mut c, 2, 120, fp, &rule());
        assert_eq!(r.point.start(), 150);
        assert_eq!(r.table.until(), Some(157));
        assert!(c.is_blocked_by(2, 156, &fp, &rule()));
    }

    /// One far-future tick wedges cooling closed: every later check is
    /// stale, so every start is refused.
    #[test]
    fn far_future_tick_fails_closed() {
        let mut c = Cooling::new();
        c.observe_tick(u64::MAX).unwrap();
        assert!(c.is_blocked_by(1, 1_000, &sha256(b"a"), &far_table()));
        assert_eq!(
            c.point_blocked(1, 1_000).unwrap_err().reason_code(),
            "stale_tick"
        );
    }

    #[test]
    fn no_overflow_or_saturation_at_the_top() {
        let mut c = Cooling::new();
        let fp = sha256(b"x");
        let r = rm(&mut c, 1, u64::MAX, fp, &rule());
        assert_eq!(r.point.until(), None);
        assert_eq!(r.table.ticks(), COOLING_FIRST_TICKS);
        assert!(c.is_blocked_by(1, u64::MAX, &fp, &rule()));
        assert!(c.is_blocked_by(1, u64::MAX, &sha256(b"y"), &far_table()));
        // Extreme steps: the L1 sum does not overflow.
        let mut t = rule();
        for s in t.steps.of_mut(Feature::Rtt) {
            *s = i64::MAX;
        }
        let mut u = rule();
        for s in u.steps.of_mut(Feature::Rtt) {
            *s = i64::MIN;
        }
        let mut c = Cooling::new();
        rm(&mut c, 1, u64::MAX - 1, sha256(b"x"), &t);
        let y = sha256(b"y");
        assert!(c
            .table_blocked_by(1, u64::MAX - 1, &y, &t)
            .unwrap()
            .is_some());
        assert_eq!(c.table_blocked_by(1, u64::MAX - 1, &y, &u), Ok(None));
    }

    #[test]
    fn repeat_removal_of_the_same_table_is_deduplicated() {
        let mut c = Cooling::new();
        let fp = sha256(b"removed");
        for k in 0..50u64 {
            rm(&mut c, 1, k, fp, &rule());
        }
        assert_eq!(c.blocks_held(1), 1);
        assert_eq!(c.removals(1), 50);
        assert_eq!(c.points[&1].removed.len(), 1);
        let r = rm(&mut c, 1, 50, fp, &rule());
        assert_eq!(r.table.until(), Some(50 + COOLING_CAP_TICKS));
    }

    #[test]
    fn blocks_are_capped_and_eviction_moves_protection_to_the_point() {
        let mut c = Cooling::new();
        let fps: Vec<Hash32> = (0u8..20).map(|i| sha256(&[i])).collect();
        let mut spans = Vec::new();
        for (k, fp) in fps.iter().enumerate() {
            let r = rm(&mut c, 1, k as u64, *fp, &spaced(k as i64 + 1));
            spans.push(r.table);
            assert!(c.blocks_held(1) <= COOLING_MAX_BLOCKS_PER_POINT);
        }
        assert_eq!(c.blocks_held(1), COOLING_MAX_BLOCKS_PER_POINT);
        assert!(c.evictions(1) > 0);
        let now = fps.len() as u64 - 1;
        // Eviction widened point cooling past a single removal's 7 ticks.
        let point = c.point_blocked(1, now).unwrap().unwrap();
        assert!(point.until().unwrap() > now + COOLING_POINT_TICKS);
        // Every removed table stays blocked for at least its own span, held
        // either by its table block or by the extended point block.
        for (k, fp) in fps.iter().enumerate() {
            let span = spans[k];
            let mut t = now;
            while span.covers(t) {
                assert!(c.is_blocked_by(1, t, fp, &spaced(k as i64 + 1)), "{k} {t}");
                t += 1;
            }
        }
    }

    /// Ties on the end tick are broken by fingerprint, then steps, so the
    /// evicted block does not depend on storage order.
    #[test]
    fn eviction_tie_break_is_by_fingerprint_then_steps() {
        // A full point of blocks with the same fingerprint and span but
        // different steps, filled in two orders, then one more block: the
        // evicted block must be the same whatever the storage order.
        let fp = sha256(b"same");
        let n = COOLING_MAX_BLOCKS_PER_POINT as i64;
        let span = CoolingSpan { start: 0, ticks: 7 };
        let fill = |order: Vec<i64>| {
            let mut p = PointCooling::default();
            for k in order {
                p.add_block(fp, steps_of(&spaced(k)), span);
            }
            p.add_block(fp, steps_of(&spaced(n + 10)), span);
            assert_eq!(p.evictions, 1);
            p
        };
        let p = fill((1..=n).collect());
        let q = fill((1..=n).rev().collect());
        let sorted = |p: &PointCooling| {
            let mut v: Vec<[i64; STEP_COUNT]> = p.blocks.iter().map(|b| b.steps).collect();
            v.sort_unstable();
            v
        };
        assert_eq!(sorted(&p), sorted(&q));
        // The smallest steps (k = 1) are the ones evicted.
        assert!(!sorted(&p).contains(&steps_of(&spaced(1))));
    }

    /// V5 R5: a removed policy (by id or by fingerprint) must re-enter its
    /// point live, for ever; other points and other policies are not
    /// affected.
    #[test]
    fn removed_policy_requires_live_for_ever() {
        let mut c = Cooling::new();
        let (id, fp) = (sha256(b"id"), sha256(b"fp"));
        let (id2, fp2) = (sha256(b"id2"), sha256(b"fp2"));
        assert!(!c.requires_live_by(1, &id, &fp));
        c.record_removal(1, 0, id, fp, &rule());
        assert!(c.requires_live_by(1, &id, &fp));
        assert!(c.requires_live_by(1, &id, &fp2));
        assert!(c.requires_live_by(1, &id2, &fp));
        assert!(!c.requires_live_by(1, &id2, &fp2));
        assert!(!c.requires_live_by(2, &id, &fp));
        // Long after every block has ended.
        c.observe_tick(1_000_000).unwrap();
        assert!(!c.is_blocked_by(1, 1_000_000, &fp, &rule()));
        assert!(c.requires_live_by(1, &id, &fp));
    }

    /// On history overflow the point fails closed: every policy there must
    /// be live.
    #[test]
    fn removed_history_overflow_makes_the_point_live_only() {
        let mut c = Cooling::new();
        let fresh = sha256(b"never removed");
        for i in 0..COOLING_MAX_REMOVED_PER_POINT as u64 {
            let h = sha256(&i.to_be_bytes());
            c.record_removal(1, i, h, h, &rule());
            assert!(!c.requires_live_by(1, &fresh, &fresh));
        }
        assert_eq!(c.points[&1].removed.len(), COOLING_MAX_REMOVED_PER_POINT);
        let h = sha256(b"one more");
        c.record_removal(1, 100, h, h, &rule());
        assert!(c.points[&1].all_live);
        assert!(c.points[&1].removed.is_empty());
        assert!(c.requires_live_by(1, &fresh, &fresh));
        assert!(!c.requires_live_by(2, &fresh, &fresh));
    }

    /// Property (tested): over random removals at monotone ticks (3 points,
    /// 12 fingerprints), at every tick from the current one to the end of
    /// every returned table span, the removed (point, fingerprint) is
    /// blocked wherever a returned span covers the tick; at every tick from
    /// the current one to one past the latest point span, the point block
    /// is in force exactly when a returned point span covers the tick, and
    /// a far table with a fresh fingerprint is blocked exactly then; no
    /// point holds more than the cap; and evictions happened.
    #[test]
    fn property_blocks_never_end_early() {
        let mut rng = SplitMix64::new(0xC001);
        let fps: Vec<Hash32> = (0u8..12).map(|i| sha256(&[i])).collect();
        let fresh = sha256(b"never removed");
        let mut evictions = 0u64;
        for _ in 0..40 {
            let mut c = Cooling::new();
            let mut table_spans: BTreeMap<(u16, Hash32), Vec<CoolingSpan>> = BTreeMap::new();
            let mut point_spans: BTreeMap<u16, Vec<CoolingSpan>> = BTreeMap::new();
            let mut tick = 0u64;
            for _ in 0..40 {
                tick += rng.below(10);
                let point = rng.below(3) as u16;
                let fp = fps[rng.below(fps.len() as u64) as usize];
                let r = rm(&mut c, point, tick, fp, &rule());
                table_spans.entry((point, fp)).or_default().push(r.table);
                point_spans.entry(point).or_default().push(r.point);
                assert!(c.blocks_held(point) <= COOLING_MAX_BLOCKS_PER_POINT);
                for ((p, f), spans) in &table_spans {
                    let end = spans.iter().filter_map(CoolingSpan::until).max();
                    for t in tick..end.unwrap_or(tick) {
                        if spans.iter().any(|s| s.covers(t)) {
                            assert!(c.is_blocked_by(*p, t, f, &far_table()), "{p} {t}");
                        }
                    }
                }
                for (p, spans) in &point_spans {
                    let end = spans.iter().filter_map(CoolingSpan::until).max();
                    for t in tick..=end.unwrap_or(tick) {
                        let by_removals = spans.iter().any(|s| s.covers(t));
                        let got = c.point_blocked(*p, t).unwrap().is_some();
                        assert_eq!(got, by_removals, "{p} {t}");
                        assert_eq!(c.is_blocked_by(*p, t, &fresh, &far_table()), got);
                    }
                }
            }
            evictions += (0..3u16).map(|p| u64::from(c.evictions(p))).sum::<u64>();
        }
        assert!(evictions > 0);
    }
}
