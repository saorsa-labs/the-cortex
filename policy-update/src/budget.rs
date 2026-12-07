//! Trial budgets per decision point and the one-live-trial-per-node lock
//! (spec §8; `DEFAULTS-USED.md` D1, D2, D3, D10).
//!
//! [`TrialBudget`] allows at most [`T_MAX_TRIALS_PER_EPOCH`] trial starts
//! per decision point per epoch. The k-th start of an epoch (k = 0..3) gets
//! the adoption threshold `ADOPT_Z_LADDER[k]`, so later trials in the same
//! epoch need stronger evidence (Fable's threshold ladder). The stop rule
//! ([`STOP_Z_HUNDREDTHS`]) and the minimum n for adoption ([`MIN_ADOPT_N`])
//! stay as the design study gives them (D3).
//!
//! Budgets are keyed by the decision point only. Nothing about the proposer
//! or the proposal is an input to [`TrialBudget::try_start`], so new
//! identities buy no extra trials.
//!
//! Epochs: the budget keeps the newest epoch it has seen and refuses an
//! older one, as admission's rate limit does, so an out-of-order epoch
//! cannot reopen spent slots. Moving to a newer epoch resets every point,
//! so the cap is only as good as the epoch source: a caller that advances
//! the epoch early gets fresh budgets at every point. The epoch must come
//! from the node's own clock, never from a proposer or peer. The converse
//! also holds: one far-future epoch (say `u64::MAX`) makes every later
//! start `stale_epoch` until the node's state is rebuilt, so a bad clock
//! wedges the budget closed (it fails closed, never open).
//!
//! **Not built: earn-back.** The design's target (spec §8) also lets a
//! point earn room back (Gemini's α-investing: +5,000 μα after an adopted
//! policy survives 4 clean Watch periods). This build has only the hard cap
//! and the ladder; nothing raises the cap.
//!
//! [`NodeTrialLock`] is the separate guard for D10: at most one live trial
//! per node at a time, across all points. Only
//! [`crate::lifecycle_gate::start_trial`] takes it and only
//! [`crate::lifecycle_gate::end_trial`] (which consumes the trial's plan)
//! releases it: its constructor, `acquire` and `release` are crate-private.
//!
//! **Per instance.** Both guards hold per instance. Neither type is
//! `Clone`, and the gate reaches them only through one
//! [`crate::lifecycle_gate::NodeTrialState`], which owns the node's budget,
//! cooling and lock together. The caller must keep exactly one such state
//! per node: a second state is a second budget and a second lock.

use std::collections::BTreeMap;

use crate::hash::Hash32;

/// At most this many trial starts per decision point per epoch (D1).
pub const T_MAX_TRIALS_PER_EPOCH: u8 = 4;

/// Adoption threshold for the k-th trial of an epoch, in hundredths of z
/// (3.09, 3.29, 3.48, 3.66; one-sided levels of about 1000, 500, 250 and
/// 125 ppm). Strictly increasing.
pub const ADOPT_Z_LADDER: [u16; T_MAX_TRIALS_PER_EPOCH as usize] = [309, 329, 348, 366];

/// The stop threshold magnitude in hundredths: a trial stops as worse when
/// z ≤ −2.33 on either measure. The same for every ordinal.
pub const STOP_Z_HUNDREDTHS: u16 = 233;

/// Minimum number of policy-decided contested samples before adoption.
pub const MIN_ADOPT_N: u32 = 64;

/// Planning figure for one null trial's adoption probability, in parts per
/// million (D2): the design text's union-bound estimate of at most about
/// 0.7% over 7 looks under a normal approximation. The null-sim harness
/// (`src/bin/null_sim/`) has since measured per-trial rates; see
/// `docs/research/null-adoption-sim.md` and `DEFAULTS-USED.md` D2. This
/// constant is still the planning figure and was not changed to match
/// them. No code path depends on it.
pub const NULL_ADOPTION_UPPER_PPM: u32 = 7_000;

