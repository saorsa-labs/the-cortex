//! The Trial (V5 spec §2.1 and §5.1; mechanisms spec §5 and §8).
//!
//! A [`Trial`] judges one admitted candidate on fresh, contested decisions.
//! It has two modes:
//!
//! * **Live** ([`Trial::live`]): the candidate decides the sampled
//!   contested decisions (one in ten), and the rule decides the rest. The
//!   test is the split (two-sample) test; the looks count the candidate's
//!   arm only, so n is the number of **policy-decided contested samples**
//!   (`DEFAULTS-USED.md` Q4).
//! * **On copies** ([`Trial::copies`]): each sample is a pair, the rule's
//!   outcome and the copy sent the candidate's way; the test is paired.
//!
//! Each sample is scored on two measures ([`crate::outcome`]): typical (the
//! fixed-point log) and total (the raw clamped outcome).
//!
//! ## Verdicts
//!
//! A verdict can appear only on a counted sample that lands on a look,
//! n ∈ [`LOOKS`] = 8, 16, …, 4,096. At a look, in this order:
//!
//! 1. if the test is ready (split: the other arm has at least
//!    [`MIN_OTHER_ARM`] samples, as in the simulation; paired: always), and
//!    the candidate is clearly worse on **either** measure (z ≤ −2.33),
//!    the trial stops: [`Verdict::StoppedWorse`];
//! 2. else, if ready, n ≥ [`MIN_ADOPT_N`], the candidate is clearly better
//!    on **both** measures at the slot's ladder threshold (z ≥ 3.09, 3.29,
//!    3.48 or 3.66), and (successor mode only) the successor rule holds,
//!    the trial adopts: [`Verdict::Adopted`];
//! 3. else, at n = 4,096 the trial ends [`Verdict::NotAdopted`].
//!
//! A verdict, once given, never changes. The deadline
//! ([`crate::shadow::TrialDeadline`]) ends a running trial as
//! [`Verdict::NotAdopted`] through [`Trial::expire`].
//!
//! The adoption looks are the seven looks from 64 to 4,096 (the "7 looks"
//! of Q3); the stop rule is checked at all ten.
//!
//! ## Successor rule (mechanisms spec §5); not used by the node
//!
//! [`crate::node`] does **not** use this mode in this build: it starts a
//! trial only at a point with no adopted policy (V5 P2) and refuses the
//! rest (`node::REASON_SUCCESSOR_REFUSED`). Beside an incumbent, the rule
//! decides only the Watch's control samples, so the rule arm, the
//! candidate arm and the incumbent arm that a node could feed come from
//! different decision populations and the comparisons are confounded. A
//! sound successor trial needs both arms of each comparison drawn from one
//! population by keyed randomisation; that is future work. The mode is kept
//! here for it, and is tested only as a statistic over given streams.
//!
//! A live trial built with `successor = true` keeps a second split
//! comparison. The candidate must still beat the fixed rule as above, and
//! it must also **not be clearly worse than the incumbent** on the
//! decisions where the two differ: z > −2.33 on both measures, by the split
//! test of the candidate's samples where its pick differs from the
//! incumbent's against incumbent samples. Like the rule comparison, it
//! must be ready: both of its arms need at least [`MIN_OTHER_ARM`]
//! samples, and until then the trial does not adopt (it may still stop),
//! so an empty or one-sample arm neither blocks nor passes on the sign of
//! a difference alone. This condition only blocks adoption at a look; it
//! does not stop the trial.
//!
//! ## Fresh samples and arm caps
//!
//! The trial is fed only by the caller, and the node feeds it only
//! decisions after the shadow window ([`crate::shadow`]); nothing from the
//! shadow reaches it. The counted arm ends at 4,096. The other arms
//! (rule, incumbent) stop taking samples at [`OTHER_ARM_CAP`] = 32,768,
//! which bounds the exact test's integers (V5 spec §8 risk 5: in a live
//! trial the rule arm gets about nine samples per candidate sample, so
//! without a cap it is not bounded). With costs in `[0, 2¹⁶]`, the counted
//! arm at most 2¹² and the other at most 2¹⁵, the largest term of the split
//! test is `den²·n_p·n_r·diff² ≤ 10⁴·2²⁷·(2¹²·2¹⁵·2¹⁶)² < 2^126.3`, inside
//! `i128` (tested at the caps in [`crate::ztest`]). The cap is this crate's
//! choice; a cap that keeps the most recent samples would need simulation.
//!
//! ## Errors
//!
//! The exact tests return [`crate::ztest::ZError`] only on overflow, which
//! the caps rule out. The trial still handles it conservatively: an error in
//! a stop test counts as "worse" (stop), and an error in an adoption or
//! successor test counts as "not passed".
//!
//! ## What the proposer sees
//!
//! Only [`Feedback`] (one of three verdicts, and n), and only after the
//! trial has ended ([`Trial::feedback`] is `None` while it runs). The
//! running sums and z values are private, and nothing public returns them;
//! `Debug` prints only whether the trial has ended.

