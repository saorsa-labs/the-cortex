//! The shadow gate, fresh samples and the trial deadline (spec §5).
//!
//! **Shadow.** Before its trial, an admitted policy runs in shadow for
//! [`SHADOW_WINDOW`] decisions at its point. In shadow it decides nothing:
//! [`ShadowGate::observe`] only counts how many of those decisions were
//! contested (the policy's pick differs from the rule's). The caller
//! computes that from both picks and always acts on the rule's pick. Each
//! observation carries the point's decision index, and the gate takes only
//! the next one in order (`first_decision`, `first_decision + 1`, …), so
//! the window is exactly decisions `[first_decision, fresh_from)`: none
//! skipped, none counted twice. At the
//! end of the window the gate gives [`ShadowVerdict::Proceed`] only if
//!
//! * at least [`SHADOW_MIN_CONTESTS`] decisions were contested, and
//! * at that contest rate, the trial could expect n = [`MIN_ADOPT_N`]
//!   policy-decided contested samples before its deadline
//!   ([`can_reach_min_n`]),
//!
//! and [`ShadowVerdict::Drop`] otherwise. This stops near-clones of the
//! rule holding the node's one trial slot while contesting almost nothing.
//!
//! **One gate, one trial.** A gate is not `Clone`, and
//! [`crate::lifecycle_gate::start_trial`] marks it spent when a trial
//! starts from it; a spent gate is refused. A gate whose window ended more
//! than [`SHADOW_MAX_AGE_DECISIONS`] decisions before the start is stale and
//! refused too, so a verdict is never carried to a much later trial.
//!
//! **Fresh samples.** The trial starts at the point's current decision
//! index `now`, which must be at or after [`ShadowGate::fresh_from`] (the
//! first decision after the window). [`TrialDeadline::in_trial`] is false
//! for every decision before `now`, and so for every shadow decision and
//! every decision made while the policy waited: the shadow's selection
//! cannot bias the trial's statistics, and no decision from before the
//! trial existed is counted.
//!
//! **Deadline.** A trial lasts at most [`TRIAL_DEADLINE_DECISIONS`]
//! decisions at its point, counted from its start. On expiry the result is
//! "not adopted" ([`DeadlineStatus::NotAdopted`]). The design study has no
//! deadline; this adds one. Because the window starts when the trial does,
//! every trial gets the full window that [`can_reach_min_n`] assumed.
//!
//! **No overflow.** A gate whose window would pass `u64::MAX`, or a
//! deadline whose window would, cannot be built (`new` returns `None`), so
//! nothing here saturates.

use crate::band_guard::AdmittedPolicy;
use crate::budget::MIN_ADOPT_N;
use crate::hash::Hash32;
use crate::sampler::SampleRate;

/// Shadow window length, in decisions at the point.
pub const SHADOW_WINDOW: u64 = 4_096;

/// Fewest contested decisions in the shadow window for a trial to start.
pub const SHADOW_MIN_CONTESTS: u64 = 32;

/// Trial deadline, in decisions at the point after the trial's start.
///
/// 65,536 (sixteen shadow windows). At this length, a live trial (one
/// contested decision in ten sampled) expects 64 samples only if at least
/// 40 of 4,096 shadow decisions were contested, so the n-reachability
/// check binds above the 32-contest floor for live trials; a trial on
/// copies (one in five) needs 20, so the floor binds there. A policy that
/// contests rarely cannot reach the study's later looks (up to 4,096
/// samples) before the deadline and ends "not adopted". This is a
/// parameter that needs simulation; nothing here shows it is right.
pub const TRIAL_DEADLINE_DECISIONS: u64 = 65_536;

/// Largest gap, in decisions at the point, between the end of the shadow
/// window and the trial's start. A start at `fresh_from + this` or later is
/// refused as stale and the policy must be shadowed again. Set to one trial
/// deadline: under the one-live-trial rule a policy may wait for another
/// trial, but not for longer than a trial can last at its own point. This
/// is a choice that needs simulation.
pub const SHADOW_MAX_AGE_DECISIONS: u64 = TRIAL_DEADLINE_DECISIONS;