/// A granted trial start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrialSlot {
    ordinal: u8,
    adopt_z_hundredths: u16,
}

impl TrialSlot {
    /// Position of this start in its point's epoch (0-based).
    #[must_use]
    pub const fn ordinal(&self) -> u8 {
        self.ordinal
    }

    /// Adoption threshold for this trial, in hundredths of z.
    #[must_use]
    pub const fn adopt_z_hundredths(&self) -> u16 {
        self.adopt_z_hundredths
    }

    /// Stop threshold magnitude, in hundredths of z ([`STOP_Z_HUNDREDTHS`]).
    #[must_use]
    pub const fn stop_z_hundredths(&self) -> u16 {
        STOP_Z_HUNDREDTHS
    }

    /// Minimum n for adoption ([`MIN_ADOPT_N`]).
    #[must_use]
    pub const fn min_adopt_n(&self) -> u32 {
        MIN_ADOPT_N
    }
}

/// Why a budget refused a trial start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetError {
    /// The point has used all its starts this epoch.
    Exhausted {
        /// Decision point.
        point: u16,
        /// Epoch.
        epoch: u64,
    },
    /// The epoch is older than the newest epoch the budget has seen.
    StaleEpoch {
        /// Epoch asked for.
        epoch: u64,
        /// Newest epoch seen.
        newest: u64,
    },
}

impl BudgetError {
    /// A stable machine-readable reason code.
    #[must_use]
    pub const fn reason_code(&self) -> &'static str {
        match self {
            BudgetError::Exhausted { .. } => "budget_exhausted",
            BudgetError::StaleEpoch { .. } => "stale_epoch",
        }
    }
}

impl std::fmt::Display for BudgetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.reason_code())
    }
}

impl std::error::Error for BudgetError {}

/// Per-point trial counts for the newest epoch. Not `Clone`: a budget
/// restored from a copy would grant an ordinal again.
#[derive(Debug, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(Clone))]
pub struct TrialBudget {
    newest_epoch: Option<u64>,
    used: BTreeMap<u16, u8>,
}

impl TrialBudget {
    /// An empty budget.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The slot [`Self::try_start`] would grant, without taking it.
    ///
    /// # Errors
    /// [`BudgetError::StaleEpoch`] or [`BudgetError::Exhausted`].
    pub fn peek(&self, point: u16, epoch: u64) -> Result<TrialSlot, BudgetError> {
        let used = match self.newest_epoch {
            Some(newest) if epoch < newest => {
                return Err(BudgetError::StaleEpoch { epoch, newest });
            }
            Some(newest) if epoch == newest => self.used.get(&point).copied().unwrap_or(0),
            _ => 0,
        };
        match ADOPT_Z_LADDER.get(usize::from(used)) {
            Some(&z) => Ok(TrialSlot {
                ordinal: used,
                adopt_z_hundredths: z,
            }),
            None => Err(BudgetError::Exhausted { point, epoch }),
        }
    }

    /// Take the next trial start for `point` in `epoch`.
    ///
    /// # Errors
    /// [`BudgetError::StaleEpoch`] for an epoch older than the newest seen;
    /// [`BudgetError::Exhausted`] after [`T_MAX_TRIALS_PER_EPOCH`] starts.
    /// An error changes nothing.
    pub fn try_start(&mut self, point: u16, epoch: u64) -> Result<TrialSlot, BudgetError> {
        let slot = self.peek(point, epoch)?;
        if self.newest_epoch != Some(epoch) {
            self.newest_epoch = Some(epoch);
            self.used.clear();
        }
        self.used.insert(point, slot.ordinal.saturating_add(1));
        Ok(slot)
    }

    /// Starts used by `point` in `epoch` (0 for any epoch but the newest).
    #[must_use]
    pub fn used(&self, point: u16, epoch: u64) -> u8 {
        if self.newest_epoch == Some(epoch) {
            self.used.get(&point).copied().unwrap_or(0)
        } else {
            0
        }
    }
}

