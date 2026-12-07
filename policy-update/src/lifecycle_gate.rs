//! The seam where an admitted policy becomes a trial (spec §5 and §8).
//!
//! [`start_trial`] takes a [`StartRequest`] (the admitted policy, its
//! finished [`ShadowGate`], the epoch, the cooling tick, the point's current
//! decision index and the node's sampling key) and the node's [`Cooling`],
//! [`TrialBudget`] and [`NodeTrialLock`]. It refuses, cheapest check first,
//! in this order:
//!
//! 1. `shadow_mismatch`: the shadow gate is for another policy or point;
//! 2. `shadow_incomplete`: the shadow window is not full yet;
//! 3. `shadow_dropped`: the shadow gate said drop;
//! 4. `shadow_spent`: a trial already started from this gate;
//! 5. `not_fresh`: the current decision index is inside the shadow window;
//! 6. `shadow_stale`: the window ended
//!    [`crate::shadow::SHADOW_MAX_AGE_DECISIONS`] or more decisions ago;
//! 7. `decision_index_overflow`: the trial's window would pass `u64::MAX`;
//! 8. `node_busy`: another trial is live on this node (Q10);
//! 9. `stale_epoch` or `budget_exhausted`: the point's budget refuses;
//! 10. `stale_tick`: the tick is older than the newest cooling has seen;
//! 11. `point_cooling`: the point is cooling after a removal;
//! 12. `cooling_blocked`: the fingerprint or an L1 neighbour is cooling at
//!     the point. This is the only check that is not O(1) or O(log P): it
//!     compares at most [`crate::cooling::COOLING_MAX_BLOCKS_PER_POINT`]
//!     blocks of 43 steps, so it runs last.
//!
//! **A refusal changes nothing**: no budget slot is used, the lock is not
//! taken, the gate is not spent and the cooling clock does not move. All
//! checks are read-only; only after every one passes does the gate take
//! the lock, then the budget slot (releasing the lock again if the slot
//! cannot be taken, which the checks rule out), then mark the shadow gate
//! spent and record the tick.
//!
//! **The trial starts now.** The trial's window
//! ([`crate::shadow::TrialDeadline`]) starts at the request's `now`, not at
//! the end of the shadow window, so a policy that waited for the node lock
//! still gets the full window, and no decision made before the trial
//! existed is ever a sample.
//!
//! On success it returns a [`TrialPlan`]. A plan can be built only here
//! (its fields are private) and is not `Clone`, so holding one shows the
//! gate was passed. The plan fixes the ladder threshold for its slot, the
//! fresh-sample range and deadline, and the sampling commitment to publish.
//! When the trial ends, [`end_trial`] consumes the plan, releases the lock
//! and returns the [`Reveal`] for the replay log; the reveal is not
//! available before that. Dropping a plan without ending it leaves the node
//! locked (fail closed).
//!
//! **State lives in memory.** The trial id is a pure function of public
//! values ([`derive_trial_id`]). A node that restarts and loses its budget,
//! cooling and lock state could start a trial with the same point, epoch,
//! ordinal, policy and first decision again, and so re-derive a trial key it
//! has already revealed. The trial state machine (a later part) must
//! persist this state or bind a restart counter into the id.

use crate::band_guard::AdmittedPolicy;
use crate::budget::{BudgetError, LockError, NodeTrialLock, TrialBudget, TrialSlot};
use crate::cooling::{Cooling, CoolingError, CoolingSpan};
use crate::hash::{domain_hasher, Hash32};
use crate::sampler::{NodeKey, Reveal, SampleRate, Sampler};
use crate::shadow::{DeadlineStatus, Freshness, ShadowGate, ShadowVerdict, TrialDeadline};

const TRIAL_ID_DOMAIN: &[u8] = b"cortex-trial-id-v1";

/// Everything a trial start needs from the caller.
#[derive(Debug)]
pub struct StartRequest<'a> {
    /// The policy, as admission returned it.
    pub policy: &'a AdmittedPolicy,
    /// Its shadow gate (window full). Marked spent if the trial starts.
    pub shadow: &'a mut ShadowGate,
    /// Current epoch (budgets).
    pub epoch: u64,
    /// Current cooling tick.
    pub tick: u64,
    /// The point's current decision index: the trial's first decision.
    pub now: u64,
    /// The node's sampling secret.
    pub node_key: &'a NodeKey,
}