/// Whether `contests` in `window` decisions, sampled one in `rate`, gives
/// an expected [`MIN_ADOPT_N`] samples within `deadline` decisions:
/// `deadline × contests ≥ MIN_ADOPT_N × rate × window`, in integers
/// (u128, so no product overflows). A zero window never reaches it.
#[must_use]
pub fn can_reach_min_n(contests: u64, window: u64, rate: SampleRate, deadline: u64) -> bool {
    if window == 0 {
        return false;
    }
    let have = u128::from(deadline) * u128::from(contests);
    let need = u128::from(MIN_ADOPT_N) * u128::from(rate.get()) * u128::from(window);
    have >= need
}

/// The shadow gate's result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShadowVerdict {
    /// Enough contests: the trial may start.
    Proceed,
    /// Too few contests: drop the proposal.
    Drop,
}

/// Why a shadow gate cannot start a trial at decision `now`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    /// `now` is inside the shadow window.
    NotFresh,
    /// The window ended [`SHADOW_MAX_AGE_DECISIONS`] or more decisions ago.
    Stale,
}

/// A shadow observation that is not the window's next decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShadowOutOfOrder {
    /// The decision index the gate expects next.
    pub expected: u64,
    /// The index given.
    pub got: u64,
}

impl std::fmt::Display for ShadowOutOfOrder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("shadow_out_of_order")
    }
}

impl std::error::Error for ShadowOutOfOrder {}

/// Shadow-window counter for one admitted policy at its point. Not `Clone`:
/// one gate starts at most one trial.
#[derive(Debug, PartialEq, Eq)]
pub struct ShadowGate {
    point: u16,
    policy_id: Hash32,
    fresh_from: u64,
    rate: SampleRate,
    decisions: u64,
    contests: u64,
    verdict: Option<ShadowVerdict>,
    spent: bool,
}

impl ShadowGate {
    /// Start shadowing `policy`; `first_decision` is the point's decision
    /// index of the first shadow decision and `rate` the trial's sampling
    /// rate. `None` if the window would end past `u64::MAX`.
    #[must_use]
    pub fn new(policy: &AdmittedPolicy, first_decision: u64, rate: SampleRate) -> Option<Self> {
        Some(Self {
            point: policy.point(),
            policy_id: policy.id(),
            fresh_from: first_decision.checked_add(SHADOW_WINDOW)?,
            rate,
            decisions: 0,
            contests: 0,
            verdict: None,
            spent: false,
        })
    }

    /// Count shadow decision `index`. Returns the verdict once the window
    /// is full, and the same verdict for every later call (which counts
    /// nothing more).
    ///
    /// # Errors
    /// [`ShadowOutOfOrder`] if `index` is not the next decision of the
    /// window; nothing is counted.
    pub fn observe(
        &mut self,
        index: u64,
        contested: bool,
    ) -> Result<Option<ShadowVerdict>, ShadowOutOfOrder> {
        if self.verdict.is_some() {
            return Ok(self.verdict);
        }
        // `decisions < SHADOW_WINDOW` here and `fresh_from` was built as
        // `first + SHADOW_WINDOW`, so this neither underflows nor overflows.
        let expected = self.fresh_from - SHADOW_WINDOW + self.decisions;
        if index != expected {
            return Err(ShadowOutOfOrder {
                expected,
                got: index,
            });
        }
        self.decisions += 1;
        if contested {
            self.contests += 1;
        }
        if self.decisions >= SHADOW_WINDOW {
            self.verdict = Some(self.judge());
        }
        Ok(self.verdict)
    }

    fn judge(&self) -> ShadowVerdict {
        let reachable = can_reach_min_n(
            self.contests,
            SHADOW_WINDOW,
            self.rate,
            TRIAL_DEADLINE_DECISIONS,
        );
        if self.contests >= SHADOW_MIN_CONTESTS && reachable {
            ShadowVerdict::Proceed
        } else {
            ShadowVerdict::Drop
        }
    }

    /// The verdict, once the window is full.
    #[must_use]
    pub const fn verdict(&self) -> Option<ShadowVerdict> {
        self.verdict
    }

