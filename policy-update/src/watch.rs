//! The Watch (V5 spec §2.2 and §5.1; mechanisms spec §1).
//!
//! Adoption does not end the comparison. While an adopted policy runs at a
//! point, one contested decision in ten (chosen by the node's keyed
//! sampler) still goes the fixed rule's way: a **control** sample. The rest
//! of the contested decisions go the policy's way. The Watch compares the
//! two arms with the split test.
//!
//! * **Periods.** The Watch runs in periods of up to [`LAST_LOOK`] = 4,096
//!   control samples, each a fresh comparison from empty sums, so a policy
//!   is always judged on recent evidence. The policy's arm stops taking
//!   samples at [`crate::trial::OTHER_ARM_CAP`] within a period (see
//!   [`crate::trial`]).
//! * **Looks.** The same looks as the Trial, 8, 16, …, 4,096, counted on
//!   the control samples. A look needs at least [`MIN_OTHER_ARM`] samples on
//!   the policy's arm (the simulation's rule, V5 spec Q6).
//! * **Removal.** At a look, if the policy is clearly worse than the rule
//!   on **either** measure (z ≤ −2.33), the Watch reports
//!   [`WatchStep::Removed`]. There is no minimum n: removal can happen at
//!   the first look. An arithmetic error (ruled out by the caps) counts as
//!   worse, so it removes: the safe state is the fixed rule.
//! * **Period end.** Otherwise, at 4,096 control samples the period ends
//!   and the next one starts fresh ([`WatchStep::PeriodEnded`]). Later
//!   periods use the same thresholds and looks as the first (V5 spec Q5,
//!   the model's assumption).
//!
//! What removal does is the caller's job, and [`crate::node`] does all of
//! it: the point goes back to the fixed rule (the safe state), the removal
//! is recorded with [`crate::lifecycle_gate::NodeTrialState::on_removal`]
//! (Q6), which cools the whole point for its point block (no trial of any
//! policy starts there) and the removed table and its L1 neighbours for the
//! longer table block, and remembers the policy so that the gate refuses it
//! anything but a live trial for ever after (`reentry_needs_live`). The
//! policy can come back only by being admitted again and passing the shadow
//! gate and a fresh **live** Trial through [`crate::lifecycle_gate`] (the
//! node runs live trials only).
//!
//! Not built: margin narrowing on removal (V5 spec Q9), and the rule that a
//! policy adopted on copies is watched at least partly on live decisions
//! (V5 spec Q3), since the node adopts only through live trials.

use crate::outcome::{costs, Outcome};
use crate::trial::{Split, LAST_LOOK, LOOKS, MIN_OTHER_ARM};
use crate::ztest::STOP;

/// Which arm a watched decision belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchArm {
    /// A sampled contested decision the fixed rule decided. Counted.
    Control,
    /// A contested decision the adopted policy decided.
    Policy,
}

/// What one observation did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchStep {
    /// Nothing changed.
    Running,
    /// The policy is clearly worse on some measure: remove it.
    Removed,
    /// The period reached 4,096 control samples without a removal; a fresh
    /// period has started.
    PeriodEnded {
        /// The new period's number (the first period is 0).
        next_period: u32,
    },
}

/// The Watch over one adopted policy.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Watch {
    period: u32,
    arms: Split,
    removed: bool,
}

impl std::fmt::Debug for Watch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watch")
            .field("period", &self.period)
            .field("removed", &self.removed)
            .finish_non_exhaustive()
    }
}

impl Watch {
    /// A Watch at period 0 with empty sums.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The current period (0 first).
    #[must_use]
    pub const fn period(&self) -> u32 {
        self.period
    }

    /// Whether the Watch has removed the policy. Once removed it ignores
    /// every later observation.
    #[must_use]
    pub const fn is_removed(&self) -> bool {
        self.removed
    }

    /// Feed one watched decision. Removal is terminal: after it, every
    /// observation changes nothing and returns [`WatchStep::Removed`] again
    /// (as a finished Trial keeps returning its verdict); a caller acts on
    /// the first one.
    pub fn observe(&mut self, arm: WatchArm, outcome: Outcome) -> WatchStep {
        if self.removed {
            return WatchStep::Removed;
        }
        let c = costs(outcome);
        let pushed = match arm {
            WatchArm::Policy => self.arms.push_p_capped(c),
            WatchArm::Control => self.arms.push_r(c),
        };
        if pushed.is_err() {
            self.removed = true;
            return WatchStep::Removed;
        }
        if arm == WatchArm::Policy {
            return WatchStep::Running;
        }
        let n = self.arms.r_n();
        let at_look = LOOKS.iter().any(|&l| u64::from(l) == n);
        if at_look && self.arms.p_n() >= MIN_OTHER_ARM && self.arms.worse(STOP) {
            self.removed = true;
            return WatchStep::Removed;
        }
        if n >= u64::from(LAST_LOOK) {
            self.period = self.period.saturating_add(1);
            self.arms = Split::default();
            return WatchStep::PeriodEnded {
                next_period: self.period,
            };
        }
        WatchStep::Running
    }