/// Why a trial did not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartRefusal {
    /// The shadow gate belongs to another policy or point.
    ShadowMismatch,
    /// The shadow window is not full.
    ShadowIncomplete,
    /// The shadow gate dropped the proposal.
    ShadowDropped,
    /// A trial already started from this shadow gate.
    ShadowSpent,
    /// The current decision index is inside the shadow window.
    NotFresh {
        /// The request's decision index.
        now: u64,
        /// The first decision a trial may start at.
        fresh_from: u64,
    },
    /// The shadow window ended too long ago.
    ShadowStale {
        /// The request's decision index.
        now: u64,
        /// The first decision after the shadow window.
        fresh_from: u64,
    },
    /// The trial's window would end past `u64::MAX`.
    DecisionIndexOverflow,
    /// Another trial is live on this node.
    NodeBusy {
        /// Point of the live trial.
        point: u16,
        /// Id of the live trial.
        trial_id: Hash32,
    },
    /// The point's budget refused.
    Budget(BudgetError),
    /// The tick is older than the newest cooling has seen.
    StaleTick {
        /// Tick asked for.
        tick: u64,
        /// Newest tick seen.
        newest: u64,
    },
    /// The whole point is cooling after a removal.
    PointCooling {
        /// The point block.
        span: CoolingSpan,
    },
    /// The fingerprint or a near table is cooling at the point.
    CoolingBlocked {
        /// The table block.
        span: CoolingSpan,
    },
}

impl StartRefusal {
    /// A stable machine-readable reason code.
    #[must_use]
    pub const fn reason_code(&self) -> &'static str {
        match self {
            StartRefusal::ShadowMismatch => "shadow_mismatch",
            StartRefusal::ShadowIncomplete => "shadow_incomplete",
            StartRefusal::ShadowDropped => "shadow_dropped",
            StartRefusal::ShadowSpent => "shadow_spent",
            StartRefusal::NotFresh { .. } => "not_fresh",
            StartRefusal::ShadowStale { .. } => "shadow_stale",
            StartRefusal::DecisionIndexOverflow => "decision_index_overflow",
            StartRefusal::NodeBusy { .. } => "node_busy",
            StartRefusal::Budget(e) => e.reason_code(),
            StartRefusal::StaleTick { .. } => "stale_tick",
            StartRefusal::PointCooling { .. } => "point_cooling",
            StartRefusal::CoolingBlocked { .. } => "cooling_blocked",
        }
    }
}

impl std::fmt::Display for StartRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.reason_code())
    }
}

impl std::error::Error for StartRefusal {}

impl From<CoolingError> for StartRefusal {
    fn from(e: CoolingError) -> Self {
        match e {
            CoolingError::StaleTick { tick, newest } => StartRefusal::StaleTick { tick, newest },
        }
    }
}

/// A started trial. Built only by [`start_trial`]; ended only by
/// [`end_trial`].
#[must_use = "dropping a plan without `end_trial` leaves the node locked"]
#[derive(PartialEq, Eq)]
pub struct TrialPlan {
    point: u16,
    policy_id: Hash32,
    fingerprint: Hash32,
    epoch: u64,
    slot: TrialSlot,
    deadline: TrialDeadline,
    sampler: Sampler,
    commitment: Hash32,
}

impl std::fmt::Debug for TrialPlan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrialPlan")
            .field("point", &self.point)
            .field("policy_id", &self.policy_id.to_string())
            .field("fingerprint", &self.fingerprint.to_string())
            .field("epoch", &self.epoch)
            .field("slot", &self.slot)
            .field("deadline", &self.deadline)
            .field("sampler", &self.sampler)
            .field("commitment", &self.commitment.to_string())
            .finish()
    }
}

impl TrialPlan {
    /// Decision point.
    #[must_use]
    pub const fn point(&self) -> u16 {
        self.point
    }

    /// Id of the policy on trial.
    #[must_use]
    pub const fn policy_id(&self) -> Hash32 {
        self.policy_id
    }

    /// Fingerprint of the policy on trial.
    #[must_use]
    pub const fn fingerprint(&self) -> Hash32 {
        self.fingerprint
    }

    /// Epoch the budget slot was charged to.
    #[must_use]
    pub const fn epoch(&self) -> u64 {
        self.epoch
    }

    /// The budget slot (ordinal and ladder threshold).
    #[must_use]
    pub const fn slot(&self) -> TrialSlot {
        self.slot
    }

    /// The fresh-sample range and deadline.
    #[must_use]
    pub const fn deadline(&self) -> TrialDeadline {
        self.deadline
    }

    /// The trial id (holds the node lock).
    #[must_use]
    pub const fn trial_id(&self) -> Hash32 {
        self.sampler.trial_id()
    }