use crate::budget::{TrialSlot, MIN_ADOPT_N};
use crate::outcome::{costs, Costs, Measure, Outcome};
use crate::ztest::{
    paired_better, paired_worse, split_better, split_worse, Sums, Threshold, ZError, STOP,
};

/// The looks: a verdict can appear only when the counted n is one of these.
pub const LOOKS: [u32; 10] = [8, 16, 32, 64, 128, 256, 512, 1_024, 2_048, 4_096];

/// The last look; a trial with no verdict here ends "not adopted".
pub const LAST_LOOK: u32 = 4_096;

/// Fewest samples on the other arm of a split test before a look counts
/// (the simulation's rule; V5 spec Q6).
pub const MIN_OTHER_ARM: u64 = 8;

/// The other arm of a split test takes at most this many samples.
pub const OTHER_ARM_CAP: u64 = 32_768;

/// The coarse verdict a proposer may learn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Verdict {
    /// Clearly worse than the rule on some measure at a look.
    StoppedWorse,
    /// No verdict by the last look, or the deadline passed.
    NotAdopted,
    /// Clearly better on both measures with n ≥ 64 (and the successor rule).
    Adopted,
}

impl Verdict {
    /// Stable code for encodings.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Verdict::StoppedWorse => 0,
            Verdict::NotAdopted => 1,
            Verdict::Adopted => 2,
        }
    }
}

/// Everything a proposer learns about its trial: the verdict and n.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Feedback {
    /// The coarse verdict.
    pub verdict: Verdict,
    /// Policy-decided contested samples (or pairs) counted.
    pub n: u32,
}

/// Why a trial refused an observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrialError {
    /// A paired sample for a live trial, or a live sample for one on copies.
    WrongMode,
}

impl std::fmt::Display for TrialError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("trial_wrong_mode")
    }
}

impl std::error::Error for TrialError {}

/// One observation for a live trial. The caller picks the arm from who
/// decided and whether the picks differ. The node sends only `Candidate`
/// (with `differs_from_incumbent: false`) and `Rule`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveSample {
    /// A sampled contested decision (candidate pick ≠ rule pick) that the
    /// candidate decided. Counted. `differs_from_incumbent` says whether the
    /// candidate's pick also differs from the incumbent's (successor trials).
    Candidate {
        /// The outcome.
        outcome: Outcome,
        /// Candidate pick ≠ incumbent pick.
        differs_from_incumbent: bool,
    },
    /// A decision the rule decided where the candidate's pick differs.
    Rule(Outcome),
    /// A decision the incumbent decided where the candidate's pick differs
    /// from the incumbent's (successor trials only; not used by the node).
    Incumbent(Outcome),
}

/// Sums for both measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Pair([Sums; 2]);

impl Pair {
    fn push(&mut self, c: Costs) -> Result<(), ZError> {
        let mut next = *self;
        for m in Measure::BOTH {
            next.0[m.index()].push(c.get(m))?;
        }
        *self = next;
        Ok(())
    }

    fn push_diff(&mut self, policy: Costs, rule: Costs) -> Result<(), ZError> {
        let d = Costs {
            typical: policy.typical - rule.typical,
            total: policy.total - rule.total,
        };
        self.push(d)
    }

    fn n(&self) -> u64 {
        self.0[0].n()
    }

    fn get(&self, m: Measure) -> &Sums {
        &self.0[m.index()]
    }

    #[cfg(test)]
    pub(crate) fn encode(&self, out: &mut Vec<u8>) {
        for s in &self.0 {
            out.extend_from_slice(&s.n().to_be_bytes());
            out.extend_from_slice(&s.s1().to_be_bytes());
            out.extend_from_slice(&s.s2().to_be_bytes());
        }
    }
}

/// `test(m)` on both measures, with an error counting as `on_error`.
fn any_measure(test: impl Fn(Measure) -> Result<bool, ZError>, on_error: bool) -> bool {
    Measure::BOTH.iter().any(|&m| test(m).unwrap_or(on_error))
}

fn all_measures(test: impl Fn(Measure) -> Result<bool, ZError>) -> bool {
    Measure::BOTH.iter().all(|&m| test(m).unwrap_or(false))
}

/// Split arms: the policy's arm `p` against the other arm `r`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Split {
    p: Pair,
    r: Pair,
}

impl Split {
    /// Add to the policy's arm.
    pub(crate) fn push_p(&mut self, c: Costs) -> Result<(), ZError> {
        self.p.push(c)
    }

    /// Add to the policy's arm unless it holds [`OTHER_ARM_CAP`] samples.
    pub(crate) fn push_p_capped(&mut self, c: Costs) -> Result<(), ZError> {
        if self.p.n() < OTHER_ARM_CAP {
            self.p.push(c)?;
        }
        Ok(())
    }

    /// Add to the other arm.
    pub(crate) fn push_r(&mut self, c: Costs) -> Result<(), ZError> {
        self.r.push(c)
    }