    /// Bytes of the full state, for the node's replay test (test builds
    /// only).
    #[cfg(test)]
    pub(crate) fn encode_state(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.period.to_be_bytes());
        out.push(u8::from(self.removed));
        self.arms.encode(out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admission::tests::admit_table;
    use crate::band_guard::AdmittedPolicy;
    use crate::lifecycle_gate::{
        end_trial, start_trial, NodeTrialState, StartRefusal, StartRequest, TrialPlan,
    };
    use crate::sampler::{NodeKey, SampleRate};
    use crate::shadow::tests::run_window;
    use crate::shadow::{ShadowGate, ShadowVerdict, SHADOW_WINDOW};
    use crate::steps44::Steps44;
    use crate::trial::{LiveSample, Trial, Verdict, OTHER_ARM_CAP};
    use policy_poc::{Feature, PointsTable, QUANT};

    fn v(x: i64) -> Outcome {
        Outcome::Value(x)
    }

    /// Feed `k` policy samples then one control sample, `rounds` times;
    /// return the step of each control sample.
    fn rounds(w: &mut Watch, rounds: usize, policy: i64, control: i64) -> Vec<WatchStep> {
        (0..rounds)
            .map(|i| {
                for j in 0..9 {
                    w.observe(WatchArm::Policy, v(policy + (i as i64 + j) % 3));
                }
                w.observe(WatchArm::Control, v(control + (i as i64) % 3))
            })
            .collect()
    }

    /// No minimum n: a clearly worse policy is removed at the first look,
    /// on the 8th control sample.
    #[test]
    fn removal_at_first_look() {
        let mut w = Watch::new();
        let steps = rounds(&mut w, 8, 1_000, 50_000);
        assert!(steps[..7].iter().all(|s| *s == WatchStep::Running));
        assert_eq!(steps[7], WatchStep::Removed);
        assert!(w.is_removed());
        // Terminal and absorbing.
        let before = w.clone();
        assert_eq!(w.observe(WatchArm::Control, v(1)), WatchStep::Removed);
        assert_eq!(w.observe(WatchArm::Policy, v(1)), WatchStep::Removed);
        assert_eq!(w, before);
    }

    /// The policy arm stops at `OTHER_ARM_CAP` within a period: past it a
    /// sample changes nothing. A period end starts the arm from empty.
    #[test]
    fn policy_arm_stops_at_the_cap() {
        let mut w = Watch::new();
        // Four control samples: below the first look.
        for _ in 0..4 {
            assert_eq!(w.observe(WatchArm::Control, v(30_000)), WatchStep::Running);
        }
        for i in 0..(OTHER_ARM_CAP + 3_000) {
            let x = 20_000 + (i % 7) as i64;
            assert_eq!(w.observe(WatchArm::Policy, v(x)), WatchStep::Running);
        }
        assert_eq!(w.arms.p_n(), OTHER_ARM_CAP);
        let before = w.clone();
        assert_eq!(w.observe(WatchArm::Policy, v(1)), WatchStep::Running);
        assert_eq!(w, before);
        // The capped policy arm (worse) still removes at the first look.
        let steps: Vec<_> = (0..4)
            .map(|i| w.observe(WatchArm::Control, v(30_000 + i)))
            .collect();
        assert_eq!(steps[3], WatchStep::Removed);
    }

    /// Removal only at a look: with the policy arm below 8 at the look of
    /// 8, nothing fires until the next look, 16.
    #[test]
    fn removal_only_at_looks_with_other_arm_ready() {
        let mut w = Watch::new();
        for _ in 0..8 {
            assert_eq!(w.observe(WatchArm::Control, v(50_000)), WatchStep::Running);
        }
        for _ in 0..7 {
            w.observe(WatchArm::Policy, v(1));
        }
        for _ in 8..15 {
            assert_eq!(w.observe(WatchArm::Control, v(50_000)), WatchStep::Running);
        }
        w.observe(WatchArm::Policy, v(1));
        assert_eq!(w.observe(WatchArm::Control, v(50_001)), WatchStep::Removed);
    }

    /// A policy no worse than the rule is never removed; each period ends
    /// at 4,096 control samples and the next starts fresh. A fresh period
    /// then removes a policy that turned bad at its own first look, which
    /// would not happen if the earlier good evidence were kept.
    #[test]
    fn period_end_starts_fresh() {
        let mut w = Watch::new();
        for period in 0..2u32 {
            let steps = rounds(&mut w, 4_096, 40_000, 20_000);
            assert!(steps[..4_095].iter().all(|s| *s == WatchStep::Running));
            assert_eq!(
                steps[4_095],
                WatchStep::PeriodEnded {
                    next_period: period + 1
                }
            );
        }
        assert_eq!(w.period(), 2);
        let steps = rounds(&mut w, 8, 1_000, 50_000);
        assert_eq!(steps[7], WatchStep::Removed);
    }

    /// The gate's view of one node in these tests.
    struct Gate {
        state: NodeTrialState,
        key: NodeKey,
    }

    impl Gate {
        fn start(
            &mut self,
            policy: &AdmittedPolicy,
            gate: &mut ShadowGate,
            tick: u64,
        ) -> Result<TrialPlan, StartRefusal> {
            let req = StartRequest {
                policy,
                shadow: gate,
                epoch: 0,
                tick,
                now: SHADOW_WINDOW,
                node_key: &self.key,
            };
            start_trial(req, &mut self.state)
        }
    }

    fn passed_gate(p: &AdmittedPolicy) -> ShadowGate {
        passed_gate_at(p, SampleRate::LIVE)
    }

    fn passed_gate_at(p: &AdmittedPolicy, rate: SampleRate) -> ShadowGate {
        let mut gate = ShadowGate::new(p, 0, rate).unwrap();
        assert_eq!(run_window(&mut gate, 200), ShadowVerdict::Proceed);
        gate
    }

    /// Far from the rule in L1 (one RTT step 50 quanta larger).
    fn far_table() -> PointsTable {
        let mut t = Steps44::fixed_rule().table;
        t.steps.of_mut(Feature::Rtt)[0] -= 50 * QUANT;
        t
    }

    /// Removal rolls back and cools the whole point; the removed policy
    /// cannot come back without the lifecycle gate and a Trial. During the
    /// point block the gate refuses every policy at the point (`point_cooling`),
    /// near or far. After a repeat removal the table block outlasts the point
    /// block: in between, a far policy may start but the removed one is still
    /// refused (`cooling_blocked`). After both blocks the gate refuses the
    /// removed policy on copies (`reentry_needs_live`) and gives only a live
    /// trial plan, whose Trial must still adopt.
    #[test]
    fn removed_policy_reenters_only_through_gate_and_trial() {
        let p = admit_table(&Steps44::fixed_rule().table, 0);
        let far = admit_table(&far_table(), 0);
        assert_eq!(p.point(), far.point());
        let mut w = Watch::new();
        assert_eq!(rounds(&mut w, 8, 1_000, 50_000)[7], WatchStep::Removed);
        let mut n = Gate {
            state: NodeTrialState::new(),
            key: NodeKey::from_bytes([3; 32]).unwrap(),
        };
        let mut gate = passed_gate(&p);
        let mut far_gate = passed_gate(&far);

        // First removal: point and table blocks both last 7 ticks.
        let r1 = n.state.on_removal(100, &p);
        assert_eq!(r1.point, r1.table);
        for tick in 100..r1.point.until().unwrap() {
            for (q, g) in [(&p, &mut gate), (&far, &mut far_gate)] {
                let r = n.start(q, g, tick).unwrap_err();
                assert_eq!(r, StartRefusal::PointCooling { span: r1.point });
            }
        }

        // Repeat removal: the table block (14) outlasts the point block (7).
        let r2 = n.state.on_removal(200, &p);
        let point_until = r2.point.until().unwrap();
        let table_until = r2.table.until().unwrap();
        assert!(point_until < table_until);
        for tick in 200..point_until {
            let r = n.start(&far, &mut far_gate, tick).unwrap_err();
            assert_eq!(r.reason_code(), "point_cooling");
        }
        for tick in point_until..table_until {
            let r = n.start(&p, &mut gate, tick).unwrap_err();
            assert_eq!(r, StartRefusal::CoolingBlocked { span: r2.table });
        }
        assert_eq!(n.state.budget().used(p.point(), 0), 0);
        // The far policy is free once point cooling ends.
        let far_plan = n.start(&far, &mut far_gate, point_until).unwrap();
        end_trial(far_plan, &mut n.state).unwrap();

        // After both blocks the removed policy may not re-enter on copies.
        let mut copies_gate = passed_gate_at(&p, SampleRate::COPIES);
        let r = n.start(&p, &mut copies_gate, table_until).unwrap_err();
        assert_eq!(r, StartRefusal::ReentryNeedsLive);

        let plan = n.start(&p, &mut gate, table_until).unwrap();
        assert_eq!(plan.rate(), SampleRate::LIVE);
        // The plan alone adopts nothing: a fresh live Trial must decide.
        let mut t = Trial::live(plan.slot(), false);
        assert_eq!(t.feedback(), None);
        for _ in 0..8 {
            t.observe_live(LiveSample::Rule(v(50_000))).unwrap();
        }
        let mut f = None;
        for _ in 0..8 {
            f = t
                .observe_live(LiveSample::Candidate {
                    outcome: v(1_000),
                    differs_from_incumbent: false,
                })
                .unwrap();
        }
        assert_eq!(f.unwrap().verdict, Verdict::StoppedWorse);
        end_trial(plan, &mut n.state).unwrap();
    }

    #[test]
    fn debug_hides_sums() {
        let mut w = Watch::new();
        w.observe(WatchArm::Policy, v(12_345));
        assert_eq!(format!("{w:?}"), "Watch { period: 0, removed: false, .. }");
    }
}