    /// Contested decisions counted so far.
    #[must_use]
    pub const fn contests(&self) -> u64 {
        self.contests
    }

    /// Point of the shadowed policy.
    #[must_use]
    pub const fn point(&self) -> u16 {
        self.point
    }

    /// Id of the shadowed policy.
    #[must_use]
    pub const fn policy_id(&self) -> Hash32 {
        self.policy_id
    }

    /// The trial's sampling rate.
    #[must_use]
    pub const fn rate(&self) -> SampleRate {
        self.rate
    }

    /// The first decision index after the shadow window: the earliest
    /// decision a trial may start at.
    #[must_use]
    pub const fn fresh_from(&self) -> u64 {
        self.fresh_from
    }

    /// Whether a trial has already started from this gate.
    #[must_use]
    pub const fn is_spent(&self) -> bool {
        self.spent
    }

    /// Whether a trial could start at decision `now` as far as the window's
    /// timing goes: not before [`Self::fresh_from`], and less than
    /// [`SHADOW_MAX_AGE_DECISIONS`] after it.
    ///
    /// # Errors
    /// [`Freshness::NotFresh`] or [`Freshness::Stale`].
    pub const fn check_fresh(&self, now: u64) -> Result<(), Freshness> {
        if now < self.fresh_from {
            Err(Freshness::NotFresh)
        } else if now - self.fresh_from >= SHADOW_MAX_AGE_DECISIONS {
            Err(Freshness::Stale)
        } else {
            Ok(())
        }
    }

    /// Mark the gate used by a trial start.
    pub(crate) fn spend(&mut self) {
        self.spent = true;
    }

    /// A gate whose window is already full with `contests` contests, for
    /// tests that do not need to run 4,096 observations.
    #[cfg(test)]
    pub(crate) fn finished(
        policy: &AdmittedPolicy,
        first_decision: u64,
        rate: SampleRate,
        contests: u64,
    ) -> Self {
        let mut g = Self::new(policy, first_decision, rate).unwrap();
        g.decisions = SHADOW_WINDOW;
        g.contests = contests;
        g.verdict = Some(g.judge());
        g
    }
}

/// Where a decision index stands against the trial deadline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeadlineStatus {
    /// Before the trial's first decision.
    NotStarted,
    /// Inside the trial.
    Running,
    /// Past the deadline: the trial ends "not adopted".
    NotAdopted,
}

/// The trial's decision range: [`TRIAL_DEADLINE_DECISIONS`] decisions from
/// the trial's first one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrialDeadline {
    first: u64,
}

impl TrialDeadline {
    /// A deadline counted from decision `first`; `None` if the window would
    /// end past `u64::MAX`.
    #[must_use]
    pub const fn new(first: u64) -> Option<Self> {
        match first.checked_add(TRIAL_DEADLINE_DECISIONS) {
            Some(_) => Some(Self { first }),
            None => None,
        }
    }

    /// First trial decision index.
    #[must_use]
    pub const fn first(&self) -> u64 {
        self.first
    }

    /// Status of decision `index`.
    #[must_use]
    pub const fn status(&self, index: u64) -> DeadlineStatus {
        if index < self.first {
            DeadlineStatus::NotStarted
        } else if index - self.first < TRIAL_DEADLINE_DECISIONS {
            DeadlineStatus::Running
        } else {
            DeadlineStatus::NotAdopted
        }
    }

