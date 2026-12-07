//! The seam where an admitted policy becomes a trial (spec §5 and §8).
//!
//! [`start_trial`] takes a [`StartRequest`] (the admitted policy, its
//! finished [`ShadowGate`], the epoch, the cooling tick and the node's
//! sampling key) and the node's [`Cooling`], [`TrialBudget`] and
//! [`NodeTrialLock`]. It refuses, in this order:
//!
//! 1. `cooling_blocked`: the fingerprint or an L1 neighbour is cooling at
//!    the point;
//! 2. `shadow_mismatch`: the shadow gate is for another policy or point;
//! 3. `shadow_incomplete`: the shadow window is not full yet;
//! 4. `shadow_dropped`: the shadow gate said drop;
//! 5. `node_busy`: another trial is live on this node (Q10);
//! 6. `stale_epoch` or `budget_exhausted`: the point's budget refuses.
//!
//! **A refusal changes nothing**: no budget slot is used and the lock is
//! not taken. All checks are read-only; only after every one passes does
//! the gate take the lock and then the budget slot (releasing the lock
//! again if the slot cannot be taken, which the checks rule out).
//!
//! On success it returns a [`TrialPlan`]. A plan can be built only here
//! (its fields are private), so holding one shows the gate was passed. The
//! plan fixes the ladder threshold for its slot, the fresh-sample range and
//! deadline, and the sampling commitment to publish. When the trial ends,
//! the caller releases the lock with [`TrialPlan::trial_id`] and publishes
//! [`TrialPlan::reveal`].

use crate::band_guard::AdmittedPolicy;
use crate::budget::{BudgetError, LockError, NodeTrialLock, TrialBudget, TrialSlot};
use crate::cooling::Cooling;
use crate::hash::{domain_hasher, Hash32};
use crate::sampler::{NodeKey, Reveal, SampleRate, Sampler};
use crate::shadow::{DeadlineStatus, ShadowGate, ShadowVerdict, TrialDeadline};

const TRIAL_ID_DOMAIN: &[u8] = b"cortex-trial-id-v1";

/// Everything a trial start needs from the caller.
#[derive(Debug)]
pub struct StartRequest<'a> {
    /// The policy, as admission returned it.
    pub policy: &'a AdmittedPolicy,
    /// Its shadow gate (window full).
    pub shadow: &'a ShadowGate,
    /// Current epoch (budgets).
    pub epoch: u64,
    /// Current cooling tick.
    pub tick: u64,
    /// The node's sampling secret.
    pub node_key: &'a NodeKey,
}

/// Why a trial did not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartRefusal {
    /// The fingerprint or a near table is cooling at the point.
    CoolingBlocked {
        /// Tick at which the block ends.
        until: u64,
    },
    /// The shadow gate belongs to another policy or point.
    ShadowMismatch,
    /// The shadow window is not full.
    ShadowIncomplete,
    /// The shadow gate dropped the proposal.
    ShadowDropped,
    /// Another trial is live on this node.
    NodeBusy(LockError),
    /// The point's budget refused.
    Budget(BudgetError),
}

impl StartRefusal {
    /// A stable machine-readable reason code.
    #[must_use]
    pub const fn reason_code(&self) -> &'static str {
        match self {
            StartRefusal::CoolingBlocked { .. } => "cooling_blocked",
            StartRefusal::ShadowMismatch => "shadow_mismatch",
            StartRefusal::ShadowIncomplete => "shadow_incomplete",
            StartRefusal::ShadowDropped => "shadow_dropped",
            StartRefusal::NodeBusy(e) => e.reason_code(),
            StartRefusal::Budget(e) => e.reason_code(),
        }
    }
}

impl std::fmt::Display for StartRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.reason_code())
    }
}

impl std::error::Error for StartRefusal {}

/// A started trial. Built only by [`start_trial`].
#[derive(Clone, PartialEq, Eq)]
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
    /// after the shadow window, before the deadline, and chosen by the
    /// keyed sampler.
    #[must_use]
    pub fn is_sample(&self, index: u64, contested: bool) -> bool {
        contested && self.deadline.in_trial(index) && self.sampler.decide(index)
    }

    /// Status of decision `index` against the deadline.
    #[must_use]
    pub const fn deadline_status(&self, index: u64) -> DeadlineStatus {
        self.deadline.status(index)
    }

    /// The reveal for the replay log. Publish only after the trial ends.
    #[must_use]
    pub fn reveal(&self) -> Reveal {
        self.sampler.reveal()
    }
}

