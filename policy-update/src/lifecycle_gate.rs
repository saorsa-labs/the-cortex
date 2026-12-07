//! The seam where an admitted policy becomes a trial (spec §5 and §8).
//!
//! [`start_trial`] takes a [`StartRequest`] (the admitted policy, its
//! finished [`ShadowGate`], the epoch, the cooling tick, the point's current
//! decision index and the node's sampling key) and the node's
//! [`NodeTrialState`], which owns its [`Cooling`], [`TrialBudget`] and
//! [`NodeTrialLock`] together. It refuses, cheapest check first, in this
//! order:
//!
//! 1. `shadow_mismatch`: the shadow gate is for another policy or point;
//! 2. `shadow_incomplete`: the shadow window is not full yet;
//! 3. `shadow_dropped`: the shadow gate said drop;
//! 4. `shadow_spent`: a trial already started from this gate;
//! 5. `not_fresh`: the current decision index is inside the shadow window;
//! 6. `shadow_stale`: the window ended
//!    [`crate::shadow::SHADOW_MAX_AGE_DECISIONS`] or more decisions ago;
//! 7. `decision_index_overflow`: the trial's window would pass `u64::MAX`;
//! 8. `node_busy`: another trial is live on this node (D10);
//! 9. `stale_epoch` or `budget_exhausted`: the point's budget refuses;
//! 10. `stale_tick`: the tick is older than the newest cooling has seen;
//! 11. `point_cooling`: the point is cooling after a removal;
//! 12. `reentry_needs_live`: the Watch removed this policy (by id or
//!     fingerprint) at this point before, or the point's removed-policy
//!     history overflowed, and the gate's rate is not
//!     [`SampleRate::LIVE`] (spec §1, V5 spec R5; see [`crate::cooling`]).
//!     Shadow again at the live rate;
//! 13. `cooling_blocked`: the fingerprint or an L1 neighbour is cooling at
//!     the point. This is the only check that is not O(1) or O(log P) plus
//!     a fixed number of hash comparisons: it compares at most
//!     [`crate::cooling::COOLING_MAX_BLOCKS_PER_POINT`] blocks of 43 steps,
//!     so it runs last.
//!
//! Pairs that cannot both hold (2 to 4, 5 and 6, the two codes of 9) have
//! no order between them.
//!
//! **A refusal changes nothing**: no budget slot is used, the lock is not
//! taken, the gate is not spent and the cooling state (including its clock)
//! does not move. All checks are read-only; only after every one passes
//! does the gate take the lock, then the budget slot (releasing the lock
//! again if the slot cannot be taken, which the checks rule out), then mark
//! the shadow gate spent and record the tick.
//!
//! **The trial starts now.** The trial's window
//! ([`crate::shadow::TrialDeadline`]) starts at the request's `now`, not at
//! the end of the shadow window, so a policy that waited for the node lock
//! still gets the full window, and no decision made before the trial
//! existed is ever a sample. `now` must be the point's real current
//! decision index; the gate cannot check that. Trial ids stay unique
//! within one state even if `now` goes backwards, because each start at a
//! point and epoch takes a new budget ordinal.
//!
//! On success it returns a [`TrialPlan`]. A plan can be built only here
//! (its fields are private) and is not `Clone`, so holding one shows the
//! gate was passed. The plan fixes the ladder threshold for its slot, the
//! fresh-sample range and deadline, and the sampling commitment to publish
//! ([`TrialPlan::public`]). When the trial ends, [`end_trial`] consumes the
//! plan, releases the lock and returns the [`Reveal`] for the replay log.
//! Through this crate's public API there is no other way to get a trial's
//! reveal (see [`crate::sampler`]).
//!
//! **Caller obligations** (not enforced here; the trial state machine, a
//! later part, must meet them):
//!
//! * `end_trial` is also the abort path. Every exit from a trial, including
//!   early returns and errors, must go through it. A plan dropped without
//!   it leaves the node locked (fail closed) until the state is rebuilt,
//!   and rebuilding is the restart case below.
//! * One [`NodeTrialState`] per node. A second state is a second budget and
//!   a second lock.
//! * **State lives in memory.** The trial id is a pure function of public
//!   values ([`derive_trial_id`]). A node that restarts and loses its
//!   state could start a trial with the same point, epoch, ordinal, policy
//!   and first decision again, and so re-derive a trial key it has already
//!   revealed. The state must be persisted, or a restart counter bound into
//!   the id.
//! * Epochs and ticks come from the node's own clock. One far-future epoch
//!   or tick refuses every later start (`stale_epoch` or `stale_tick`)
//!   until the state is rebuilt: a bad clock fails closed.