    /// Whether decision `index` may give a trial sample.
    #[must_use]
    pub const fn in_trial(&self, index: u64) -> bool {
        matches!(self.status(index), DeadlineStatus::Running)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::admission::tests::admit_table;
    use crate::admission::{
        Admission, AdmissionConfig, AdmissionCtx, CapabilityCheck, CapabilityFailure,
    };
    use crate::proposal::{Kind, Origin, Proposal};
    use crate::steps44::Steps44;
    use policy_poc::PointsTable;

    pub(crate) fn rule_policy() -> AdmittedPolicy {
        admit_table(&Steps44::fixed_rule().table, 0)
    }

    struct AllowAll;

    impl CapabilityCheck for AllowAll {
        fn verify(&self, _: &Proposal, _: &[u8]) -> Result<(), CapabilityFailure> {
            Ok(())
        }
    }

    /// Admit `table` for `point` through a fresh pipeline.
    pub(crate) fn admit_at(table: &PointsTable, point: u16) -> AdmittedPolicy {
        let p = Proposal {
            point,
            kind: Kind::Steps44,
            parent: Hash32::ZERO,
            body: Steps44::new(*table).to_body(),
            origin: Origin::A {
                algo_ver: 1,
                seed: Hash32::ZERO,
                generation: 0,
                member: 0,
                log_hash: Hash32::ZERO,
            },
            proposer: 7,
            signature: Vec::new(),
        };
        let ctx = AdmissionCtx {
            epoch: 0,
            local_node: 7,
        };
        Admission::new(AdmissionConfig::with_key(Hash32([0x5A; 32])), AllowAll)
            .unwrap()
            .admit(&p.encode().unwrap(), ctx)
            .unwrap()
            .policy
    }

    /// Run a full window with the first `contests` decisions contested.
    pub(crate) fn run_window(gate: &mut ShadowGate, contests: u64) -> ShadowVerdict {
        let mut last = None;
        let first = gate.fresh_from() - SHADOW_WINDOW;
        for i in 0..SHADOW_WINDOW {
            last = gate.observe(first + i, i < contests).unwrap();
            if i + 1 < SHADOW_WINDOW {
                assert_eq!(last, None);
            }
        }
        last.unwrap()
    }

    fn gate(p: &AdmittedPolicy, first: u64, rate: SampleRate) -> ShadowGate {
        ShadowGate::new(p, first, rate).unwrap()
    }

    #[test]
    fn reachability_thresholds() {
        let d = TRIAL_DEADLINE_DECISIONS;
        let w = SHADOW_WINDOW;
        assert!(!can_reach_min_n(39, w, SampleRate::LIVE, d));
        assert!(can_reach_min_n(40, w, SampleRate::LIVE, d));
        assert!(!can_reach_min_n(19, w, SampleRate::COPIES, d));
        assert!(can_reach_min_n(20, w, SampleRate::COPIES, d));
        assert!(!can_reach_min_n(u64::MAX, 0, SampleRate::LIVE, d));
        assert!(can_reach_min_n(
            u64::MAX,
            u64::MAX,
            SampleRate::LIVE,
            u64::MAX
        ));
    }

    #[test]
    fn verdicts_at_the_floors() {
        let p = rule_policy();
        let mut g = gate(&p, 0, SampleRate::COPIES);
        assert_eq!(run_window(&mut g, 31), ShadowVerdict::Drop);
        let mut g = gate(&p, 0, SampleRate::COPIES);
        assert_eq!(run_window(&mut g, 32), ShadowVerdict::Proceed);
        // Live: 32 contests pass the floor but cannot reach n = 64.
        let mut g = gate(&p, 0, SampleRate::LIVE);
        assert_eq!(run_window(&mut g, 39), ShadowVerdict::Drop);
        let mut g = gate(&p, 0, SampleRate::LIVE);
        assert_eq!(run_window(&mut g, 40), ShadowVerdict::Proceed);
        assert_eq!(g.contests(), 40);
        let f = ShadowGate::finished(&p, 0, SampleRate::LIVE, 40);
        assert_eq!(f.verdict(), Some(ShadowVerdict::Proceed));
    }

    #[test]
    fn verdict_is_sticky() {
        let p = rule_policy();
        let mut g = gate(&p, 0, SampleRate::LIVE);
        assert_eq!(run_window(&mut g, 0), ShadowVerdict::Drop);
        for i in 0..100 {
            assert_eq!(g.observe(i, true), Ok(Some(ShadowVerdict::Drop)));
        }
        assert_eq!(g.contests(), 0);
    }

    /// The window is exactly the decisions `[first, fresh_from)`, in order:
    /// a skipped, repeated or earlier index is refused and counts nothing.
    #[test]
    fn observations_must_be_contiguous() {
        let p = rule_policy();
        let mut g = gate(&p, 50, SampleRate::LIVE);
        let wrong = |expected, got| Err(ShadowOutOfOrder { expected, got });
        assert_eq!(g.observe(49, true), wrong(50, 49));
        assert_eq!(g.observe(51, true), wrong(50, 51));
        assert_eq!(g.contests(), 0);
        assert_eq!(g.observe(50, true), Ok(None));
        assert_eq!(g.observe(50, true), wrong(51, 50));
        assert_eq!(g.observe(52, true), wrong(51, 52));
        assert_eq!(g.contests(), 1);
        for i in 51..50 + SHADOW_WINDOW - 1 {
            assert_eq!(g.observe(i, true), Ok(None));
        }
        let last = 50 + SHADOW_WINDOW - 1;
        assert_eq!(g.observe(last, true), Ok(Some(ShadowVerdict::Proceed)));
        assert_eq!(g.fresh_from(), last + 1);
        // After the verdict nothing more is counted.
        assert_eq!(g.observe(0, true), Ok(Some(ShadowVerdict::Proceed)));
        assert_eq!(g.contests(), SHADOW_WINDOW);
        assert_eq!(
            ShadowOutOfOrder {
                expected: 1,
                got: 2
            }
            .to_string(),
            "shadow_out_of_order"
        );
    }

    #[test]
    fn deadline_expiry_is_not_adopted() {
        let d = TrialDeadline::new(100).unwrap();
        assert_eq!(d.status(99), DeadlineStatus::NotStarted);
        assert_eq!(d.status(100), DeadlineStatus::Running);
        assert_eq!(
            d.status(100 + TRIAL_DEADLINE_DECISIONS - 1),
            DeadlineStatus::Running
        );
        assert_eq!(
            d.status(100 + TRIAL_DEADLINE_DECISIONS),
            DeadlineStatus::NotAdopted
        );
    }

    /// Neither a gate nor a deadline saturates near `u64::MAX`: one whose
    /// window would not fit cannot be built.
    #[test]
    fn no_saturation_near_the_top() {
        let p = rule_policy();
        let top = u64::MAX - SHADOW_WINDOW;
        assert_eq!(gate(&p, top, SampleRate::LIVE).fresh_from(), u64::MAX);
        assert!(ShadowGate::new(&p, top + 1, SampleRate::LIVE).is_none());
        assert!(ShadowGate::new(&p, u64::MAX, SampleRate::LIVE).is_none());
        let top = u64::MAX - TRIAL_DEADLINE_DECISIONS;
        assert!(TrialDeadline::new(top).is_some());
        assert!(TrialDeadline::new(top + 1).is_none());
        assert!(TrialDeadline::new(u64::MAX).is_none());
    }

    #[test]
    fn freshness_window() {
        let p = rule_policy();
        let g = ShadowGate::finished(&p, 1_000, SampleRate::LIVE, 100);
        let f = g.fresh_from();
        assert_eq!(f, 1_000 + SHADOW_WINDOW);
        assert_eq!(g.check_fresh(f - 1), Err(Freshness::NotFresh));
        assert_eq!(g.check_fresh(f), Ok(()));
        assert_eq!(g.check_fresh(f + SHADOW_MAX_AGE_DECISIONS - 1), Ok(()));
        assert_eq!(
            g.check_fresh(f + SHADOW_MAX_AGE_DECISIONS),
            Err(Freshness::Stale)
        );
        assert_eq!(g.check_fresh(u64::MAX), Err(Freshness::Stale));
    }

    /// Trial samples come only from decisions at or after the trial start.
    #[test]
    fn trial_samples_only_after_the_shadow_window() {
        let p = rule_policy();
        let start = 1_000;
        let mut g = gate(&p, start, SampleRate::LIVE);
        run_window(&mut g, 100);
        assert_eq!(g.fresh_from(), start + SHADOW_WINDOW);
        let d = TrialDeadline::new(g.fresh_from()).unwrap();
        for i in start..start + SHADOW_WINDOW {
            assert!(!d.in_trial(i));
        }
        assert!(d.in_trial(start + SHADOW_WINDOW));
    }
}