    /// Add to the other arm unless it holds [`OTHER_ARM_CAP`] samples.
    pub(crate) fn push_r_capped(&mut self, c: Costs) -> Result<(), ZError> {
        if self.r.n() < OTHER_ARM_CAP {
            self.r.push(c)?;
        }
        Ok(())
    }

    /// Clearly worse on either measure; an arithmetic error counts as worse.
    pub(crate) fn worse(&self, c: Threshold) -> bool {
        any_measure(|m| split_worse(self.p.get(m), self.r.get(m), c), true)
    }

    /// Clearly better on both measures; an arithmetic error counts as not.
    fn better(&self, c: Threshold) -> bool {
        all_measures(|m| split_better(self.p.get(m), self.r.get(m), c))
    }

    /// Samples on the policy's arm.
    pub(crate) fn p_n(&self) -> u64 {
        self.p.n()
    }

    /// Samples on the other arm.
    pub(crate) fn r_n(&self) -> u64 {
        self.r.n()
    }

    /// Both arms hold at least [`MIN_OTHER_ARM`] samples.
    fn ready(&self) -> bool {
        self.p_n() >= MIN_OTHER_ARM && self.r_n() >= MIN_OTHER_ARM
    }

    #[cfg(test)]
    pub(crate) fn encode(&self, out: &mut Vec<u8>) {
        self.p.encode(out);
        self.r.encode(out);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Stats {
    Paired(Pair),
    Live {
        vs_rule: Box<Split>,
        vs_incumbent: Option<Box<Split>>,
    },
}

/// One trial's state. See the module docs.
#[derive(Clone, PartialEq, Eq)]
pub struct Trial {
    /// The adoption threshold; `None` never adopts (fail closed).
    adopt: Option<Threshold>,
    n: u32,
    stats: Stats,
    verdict: Option<Verdict>,
    /// Set when an arithmetic error forced a conservative outcome.
    arith_error: bool,
}

impl std::fmt::Debug for Trial {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Trial")
            .field("finished", &self.verdict.is_some())
            .finish_non_exhaustive()
    }
}

/// The adoption threshold of a slot. Ladder entries are never zero; were
/// one zero, there would be no threshold and the trial would never adopt
/// (fail closed; it can still stop).
fn adopt_threshold(slot: TrialSlot) -> Option<Threshold> {
    Threshold::hundredths(slot.adopt_z_hundredths())
}

impl Trial {
    /// A live trial with the slot's ladder threshold; `successor` when a
    /// policy is already adopted at the point. The node always passes
    /// `false` (it runs no successor trials; see the module docs).
    #[must_use]
    pub fn live(slot: TrialSlot, successor: bool) -> Self {
        Self::with_stats(
            slot,
            Stats::Live {
                vs_rule: Box::default(),
                vs_incumbent: successor.then(Box::default),
            },
        )
    }

    /// A trial on copies (paired) with the slot's ladder threshold. The
    /// successor rule is not defined for copies in this build.
    #[must_use]
    pub fn copies(slot: TrialSlot) -> Self {
        Self::with_stats(slot, Stats::Paired(Pair::default()))
    }

    fn with_stats(slot: TrialSlot, stats: Stats) -> Self {
        Self {
            adopt: adopt_threshold(slot),
            n: 0,
            stats,
            verdict: None,
            arith_error: false,
        }
    }

    /// Whether this is a successor trial (never, for trials the node
    /// builds in this build).
    #[must_use]
    pub fn is_successor(&self) -> bool {
        matches!(
            self.stats,
            Stats::Live {
                vs_incumbent: Some(_),
                ..
            }
        )
    }

    /// The feedback, once the trial has ended; `None` while it runs.
    #[must_use]
    pub fn feedback(&self) -> Option<Feedback> {
        self.verdict.map(|verdict| Feedback { verdict, n: self.n })
    }

    /// Whether the trial has ended.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.verdict.is_some()
    }

    /// End a running trial as "not adopted" (deadline, or the node aborts
    /// it). A finished trial keeps its verdict.
    pub fn expire(&mut self) -> Feedback {
        let verdict = *self.verdict.get_or_insert(Verdict::NotAdopted);
        Feedback { verdict, n: self.n }
    }

    /// Feed one paired sample (trial on copies): the outcome of the copy
    /// sent the candidate's way and of the message sent the rule's way.
    /// Returns the feedback once the trial has ended.
    ///
    /// # Errors
    /// [`TrialError::WrongMode`] for a live trial.
    pub fn observe_paired(
        &mut self,
        candidate: Outcome,
        rule: Outcome,
    ) -> Result<Option<Feedback>, TrialError> {
        let Stats::Paired(pair) = &mut self.stats else {
            return Err(TrialError::WrongMode);
        };
        if self.verdict.is_none() {
            if pair.push_diff(costs(candidate), costs(rule)).is_err() {
                self.fail_closed();
            } else {
                self.n = self.n.saturating_add(1);
                self.look();
            }
        }
        Ok(self.feedback())
    }