use crate::band_guard::AdmittedPolicy;
use crate::budget::{BudgetError, NodeTrialLock, TrialBudget, TrialSlot};
use crate::cooling::{Cooling, CoolingError, CoolingSpan, Removal};
use crate::hash::{domain_hasher, Hash32};
use crate::sampler::{self, NodeKey, Reveal, SampleRate, Sampler};
use crate::shadow::{DeadlineStatus, Freshness, ShadowGate, ShadowVerdict, TrialDeadline};

const TRIAL_ID_DOMAIN: &[u8] = b"cortex-trial-id-v1";

/// A node's trial state: cooling, per-point budgets and the one-trial
/// lock, owned together so the gate always sees all three of the same
/// node. Not `Clone`: a copy restored later would re-grant budget ordinals,
/// undo removals or free the lock.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(Clone))]
pub struct NodeTrialState {
    cooling: Cooling,
    budget: TrialBudget,
    lock: NodeTrialLock,
}

impl Default for NodeTrialState {
    fn default() -> Self {
        Self::new()
    }
}

impl NodeTrialState {
    /// No removals, no starts, no live trial.
    #[must_use]
    pub fn new() -> Self {
        Self {
            cooling: Cooling::new(),
            budget: TrialBudget::new(),
            lock: NodeTrialLock::new(),
        }
    }

    /// Cooling state.
    #[must_use]
    pub const fn cooling(&self) -> &Cooling {
        &self.cooling
    }

    /// Budget state.
    #[must_use]
    pub const fn budget(&self) -> &TrialBudget {
        &self.budget
    }

    /// The node lock.
    #[must_use]
    pub const fn lock(&self) -> &NodeTrialLock {
        &self.lock
    }

    /// Record a Watch removal of `policy` ([`Cooling::on_removal`]).
    pub fn on_removal(&mut self, tick: u64, policy: &AdmittedPolicy) -> Removal {
        self.cooling.on_removal(tick, policy)
    }

    /// Record the cooling clock ([`Cooling::observe_tick`]).
    ///
    /// # Errors
    /// [`CoolingError::StaleTick`] for a tick older than the newest seen.
    pub fn observe_tick(&mut self, tick: u64) -> Result<(), CoolingError> {
        self.cooling.observe_tick(tick)
    }
}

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
    /// The policy was removed at this point before (or the point's history
    /// overflowed) and may re-enter only through a live trial.
    ReentryNeedsLive,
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
            StartRefusal::ReentryNeedsLive => "reentry_needs_live",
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

/// What a trial publishes when it starts: enough, with the [`Reveal`] from
/// the replay log, for anyone to audit its sampling ([`audit_trial`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrialPublic {
    /// Decision point.
    pub point: u16,
    /// Epoch the budget slot was charged to.
    pub epoch: u64,
    /// Budget ordinal of the slot.
    pub ordinal: u8,
    /// Id of the policy on trial.
    pub policy_id: Hash32,
    /// First trial decision index (start of the deadline window).
    pub first: u64,
    /// The sampling commitment.
    pub commitment: Hash32,
}