fn trial_id(point: u16, epoch: u64, ordinal: u8, policy_id: &Hash32, first: u64) -> Hash32 {
    let mut h = domain_hasher(TRIAL_ID_DOMAIN);
    h.update(&point.to_be_bytes());
    h.update(&epoch.to_be_bytes());
    h.update(&[ordinal]);
    h.update(&policy_id.0);
    h.update(&first.to_be_bytes());
    h.finish()
}

fn check_shadow(req: &StartRequest<'_>) -> Result<(), StartRefusal> {
    if req.shadow.policy_id() != req.policy.id() || req.shadow.point() != req.policy.point() {
        return Err(StartRefusal::ShadowMismatch);
    }
    match req.shadow.verdict() {
        None => Err(StartRefusal::ShadowIncomplete),
        Some(ShadowVerdict::Drop) => Err(StartRefusal::ShadowDropped),
        Some(ShadowVerdict::Proceed) => Ok(()),
    }
}

/// Start a trial, or refuse without changing any state.
///
/// # Errors
/// A [`StartRefusal`]; see the module docs for the order.
pub fn start_trial(
    req: &StartRequest<'_>,
    cooling: &Cooling,
    budget: &mut TrialBudget,
    lock: &mut NodeTrialLock,
) -> Result<TrialPlan, StartRefusal> {
    let policy = req.policy;
    let point = policy.point();
    let fp = policy.fingerprint();
    if let Some(until) = cooling.blocked_until(point, req.tick, &fp, policy.table()) {
        return Err(StartRefusal::CoolingBlocked { until });
    }
    check_shadow(req)?;
    if let Some((point, trial_id)) = lock.holder() {
        return Err(StartRefusal::NodeBusy(LockError::Held { point, trial_id }));
    }
    let peeked = budget
        .peek(point, req.epoch)
        .map_err(StartRefusal::Budget)?;
    let first = req.shadow.fresh_from();
    let id = trial_id(point, req.epoch, peeked.ordinal(), &policy.id(), first);
    lock.acquire(point, id).map_err(StartRefusal::NodeBusy)?;
    let slot = match budget.try_start(point, req.epoch) {
        Ok(slot) => slot,
        Err(e) => {
            // Ruled out by `peek` above; undo the lock rather than leak it.
            let _ = lock.release(id);
            return Err(StartRefusal::Budget(e));
        }
    };
    let sampler = Sampler::new(req.node_key, id, req.shadow.rate());
    Ok(TrialPlan {
        point,
        policy_id: policy.id(),
        fingerprint: fp,
        epoch: req.epoch,
        slot,
        deadline: TrialDeadline::new(first),
        commitment: sampler.commitment(),
        sampler,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admission::tests::admit_table;
    use crate::budget::{ADOPT_Z_LADDER, T_MAX_TRIALS_PER_EPOCH};
    use crate::sampler::{audit, commit, verify_reveal};
    use crate::shadow::tests::{rule_policy, run_window};
    use crate::shadow::{SHADOW_WINDOW, TRIAL_DEADLINE_DECISIONS};
    use crate::steps44::Steps44;
    use policy_poc::rng::SplitMix64;
    use policy_poc::{Feature, QUANT};
    use std::collections::BTreeMap;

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

        fn start(
            &mut self,
            policy: &AdmittedPolicy,
            shadow: &ShadowGate,
            epoch: u64,
            tick: u64,
        ) -> Result<TrialPlan, StartRefusal> {
            let req = StartRequest {
                policy,
                shadow,
                epoch,
                tick,
                node_key: &self.key,
            };
            start_trial(&req, &self.cooling, &mut self.budget, &mut self.lock)
        }

        fn unchanged(&self, point: u16, epoch: u64) {
            assert_eq!(self.budget.used(point, epoch), 0);
            assert!(!self.lock.is_held());
        }
    }

    fn passed_shadow(policy: &AdmittedPolicy) -> ShadowGate {
        let mut g = ShadowGate::new(policy, 0, SampleRate::LIVE);
        assert_eq!(run_window(&mut g, 100), ShadowVerdict::Proceed);
        g
    }

    fn other_policy() -> AdmittedPolicy {
        let mut t = Steps44::fixed_rule().table;
        // RTT steps are penalties: a larger one keeps the checker's direction.
        t.steps.of_mut(Feature::Rtt)[0] -= 50 * QUANT;
        admit_table(&t, 0)
    }

    #[test]
    fn happy_path() {
        let p = rule_policy();
        let g = passed_shadow(&p);
        let mut n = Node::new();
        let plan = n.start(&p, &g, 3, 0).unwrap();
        assert_eq!(plan.point(), p.point());
        assert_eq!(plan.policy_id(), p.id());
        assert_eq!(plan.fingerprint(), p.fingerprint());
        assert_eq!(plan.epoch(), 3);
        assert_eq!(plan.slot().ordinal(), 0);
        assert_eq!(plan.slot().adopt_z_hundredths(), ADOPT_Z_LADDER[0]);
        assert_eq!(plan.rate(), SampleRate::LIVE);
        assert_eq!(plan.deadline().first(), SHADOW_WINDOW);
        assert_eq!(n.lock.holder(), Some((p.point(), plan.trial_id())));
        assert_eq!(n.budget.used(p.point(), 3), 1);
        assert_eq!(
            plan.commitment(),
            commit(&n.key, &plan.trial_id(), SampleRate::LIVE)
        );
        assert!(verify_reveal(&plan.commitment(), &plan.reveal()));
        let log: Vec<(u64, bool)> = (SHADOW_WINDOW..SHADOW_WINDOW + 300)
            .map(|i| (i, plan.is_sample(i, true)))
            .collect();
        assert!(audit(&plan.commitment(), &plan.reveal(), &log));
        let dbg = format!("{plan:?}");
        assert!(!dbg.contains("trial_key"), "{dbg}");
    }

    #[test]
    fn samples_only_fresh_contested_and_before_deadline() {
        let p = rule_policy();
        let g = passed_shadow(&p);
        let plan = Node::new().start(&p, &g, 0, 0).unwrap();
        assert!((0..SHADOW_WINDOW).all(|i| !plan.is_sample(i, true)));
        let fresh = SHADOW_WINDOW..SHADOW_WINDOW + 2_000;
        assert!(fresh.clone().any(|i| plan.is_sample(i, true)));
        assert!(fresh.clone().all(|i| !plan.is_sample(i, false)));
        let end = SHADOW_WINDOW + TRIAL_DEADLINE_DECISIONS;
        assert!((end..end + 2_000).all(|i| !plan.is_sample(i, true)));
        assert_eq!(plan.deadline_status(end), DeadlineStatus::NotAdopted);
    }

    #[test]
    fn refusal_cooling_blocked_never_gets_a_slot() {
        let p = rule_policy();
        let g = passed_shadow(&p);
        let mut n = Node::new();
        let until = n
            .cooling
            .on_removal(p.point(), 10, p.fingerprint(), p.table());
        for tick in 10..until {
            for _ in 0..6 {
                let r = n.start(&p, &g, 0, tick).unwrap_err();
                assert_eq!(r, StartRefusal::CoolingBlocked { until });
                assert_eq!(r.reason_code(), "cooling_blocked");
            }
        }
        n.unchanged(p.point(), 0);
        assert!(n.start(&p, &g, 0, until).is_ok());
    }

    #[test]
    fn refusal_cooling_blocks_near_table_with_new_fingerprint() {
        let p = rule_policy();
        let mut t = Steps44::fixed_rule().table;
        t.steps.of_mut(Feature::Loss)[0] += QUANT;
        let near = admit_table(&t, 0);
        assert_ne!(near.fingerprint(), p.fingerprint());
        let g = passed_shadow(&near);
        let mut n = Node::new();
        n.cooling
            .on_removal(p.point(), 0, p.fingerprint(), p.table());
        let r = n.start(&near, &g, 0, 0).unwrap_err();
        assert_eq!(r.reason_code(), "cooling_blocked");
        n.unchanged(p.point(), 0);
    }

    #[test]
    fn refusal_shadow_mismatch_incomplete_dropped() {
        let p = rule_policy();
        let q = other_policy();
        let mut n = Node::new();
        let r = n.start(&p, &passed_shadow(&q), 0, 0).unwrap_err();
        assert_eq!(r, StartRefusal::ShadowMismatch);
        assert_eq!(r.reason_code(), "shadow_mismatch");

        let mut g = ShadowGate::new(&p, 0, SampleRate::LIVE);
        for _ in 0..SHADOW_WINDOW - 1 {
            g.observe(true);
        }
        let r = n.start(&p, &g, 0, 0).unwrap_err();
        assert_eq!(r.reason_code(), "shadow_incomplete");

        let mut g = ShadowGate::new(&p, 0, SampleRate::LIVE);
        assert_eq!(run_window(&mut g, 10), ShadowVerdict::Drop);
        let r = n.start(&p, &g, 0, 0).unwrap_err();
        assert_eq!(r, StartRefusal::ShadowDropped);
        assert_eq!(r.reason_code(), "shadow_dropped");
        n.unchanged(p.point(), 0);
    }

    #[test]
    fn refusal_node_busy_does_not_spend_budget() {
        let p = rule_policy();
        let q = other_policy();
        let mut n = Node::new();
        let plan = n.start(&p, &passed_shadow(&p), 0, 0).unwrap();
        let r = n.start(&q, &passed_shadow(&q), 0, 0).unwrap_err();
        assert_eq!(r.reason_code(), "node_busy");
        assert_eq!(n.budget.used(q.point(), 0), 1);
        n.lock.release(plan.trial_id()).unwrap();
        let plan2 = n.start(&q, &passed_shadow(&q), 0, 0).unwrap();
        assert_eq!(plan2.slot().ordinal(), 1);
        assert_ne!(plan2.trial_id(), plan.trial_id());
    }

    #[test]
    fn refusal_budget_exhausted_and_stale_epoch_leave_lock_free() {
        let p = rule_policy();
        let g = passed_shadow(&p);
        let mut n = Node::new();
        for k in 0..T_MAX_TRIALS_PER_EPOCH {
            let plan = n.start(&p, &g, 5, 0).unwrap();
            assert_eq!(plan.slot().ordinal(), k);
            n.lock.release(plan.trial_id()).unwrap();
        }
        let r = n.start(&p, &g, 5, 0).unwrap_err();
        assert_eq!(r.reason_code(), "budget_exhausted");
        assert!(!n.lock.is_held());
        let r = n.start(&p, &g, 4, 0).unwrap_err();
        assert_eq!(r.reason_code(), "stale_epoch");
        assert!(!n.lock.is_held());
        assert_eq!(n.budget.used(p.point(), 5), 4);
        assert!(n.start(&p, &g, 6, 0).is_ok());
    }

    /// Property (tested): over random sequences of epochs, policies, ticks,
    /// removals and lock releases, the gate never grants more than four
    /// starts per point per epoch, never two live trials, never a start
    /// for a cooling fingerprint, and grants ladder thresholds in order.
    #[test]
    fn property_gate_invariants() {
        let policies = [rule_policy(), other_policy()];
        let shadows: Vec<ShadowGate> = policies.iter().map(passed_shadow).collect();
        let mut rng = SplitMix64::new(0x6A7E);
        for _ in 0..20 {
            let mut n = Node::new();
            let mut granted: BTreeMap<(u64, u16), Vec<u16>> = BTreeMap::new();
            let mut live: Option<Hash32> = None;
            let (mut epoch, mut tick) = (0u64, 0u64);
            for _ in 0..400 {
                match rng.below(8) {
                    0 => epoch += 1,
                    1 => tick += rng.below(20),
                    2 => {
                        if let Some(id) = live.take() {
                            n.lock.release(id).unwrap();
                        }
                    }
                    3 => {
                        let p = &policies[rng.below(2) as usize];
                        n.cooling
                            .on_removal(p.point(), tick, p.fingerprint(), p.table());
                    }
                    _ => {}
                }
                let i = rng.below(2) as usize;
                let (p, g) = (&policies[i], &shadows[i]);
                let blocked = n
                    .cooling
                    .is_blocked(p.point(), tick, &p.fingerprint(), p.table());
                let was_live = live.is_some();
                match n.start(p, g, epoch, tick) {
                    Ok(plan) => {
                        assert!(!blocked && !was_live);
                        live = Some(plan.trial_id());
                        granted
                            .entry((epoch, p.point()))
                            .or_default()
                            .push(plan.slot().adopt_z_hundredths());
                    }
                    Err(_) => assert_eq!(n.lock.holder().map(|h| h.1), live),
                }
            }
            for zs in granted.values() {
                assert!(zs.len() <= usize::from(T_MAX_TRIALS_PER_EPOCH));
                assert_eq!(zs[..], ADOPT_Z_LADDER[..zs.len()]);
            }
        }
    }
}