    /// The sampling rate.
    #[must_use]
    pub const fn rate(&self) -> SampleRate {
        self.sampler.rate()
    }

    /// The sampling commitment to publish at trial start.
    #[must_use]
    pub const fn commitment(&self) -> Hash32 {
        self.commitment
    }

    /// Whether decision `index` at the point is a trial sample: contested,
    /// at or after the trial's start, before the deadline, and chosen by
    /// the keyed sampler.
    #[must_use]
    pub fn is_sample(&self, index: u64, contested: bool) -> bool {
        contested && self.deadline.in_trial(index) && self.sampler.decide(index)
    }

    /// Status of decision `index` against the deadline.
    #[must_use]
    pub const fn deadline_status(&self, index: u64) -> DeadlineStatus {
        self.deadline.status(index)
    }
}

/// The trial id: `hash_domain("cortex-trial-id-v1", point ‖ epoch ‖
/// ordinal ‖ policy_id ‖ first)`, integers big-endian. Public so an auditor
/// can recompute the id in a [`Reveal`] from the plan's public fields.
#[must_use]
pub fn derive_trial_id(
    point: u16,
    epoch: u64,
    ordinal: u8,
    policy_id: &Hash32,
    first: u64,
) -> Hash32 {
    let mut h = domain_hasher(TRIAL_ID_DOMAIN);
    h.update(&point.to_be_bytes());
    h.update(&epoch.to_be_bytes());
    h.update(&[ordinal]);
    h.update(&policy_id.0);
    h.update(&first.to_be_bytes());
    h.finish()
}

/// Checks 1 to 7: the shadow gate and the decision index. O(1).
fn check_shadow(req: &StartRequest<'_>) -> Result<TrialDeadline, StartRefusal> {
    let g = &*req.shadow;
    if g.policy_id() != req.policy.id() || g.point() != req.policy.point() {
        return Err(StartRefusal::ShadowMismatch);
    }
    match g.verdict() {
        None => return Err(StartRefusal::ShadowIncomplete),
        Some(ShadowVerdict::Drop) => return Err(StartRefusal::ShadowDropped),
        Some(ShadowVerdict::Proceed) => {}
    }
    if g.is_spent() {
        return Err(StartRefusal::ShadowSpent);
    }
    let (now, fresh_from) = (req.now, g.fresh_from());
    match g.check_fresh(now) {
        Err(Freshness::NotFresh) => return Err(StartRefusal::NotFresh { now, fresh_from }),
        Err(Freshness::Stale) => return Err(StartRefusal::ShadowStale { now, fresh_from }),
        Ok(()) => {}
    }
    TrialDeadline::new(now).ok_or(StartRefusal::DecisionIndexOverflow)
}

/// Checks 10 to 12: the cooling clock, point cooling, then the bounded
/// table-block scan.
fn check_cooling(req: &StartRequest<'_>, cooling: &Cooling) -> Result<(), StartRefusal> {
    let p = req.policy;
    if let Some(span) = cooling.point_blocked(p.point(), req.tick)? {
        return Err(StartRefusal::PointCooling { span });
    }
    let fp = p.fingerprint();
    if let Some(span) = cooling.table_blocked(p.point(), req.tick, &fp, p.table())? {
        return Err(StartRefusal::CoolingBlocked { span });
    }
    Ok(())
}

/// Start a trial, or refuse without changing any state.
///
/// # Errors
/// A [`StartRefusal`]; see the module docs for the order.
pub fn start_trial(
    req: StartRequest<'_>,
    cooling: &mut Cooling,
    budget: &mut TrialBudget,
    lock: &mut NodeTrialLock,
) -> Result<TrialPlan, StartRefusal> {
    let deadline = check_shadow(&req)?;
    if let Some((point, trial_id)) = lock.holder() {
        return Err(StartRefusal::NodeBusy { point, trial_id });
    }
    let policy = req.policy;
    let point = policy.point();
    let peeked = budget
        .peek(point, req.epoch)
        .map_err(StartRefusal::Budget)?;
    check_cooling(&req, cooling)?;

    let id = derive_trial_id(point, req.epoch, peeked.ordinal(), &policy.id(), req.now);
    if let Err(LockError::Held { point, trial_id }) = lock.acquire(point, id) {
        // Ruled out by the `holder` check above.
        return Err(StartRefusal::NodeBusy { point, trial_id });
    }
    let slot = match budget.try_start(point, req.epoch) {
        Ok(slot) => slot,
        Err(e) => {
            // Ruled out by `peek` above; undo the lock rather than leak it.
            let _ = lock.release(id);
            return Err(StartRefusal::Budget(e));
        }
    };
    req.shadow.spend();
    cooling.advance_tick(req.tick);
    let sampler = Sampler::new(req.node_key, id, req.shadow.rate());
    Ok(TrialPlan {
        point,
        policy_id: policy.id(),
        fingerprint: policy.fingerprint(),
        epoch: req.epoch,
        slot,
        deadline,
        commitment: sampler.commitment(),
        sampler,
    })
}