/// A started trial. Built only by [`start_trial`]; ended only by
/// [`end_trial`].
#[must_use = "dropping a plan without `end_trial` leaves the node locked"]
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

    /// The record to publish at trial start, for [`audit_trial`].
    #[must_use]
    pub const fn public(&self) -> TrialPublic {
        TrialPublic {
            point: self.point,
            epoch: self.epoch,
            ordinal: self.slot.ordinal(),
            policy_id: self.policy_id,
            first: self.deadline.first(),
            commitment: self.commitment,
        }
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
/// can recompute it ([`audit_trial`] does).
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

/// Audit a finished trial's sampling log against what it published at
/// start.
///
/// **Required log shape.** One `(decision index, sampled)` entry for every
/// *contested* decision at the point inside the trial's window
/// (`public.first` for [`crate::shadow::TRIAL_DEADLINE_DECISIONS`]
/// decisions), in strictly increasing index order, where `sampled` is what
/// [`TrialPlan::is_sample`] returned. Uncontested decisions and decisions
/// outside the window are not logged.
///
/// Checks, cheapest first: the window fits in `u64`; the log has at most
/// one entry per window decision, is strictly increasing and lies inside
/// the window (integer checks only, no hashing); the reveal's trial id is
/// [`derive_trial_id`] of the public fields, so the window cannot be
/// shifted; the reveal opens the commitment; every flag matches the
/// recomputed choice. Whether the log omits a contested decision cannot be
/// told from this log alone: that needs the point's decision log, which is
/// not in this crate.
#[must_use]
pub fn audit_trial(public: &TrialPublic, reveal: &Reveal, observed: &[(u64, bool)]) -> bool {
    let Some(deadline) = TrialDeadline::new(public.first) else {
        return false;
    };
    if !sampler::log_shape_ok(&deadline, observed) {
        return false;
    }
    let id = derive_trial_id(
        public.point,
        public.epoch,
        public.ordinal,
        &public.policy_id,
        public.first,
    );
    id == reveal.trial_id && sampler::reveal_and_flags_ok(&public.commitment, reveal, observed)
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

/// Checks 10 to 13: the cooling clock, point cooling, live-only re-entry,
/// then the bounded table-block scan.
fn check_cooling(req: &StartRequest<'_>, cooling: &Cooling) -> Result<(), StartRefusal> {
    let p = req.policy;
    if let Some(span) = cooling.point_blocked(p.point(), req.tick)? {
        return Err(StartRefusal::PointCooling { span });
    }
    if req.shadow.rate() != SampleRate::LIVE && cooling.requires_live(p) {
        return Err(StartRefusal::ReentryNeedsLive);
    }
    if let Some(span) = cooling.table_blocked(req.tick, p)? {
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
    state: &mut NodeTrialState,
) -> Result<TrialPlan, StartRefusal> {
    let deadline = check_shadow(&req)?;
    if let Some((point, trial_id)) = state.lock.holder() {
        return Err(StartRefusal::NodeBusy { point, trial_id });
    }
    let policy = req.policy;
    let point = policy.point();
    let peeked = state
        .budget
        .peek(point, req.epoch)
        .map_err(StartRefusal::Budget)?;
    check_cooling(&req, &state.cooling)?;

    let id = derive_trial_id(point, req.epoch, peeked.ordinal(), &policy.id(), req.now);
    if let Err(held) = state.lock.acquire(point, id) {
        // Ruled out by the `holder` check above.
        return Err(StartRefusal::NodeBusy {
            point: held.point,
            trial_id: held.trial_id,
        });
    }
    let slot = match state.budget.try_start(point, req.epoch) {
        Ok(slot) => slot,
        Err(e) => {
            // Ruled out by `peek` above; undo the lock rather than leak it.
            state.lock.release(id);
            return Err(StartRefusal::Budget(e));
        }
    };
    req.shadow.spend();
    state.cooling.advance_tick(req.tick);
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

/// End a trial (or abort it): release the node lock and return the reveal
/// for the replay log.
///
/// # Errors
/// If `state`'s lock is not held by this plan's trial (another node's
/// state was passed), nothing changes and the plan is handed back.
pub fn end_trial(plan: TrialPlan, state: &mut NodeTrialState) -> Result<Reveal, Box<TrialPlan>> {
    if state.lock.holder() != Some((plan.point, plan.trial_id()))
        || !state.lock.release(plan.trial_id())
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
    use std::collections::{BTreeMap, BTreeSet};

    /// Shadow windows in these tests start here, so trials start here plus
    /// [`SHADOW_WINDOW`].
    const SHADOW_FROM: u64 = 1_000;
    const FRESH: u64 = SHADOW_FROM + SHADOW_WINDOW;

    struct Node {
        state: NodeTrialState,
        key: NodeKey,
    }

    impl Node {
        fn new() -> Self {
            Self {
                state: NodeTrialState::new(),
                key: NodeKey::from_bytes([7; 32]).unwrap(),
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
            start_trial(req, &mut self.state)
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
            end_trial(plan, &mut self.state).unwrap()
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

    /// One quantum from the rule on one step: inside the L1 radius, with
    /// another id and fingerprint.
    fn near_policy() -> AdmittedPolicy {
        let mut t = Steps44::fixed_rule().table;
        t.steps.of_mut(Feature::Loss)[0] += QUANT;
        admit_table(&t, 0)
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
        assert_eq!(n.state.lock().holder(), Some((p.point(), plan.trial_id())));
        assert_eq!(n.state.budget().used(p.point(), 3), 1);
        assert_eq!(n.state.cooling().newest_tick(), Some(0));
        assert_eq!(
            plan.commitment(),
            commit(&n.key, &plan.trial_id(), SampleRate::LIVE)
        );
        let dbg = format!("{plan:?}");
        // A log of contested decisions only (every third decision).
        let log: Vec<(u64, bool)> = (FRESH..FRESH + 900)
            .step_by(3)
            .map(|i| (i, plan.is_sample(i, true)))
            .collect();
        let (public, deadline) = (plan.public(), plan.deadline());
        assert_eq!(public.commitment, plan.commitment());
        assert_eq!(public.first, FRESH);
        let reveal = n.end(plan);
        assert!(!n.state.lock().is_held());
        // The plan's Debug never showed the trial key.
        assert!(!dbg.contains("trial_key"), "{dbg}");
        assert!(!dbg.contains(&format!("{:?}", reveal.trial_key)), "{dbg}");
        let hex = Hash32(reveal.trial_key).to_string();
        assert!(!dbg.contains(&hex), "{dbg}");
        assert!(dbg.contains(&p.fingerprint().to_string()), "{dbg}");
        assert!(check_reveal(&public.commitment, &reveal));
        assert!(audit(&public.commitment, &reveal, &deadline, &log));
        assert!(audit_trial(&public, &reveal, &log));
    }

    /// `audit_trial` binds the window to the trial id: a shifted window,
    /// another ordinal, epoch, point or policy, a wrong commitment, an
    /// oversized log or one outside the window is refused.
    #[test]
    fn audit_trial_binds_the_public_record() {
        let p = rule_policy();
        let mut n = Node::new();
        let plan = n.start(&p, 0, 0).unwrap();
        let public = plan.public();
        let first = public.first;
        let log: Vec<(u64, bool)> = (first..first + 300)
            .map(|i| (i, plan.is_sample(i, true)))
            .collect();
        let reveal = n.end(plan);
        assert!(audit_trial(&public, &reveal, &log));
        let shifted: Vec<(u64, bool)> = log.iter().map(|&(i, s)| (i + 1, s)).collect();
        let tampered = [
            TrialPublic {
                first: first + 1,
                ..public
            },
            TrialPublic {
                first: first - 1,
                ..public
            },
            TrialPublic {
                ordinal: 1,
                ..public
            },
            TrialPublic { epoch: 1, ..public },
            TrialPublic { point: 9, ..public },
            TrialPublic {
                policy_id: Hash32::ZERO,
                ..public
            },
            TrialPublic {
                commitment: Hash32::ZERO,
                ..public
            },
            TrialPublic {
                first: u64::MAX,
                ..public
            },
        ];
        for t in &tampered {
            assert!(!audit_trial(t, &reveal, &log), "{t:?}");
            assert!(!audit_trial(t, &reveal, &shifted), "{t:?}");
        }
        let flood = vec![(first, false); TRIAL_DEADLINE_DECISIONS as usize + 1];
        assert!(!audit_trial(&public, &reveal, &flood));
        assert!(!audit_trial(&public, &reveal, &[(first - 1, false)]));
    }

    #[test]
    fn end_with_another_state_hands_the_plan_back() {
        let p = rule_policy();
        let mut n = Node::new();
        let plan = n.start(&p, 0, 0).unwrap();
        let id = plan.trial_id();
        let mut other = NodeTrialState::new();
        let plan = *end_trial(plan, &mut other).unwrap_err();
        assert_eq!(other, NodeTrialState::new());
        assert_eq!(n.state.lock().holder(), Some((p.point(), id)));
        n.end(plan);
        assert!(!n.state.lock().is_held());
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

    #[test]
    fn a_gate_starts_at_most_one_trial() {
        let p = rule_policy();
        let mut n = Node::new();
        let mut g = passed(&p);
        let plan = n.start_at(&p, &mut g, 0, 0, FRESH).unwrap();
        n.end(plan);
        let r = n.start_at(&p, &mut g, 0, 0, FRESH + 1).unwrap_err();
        assert_eq!(r, StartRefusal::ShadowSpent);
        assert_eq!(n.state.budget().used(p.point(), 0), 1);
    }

    #[test]
    fn refusal_values_carry_the_details() {
        let p = rule_policy();
        let q = admit_at(&other_table(), 2);
        let mut n = Node::new();
        let plan = n.start(&p, 5, 10).unwrap();
        let r = n.start(&q, 5, 10).unwrap_err();
        let id = plan.trial_id();
        assert_eq!(
            r,
            StartRefusal::NodeBusy {
                point: p.point(),
                trial_id: id
            }
        );
        n.end(plan);
        assert_eq!(
            n.start(&q, 4, 10).unwrap_err(),
            StartRefusal::Budget(BudgetError::StaleEpoch {
                epoch: 4,
                newest: 5
            })
        );
        assert_eq!(
            n.start(&q, 5, 9).unwrap_err(),
            StartRefusal::StaleTick {
                tick: 9,
                newest: 10
            }
        );
        let now = FRESH + SHADOW_MAX_AGE_DECISIONS;
        assert_eq!(
            n.start_at(&q, &mut passed(&q), 5, 10, now).unwrap_err(),
            StartRefusal::ShadowStale {
                now,
                fresh_from: FRESH
            }
        );
        assert_eq!(
            n.start_at(&q, &mut passed(&q), 5, 10, FRESH - 1)
                .unwrap_err(),
            StartRefusal::NotFresh {
                now: FRESH - 1,
                fresh_from: FRESH
            }
        );
        // Two removals: point [10, 17), table [10, 24).
        n.state.on_removal(10, &p);
        let r = n.state.on_removal(10, &p);
        assert_eq!(r.table.until(), Some(24));
        assert_eq!(
            n.start(&p, 5, 10).unwrap_err(),
            StartRefusal::PointCooling { span: r.point }
        );
        let near = near_policy();
        assert_eq!(
            n.start(&near, 5, 17).unwrap_err(),
            StartRefusal::CoolingBlocked { span: r.table }
        );
    }

    #[test]
    fn point_cooling_then_table_block_then_free() {
        let p = rule_policy();
        let q = other_policy();
        let mut n = Node::new();
        n.state.on_removal(0, &p);
        let r = n.state.on_removal(10, &p);
        let (point_until, table_until) = (r.point.until().unwrap(), r.table.until().unwrap());
        assert_eq!((point_until, table_until), (17, 24));
        for tick in 10..point_until {
            for pol in [&p, &q] {
                assert_eq!(
                    n.start(pol, 0, tick).unwrap_err(),
                    StartRefusal::PointCooling { span: r.point }
                );
            }
        }
        for tick in point_until..table_until {
            assert_eq!(
                n.start(&p, 0, tick).unwrap_err().reason_code(),
                "cooling_blocked"
            );
        }
        // A far policy is free once point cooling ends.
        let plan = n.start(&q, 0, point_until).unwrap();
        n.end(plan);
        assert!(n.start(&p, 0, table_until).is_ok());
    }

    /// V5 R5: after cooling ends, a removed policy (or another policy with
    /// its fingerprint, or its id at the same point) may start only a live
    /// trial; a policy never removed may start on copies.
    #[test]
    fn removed_policy_reenters_only_live() {
        let p = rule_policy();
        let q = other_policy();
        let mut n = Node::new();
        n.state.on_removal(0, &p);
        let after = 1_000;
        let copies =
            |pol: &AdmittedPolicy| ShadowGate::finished(pol, SHADOW_FROM, SampleRate::COPIES, 100);
        let mut g = copies(&p);
        let before = n.state.clone();
        let r = n.start_at(&p, &mut g, 0, after, FRESH).unwrap_err();
        assert_eq!(r, StartRefusal::ReentryNeedsLive);
        assert_eq!(r.reason_code(), "reentry_needs_live");
        assert_eq!(n.state, before);
        assert!(!g.is_spent());
        // A never-removed policy at the same point may run on copies.
        let plan = n.start_at(&q, &mut copies(&q), 0, after, FRESH).unwrap();
        assert_eq!(plan.rate(), SampleRate::COPIES);
        n.end(plan);
        // The removed one may come back live.
        let plan = n.start_at(&p, &mut passed(&p), 0, after, FRESH).unwrap();
        assert_eq!(plan.rate(), SampleRate::LIVE);
        n.end(plan);
        // The same table at another point was never removed there.
        let p2 = admit_at(p.table(), 2);
        assert!(n.start_at(&p2, &mut copies(&p2), 0, after, FRESH).is_ok());
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum GateFault {
        None,
        Incomplete,
        Dropped,
        Spent,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum FreshFault {
        None,
        NotFresh,
        Stale,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum BudgetFault {
        None,
        StaleEpoch,
        Exhausted,
    }

    /// One combination of the faults `start_trial` checks for.
    #[derive(Clone, Copy, Debug)]
    struct Faults {
        mismatch: bool,
        gate: GateFault,
        fresh: FreshFault,
        overflow: bool,
        busy: bool,
        budget: BudgetFault,
        stale_tick: bool,
        point_cooling: bool,
        reentry: bool,
        table_block: bool,
    }

    impl Faults {
        const COMBINATIONS: u32 = 2 * 4 * 3 * 2 * 2 * 3 * 2 * 2 * 2 * 2;

        fn decode(mut k: u32) -> Self {
            let mut take = |n: u32| {
                let v = k % n;
                k /= n;
                v
            };
            Self {
                mismatch: take(2) == 1,
                gate: [
                    GateFault::None,
                    GateFault::Incomplete,
                    GateFault::Dropped,
                    GateFault::Spent,
                ][take(4) as usize],
                fresh: [FreshFault::None, FreshFault::NotFresh, FreshFault::Stale]
                    [take(3) as usize],
                overflow: take(2) == 1,
                busy: take(2) == 1,
                budget: [
                    BudgetFault::None,
                    BudgetFault::StaleEpoch,
                    BudgetFault::Exhausted,
                ][take(3) as usize],
                stale_tick: take(2) == 1,
                point_cooling: take(2) == 1,
                reentry: take(2) == 1,
                table_block: take(2) == 1,
            }
        }

        /// The code the documented order says wins, or `None` for a start.
        fn expected(&self) -> Option<&'static str> {
            [
                (self.mismatch, "shadow_mismatch"),
                (self.gate == GateFault::Incomplete, "shadow_incomplete"),
                (self.gate == GateFault::Dropped, "shadow_dropped"),
                (self.gate == GateFault::Spent, "shadow_spent"),
                (self.fresh == FreshFault::NotFresh, "not_fresh"),
                (self.fresh == FreshFault::Stale, "shadow_stale"),
                (self.overflow, "decision_index_overflow"),
                (self.busy, "node_busy"),
                (self.budget == BudgetFault::StaleEpoch, "stale_epoch"),
                (self.budget == BudgetFault::Exhausted, "budget_exhausted"),
                (self.stale_tick, "stale_tick"),
                (self.point_cooling, "point_cooling"),
                (self.reentry, "reentry_needs_live"),
                (self.table_block, "cooling_blocked"),
            ]
            .iter()
            .find(|(on, _)| *on)
            .map(|(_, code)| *code)
        }
    }

    struct Policies {
        p: AdmittedPolicy,
        p_elsewhere: AdmittedPolicy,
        busy: AdmittedPolicy,
        far: AdmittedPolicy,
        near: AdmittedPolicy,
    }

    const EPOCH: u64 = 10;
    const NEWEST_TICK: u64 = 100;

    /// Build the node and gate for `f`. Cooling's newest tick is
    /// `NEWEST_TICK`, and a request without `stale_tick` asks for a later
    /// tick, so a refusal that moved the clock would show.
    fn scenario(f: &Faults, ps: &Policies) -> (Node, Option<TrialPlan>, ShadowGate, u64, u64, u64) {
        let mut n = Node::new();
        if f.budget == BudgetFault::Exhausted {
            for _ in 0..T_MAX_TRIALS_PER_EPOCH {
                let plan = n.start(&ps.p, EPOCH, 0).unwrap();
                n.end(plan);
            }
        }
        // Always one start at `EPOCH`, so the budget's newest epoch is set.
        let plan = n.start(&ps.busy, EPOCH, 0).unwrap();
        let live = if f.busy {
            Some(plan)
        } else {
            n.end(plan);
            None
        };
        if f.reentry {
            // Long expired by `NEWEST_TICK`; only the history remains.
            n.state.on_removal(0, &ps.p);
        }
        if f.table_block {
            // Two removals: table block [90, 104) or longer, point [90, 97).
            n.state.on_removal(90, &ps.near);
            n.state.on_removal(90, &ps.near);
        }
        if f.point_cooling {
            n.state.on_removal(NEWEST_TICK, &ps.far);
        }
        n.state.observe_tick(NEWEST_TICK).unwrap();

        let fresh_from = match (f.overflow, f.fresh) {
            (false, _) => FRESH,
            (true, FreshFault::Stale) => u64::MAX - SHADOW_MAX_AGE_DECISIONS - 10,
            (true, _) => u64::MAX - 10,
        };
        let now = match f.fresh {
            FreshFault::None => fresh_from,
            FreshFault::NotFresh => fresh_from - 1,
            FreshFault::Stale => fresh_from + SHADOW_MAX_AGE_DECISIONS,
        };
        let first = fresh_from - SHADOW_WINDOW;
        let gate_policy = if f.mismatch { &ps.p_elsewhere } else { &ps.p };
        let rate = if f.reentry {
            SampleRate::COPIES
        } else {
            SampleRate::LIVE
        };
        let g = match f.gate {
            GateFault::Incomplete => ShadowGate::new(gate_policy, first, rate).unwrap(),
            GateFault::Dropped => ShadowGate::finished(gate_policy, first, rate, 10),
            GateFault::Spent => {
                let mut g = ShadowGate::finished(gate_policy, first, rate, 100);
                g.spend();
                g
            }
            GateFault::None => ShadowGate::finished(gate_policy, first, rate, 100),
        };
        let epoch = match f.budget {
            BudgetFault::StaleEpoch => EPOCH - 1,
            _ => EPOCH,
        };
        let tick = if f.stale_tick {
            NEWEST_TICK - 1
        } else {
            NEWEST_TICK + 1
        };
        (n, live, g, epoch, tick, now)
    }

    /// Table-driven, over every combination of the faults (4,608): the
    /// reported refusal is the first in the documented order, and a
    /// refusal leaves the whole node state (budget, lock, cooling blocks,
    /// history and clock) and the gate exactly as they were; with no fault
    /// the trial starts. Every one of the 14 refusal codes is reported in
    /// some combination.
    #[test]
    fn every_refusal_in_every_combination_changes_nothing() {
        let p = rule_policy();
        let ps = Policies {
            p_elsewhere: admit_at(p.table(), 2),
            busy: admit_at(&other_table(), 2),
            far: other_policy(),
            near: near_policy(),
            p,
        };
        assert_ne!(ps.near.fingerprint(), ps.p.fingerprint());
        let mut seen: BTreeSet<&'static str> = BTreeSet::new();
        for k in 0..Faults::COMBINATIONS {
            let f = Faults::decode(k);
            let (mut n, live, mut g, epoch, tick, now) = scenario(&f, &ps);
            let before = n.state.clone();
            let gate_before = format!("{g:?}");
            let got = n.start_at(&ps.p, &mut g, epoch, tick, now);
            match (got, f.expected()) {
                (Err(r), Some(code)) => {
                    assert_eq!(r.reason_code(), code, "{f:?}");
                    assert!(n.state == before, "{f:?}");
                    assert_eq!(format!("{g:?}"), gate_before, "{f:?}");
                    assert_eq!(n.state.cooling().newest_tick(), Some(NEWEST_TICK));
                    seen.insert(code);
                }
                (Ok(plan), None) => {
                    assert!(g.is_spent());
                    assert_eq!(n.state.cooling().newest_tick(), Some(tick));
                    assert_eq!(n.state.budget().used(ps.p.point(), EPOCH), 1);
                    n.end(plan);
                    seen.insert("started");
                }
                (got, want) => panic!("{f:?}: got {got:?}, want {want:?}"),
            }
            if let Some(plan) = live {
                n.end(plan);
            }
        }
        assert_eq!(seen.len(), 15, "{seen:?}");
    }

    /// Property (tested): over random sequences of epochs, ticks, decision
    /// indices, sampling rates, removals and trial ends at two points, the
    /// gate never grants more than four starts per point per epoch, never
    /// two live trials, never a start inside a point or table span that a
    /// removal returned (an oracle kept by the test, not `Cooling`'s own
    /// check), never a trial on copies for a removed policy, grants ladder
    /// thresholds in order, and a refusal leaves the whole node state and
    /// the gate unchanged. Coverage is asserted: some point reached four
    /// starts in an epoch, and `budget_exhausted`, `node_busy`,
    /// `point_cooling`, `reentry_needs_live` and `cooling_blocked` were
    /// each seen.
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
            // Oracle: spans each removal returned, and removed policies.
            let mut point_spans: Vec<(u16, CoolingSpan)> = Vec::new();
            let mut table_spans: Vec<(u16, Hash32, CoolingSpan)> = Vec::new();
            let mut removed: BTreeSet<(u16, Hash32)> = BTreeSet::new();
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
                        let r = n.state.on_removal(tick, p);
                        point_spans.push((p.point(), r.point));
                        table_spans.push((p.point(), p.fingerprint(), r.table));
                        removed.insert((p.point(), p.id()));
                        tick = tick.max(n.state.cooling().newest_tick().unwrap());
                    }
                    _ => {}
                }
                let p = &policies[rng.below(4) as usize];
                let at = now.get_mut(&p.point()).unwrap();
                *at += rng.below(500);
                let rate = if rng.below(4) == 0 {
                    SampleRate::COPIES
                } else {
                    SampleRate::LIVE
                };
                let mut g = ShadowGate::finished(p, *at - SHADOW_WINDOW, rate, 100);
                let was_live = live.as_ref().map(TrialPlan::trial_id);
                let before = n.state.clone();
                let used = n.state.budget().used(p.point(), epoch);
                match n.start_at(p, &mut g, epoch, tick, *at) {
                    Ok(plan) => {
                        assert!(was_live.is_none());
                        let pt = p.point();
                        assert!(!point_spans.iter().any(|(q, s)| *q == pt && s.covers(tick)));
                        let fp = p.fingerprint();
                        assert!(!table_spans
                            .iter()
                            .any(|(q, f, s)| *q == pt && *f == fp && s.covers(tick)));
                        assert!(rate == SampleRate::LIVE || !removed.contains(&(pt, p.id())));
                        assert_eq!(n.state.budget().used(pt, epoch), used + 1);
                        let zs = granted.entry((epoch, pt)).or_default();
                        zs.push(plan.slot().adopt_z_hundredths());
                        live = Some(plan);
                    }
                    Err(r) => {
                        *reasons.entry(r.reason_code()).or_default() += 1;
                        assert!(n.state == before, "{r:?}");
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
            "reentry_needs_live",
            "cooling_blocked",
        ] {
            assert!(
                reasons.get(code).copied().unwrap_or(0) > 0,
                "{code}: {reasons:?}"
            );
        }
    }
}
