//! The shadow gate, fresh samples and the trial deadline (spec §5).
//!
//! **Shadow.** Before its trial, an admitted policy runs in shadow for
//! [`SHADOW_WINDOW`] decisions at its point. In shadow it decides nothing:
//! [`ShadowGate::observe`] only counts how many of those decisions were
//! contested (the policy's pick differs from the rule's). The caller
//! computes that from both picks and always acts on the rule's pick. At the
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
//! **Fresh samples.** The trial counts only decisions after the shadow
//! window ([`ShadowGate::fresh_from`]); [`TrialDeadline::in_trial`] is false
//! for every decision inside the window, so the shadow's selection cannot
//! bias the trial's statistics.
//!
//! **Deadline.** A trial lasts at most [`TRIAL_DEADLINE_DECISIONS`]
//! decisions at its point, counted from the first fresh decision. On expiry
//! the result is "not adopted" ([`DeadlineStatus::NotAdopted`]). The design
//! study has no deadline; this adds one.

use crate::band_guard::AdmittedPolicy;
use crate::budget::MIN_ADOPT_N;
use crate::hash::Hash32;
use crate::sampler::SampleRate;

/// Shadow window length, in decisions at the point.
pub const SHADOW_WINDOW: u64 = 4_096;

/// Fewest contested decisions in the shadow window for a trial to start.
pub const SHADOW_MIN_CONTESTS: u64 = 32;

/// Trial deadline, in decisions at the point after the shadow window.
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

/// Shadow-window counter for one admitted policy at its point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadowGate {
    point: u16,
    policy_id: Hash32,
    first_decision: u64,
    rate: SampleRate,
    decisions: u64,
    contests: u64,
    verdict: Option<ShadowVerdict>,
}

impl ShadowGate {
    /// Start shadowing `policy`; `first_decision` is the point's decision
    /// index of the first shadow decision and `rate` the trial's sampling
    /// rate.
    #[must_use]
    pub fn new(policy: &AdmittedPolicy, first_decision: u64, rate: SampleRate) -> Self {
        Self {
            point: policy.point(),
            policy_id: policy.id(),
            first_decision,
            rate,
            decisions: 0,
            contests: 0,
            verdict: None,
        }
    }

    /// Count one shadow decision. Returns the verdict once the window is
    /// full, and the same verdict for every later call (which counts
    /// nothing more).
    pub fn observe(&mut self, contested: bool) -> Option<ShadowVerdict> {
        if self.verdict.is_some() {
            return self.verdict;
        }
        self.decisions += 1;
        if contested {
            self.contests += 1;
        }
        if self.decisions >= SHADOW_WINDOW {
            self.verdict = Some(self.judge());
        }
        self.verdict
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

    /// The first decision index after the shadow window: the trial's first
    /// fresh decision.
    #[must_use]
    pub const fn fresh_from(&self) -> u64 {
        self.first_decision.saturating_add(SHADOW_WINDOW)
    }
}

/// Where a decision index stands against the trial deadline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeadlineStatus {
    /// Before the first fresh decision (still in shadow).
    NotStarted,
    /// Inside the trial.
    Running,
    /// Past the deadline: the trial ends "not adopted".
    NotAdopted,
}

/// The trial's decision range: [`TRIAL_DEADLINE_DECISIONS`] decisions from
/// the first fresh one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrialDeadline {
    first: u64,
}

impl TrialDeadline {
    /// A deadline counted from decision `first`.
    #[must_use]
    pub const fn new(first: u64) -> Self {
        Self { first }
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
    use crate::steps44::Steps44;

    pub(crate) fn rule_policy() -> AdmittedPolicy {
        admit_table(&Steps44::fixed_rule().table, 0)
    }

    /// Run a full window with the first `contests` decisions contested.
    pub(crate) fn run_window(gate: &mut ShadowGate, contests: u64) -> ShadowVerdict {
        let mut last = None;
        for i in 0..SHADOW_WINDOW {
            last = gate.observe(i < contests);
            if i + 1 < SHADOW_WINDOW {
                assert_eq!(last, None);
            }
        }
        last.unwrap()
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
        let mut g = ShadowGate::new(&p, 0, SampleRate::COPIES);
        assert_eq!(run_window(&mut g, 31), ShadowVerdict::Drop);
        let mut g = ShadowGate::new(&p, 0, SampleRate::COPIES);
        assert_eq!(run_window(&mut g, 32), ShadowVerdict::Proceed);
        // Live: 32 contests pass the floor but cannot reach n = 64.
        let mut g = ShadowGate::new(&p, 0, SampleRate::LIVE);
        assert_eq!(run_window(&mut g, 39), ShadowVerdict::Drop);
        let mut g = ShadowGate::new(&p, 0, SampleRate::LIVE);
        assert_eq!(run_window(&mut g, 40), ShadowVerdict::Proceed);
        assert_eq!(g.contests(), 40);
    }

    #[test]
    fn verdict_is_sticky() {
        let p = rule_policy();
        let mut g = ShadowGate::new(&p, 0, SampleRate::LIVE);
        assert_eq!(run_window(&mut g, 0), ShadowVerdict::Drop);
        for _ in 0..100 {
            assert_eq!(g.observe(true), Some(ShadowVerdict::Drop));
        }
        assert_eq!(g.contests(), 0);
    }

    #[test]
    fn deadline_expiry_is_not_adopted() {
        let d = TrialDeadline::new(100);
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
        assert_eq!(
            TrialDeadline::new(u64::MAX).status(u64::MAX),
            DeadlineStatus::Running
        );
    }

    /// Trial samples come only from decisions after the shadow window.
    #[test]
    fn trial_samples_only_after_the_shadow_window() {
        let p = rule_policy();
        let start = 1_000;
        let mut g = ShadowGate::new(&p, start, SampleRate::LIVE);
        run_window(&mut g, 100);
        assert_eq!(g.fresh_from(), start + SHADOW_WINDOW);
        let d = TrialDeadline::new(g.fresh_from());
        for i in start..start + SHADOW_WINDOW {
            assert!(!d.in_trial(i));
        }
        assert!(d.in_trial(start + SHADOW_WINDOW));
    }
}