/// End a trial: release the node lock and return the reveal for the replay
/// log.
///
/// # Errors
/// If `lock` is not held by this plan's trial (another lock was passed),
/// nothing changes and the plan is handed back.
pub fn end_trial(plan: TrialPlan, lock: &mut NodeTrialLock) -> Result<Reveal, Box<TrialPlan>> {
    if lock.holder() != Some((plan.point, plan.trial_id()))
        || lock.release(plan.trial_id()).is_err()
    {
        return Err(Box::new(plan));
    }
    Ok(plan.sampler.into_reveal())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admission::tests::admit_table;
    use crate::budget::{ADOPT_Z_LADDER, T_MAX_TRIALS_PER_EPOCH};
    use crate::sampler::{audit, check_reveal, commit};
    use crate::shadow::tests::{admit_at, rule_policy, run_window};
    use crate::shadow::{SHADOW_MAX_AGE_DECISIONS, SHADOW_WINDOW, TRIAL_DEADLINE_DECISIONS};
    use crate::steps44::Steps44;
    use policy_poc::rng::SplitMix64;
    use policy_poc::{Feature, QUANT};
    use std::collections::BTreeMap;

    /// Shadow windows in these tests start here, so trials start here plus
    /// [`SHADOW_WINDOW`].
    const SHADOW_FROM: u64 = 1_000;
    const FRESH: u64 = SHADOW_FROM + SHADOW_WINDOW;

    struct Node {
        cooling: Cooling,
        budget: TrialBudget,
        lock: NodeTrialLock,
        key: NodeKey,
    }

    impl Node {
        fn new() -> Self {
            Self {
                cooling: Cooling::new(),
                budget: TrialBudget::new(),
                lock: NodeTrialLock::new(),
                key: NodeKey::from_bytes([7; 32]),
            }
        }

        fn start_at(
            &mut self,
            policy: &AdmittedPolicy,
            shadow: &mut ShadowGate,
            epoch: u64,
            tick: u64,
            now: u64,
        ) -> Result<TrialPlan, StartRefusal> {
            let req = StartRequest {
                policy,
                shadow,
                epoch,
                tick,
                now,
                node_key: &self.key,
            };
            start_trial(req, &mut self.cooling, &mut self.budget, &mut self.lock)
        }

        /// Start with a fresh passed gate, at its first fresh decision.
        fn start(
            &mut self,
            policy: &AdmittedPolicy,
            epoch: u64,
            tick: u64,
        ) -> Result<TrialPlan, StartRefusal> {
            let mut g = passed(policy);
            self.start_at(policy, &mut g, epoch, tick, FRESH)
        }

        fn end(&mut self, plan: TrialPlan) -> Reveal {
            end_trial(plan, &mut self.lock).unwrap()
        }

        fn unchanged(&self, point: u16, epoch: u64) {
            assert_eq!(self.budget.used(point, epoch), 0);
            assert!(!self.lock.is_held());
        }
    }

    fn passed(policy: &AdmittedPolicy) -> ShadowGate {
        ShadowGate::finished(policy, SHADOW_FROM, SampleRate::LIVE, 100)
    }

    fn other_table() -> policy_poc::PointsTable {
        let mut t = Steps44::fixed_rule().table;
        // RTT steps are penalties: a larger one keeps the checker's direction.
        t.steps.of_mut(Feature::Rtt)[0] -= 50 * QUANT;
        t
    }

    fn other_policy() -> AdmittedPolicy {
        admit_table(&other_table(), 0)
    }

    #[test]
    fn happy_path_and_end() {
        let p = rule_policy();
        let mut g = ShadowGate::new(&p, SHADOW_FROM, SampleRate::LIVE).unwrap();
        assert_eq!(run_window(&mut g, 100), ShadowVerdict::Proceed);
        let mut n = Node::new();
        let plan = n.start_at(&p, &mut g, 3, 0, FRESH).unwrap();
        assert!(g.is_spent());
        assert_eq!(plan.point(), p.point());
        assert_eq!(plan.policy_id(), p.id());
        assert_eq!(plan.fingerprint(), p.fingerprint());
        assert_eq!(plan.epoch(), 3);
        assert_eq!(plan.slot().ordinal(), 0);
        assert_eq!(plan.slot().adopt_z_hundredths(), ADOPT_Z_LADDER[0]);
        assert_eq!(plan.rate(), SampleRate::LIVE);
        assert_eq!(plan.deadline().first(), FRESH);
        assert_eq!(
            plan.trial_id(),
            derive_trial_id(p.point(), 3, 0, &p.id(), FRESH)
        );
        assert_eq!(n.lock.holder(), Some((p.point(), plan.trial_id())));
        assert_eq!(n.budget.used(p.point(), 3), 1);
        assert_eq!(n.cooling.newest_tick(), Some(0));
        assert_eq!(
            plan.commitment(),
            commit(&n.key, &plan.trial_id(), SampleRate::LIVE)
        );
        let dbg = format!("{plan:?}");
        assert!(!dbg.contains("trial_key"), "{dbg}");
        assert!(dbg.contains(&p.fingerprint().to_string()), "{dbg}");
        // A log of contested decisions only (every third decision).
        let log: Vec<(u64, bool)> = (FRESH..FRESH + 900)
            .step_by(3)
            .map(|i| (i, plan.is_sample(i, true)))
            .collect();
        let (commitment, deadline) = (plan.commitment(), plan.deadline());
        let reveal = n.end(plan);
        assert!(!n.lock.is_held());
        assert!(check_reveal(&commitment, &reveal));
        assert!(audit(&commitment, &reveal, &deadline, &log));
    }

    #[test]
    fn end_with_the_wrong_lock_hands_the_plan_back() {
        let p = rule_policy();
        let mut n = Node::new();
        let plan = n.start(&p, 0, 0).unwrap();
        let id = plan.trial_id();
        let mut other = NodeTrialLock::new();
        let plan = *end_trial(plan, &mut other).unwrap_err();
        assert_eq!(n.lock.holder(), Some((p.point(), id)));
        n.end(plan);
        assert!(!n.lock.is_held());
    }

    #[test]
    fn samples_only_fresh_contested_and_before_deadline() {
        let p = rule_policy();
        let plan = Node::new().start(&p, 0, 0).unwrap();
        assert!((0..FRESH).all(|i| !plan.is_sample(i, true)));
        let fresh = FRESH..FRESH + 2_000;
        assert!(fresh.clone().any(|i| plan.is_sample(i, true)));
        assert!(fresh.clone().all(|i| !plan.is_sample(i, false)));
        let end = FRESH + TRIAL_DEADLINE_DECISIONS;
        assert!((end..end + 2_000).all(|i| !plan.is_sample(i, true)));
        assert_eq!(plan.deadline_status(end), DeadlineStatus::NotAdopted);
    }

    /// A policy that waits (for the node lock) starts its trial at the
    /// current decision, with the full window, and no decision made while
    /// it waited is a sample.
    #[test]
    fn delayed_start_gets_the_full_window_from_now() {
        let p = rule_policy();
        let mut n = Node::new();
        let now = FRESH + SHADOW_MAX_AGE_DECISIONS - 1;
        let plan = n.start_at(&p, &mut passed(&p), 0, 0, now).unwrap();
        assert_eq!(plan.deadline().first(), now);
        assert!((FRESH..now).all(|i| !plan.is_sample(i, true)));
        assert_eq!(plan.deadline_status(now - 1), DeadlineStatus::NotStarted);
        let last = now + TRIAL_DEADLINE_DECISIONS - 1;
        assert_eq!(plan.deadline_status(last), DeadlineStatus::Running);
        assert_eq!(plan.deadline_status(last + 1), DeadlineStatus::NotAdopted);
    }

    /// A start delayed past where a trial anchored at the shadow window's
    /// end would already have hit its deadline is refused as stale, and
    /// spends nothing.
    #[test]
    fn start_delayed_past_the_deadline_is_refused() {
        let p = rule_policy();
        let mut n = Node::new();
        let mut g = passed(&p);
        let now = FRESH + TRIAL_DEADLINE_DECISIONS;
        let r = n.start_at(&p, &mut g, 0, 0, now).unwrap_err();
        assert_eq!(
            r,
            StartRefusal::ShadowStale {
                now,
                fresh_from: FRESH
            }
        );
        assert_eq!(r.reason_code(), "shadow_stale");
        assert!(!g.is_spent());
        assert_eq!(n.cooling.newest_tick(), None);
        n.unchanged(p.point(), 0);
    }

    #[test]
    fn refusal_not_fresh_and_index_overflow() {
        let p = rule_policy();
        let mut n = Node::new();
        let mut g = passed(&p);
        let r = n.start_at(&p, &mut g, 0, 0, FRESH - 1).unwrap_err();
        assert_eq!(r.reason_code(), "not_fresh");
        let first = u64::MAX - SHADOW_WINDOW - 10;
        let mut g = ShadowGate::finished(&p, first, SampleRate::LIVE, 100);
        let r = n.start_at(&p, &mut g, 0, 0, u64::MAX - 10).unwrap_err();
        assert_eq!(r, StartRefusal::DecisionIndexOverflow);
        assert_eq!(r.reason_code(), "decision_index_overflow");
        assert!(!g.is_spent());
        n.unchanged(p.point(), 0);
    }

    #[test]
    fn a_gate_starts_at_most_one_trial() {
        let p = rule_policy();
        let mut n = Node::new();
        let mut g = passed(&p);
        let plan = n.start_at(&p, &mut g, 0, 0, FRESH).unwrap();
        n.end(plan);
        let r = n.start_at(&p, &mut g, 0, 0, FRESH + 1).unwrap_err();
        assert_eq!(r, StartRefusal::ShadowSpent);
        assert_eq!(r.reason_code(), "shadow_spent");
        assert_eq!(n.budget.used(p.point(), 0), 1);
        assert!(!n.lock.is_held());
    }

    #[test]
    fn refusal_point_cooling_then_table_block() {
        let p = rule_policy();
        let q = other_policy();
        let mut n = Node::new();
        n.cooling
            .on_removal(p.point(), 0, p.fingerprint(), p.table());
        let r = n
            .cooling
            .on_removal(p.point(), 10, p.fingerprint(), p.table());
        let (point_until, table_until) = (r.point.until().unwrap(), r.table.until().unwrap());
        assert_eq!((point_until, table_until), (17, 24));
        for tick in 10..point_until {
            // Every policy at the point, however far, is refused.
            for pol in [&p, &q] {
                let r = n.start(pol, 0, tick).unwrap_err();
                assert_eq!(
                    r,
                    StartRefusal::PointCooling {
                        span: r_point(&n, pol)
                    }
                );
                assert_eq!(r.reason_code(), "point_cooling");
            }
        }
        for tick in point_until..table_until {
            let r = n.start(&p, 0, tick).unwrap_err();
            assert_eq!(r.reason_code(), "cooling_blocked");
        }
        n.unchanged(p.point(), 0);
        // A far policy is free once point cooling ends.
        let plan = n.start(&q, 0, point_until).unwrap();
        n.end(plan);
        assert!(n.start(&p, 0, table_until).is_ok());
    }

    fn r_point(n: &Node, p: &AdmittedPolicy) -> CoolingSpan {
        let tick = n.cooling.newest_tick().unwrap();
        n.cooling.point_blocked(p.point(), tick).unwrap().unwrap()
    }

    #[test]
    fn refusal_cooling_blocks_near_table_with_new_fingerprint() {
        let p = rule_policy();
        let mut t = Steps44::fixed_rule().table;
        t.steps.of_mut(Feature::Loss)[0] += QUANT;
        let near = admit_table(&t, 0);
        assert_ne!(near.fingerprint(), p.fingerprint());
        let mut n = Node::new();
        n.cooling
            .on_removal(p.point(), 0, p.fingerprint(), p.table());
        n.cooling
            .on_removal(p.point(), 0, p.fingerprint(), p.table());
        // Past point cooling (7), inside the table block (14).
        let r = n.start(&near, 0, 10).unwrap_err();
        assert_eq!(r.reason_code(), "cooling_blocked");
        n.unchanged(p.point(), 0);
    }

    #[test]
    fn refusal_stale_tick() {
        let p = rule_policy();
        let mut n = Node::new();
        let plan = n.start(&p, 0, 10).unwrap();
        n.end(plan);
        let r = n.start(&p, 0, 9).unwrap_err();
        assert_eq!(
            r,
            StartRefusal::StaleTick {
                tick: 9,
                newest: 10
            }
        );
        assert_eq!(r.reason_code(), "stale_tick");
        assert_eq!(n.budget.used(p.point(), 0), 1);
    }

    #[test]
    fn refusal_shadow_mismatch_incomplete_dropped() {
        let p = rule_policy();
        let q = other_policy();
        let mut n = Node::new();
        let r = n.start_at(&p, &mut passed(&q), 0, 0, FRESH).unwrap_err();
        assert_eq!(r, StartRefusal::ShadowMismatch);
        assert_eq!(r.reason_code(), "shadow_mismatch");

        // Same table (same id) admitted for another point: the point check.
        let p2 = admit_at(p.table(), 2);
        assert_eq!(p2.id(), p.id());
        assert_ne!(p2.point(), p.point());
        let r = n.start_at(&p, &mut passed(&p2), 0, 0, FRESH).unwrap_err();
        assert_eq!(r, StartRefusal::ShadowMismatch);

        let mut g = ShadowGate::new(&p, SHADOW_FROM, SampleRate::LIVE).unwrap();
        for _ in 0..SHADOW_WINDOW - 1 {
            g.observe(true);
        }
        let r = n.start_at(&p, &mut g, 0, 0, FRESH).unwrap_err();
        assert_eq!(r.reason_code(), "shadow_incomplete");

        let mut g = ShadowGate::new(&p, SHADOW_FROM, SampleRate::LIVE).unwrap();
        assert_eq!(run_window(&mut g, 10), ShadowVerdict::Drop);
        let r = n.start_at(&p, &mut g, 0, 0, FRESH).unwrap_err();
        assert_eq!(r, StartRefusal::ShadowDropped);
        assert_eq!(r.reason_code(), "shadow_dropped");
        n.unchanged(p.point(), 0);
        n.unchanged(p2.point(), 0);
    }

    #[test]
    fn refusal_node_busy_across_points_does_not_spend_budget() {
        let p = rule_policy();
        let q = admit_at(&other_table(), 2);
        let mut n = Node::new();
        let plan = n.start(&p, 0, 0).unwrap();
        let r = n.start(&q, 0, 0).unwrap_err();
        assert_eq!(
            r,
            StartRefusal::NodeBusy {
                point: p.point(),
                trial_id: plan.trial_id()
            }
        );
        assert_eq!(r.reason_code(), "node_busy");
        assert_eq!(n.budget.used(q.point(), 0), 0);
        assert_eq!(n.budget.used(p.point(), 0), 1);
        let first = plan.trial_id();
        n.end(plan);
        let plan2 = n.start(&q, 0, 0).unwrap();
        assert_eq!(plan2.slot().ordinal(), 0);
        assert_ne!(plan2.trial_id(), first);
    }

    #[test]
    fn refusal_budget_exhausted_and_stale_epoch_leave_lock_free() {
        let p = rule_policy();
        let mut n = Node::new();
        for k in 0..T_MAX_TRIALS_PER_EPOCH {
            let plan = n.start(&p, 5, 0).unwrap();
            assert_eq!(plan.slot().ordinal(), k);
            n.end(plan);
        }
        let r = n.start(&p, 5, 0).unwrap_err();
        assert_eq!(r.reason_code(), "budget_exhausted");
        assert!(!n.lock.is_held());
        let r = n.start(&p, 4, 0).unwrap_err();
        assert_eq!(r.reason_code(), "stale_epoch");
        assert!(!n.lock.is_held());
        assert_eq!(n.budget.used(p.point(), 5), 4);
        assert!(n.start(&p, 6, 0).is_ok());
    }

    /// When several checks fail, the earliest in the documented order is
    /// reported.
    #[test]
    fn refusal_precedence() {
        let p = rule_policy();
        let q = admit_at(&other_table(), 2);
        let mut n = Node::new();
        // Spend p's point budget, then hold the lock with q, then cool p.
        for _ in 0..T_MAX_TRIALS_PER_EPOCH {
            let plan = n.start(&p, 0, 0).unwrap();
            n.end(plan);
        }
        let mut spent = passed(&p);
        let plan = n.start_at(&q, &mut passed(&q), 0, 0, FRESH).unwrap();
        n.cooling
            .on_removal(p.point(), 0, p.fingerprint(), p.table());
        n.cooling
            .on_removal(p.point(), 0, p.fingerprint(), p.table());
        spent.spend();
        let code = |n: &mut Node, g: &mut ShadowGate, tick: u64, now: u64| {
            n.start_at(&p, g, 0, tick, now).unwrap_err().reason_code()
        };
        assert_eq!(code(&mut n, &mut passed(&q), 0, 0), "shadow_mismatch");
        assert_eq!(code(&mut n, &mut spent, 0, 0), "shadow_spent");
        assert_eq!(code(&mut n, &mut passed(&p), 0, 0), "not_fresh");
        assert_eq!(code(&mut n, &mut passed(&p), 0, FRESH), "node_busy");
        n.end(plan);
        assert_eq!(code(&mut n, &mut passed(&p), 0, FRESH), "budget_exhausted");
        let mut fresh_budget = Node::new();
        fresh_budget.cooling = n.cooling.clone();
        let mut code2 = |tick: u64| code(&mut fresh_budget, &mut passed(&p), tick, FRESH);
        assert_eq!(code2(1), "point_cooling");
        assert_eq!(code2(8), "cooling_blocked");
        assert_eq!(code2(0), "point_cooling");
        n.unchanged(q.point(), 1);
    }

    /// Property (tested): over random sequences of epochs, ticks, decision
    /// indices, removals and trial ends at two points, the gate never
    /// grants more than four starts per point per epoch, never two live
    /// trials, never a start for a cooling point or table, grants ladder
    /// thresholds in order, and a refusal changes no budget, lock or
    /// cooling clock. Coverage is asserted: some point reached four starts
    /// in an epoch, and `budget_exhausted`, `node_busy` and both cooling
    /// refusals were each seen.
    #[test]
    fn property_gate_invariants() {
        let policies = [
            rule_policy(),
            other_policy(),
            admit_at(&Steps44::fixed_rule().table, 2),
            admit_at(&other_table(), 2),
        ];
        let mut rng = SplitMix64::new(0x6A7E);
        let mut reasons: BTreeMap<&'static str, u32> = BTreeMap::new();
        let mut full_epochs = 0u32;
        for _ in 0..40 {
            let mut n = Node::new();
            let mut granted: BTreeMap<(u64, u16), Vec<u16>> = BTreeMap::new();
            let mut live: Option<TrialPlan> = None;
            let (mut epoch, mut tick) = (0u64, 0u64);
            let mut now: BTreeMap<u16, u64> = [(1, FRESH), (2, FRESH)].into();
            for _ in 0..400 {
                match rng.below(40) {
                    0..=1 => epoch += 1,
                    2..=9 => tick += rng.below(5),
                    10..=21 => {
                        if let Some(plan) = live.take() {
                            n.end(plan);
                        }
                    }
                    22 => {
                        let p = &policies[rng.below(4) as usize];
                        n.cooling
                            .on_removal(p.point(), tick, p.fingerprint(), p.table());
                        tick = tick.max(n.cooling.newest_tick().unwrap());
                    }
                    _ => {}
                }
                let p = &policies[rng.below(4) as usize];
                let at = now.get_mut(&p.point()).unwrap();
                *at += rng.below(500);
                let mut g = ShadowGate::finished(p, *at - SHADOW_WINDOW, SampleRate::LIVE, 100);
                let blocked = n
                    .cooling
                    .is_blocked(p.point(), tick, &p.fingerprint(), p.table());
                let was_live = live.as_ref().map(TrialPlan::trial_id);
                let used = n.budget.used(p.point(), epoch);
                let newest = n.cooling.newest_tick();
                match n.start_at(p, &mut g, epoch, tick, *at) {
                    Ok(plan) => {
                        assert!(!blocked && was_live.is_none());
                        assert_eq!(n.budget.used(p.point(), epoch), used + 1);
                        let zs = granted.entry((epoch, p.point())).or_default();
                        zs.push(plan.slot().adopt_z_hundredths());
                        live = Some(plan);
                    }
                    Err(r) => {
                        *reasons.entry(r.reason_code()).or_default() += 1;
                        assert_eq!(n.lock.holder().map(|h| h.1), was_live);
                        assert_eq!(n.budget.used(p.point(), epoch), used);
                        assert_eq!(n.cooling.newest_tick(), newest);
                        assert!(!g.is_spent());
                    }
                }
            }
            for zs in granted.values() {
                assert!(zs.len() <= usize::from(T_MAX_TRIALS_PER_EPOCH));
                assert_eq!(zs[..], ADOPT_Z_LADDER[..zs.len()]);
                if zs.len() == usize::from(T_MAX_TRIALS_PER_EPOCH) {
                    full_epochs += 1;
                }
            }
        }
        assert!(full_epochs > 0, "{reasons:?}");
        for code in [
            "budget_exhausted",
            "node_busy",
            "point_cooling",
            "cooling_blocked",
        ] {
            assert!(
                reasons.get(code).copied().unwrap_or(0) > 0,
                "{code}: {reasons:?}"
            );
        }
    }
}