    /// Feed one live observation. Returns the feedback once the trial has
    /// ended.
    ///
    /// # Errors
    /// [`TrialError::WrongMode`] for a trial on copies.
    pub fn observe_live(&mut self, sample: LiveSample) -> Result<Option<Feedback>, TrialError> {
        let Stats::Live {
            vs_rule,
            vs_incumbent,
        } = &mut self.stats
        else {
            return Err(TrialError::WrongMode);
        };
        if self.verdict.is_some() {
            return Ok(self.feedback());
        }
        let pushed = match sample {
            LiveSample::Candidate {
                outcome,
                differs_from_incumbent,
            } => {
                let c = costs(outcome);
                let r = vs_rule.push_p(c);
                let i = match vs_incumbent {
                    Some(s) if differs_from_incumbent => s.push_p(c),
                    _ => Ok(()),
                };
                r.and(i).map(|()| true)
            }
            LiveSample::Rule(o) => vs_rule.push_r_capped(costs(o)).map(|()| false),
            LiveSample::Incumbent(o) => match vs_incumbent {
                Some(s) => s.push_r_capped(costs(o)).map(|()| false),
                None => Ok(false),
            },
        };
        match pushed {
            Err(_) => self.fail_closed(),
            Ok(true) => {
                self.n = self.n.saturating_add(1);
                self.look();
            }
            Ok(false) => {}
        }
        Ok(self.feedback())
    }

    /// An arithmetic error while adding a sample: stop as worse.
    fn fail_closed(&mut self) {
        self.arith_error = true;
        self.verdict = Some(Verdict::StoppedWorse);
    }

    fn look(&mut self) {
        if !LOOKS.contains(&self.n) {
            return;
        }
        let verdict = self.look_verdict();
        self.verdict = match verdict {
            None if self.n >= LAST_LOOK => Some(Verdict::NotAdopted),
            v => v,
        };
    }

    fn look_verdict(&self) -> Option<Verdict> {
        let adopt_n = self.n >= MIN_ADOPT_N;
        match &self.stats {
            Stats::Paired(pair) => {
                let worse = any_measure(|m| paired_worse(pair.get(m), STOP), true);
                let better = self
                    .adopt
                    .is_some_and(|c| all_measures(|m| paired_better(pair.get(m), c)));
                verdict_of(worse, adopt_n && better)
            }
            Stats::Live {
                vs_rule,
                vs_incumbent,
            } => {
                if vs_rule.r_n() < MIN_OTHER_ARM {
                    return None;
                }
                let worse = vs_rule.worse(STOP);
                // Not ready, or an arithmetic error (counted as worse):
                // no adoption.
                let successor_ok = vs_incumbent
                    .as_ref()
                    .is_none_or(|s| s.ready() && !s.worse(STOP));
                let better =
                    adopt_n && successor_ok && self.adopt.is_some_and(|c| vs_rule.better(c));
                verdict_of(worse, better)
            }
        }
    }

    /// The live arms against the rule and the counted n (test builds).
    #[cfg(test)]
    pub(crate) fn live_arms(&self) -> Option<(&Split, u32)> {
        match &self.stats {
            Stats::Live { vs_rule, .. } => Some((vs_rule, self.n)),
            Stats::Paired(_) => None,
        }
    }

    /// Bytes of the full state, for the node's replay test. Test builds
    /// only: it contains the running sums.
    #[cfg(test)]
    pub(crate) fn encode_state(&self, out: &mut Vec<u8>) {
        let (num, den) = self.adopt.map_or((0, 0), |c| (c.num(), c.den()));
        out.extend_from_slice(&num.to_be_bytes());
        out.extend_from_slice(&den.to_be_bytes());
        out.extend_from_slice(&self.n.to_be_bytes());
        out.push(self.verdict.map_or(0xFF, Verdict::code));
        out.push(u8::from(self.arith_error));
        match &self.stats {
            Stats::Paired(p) => {
                out.push(0);
                p.encode(out);
            }
            Stats::Live {
                vs_rule,
                vs_incumbent,
            } => {
                out.push(1);
                vs_rule.encode(out);
                match vs_incumbent {
                    Some(s) => {
                        out.push(1);
                        s.encode(out);
                    }
                    None => out.push(0),
                }
            }
        }
    }
}