/// The lock is held by a trial (crate-private: the lifecycle gate reports
/// it as `node_busy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LockHeld {
    /// Point of the live trial.
    pub(crate) point: u16,
    /// Id of the live trial.
    pub(crate) trial_id: Hash32,
}

/// At most one live trial per node, across all points (D10). Not `Clone`,
/// and only the crate can build one.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(Clone))]
pub struct NodeTrialLock {
    holder: Option<(u16, Hash32)>,
}

impl NodeTrialLock {
    /// A free lock.
    pub(crate) const fn new() -> Self {
        Self { holder: None }
    }

    /// The live trial's point and id, if any.
    #[must_use]
    pub const fn holder(&self) -> Option<(u16, Hash32)> {
        self.holder
    }

    /// Whether a trial is live.
    #[must_use]
    pub const fn is_held(&self) -> bool {
        self.holder.is_some()
    }

    /// Take the lock for a trial; refused while any trial holds it
    /// (including this one).
    pub(crate) fn acquire(&mut self, point: u16, trial_id: Hash32) -> Result<(), LockHeld> {
        if let Some((point, trial_id)) = self.holder {
            return Err(LockHeld { point, trial_id });
        }
        self.holder = Some((point, trial_id));
        Ok(())
    }

    /// Release the lock if `trial_id` holds it, and say whether it did.
    /// Otherwise nothing changes.
    pub(crate) fn release(&mut self, trial_id: Hash32) -> bool {
        match self.holder {
            Some((_, held)) if held == trial_id => {
                self.holder = None;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::sha256;
    use policy_poc::rng::SplitMix64;

    #[test]
    fn four_starts_then_exhausted_with_ladder() {
        let mut b = TrialBudget::new();
        for (k, z) in ADOPT_Z_LADDER.iter().enumerate() {
            let s = b.try_start(7, 3).unwrap();
            assert_eq!(usize::from(s.ordinal()), k);
            assert_eq!(s.adopt_z_hundredths(), *z);
            assert_eq!(s.stop_z_hundredths(), 233);
            assert_eq!(s.min_adopt_n(), 64);
        }
        let e = b.try_start(7, 3).unwrap_err();
        assert_eq!(e, BudgetError::Exhausted { point: 7, epoch: 3 });
        assert_eq!(e.reason_code(), "budget_exhausted");
        assert_eq!(b.used(7, 3), 4);
    }

    #[test]
    fn points_are_independent_and_new_epoch_resets() {
        let mut b = TrialBudget::new();
        for _ in 0..4 {
            b.try_start(1, 0).unwrap();
        }
        assert_eq!(b.try_start(2, 0).unwrap().ordinal(), 0);
        assert!(b.try_start(1, 0).is_err());
        assert_eq!(b.try_start(1, 1).unwrap().ordinal(), 0);
        assert_eq!(b.used(2, 1), 0);
    }

    #[test]
    fn stale_epoch_refused_and_changes_nothing() {
        let mut b = TrialBudget::new();
        b.try_start(1, 5).unwrap();
        let e = b.try_start(1, 4).unwrap_err();
        assert_eq!(
            e,
            BudgetError::StaleEpoch {
                epoch: 4,
                newest: 5
            }
        );
        assert_eq!(e.reason_code(), "stale_epoch");
        assert_eq!(b.used(1, 5), 1);
        assert_eq!(b.try_start(1, 5).unwrap().ordinal(), 1);
    }

    #[test]
    fn peek_does_not_consume() {
        let mut b = TrialBudget::new();
        assert_eq!(b.peek(1, 0).unwrap().ordinal(), 0);
        assert_eq!(b.peek(1, 0).unwrap().ordinal(), 0);
        assert_eq!(b.used(1, 0), 0);
        b.try_start(1, 0).unwrap();
        assert_eq!(b.peek(1, 0).unwrap().ordinal(), 1);
    }

    /// The only inputs to a start are the point and the epoch: this binds
    /// the signature, so adding a proposer argument breaks the build here.
    #[test]
    fn budget_has_no_proposer_input() {
        let f: fn(&mut TrialBudget, u16, u64) -> Result<TrialSlot, BudgetError> =
            TrialBudget::try_start;
        let mut b = TrialBudget::new();
        // Four "different proposers" get nothing more than one would.
        for _ in 0..4 {
            f(&mut b, 9, 0).unwrap();
        }
        assert!(f(&mut b, 9, 0).is_err());
    }

    #[test]
    fn ladder_strictly_increasing_and_matches_cap() {
        assert_eq!(ADOPT_Z_LADDER.len(), usize::from(T_MAX_TRIALS_PER_EPOCH));
        assert!(ADOPT_Z_LADDER.windows(2).all(|w| w[0] < w[1]));
        assert!(ADOPT_Z_LADDER[0] > STOP_Z_HUNDREDTHS);
    }

    /// Property (tested): over random (epoch, point) start sequences, with
    /// epoch regressions, no point ever gets more than 4 starts in an
    /// epoch, and each start's threshold is the ladder entry for its order.
    #[test]
    fn property_never_more_than_four_per_point_per_epoch() {
        let mut rng = SplitMix64::new(0xB0D6);
        for _ in 0..200 {
            let mut b = TrialBudget::new();
            let mut granted: BTreeMap<(u64, u16), Vec<u16>> = BTreeMap::new();
            let mut epoch = 0u64;
            let mut newest: Option<u64> = None;
            for _ in 0..300 {
                match rng.below(10) {
                    0 => epoch += 1,
                    1 => epoch = epoch.saturating_sub(rng.below(3)),
                    _ => {}
                }
                let point = rng.below(4) as u16;
                if let Ok(s) = b.try_start(point, epoch) {
                    // A start never goes back to an older epoch.
                    assert!(newest.is_none_or(|n| epoch >= n));
                    newest = Some(epoch);
                    granted
                        .entry((epoch, point))
                        .or_default()
                        .push(s.adopt_z_hundredths());
                }
            }
            for zs in granted.values() {
                assert!(zs.len() <= 4);
                assert_eq!(zs[..], ADOPT_Z_LADDER[..zs.len()]);
            }
        }
    }

    #[test]
    fn lock_acquire_while_held_fails() {
        let mut l = NodeTrialLock::new();
        let a = sha256(b"a");
        let c = sha256(b"c");
        l.acquire(1, a).unwrap();
        assert_eq!(
            l.acquire(2, c),
            Err(LockHeld {
                point: 1,
                trial_id: a
            })
        );
        assert!(l.acquire(1, a).is_err());
        assert!(!l.release(c));
        assert_eq!(l.holder(), Some((1, a)));
        assert!(l.release(a));
        assert!(!l.is_held());
        assert!(!l.release(a));
        l.acquire(2, c).unwrap();
    }

    /// Property (tested): over random acquire and release sequences, the
    /// node never holds two trials, and the lock matches a simple model.
    #[test]
    fn property_node_never_holds_two_locks() {
        let mut rng = SplitMix64::new(0x10C4);
        let ids: Vec<Hash32> = (0u8..6).map(|i| sha256(&[i])).collect();
        let mut l = NodeTrialLock::new();
        let mut model: Option<Hash32> = None;
        for _ in 0..20_000 {
            let id = ids[rng.below(ids.len() as u64) as usize];
            if rng.below(2) == 0 {
                let ok = l.acquire(rng.below(5) as u16, id).is_ok();
                assert_eq!(ok, model.is_none());
                if ok {
                    model = Some(id);
                }
            } else {
                let ok = l.release(id);
                assert_eq!(ok, model == Some(id));
                if ok {
                    model = None;
                }
            }
            assert_eq!(l.holder().map(|h| h.1), model);
        }
    }
}