fn verdict_of(worse: bool, better: bool) -> Option<Verdict> {
    if worse {
        Some(Verdict::StoppedWorse)
    } else if better {
        Some(Verdict::Adopted)
    } else {
        None
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::budget::{TrialBudget, ADOPT_Z_LADDER};
    use crate::ztest::Sums;
    use policy_poc::rng::SplitMix64;

    /// The slot with ladder index `k` (0..4).
    pub(crate) fn slot(k: usize) -> TrialSlot {
        let mut b = TrialBudget::new();
        let mut s = b.try_start(0, 0).unwrap();
        for _ in 0..k {
            s = b.try_start(0, 0).unwrap();
        }
        s
    }

    fn v(x: i64) -> Outcome {
        Outcome::Value(x)
    }

    fn cand(x: i64) -> LiveSample {
        LiveSample::Candidate {
            outcome: v(x),
            differs_from_incumbent: true,
        }
    }

    #[test]
    fn feedback_hidden_while_running() {
        let mut t = Trial::live(slot(0), false);
        for _ in 0..7 {
            assert_eq!(t.observe_live(cand(100)).unwrap(), None);
            assert_eq!(t.feedback(), None);
        }
        assert!(!t.is_finished());
        assert_eq!(format!("{t:?}"), "Trial { finished: false, .. }");
    }

    #[test]
    fn wrong_mode_refused() {
        let mut live = Trial::live(slot(0), false);
        assert_eq!(live.observe_paired(v(1), v(1)), Err(TrialError::WrongMode));
        let mut paired = Trial::copies(slot(0));
        assert_eq!(
            paired.observe_live(LiveSample::Rule(v(1))),
            Err(TrialError::WrongMode)
        );
    }

    /// Strongly better on both measures: no verdict before 64, adopted at
    /// the look n = 64 exactly.
    #[test]
    fn adopt_needs_n_64() {
        let mut t = Trial::live(slot(0), false);
        for _ in 0..20 {
            t.observe_live(LiveSample::Rule(v(1_000))).unwrap();
            t.observe_live(LiveSample::Rule(v(1_010))).unwrap();
        }
        for i in 1..=64u32 {
            let f = t.observe_live(cand(60_000 + i64::from(i % 3))).unwrap();
            if i < 64 {
                assert_eq!(f, None, "{i}");
            } else {
                assert_eq!(
                    f,
                    Some(Feedback {
                        verdict: Verdict::Adopted,
                        n: 64
                    })
                );
            }
        }
        // Absorbing.
        for _ in 0..100 {
            t.observe_live(LiveSample::Rule(v(1))).unwrap();
            assert_eq!(t.observe_live(cand(1)).unwrap().unwrap().n, 64);
        }
    }

    /// The candidate alternates 1 and 65,536 (log mean 8 doublings, raw mean
    /// 32,768.5); the rule is a constant 32,000 (log about 14.97, raw
    /// 32,000). Worse on the typical measure, slightly better on the total.
    fn worse_typical_better_total(t: &mut Trial) -> Option<Feedback> {
        let mut f = None;
        for i in 0..16 {
            let c = if i % 2 == 0 { 1 } else { 65_536 };
            f = t.observe_paired(v(c), v(32_000)).unwrap();
            if f.is_some() {
                break;
            }
        }
        f
    }

    /// Clearly worse on one measure stops the trial, whatever the other
    /// measure says. (Stop is checked before adopt; adopt needs "better" on
    /// both measures, and "worse" and "better" exclude each other per
    /// measure, so the two can never both hold at one look.)
    #[test]
    fn worse_on_either_measure_stops() {
        let mut t = Trial::copies(slot(0));
        let f = worse_typical_better_total(&mut t).unwrap();
        assert_eq!(f.verdict, Verdict::StoppedWorse);
        assert!(f.n == 8 || f.n == 16, "{f:?}");
    }

    /// No difference at all: no verdict until the last look, then "not
    /// adopted" at n = 4,096 exactly.
    #[test]
    fn null_ends_not_adopted_at_last_look() {
        let mut t = Trial::copies(slot(0));
        for i in 1..=LAST_LOOK {
            let f = t.observe_paired(v(500), v(500)).unwrap();
            if i < LAST_LOOK {
                assert_eq!(f, None);
            } else {
                assert_eq!(
                    f,
                    Some(Feedback {
                        verdict: Verdict::NotAdopted,
                        n: LAST_LOOK
                    })
                );
            }
        }
    }

    #[test]
    fn split_look_waits_for_other_arm() {
        let mut t = Trial::live(slot(0), false);
        for _ in 0..7 {
            t.observe_live(LiveSample::Rule(v(60_000))).unwrap();
        }
        // Clearly worse, but the rule arm has 7 < 8: the looks at 8 and 16
        // pass without a verdict.
        for _ in 0..16 {
            assert_eq!(t.observe_live(cand(1)).unwrap(), None);
        }
        t.observe_live(LiveSample::Rule(v(60_000))).unwrap();
        for _ in 0..15 {
            assert_eq!(t.observe_live(cand(1)).unwrap(), None);
        }
        assert_eq!(
            t.observe_live(cand(1)).unwrap().unwrap().verdict,
            Verdict::StoppedWorse
        );
    }

    #[test]
    fn expire_is_not_adopted_and_keeps_a_verdict() {
        let mut t = Trial::live(slot(0), false);
        t.observe_live(cand(5)).unwrap();
        assert_eq!(
            t.expire(),
            Feedback {
                verdict: Verdict::NotAdopted,
                n: 1
            }
        );
        let mut t = Trial::copies(slot(0));
        worse_typical_better_total(&mut t).unwrap();
        assert_eq!(t.expire().verdict, Verdict::StoppedWorse);
    }

    /// Successor rule: a candidate clearly better than the rule but clearly
    /// worse than the incumbent is not adopted; without an incumbent the
    /// same stream adopts.
    #[test]
    fn successor_rule_blocks_adoption() {
        let run = |successor: bool| {
            let mut t = Trial::live(slot(0), successor);
            for i in 0..40 {
                t.observe_live(LiveSample::Rule(v(1_000 + i % 3))).unwrap();
                t.observe_live(LiveSample::Incumbent(v(60_000 + i % 3)))
                    .unwrap();
            }
            let mut last = None;
            for i in 0..LAST_LOOK {
                last = t.observe_live(cand(30_000 + i64::from(i % 5))).unwrap();
                if last.is_some() {
                    break;
                }
            }
            last.unwrap()
        };
        assert_eq!(
            run(false),
            Feedback {
                verdict: Verdict::Adopted,
                n: 64
            }
        );
        assert_eq!(
            run(true),
            Feedback {
                verdict: Verdict::NotAdopted,
                n: LAST_LOOK
            }
        );
    }

    /// Successor mode (not used by the node): the incumbent comparison must
    /// be ready, like the rule comparison. With one incumbent sample, a
    /// candidate one unit worse than it does not block on the sign alone,
    /// and does not pass either: no adoption while the arm is short. Once
    /// both arms hold `MIN_OTHER_ARM` samples and the candidate is not
    /// clearly worse, it adopts at the next look. The same holds for the
    /// comparison's candidate arm (samples where the candidate's pick
    /// differs from the incumbent's): with a full incumbent arm and one
    /// differing candidate sample, no adoption until 8 differ. An empty
    /// incumbent arm never lets it adopt.
    #[test]
    fn successor_comparison_needs_both_arms_ready() {
        let start = |inc: &[i64]| {
            let mut t = Trial::live(slot(0), true);
            for i in 0..40 {
                t.observe_live(LiveSample::Rule(v(1_000 + i % 3))).unwrap();
            }
            for &x in inc {
                t.observe_live(LiveSample::Incumbent(v(x))).unwrap();
            }
            t
        };
        let feed = |t: &mut Trial, k: u32| {
            let mut last = None;
            for i in 0..k {
                last = t.observe_live(cand(30_000 + i64::from(i % 5))).unwrap();
                if last.is_some() {
                    break;
                }
            }
            last
        };
        // One incumbent sample, one unit better than the candidate's mean.
        let mut t = start(&[30_003]);
        assert_eq!(feed(&mut t, 128), None);
        assert_eq!(t.feedback(), None);
        for i in 0..7 {
            t.observe_live(LiveSample::Incumbent(v(30_000 + i % 5)))
                .unwrap();
        }
        assert_eq!(
            feed(&mut t, LAST_LOOK),
            Some(Feedback {
                verdict: Verdict::Adopted,
                n: 256
            })
        );
        // The other way round: a full incumbent arm (40 samples), but the
        // candidate differs from the incumbent on only one of its samples,
        // so the comparison's candidate arm holds 1. No adoption at the
        // looks 64, 128 and 256, although that one sample is better than
        // the incumbent's mean; once 8 candidate samples differ, the next
        // look (512) adopts.
        let same = |x: i64| LiveSample::Candidate {
            outcome: v(x),
            differs_from_incumbent: false,
        };
        let inc: Vec<i64> = (0..40).map(|i| 30_000 + i % 5).collect();
        let mut t = start(&inc);
        assert_eq!(t.observe_live(cand(30_004)).unwrap(), None);
        for i in 1..256 {
            assert_eq!(t.observe_live(same(30_000 + i % 5)).unwrap(), None, "{i}");
        }
        for i in 0..7 {
            assert_eq!(t.observe_live(cand(30_000 + i % 5)).unwrap(), None);
        }
        let mut last = None;
        for i in 0..LAST_LOOK {
            last = t.observe_live(same(30_000 + i64::from(i % 5))).unwrap();
            if last.is_some() {
                break;
            }
        }
        assert_eq!(
            last,
            Some(Feedback {
                verdict: Verdict::Adopted,
                n: 512
            })
        );
        // Empty incumbent arm: never adopts.
        let mut t = start(&[]);
        assert_eq!(
            feed(&mut t, LAST_LOOK),
            Some(Feedback {
                verdict: Verdict::NotAdopted,
                n: LAST_LOOK
            })
        );
        // Without successor mode the same stream adopts at the first
        // adoption look.
        let mut t = Trial::live(slot(0), false);
        for i in 0..40 {
            t.observe_live(LiveSample::Rule(v(1_000 + i % 3))).unwrap();
        }
        assert_eq!(feed(&mut t, LAST_LOOK).unwrap().n, 64);
    }

    /// The rule and incumbent arms stop at `OTHER_ARM_CAP`: past it a
    /// sample changes nothing, and a stream crossing the cap on both arms
    /// gets the same verdict at the same sample as the reference model,
    /// which caps both arms too.
    #[test]
    fn other_arms_stop_at_the_cap() {
        let mut samples = vec![];
        let over = OTHER_ARM_CAP as usize + 3_000;
        for i in 0..over as i64 {
            samples.push(RefSample::Rule(20_000 + (i * 7_919) % 12_000));
            samples.push(RefSample::Inc(21_000 + (i * 104_729) % 12_000));
        }
        let mut rng = SplitMix64::new(0xCA9);
        for _ in 0..LAST_LOOK {
            samples.push(RefSample::Cand(
                random_value(&mut rng, 26_000, 12_000),
                true,
            ));
        }
        let adopt = Threshold::hundredths(ADOPT_Z_LADDER[0]).unwrap();
        let want = reference(&samples, adopt, true);
        let mut t = Trial::live(slot(0), true);
        let mut got = None;
        for (i, s) in samples.iter().enumerate() {
            let f = match *s {
                RefSample::Rule(r) => t.observe_live(LiveSample::Rule(v(r))),
                RefSample::Inc(r) => t.observe_live(LiveSample::Incumbent(v(r))),
                RefSample::Cand(c, d) => t.observe_live(LiveSample::Candidate {
                    outcome: v(c),
                    differs_from_incumbent: d,
                }),
                RefSample::Pair(..) => unreachable!(),
            }
            .unwrap();
            if i + 1 == 2 * over {
                let Stats::Live {
                    vs_rule,
                    vs_incumbent,
                } = &t.stats
                else {
                    unreachable!()
                };
                assert_eq!(vs_rule.r_n(), OTHER_ARM_CAP);
                assert_eq!(vs_incumbent.as_ref().unwrap().r_n(), OTHER_ARM_CAP);
                let before = t.clone();
                t.observe_live(LiveSample::Rule(v(1))).unwrap();
                t.observe_live(LiveSample::Incumbent(v(1))).unwrap();
                assert_eq!(t, before);
            }
            if let Some(f) = f {
                got = Some((f.verdict, i));
                break;
            }
        }
        assert!(want.is_some());
        assert_eq!(got, want);
    }

    /// The adoption threshold comes from the slot: a stream whose z on both
    /// measures lies between 3.09 and 3.66 adopts under slot 0 and not
    /// under slot 3. Found by a seeded search over random streams; the
    /// reference model does not check it.
    #[test]
    fn ladder_threshold_used() {
        let mut found = false;
        let mut rng = SplitMix64::new(0x1ADD);
        for _ in 0..2_000 {
            let stream: Vec<(i64, i64)> = (0..64)
                .map(|_| {
                    (
                        20_000 + rng.below(20_000) as i64,
                        20_000 + rng.below(16_000) as i64,
                    )
                })
                .collect();
            let fb = |k| {
                let mut t = Trial::copies(slot(k));
                let mut f = None;
                for &(c, r) in &stream {
                    f = t.observe_paired(v(c), v(r)).unwrap();
                }
                f
            };
            let (lo, hi) = (fb(0), fb(3));
            if lo.map(|f| f.verdict) == Some(Verdict::Adopted) && hi.is_none() {
                found = true;
                break;
            }
        }
        assert!(found);
    }

    // ---- Reference model (V5 lookVerdict / trialStep), test only. ----

    enum RefSample {
        Pair(i64, i64),
        Cand(i64, bool),
        Rule(i64),
        Inc(i64),
    }

    fn ref_pair(xs: &[[i64; 2]]) -> [Sums; 2] {
        let mut s = [Sums::new(), Sums::new()];
        for x in xs {
            s[0].push(x[0]).unwrap();
            s[1].push(x[1]).unwrap();
        }
        s
    }

    fn c2(x: i64) -> [i64; 2] {
        let c = costs(v(x));
        [c.typical, c.total]
    }

    /// Recompute every sum from the full sample list at each step and apply
    /// the spec's look rule directly. Returns (verdict, index of the sample
    /// that gave it).
    fn reference(
        samples: &[RefSample],
        adopt: Threshold,
        successor: bool,
    ) -> Option<(Verdict, usize)> {
        let mut pairs = vec![];
        let (mut cp, mut rr, mut ip, mut ii) = (vec![], vec![], vec![], vec![]);
        for (k, s) in samples.iter().enumerate() {
            let counted = match *s {
                RefSample::Pair(c, r) => {
                    let (a, b) = (c2(c), c2(r));
                    pairs.push([a[0] - b[0], a[1] - b[1]]);
                    true
                }
                RefSample::Cand(c, d) => {
                    cp.push(c2(c));
                    if d && successor {
                        ip.push(c2(c));
                    }
                    true
                }
                RefSample::Rule(r) => {
                    if (rr.len() as u64) < OTHER_ARM_CAP {
                        rr.push(c2(r));
                    }
                    false
                }
                RefSample::Inc(r) => {
                    if successor && (ii.len() as u64) < OTHER_ARM_CAP {
                        ii.push(c2(r));
                    }
                    false
                }
            };
            let n = pairs.len().max(cp.len()) as u32;
            if !counted || !LOOKS.contains(&n) {
                continue;
            }
            let m = [0usize, 1];
            let v = if !pairs.is_empty() {
                let s = ref_pair(&pairs);
                let worse = m.iter().any(|&i| paired_worse(&s[i], STOP).unwrap());
                let better = m.iter().all(|&i| paired_better(&s[i], adopt).unwrap());
                verdict_of(worse, better && n >= 64)
            } else if (rr.len() as u64) < MIN_OTHER_ARM {
                None
            } else {
                let (p, r) = (ref_pair(&cp), ref_pair(&rr));
                let (pi, ri) = (ref_pair(&ip), ref_pair(&ii));
                let worse = m.iter().any(|&i| split_worse(&p[i], &r[i], STOP).unwrap());
                let inc_ready =
                    (ip.len() as u64) >= MIN_OTHER_ARM && (ii.len() as u64) >= MIN_OTHER_ARM;
                let inc_ok = !successor
                    || (inc_ready
                        && !m
                            .iter()
                            .any(|&i| split_worse(&pi[i], &ri[i], STOP).unwrap()));
                let better = m
                    .iter()
                    .all(|&i| split_better(&p[i], &r[i], adopt).unwrap());
                verdict_of(worse, better && n >= 64 && inc_ok)
            };
            match v {
                Some(v) => return Some((v, k)),
                None if n == LAST_LOOK => return Some((Verdict::NotAdopted, k)),
                None => {}
            }
        }
        None
    }

    fn random_value(rng: &mut SplitMix64, centre: i64, spread: u64) -> i64 {
        if rng.below(50) == 0 {
            0 // a timeout-like zero now and then
        } else {
            centre + rng.below(spread) as i64
        }
    }

    /// Tested (a bookkeeping check against a direct model of the spec's
    /// look rule):
    /// over random streams, paired and live, with and without an incumbent,
    /// at random ladder slots, the trial gives the same verdict at the same
    /// sample as the model, and reports nothing before it. The model shares
    /// `Sums`, `costs`, the z functions and `verdict_of` with the code under
    /// test, so it checks the trial's bookkeeping (arms, caps, readiness,
    /// looks, order of stop and adopt), not those functions; `ztest` and
    /// `outcome` test them.
    #[test]
    fn matches_reference_model() {
        let mut rng = SplitMix64::new(0x7E1A);
        let mut verdicts = [0u32; 3];
        for case in 0..300 {
            let k = rng.below(4) as usize;
            let paired = case % 3 == 0;
            let successor = !paired && rng.below(2) == 0;
            let effect = rng.below(9_000) as i64 - 3_000;
            let len = [100, 700, 6_000][rng.below(3) as usize];
            let mut samples = vec![];
            for _ in 0..len {
                let c = random_value(&mut rng, 20_000 + effect, 12_000);
                if paired {
                    let r = random_value(&mut rng, 20_000, 12_000);
                    samples.push(RefSample::Pair(c, r));
                } else {
                    match rng.below(12) {
                        0..=1 => samples.push(RefSample::Cand(c, rng.below(3) > 0)),
                        2..=3 => {
                            samples.push(RefSample::Inc(random_value(&mut rng, 21_000, 12_000)))
                        }
                        _ => samples.push(RefSample::Rule(random_value(&mut rng, 20_000, 12_000))),
                    }
                }
            }
            let adopt = Threshold::hundredths(ADOPT_Z_LADDER[k]).unwrap();
            let want = reference(&samples, adopt, successor);
            let mut t = if paired {
                Trial::copies(slot(k))
            } else {
                Trial::live(slot(k), successor)
            };
            let mut got = None;
            for (i, s) in samples.iter().enumerate() {
                let f = match *s {
                    RefSample::Pair(c, r) => t.observe_paired(v(c), v(r)),
                    RefSample::Cand(c, d) => t.observe_live(LiveSample::Candidate {
                        outcome: v(c),
                        differs_from_incumbent: d,
                    }),
                    RefSample::Rule(r) => t.observe_live(LiveSample::Rule(v(r))),
                    RefSample::Inc(r) => t.observe_live(LiveSample::Incumbent(v(r))),
                }
                .unwrap();
                if let Some(f) = f {
                    got = Some((f.verdict, i));
                    break;
                }
            }
            assert_eq!(got, want, "case {case}");
            if let Some((v, _)) = got {
                verdicts[usize::from(v.code())] += 1;
            }
        }
        // Every verdict kind was reached.
        assert!(verdicts.iter().all(|&c| c > 0), "{verdicts:?}");
    }

    /// The type a proposer receives carries only a verdict and n: this
    /// destructuring breaks the build if a field is added, and the verdict
    /// has three fieldless variants.
    #[test]
    fn feedback_carries_no_z() {
        let f = Feedback {
            verdict: Verdict::Adopted,
            n: 64,
        };
        let Feedback { verdict, n } = f;
        let _: u32 = n;
        match verdict {
            Verdict::StoppedWorse | Verdict::NotAdopted | Verdict::Adopted => {}
        }
        assert!(std::mem::size_of::<Feedback>() <= 8);
        assert_eq!(std::mem::size_of::<Verdict>(), 1);
    }
}
