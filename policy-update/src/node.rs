//! A node's policy plane as a pure, deterministic state machine
//! (mechanisms spec §1, §5 and §8; V5 spec §5.1).
//!
//! [`Node`] owns admission, one [`NodeTrialState`] (cooling, the trial
//! budgets and the node trial lock, which every trial start and end goes
//! through) and, per decision point, one of these states:
//!
//! * **Rule**: no policy; every decision is the fixed rule's pick.
//! * **Shadow**: an admitted candidate is shadowed; it decides nothing.
//! * **Trial**: a live Trial; the candidate decides only sampled contested
//!   decisions.
//! * **Adopted** (with its Watch): the adopted policy decides contested
//!   decisions except the Watch's control samples.
//!
//! An adopted point can also shadow or trial a successor at the same time
//! ([`PointView`] shows both).
//!
//! ## Events in, effects out
//!
//! [`Node::handle`] takes one [`Event`] and returns the [`Effect`]s it
//! caused. There is no clock and no randomness: time is the [`Event::Tick`]
//! input, and sampling is the keyed PRF of [`crate::sampler`].
//!
//! * [`Event::Proposal`]: proposal bytes go through
//!   [`Admission::admit`]. That is the only way a policy gets into the
//!   node. An admitted policy waits in admission's per-point queue; when the
//!   point has no candidate, the node pops the queue and holds the policy
//!   until the node's trial lock is free, then starts its shadow.
//! * [`Event::Decision`]: one decision at a point, with its candidates, its
//!   margin and the outcome of the pick that was acted on. The node computes
//!   every pick itself: the rule's with [`band_pick`] and no policy, and
//!   each policy's with [`decide`] (the Band guard). A caller learns the
//!   pick before acting with [`Node::preview`], which gives exactly the
//!   pick the next decision at that point will make. The contested and
//!   sampled flags are computed by the node from the picks and the keyed
//!   samplers, and reported in [`Effect::Picked`], rather than taken from
//!   the caller; so a caller cannot forge a sample. (The task brief had the
//!   caller supply them; this is a deviation, in the stricter direction.)
//! * [`Event::Tick`]: the epoch (budgets) and the cooling tick. Both only
//!   move forward; an older value is ignored. The tick is passed on to
//!   [`NodeTrialState::observe_tick`].
//!
//! ## The path of a policy
//!
//! admission → queue → shadow ([`crate::shadow::ShadowGate`], 4,096
//! consecutive decisions, each passed to the gate with its decision index
//! in order; the candidate decides nothing) → [`start_trial`] (shadow
//! verdict, the node lock, the point's budget and ladder slot, cooling,
//! live-only re-entry) → a live [`Trial`] from the current decision on →
//! adopt → [`Watch`] → on removal, back to the fixed rule with
//! [`NodeTrialState::on_removal`]. Every trial ends through [`end_trial`]
//! (verdict, deadline, or abort when the incumbent is removed), which
//! releases the lock and gives the reveal.
//!
//! * The node runs **live** trials only (one contested decision in ten), so
//!   re-entry after a removal is always through a live trial, as the study
//!   requires, and the gate's `reentry_needs_live` refusal never applies
//!   to it. Trials on copies exist in [`crate::trial`] but need a second
//!   send path the node does not model.
//! * Before starting a shadow, the node also checks (read-only, in the
//!   gate's order) that the point's budget is not spent, that the point is
//!   not cooling (`point_cooling`), that a removed policy would re-enter
//!   live (always so here) and that the policy's table is not blocked
//!   (`cooling_blocked`), and rejects at once with the gate's own reason
//!   code, so no shadow window is wasted. [`start_trial`] still runs every
//!   check. A policy rejected for point cooling is not kept; it must be
//!   proposed again once the point block ends.
//! * **Fail closed.** If the shadow gate refuses a decision index as out of
//!   order, the shadowed policy is dropped ([`REASON_SHADOW_OUT_OF_ORDER`]).
//!   If [`end_trial`] hands the plan back (the node's state does not hold
//!   the trial's lock), the trial ends with [`REASON_TRIAL_END_REFUSED`]:
//!   no verdict, no reveal, no adoption. Neither happens while the node
//!   owns its one state and counts its own decisions (each path is tested
//!   by tampering with the node's private state).
//! * If the gate refuses with `node_busy` (another point's trial took the
//!   lock first), the policy waits and shadows again from scratch once the
//!   lock is free, so its samples stay fresh and its deadline whole.
//! * **Successor.** At an adopted point the trial is a successor trial
//!   ([`Trial::live`] with `successor = true`). The adopted policy keeps
//!   deciding; a sampled contested decision of the trial goes the
//!   candidate's way (it takes precedence over a Watch control sample on the
//!   same decision); the rule decides the Watch's control samples. On
//!   adoption the candidate replaces the incumbent, which is retired (not
//!   removed, so not cooled).
//! * **Removal.** The Watch removes the incumbent: the point goes back to
//!   the fixed rule, [`NodeTrialState::on_removal`] records it, and a successor
//!   trial at the point is ended "not adopted" (its comparison was against
//!   the removed incumbent) unless it reached a verdict on the same
//!   decision. The removal cools the **whole point** for its point block
//!   (no trial of any policy starts there, and no shadow either) and the
//!   removed table and its L1 neighbours for the longer table block; both
//!   are in [`Effect::Remove`]. A shadow already running at the point is
//!   refused at its trial start while the point block lasts. "Pre-adoption
//!   state" here means the policy-free state of the point (V5 R2, R4):
//!   every later decision is the fixed rule's pick until a new adoption,
//!   apart from the sampled decisions of a new live trial, which can start
//!   only after the point block ends. When a successor replaced an earlier
//!   policy, removal goes back to the fixed rule, not to the earlier policy.
//!
//! ## Replay
//!
//! Every event handled is appended to the node's [`EventLog`]. [`replay`]
//! feeds a log to a fresh node built with the same configuration, key and
//! capability check, and gives the same effects and the same final state.
//! [`EventLog::encode`] and [`EventLog::decode`] give the log as bytes.
//!
//! ## What is tested
//!
//! Over seeded random event sequences (see the tests): every pick under an
//! installed policy satisfies the Band bound; at most one live trial per
//! node and at most 4 trial starts per point per epoch; adoption only after
//! admission, shadow and trial; after a removal the point decides as the
//! fixed rule until a new adoption, apart from samples of a new live trial,
//! and no shadow or trial starts there inside the removal's point block;
//! neither fail-closed path is taken; replay gives byte-identical effects
//! and state (including an equal [`NodeTrialState`]); and the
//! proposer-visible verdict carries no z. Tested, not proved.

use std::collections::BTreeMap;

use policy_poc::{band_pick, Candidate, Features, FixedRule};

use crate::admission::{Admission, AdmissionConfig, AdmissionCtx, CapabilityCheck, ConfigError};
use crate::band_guard::{decide, AdmittedPolicy};
use crate::cooling::{CoolingSpan, Removal};
use crate::hash::{domain_hasher, Hash32};
use crate::lifecycle_gate::{
    end_trial, start_trial, NodeTrialState, StartRefusal, StartRequest, TrialPlan, TrialPublic,
};
use crate::outcome::Outcome;
use crate::sampler::{NodeKey, Reveal, SampleRate, Sampler};
use crate::shadow::{DeadlineStatus, ShadowGate};
use crate::trial::{Feedback, LiveSample, Trial, Verdict};
use crate::watch::{Watch, WatchArm, WatchStep};

const WATCH_ID_DOMAIN: &[u8] = b"cortex-watch-id-v1";
const LOG_MAGIC: &[u8; 4] = b"CXEL";
const LOG_VERSION: u8 = 1;

/// Reason code when admission evicts a queued policy the node was holding.
pub const REASON_QUEUE_EVICTED: &str = "queue_evicted";

/// Reason code when the shadow gate refused a decision index as out of
/// order ([`crate::shadow::ShadowOutOfOrder`]); the shadowed policy is
/// dropped. The node passes indices in order, so this is not expected.
pub const REASON_SHADOW_OUT_OF_ORDER: &str = "shadow_out_of_order";

/// Reason code when [`end_trial`] handed the plan back (the node's lock was
/// not held by the trial). The trial ends without a verdict or a reveal and
/// adopts nothing. The node owns its only [`NodeTrialState`], so this is
/// not expected.
pub const REASON_TRIAL_END_REFUSED: &str = "trial_end_refused";

/// The node's sampling rate: it runs live trials only.
const NODE_TRIAL_RATE: SampleRate = SampleRate::LIVE;

/// Node parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeConfig {
    /// This node's id (its own proposals count as local in the queue).
    pub local_node: u64,
    /// Admission parameters.
    pub admission: AdmissionConfig,
}

/// One decision at a point, with the outcome of the pick acted on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    /// Decision point.
    pub point: u16,
    /// The candidates.
    pub candidates: Vec<Candidate>,
    /// The Band margin (negative is treated as zero).
    pub margin: i64,
    /// Outcome of the pick that was acted on.
    pub outcome: Outcome,
}

/// An input to the node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Proposal bytes arrive.
    Proposal(Vec<u8>),
    /// A decision was made and its outcome observed.
    Decision(Decision),
    /// The epoch and the cooling tick.
    Tick {
        /// Epoch (trial budgets).
        epoch: u64,
        /// Cooling tick (one day in the design).
        tick: u64,
    },
}

/// Who decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Decider {
    /// The fixed rule.
    Rule,
    /// The candidate on trial.
    Candidate,
    /// The adopted policy.
    Incumbent,
}

impl Decider {
    const fn code(self) -> u8 {
        match self {
            Decider::Rule => 0,
            Decider::Candidate => 1,
            Decider::Incumbent => 2,
        }
    }
}

/// An output of the node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Admission accepted a proposal; it is queued at its point.
    Admitted {
        /// Point.
        point: u16,
        /// Proposal id.
        id: Hash32,
    },
    /// A proposal or a queued policy was refused.
    Reject {
        /// Point, when known.
        point: Option<u16>,
        /// Proposal id, when known.
        id: Option<Hash32>,
        /// Stable reason code (admission's, the gate's,
        /// [`REASON_QUEUE_EVICTED`], [`REASON_SHADOW_OUT_OF_ORDER`] or
        /// [`REASON_TRIAL_END_REFUSED`]).
        reason: &'static str,
    },
    /// A shadow window started.
    StartShadow {
        /// Point.
        point: u16,
        /// Policy id.
        id: Hash32,
        /// The point's decision index of the first shadow decision.
        first_decision: u64,
    },
    /// A live trial started; publish `public` (with the commitment) now.
    StartTrial {
        /// Point.
        point: u16,
        /// Policy id.
        id: Hash32,
        /// Trial id (holds the node lock).
        trial_id: Hash32,
        /// The trial's public record ([`TrialPlan::public`]): with the
        /// reveal from [`Effect::TrialEnded`], enough for
        /// [`crate::lifecycle_gate::audit_trial`].
        public: TrialPublic,
        /// Ladder threshold of the slot, in hundredths.
        adopt_z_hundredths: u16,
        /// Whether a policy was adopted at the point (successor rule).
        successor: bool,
    },
    /// A trial ended. `feedback` is all a proposer may learn; `reveal`
    /// opens the sampling commitment for the replay log.
    TrialEnded {
        /// Point.
        point: u16,
        /// Policy id.
        id: Hash32,
        /// Verdict and n.
        feedback: Feedback,
        /// The sampling reveal.
        reveal: Reveal,
    },
    /// A policy was adopted and its Watch started.
    Adopt {
        /// Point.
        point: u16,
        /// Policy id.
        id: Hash32,
        /// The incumbent it replaced, if any.
        replaced: Option<Hash32>,
        /// Commitment of the Watch's control sampler.
        watch_commitment: Hash32,
    },
    /// The Watch removed a policy; the point is back on the fixed rule.
    Remove {
        /// Point.
        point: u16,
        /// Policy id.
        id: Hash32,
        /// The blocks in force after the removal: the whole point (no trial
        /// of any policy starts there) and the removed table with its L1
        /// neighbours.
        cooling: Removal,
        /// Reveal of the Watch's control sampler.
        watch_reveal: Reveal,
    },
    /// A Watch period ended without removal; the next started fresh.
    WatchPeriod {
        /// Point.
        point: u16,
        /// Policy id.
        id: Hash32,
        /// The new period.
        period: u32,
    },
    /// The pick for one decision.
    Picked {
        /// Point.
        point: u16,
        /// The point's decision index.
        decision: u64,
        /// Index of the chosen candidate.
        chosen: Option<usize>,
        /// Who decided.
        decider: Decider,
        /// The chosen candidate differs from the rule's choice.
        contested: bool,
        /// The decision was a trial sample or a Watch control sample.
        sampled: bool,
    },
    /// [`decide`] refused a policy's pick; the rule's pick stood in for it.
    BandRefused {
        /// Point.
        point: u16,
        /// The point's decision index.
        decision: u64,
    },
}

/// What [`Node::preview`] returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickPreview {
    /// Index of the candidate the next decision will choose.
    pub chosen: Option<usize>,
    /// Who will decide.
    pub decider: Decider,
}

/// A point's main phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// No policy decides.
    Rule,
    /// A candidate is in shadow.
    Shadow,
    /// A candidate is on live trial.
    Trial,
    /// A policy is adopted and watched (and no candidate is in shadow or
    /// trial).
    Adopted,
}

/// A read-only view of one point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointView {
    /// Main phase (trial, then shadow, then adopted, then rule).
    pub phase: Phase,
    /// The adopted policy, if any.
    pub incumbent: Option<Hash32>,
    /// The candidate held, shadowed or on trial, if any.
    pub candidate: Option<Hash32>,
    /// The current Watch period, if a policy is adopted.
    pub watch_period: Option<u32>,
    /// Decisions seen at the point.
    pub decisions: u64,
}

struct Incumbent {
    policy: AdmittedPolicy,
    watch: Watch,
    sampler: Sampler,
}

#[derive(Default)]
enum Cand {
    #[default]
    Idle,
    Waiting(AdmittedPolicy),
    Shadow {
        policy: AdmittedPolicy,
        gate: ShadowGate,
    },
    Trial {
        policy: AdmittedPolicy,
        plan: Box<TrialPlan>,
        trial: Box<Trial>,
    },
}

impl Cand {
    fn policy(&self) -> Option<&AdmittedPolicy> {
        match self {
            Cand::Idle => None,
            Cand::Waiting(p) | Cand::Shadow { policy: p, .. } | Cand::Trial { policy: p, .. } => {
                Some(p)
            }
        }
    }
}

#[derive(Default)]
struct PointState {
    decisions: u64,
    incumbent: Option<Incumbent>,
    cand: Cand,
    pending: Vec<AdmittedPolicy>,
}

/// The pick for one decision, computed without changing state.
struct DecisionPlan {
    index: u64,
    rule: Option<usize>,
    /// The incumbent's pick; `None` with no incumbent or if refused.
    incumbent: Option<Option<usize>>,
    /// The candidate's pick (shadow or running trial); `None` if absent or
    /// refused.
    candidate: Option<Option<usize>>,
    refused: bool,
    trial_expired: bool,
    trial_sampled: bool,
    watch_sampled: bool,
    decider: Decider,
    chosen: Option<usize>,
}

impl DecisionPlan {
    fn candidate_contested(&self) -> bool {
        self.candidate.is_some_and(|c| c != self.rule)
    }

    fn incumbent_contested(&self) -> bool {
        self.incumbent.is_some_and(|i| i != self.rule)
    }
}

/// The node. See the module docs.
pub struct Node<C> {
    cfg: NodeConfig,
    key: NodeKey,
    admission: Admission<C>,
    trial_state: NodeTrialState,
    epoch: u64,
    tick: u64,
    points: BTreeMap<u16, PointState>,
    log: EventLog,
}

impl<C> std::fmt::Debug for Node<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Node")
            .field("local_node", &self.cfg.local_node)
            .field("epoch", &self.epoch)
            .field("tick", &self.tick)
            .field("points", &self.points.len())
            .field("events", &self.log.len())
            .finish_non_exhaustive()
    }
}

fn watch_id(trial_id: &Hash32) -> Hash32 {
    let mut h = domain_hasher(WATCH_ID_DOMAIN);
    h.update(&trial_id.0);
    h.finish()
}

/// A policy's pick through the Band guard; `None` if `decide` refused.
fn policy_pick(
    policy: &AdmittedPolicy,
    point: u16,
    candidates: &[Candidate],
    margin: i64,
) -> Option<Option<usize>> {
    decide(&FixedRule, policy, point, candidates, margin)
        .ok()
        .map(|o| o.chosen)
}

impl<C: CapabilityCheck> Node<C> {
    /// A node with no policy anywhere.
    ///
    /// # Errors
    /// [`ConfigError`] if the admission configuration is out of range.
    pub fn new(cfg: NodeConfig, capability: C, key: NodeKey) -> Result<Self, ConfigError> {
        Ok(Self {
            admission: Admission::new(cfg.admission, capability)?,
            cfg,
            key,
            trial_state: NodeTrialState::new(),
            epoch: 0,
            tick: 0,
            points: BTreeMap::new(),
            log: EventLog::default(),
        })
    }

    /// Every event handled so far.
    #[must_use]
    pub const fn log(&self) -> &EventLog {
        &self.log
    }

    /// Current epoch.
    #[must_use]
    pub const fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Current cooling tick.
    #[must_use]
    pub const fn tick(&self) -> u64 {
        self.tick
    }

    /// The live trial's point and id, if any.
    #[must_use]
    pub const fn live_trial(&self) -> Option<(u16, Hash32)> {
        self.trial_state.lock().holder()
    }

    /// Trial starts used by `point` in the current epoch.
    #[must_use]
    pub fn trials_this_epoch(&self, point: u16) -> u8 {
        self.trial_state.budget().used(point, self.epoch)
    }

    /// The node's trial state (cooling, budgets, lock), read-only.
    #[must_use]
    pub const fn trial_state(&self) -> &NodeTrialState {
        &self.trial_state
    }

    /// A read-only view of `point`.
    #[must_use]
    pub fn point_view(&self, point: u16) -> PointView {
        let Some(st) = self.points.get(&point) else {
            return PointView {
                phase: Phase::Rule,
                incumbent: None,
                candidate: None,
                watch_period: None,
                decisions: 0,
            };
        };
        let phase = match (&st.cand, &st.incumbent) {
            (Cand::Trial { .. }, _) => Phase::Trial,
            (Cand::Shadow { .. }, _) => Phase::Shadow,
            (_, Some(_)) => Phase::Adopted,
            _ => Phase::Rule,
        };
        PointView {
            phase,
            incumbent: st.incumbent.as_ref().map(|i| i.policy.id()),
            candidate: st.cand.policy().map(AdmittedPolicy::id),
            watch_period: st.incumbent.as_ref().map(|i| i.watch.period()),
            decisions: st.decisions,
        }
    }

    /// The pick the next [`Event::Decision`] at `point` with these
    /// candidates and margin will make (no state changes).
    #[must_use]
    pub fn preview(&self, point: u16, candidates: &[Candidate], margin: i64) -> PickPreview {
        let plan = match self.points.get(&point) {
            Some(st) => Self::plan(st, point, candidates, margin),
            None => Self::plan(&PointState::default(), point, candidates, margin),
        };
        PickPreview {
            chosen: plan.chosen,
            decider: plan.decider,
        }
    }

    /// Handle one event and return its effects.
    pub fn handle(&mut self, event: Event) -> Vec<Effect> {
        let mut fx = Vec::new();
        match &event {
            Event::Proposal(bytes) => self.on_proposal(bytes, &mut fx),
            Event::Decision(d) => self.on_decision(d, &mut fx),
            Event::Tick { epoch, tick } => {
                self.epoch = self.epoch.max(*epoch);
                self.tick = self.tick.max(*tick);
                // Cooling only ever sees `self.tick`, which never goes back,
                // so this is never stale.
                let _ = self.trial_state.observe_tick(self.tick);
            }
        }
        self.log.events.push(event);
        fx
    }

    fn take_point(&mut self, point: u16) -> PointState {
        self.points.remove(&point).unwrap_or_default()
    }

    fn on_proposal(&mut self, bytes: &[u8], fx: &mut Vec<Effect>) {
        let ctx = AdmissionCtx {
            epoch: self.epoch,
            local_node: self.cfg.local_node,
        };
        let admitted = match self.admission.admit(bytes, ctx) {
            Ok(a) => a,
            Err(r) => {
                fx.push(Effect::Reject {
                    point: None,
                    id: None,
                    reason: r.reason_code(),
                });
                return;
            }
        };
        let point = admitted.policy.point();
        let mut st = self.take_point(point);
        if let Some(ev) = admitted.evicted {
            st.pending.retain(|p| p.id() != ev.id);
            fx.push(Effect::Reject {
                point: Some(point),
                id: Some(ev.id),
                reason: REASON_QUEUE_EVICTED,
            });
        }
        fx.push(Effect::Admitted {
            point,
            id: admitted.policy.id(),
        });
        st.pending.push(admitted.policy);
        self.advance(point, &mut st, fx);
        self.points.insert(point, st);
    }

    /// Move an idle point on: pop its queue into `Waiting`, and start the
    /// shadow of a waiting policy once the node lock is free.
    fn advance(&mut self, point: u16, st: &mut PointState, fx: &mut Vec<Effect>) {
        loop {
            match std::mem::take(&mut st.cand) {
                Cand::Idle => {
                    let Some(entry) = self.admission.pop_next(point) else {
                        return;
                    };
                    if let Some(at) = st.pending.iter().position(|p| p.id() == entry.id) {
                        st.cand = Cand::Waiting(st.pending.remove(at));
                    }
                }
                Cand::Waiting(policy) => {
                    if self.trial_state.lock().is_held() {
                        st.cand = Cand::Waiting(policy);
                        return;
                    }
                    let gate = match self.precheck(point, &policy) {
                        Some(r) => Err(r.reason_code()),
                        None => ShadowGate::new(&policy, st.decisions, NODE_TRIAL_RATE)
                            .ok_or(StartRefusal::DecisionIndexOverflow.reason_code()),
                    };
                    let gate = match gate {
                        Ok(gate) => gate,
                        Err(reason) => {
                            fx.push(Effect::Reject {
                                point: Some(point),
                                id: Some(policy.id()),
                                reason,
                            });
                            continue;
                        }
                    };
                    fx.push(Effect::StartShadow {
                        point,
                        id: policy.id(),
                        first_decision: st.decisions,
                    });
                    st.cand = Cand::Shadow { policy, gate };
                    return;
                }
                other => {
                    st.cand = other;
                    return;
                }
            }
        }
    }

    /// Read-only checks before a shadow, in the gate's order and with its
    /// reason codes: budget, then point cooling, then live-only re-entry
    /// (never refused here: the node's trials are live), then the table
    /// block.
    fn precheck(&self, point: u16, policy: &AdmittedPolicy) -> Option<StartRefusal> {
        let state = &self.trial_state;
        if let Err(e) = state.budget().peek(point, self.epoch) {
            return Some(StartRefusal::Budget(e));
        }
        let cooling = state.cooling();
        match cooling.point_blocked(point, self.tick) {
            Err(e) => return Some(e.into()),
            Ok(Some(span)) => return Some(StartRefusal::PointCooling { span }),
            Ok(None) => {}
        }
        if NODE_TRIAL_RATE != SampleRate::LIVE && cooling.requires_live(policy) {
            return Some(StartRefusal::ReentryNeedsLive);
        }
        match cooling.table_blocked(self.tick, policy) {
            Err(e) => Some(e.into()),
            Ok(Some(span)) => Some(StartRefusal::CoolingBlocked { span }),
            Ok(None) => None,
        }
    }

    fn plan(st: &PointState, point: u16, candidates: &[Candidate], margin: i64) -> DecisionPlan {
        let index = st.decisions;
        let rule = band_pick(&FixedRule, None::<&FixedRule>, candidates, margin).chosen;
        let mut refused = false;
        let incumbent = st.incumbent.as_ref().and_then(|inc| {
            let pick = policy_pick(&inc.policy, point, candidates, margin);
            refused |= pick.is_none();
            pick
        });
        let (trial_expired, trial_plan) = match &st.cand {
            Cand::Trial { plan, .. } => {
                let expired = plan.deadline_status(index) == DeadlineStatus::NotAdopted;
                (expired, (!expired).then_some(plan))
            }
            _ => (false, None),
        };
        let cand_policy = match &st.cand {
            Cand::Shadow { policy, .. } => Some(policy),
            Cand::Trial { policy, .. } if trial_plan.is_some() => Some(policy),
            _ => None,
        };
        let candidate = cand_policy.and_then(|p| {
            let pick = policy_pick(p, point, candidates, margin);
            refused |= pick.is_none();
            pick
        });
        let cand_contested = candidate.is_some_and(|c| c != rule);
        let trial_sampled = trial_plan.is_some_and(|p| p.is_sample(index, cand_contested));
        let inc_contested = incumbent.is_some_and(|i| i != rule);
        let watch_sampled = !trial_sampled
            && inc_contested
            && st
                .incumbent
                .as_ref()
                .is_some_and(|inc| inc.sampler.decide(index));
        let (decider, chosen) = if trial_sampled {
            (Decider::Candidate, candidate.unwrap_or(rule))
        } else {
            match incumbent {
                Some(i) if !watch_sampled => (Decider::Incumbent, i),
                _ => (Decider::Rule, rule),
            }
        };
        DecisionPlan {
            index,
            rule,
            incumbent,
            candidate,
            refused,
            trial_expired,
            trial_sampled,
            watch_sampled,
            decider,
            chosen,
        }
    }

    fn on_decision(&mut self, d: &Decision, fx: &mut Vec<Effect>) {
        let point = d.point;
        let mut st = self.take_point(point);
        self.advance(point, &mut st, fx);
        let plan = Self::plan(&st, point, &d.candidates, d.margin);
        st.decisions = st.decisions.saturating_add(1);
        if plan.refused {
            fx.push(Effect::BandRefused {
                point,
                decision: plan.index,
            });
        }
        if plan.trial_expired {
            self.finish_trial(point, &mut st, fx);
        }
        fx.push(Effect::Picked {
            point,
            decision: plan.index,
            chosen: plan.chosen,
            decider: plan.decider,
            contested: plan.chosen != plan.rule,
            sampled: plan.trial_sampled || plan.watch_sampled,
        });
        self.feed_shadow(point, &mut st, &plan, fx);
        let removed = Self::feed_watch(point, &mut st, &plan, d.outcome, fx);
        Self::feed_trial(&mut st, &plan, d.outcome);
        if removed {
            self.remove(point, &mut st, fx);
        }
        if matches!(&st.cand, Cand::Trial { trial, .. } if trial.is_finished()) {
            self.finish_trial(point, &mut st, fx);
        }
        self.advance(point, &mut st, fx);
        self.points.insert(point, st);
    }

    fn feed_shadow(
        &mut self,
        point: u16,
        st: &mut PointState,
        plan: &DecisionPlan,
        fx: &mut Vec<Effect>,
    ) {
        let step = match &mut st.cand {
            Cand::Shadow { gate, .. } => gate.observe(plan.index, plan.candidate_contested()),
            _ => return,
        };
        match step {
            Ok(Some(_)) => self.try_start_trial(point, st, fx),
            Ok(None) => {}
            // Fail closed: drop the shadowed policy.
            Err(_) => {
                if let Cand::Shadow { policy, .. } = std::mem::take(&mut st.cand) {
                    fx.push(Effect::Reject {
                        point: Some(point),
                        id: Some(policy.id()),
                        reason: REASON_SHADOW_OUT_OF_ORDER,
                    });
                }
            }
        }
    }

    fn try_start_trial(&mut self, point: u16, st: &mut PointState, fx: &mut Vec<Effect>) {
        let Cand::Shadow { policy, mut gate } = std::mem::take(&mut st.cand) else {
            return;
        };
        let req = StartRequest {
            policy: &policy,
            shadow: &mut gate,
            epoch: self.epoch,
            tick: self.tick,
            now: st.decisions,
            node_key: &self.key,
        };
        match start_trial(req, &mut self.trial_state) {
            Ok(plan) => {
                let successor = st.incumbent.is_some();
                let trial = Trial::live(plan.slot(), successor);
                fx.push(Effect::StartTrial {
                    point,
                    id: policy.id(),
                    trial_id: plan.trial_id(),
                    public: plan.public(),
                    adopt_z_hundredths: plan.slot().adopt_z_hundredths(),
                    successor,
                });
                st.cand = Cand::Trial {
                    policy,
                    plan: Box::new(plan),
                    trial: Box::new(trial),
                };
            }
            Err(StartRefusal::NodeBusy { .. }) => st.cand = Cand::Waiting(policy),
            Err(r) => fx.push(Effect::Reject {
                point: Some(point),
                id: Some(policy.id()),
                reason: r.reason_code(),
            }),
        }
    }

    /// Feed the Watch; returns whether it removed the incumbent.
    fn feed_watch(
        point: u16,
        st: &mut PointState,
        plan: &DecisionPlan,
        outcome: Outcome,
        fx: &mut Vec<Effect>,
    ) -> bool {
        let Some(inc) = st.incumbent.as_mut() else {
            return false;
        };
        if !plan.incumbent_contested() {
            return false;
        }
        let arm = match plan.decider {
            Decider::Rule if plan.watch_sampled => WatchArm::Control,
            Decider::Incumbent => WatchArm::Policy,
            _ => return false,
        };
        match inc.watch.observe(arm, outcome) {
            WatchStep::Removed => true,
            WatchStep::PeriodEnded { next_period } => {
                fx.push(Effect::WatchPeriod {
                    point,
                    id: inc.policy.id(),
                    period: next_period,
                });
                false
            }
            WatchStep::Running => false,
        }
    }

    fn feed_trial(st: &mut PointState, plan: &DecisionPlan, outcome: Outcome) {
        let Cand::Trial {
            plan: tp, trial, ..
        } = &mut st.cand
        else {
            return;
        };
        if !tp.deadline().in_trial(plan.index) {
            return;
        }
        let Some(cand) = plan.candidate else {
            return;
        };
        let sample = match plan.decider {
            Decider::Candidate => Some(LiveSample::Candidate {
                outcome,
                differs_from_incumbent: plan.incumbent.is_some_and(|i| i != cand),
            }),
            Decider::Rule if cand != plan.rule => Some(LiveSample::Rule(outcome)),
            Decider::Incumbent if plan.incumbent.is_some_and(|i| i != cand) => {
                Some(LiveSample::Incumbent(outcome))
            }
            _ => None,
        };
        if let Some(s) = sample {
            // A live trial never refuses a live sample.
            let _ = trial.observe_live(s);
        }
    }

    /// End the point's trial (verdict reached, deadline, or abort) through
    /// [`end_trial`], which releases the lock, and adopt on an "adopted"
    /// verdict. If `end_trial` hands the plan back, fail closed: reject
    /// with [`REASON_TRIAL_END_REFUSED`], publish no verdict and no reveal,
    /// adopt nothing, and leave the lock as it is.
    fn finish_trial(&mut self, point: u16, st: &mut PointState, fx: &mut Vec<Effect>) {
        let Cand::Trial {
            policy,
            plan,
            mut trial,
        } = std::mem::take(&mut st.cand)
        else {
            return;
        };
        let feedback = trial.expire();
        let trial_id = plan.trial_id();
        let reveal = match end_trial(*plan, &mut self.trial_state) {
            Ok(reveal) => reveal,
            // The plan does not hold this state's lock, so dropping it
            // releases nothing.
            Err(_plan) => {
                fx.push(Effect::Reject {
                    point: Some(point),
                    id: Some(policy.id()),
                    reason: REASON_TRIAL_END_REFUSED,
                });
                return;
            }
        };
        fx.push(Effect::TrialEnded {
            point,
            id: policy.id(),
            feedback,
            reveal,
        });
        if feedback.verdict != Verdict::Adopted {
            return;
        }
        let replaced = st.incumbent.take().map(|i| i.policy.id());
        let sampler = Sampler::new(&self.key, watch_id(&trial_id), SampleRate::LIVE);
        fx.push(Effect::Adopt {
            point,
            id: policy.id(),
            replaced,
            watch_commitment: sampler.commitment(),
        });
        st.incumbent = Some(Incumbent {
            policy,
            watch: Watch::new(),
            sampler,
        });
    }

    /// Watch removal: back to the fixed rule, cool the point and the table,
    /// end a successor trial.
    fn remove(&mut self, point: u16, st: &mut PointState, fx: &mut Vec<Effect>) {
        let Some(Incumbent {
            policy: p, sampler, ..
        }) = st.incumbent.take()
        else {
            return;
        };
        let cooling = self.trial_state.on_removal(self.tick, &p);
        fx.push(Effect::Remove {
            point,
            id: p.id(),
            cooling,
            watch_reveal: sampler.into_reveal(),
        });
        if matches!(st.cand, Cand::Trial { .. }) {
            self.finish_trial(point, st, fx);
        }
    }

    /// Bytes of the node's full state, for the replay test. Test builds
    /// only: it contains the running Trial and Watch sums.
    #[cfg(test)]
    pub(crate) fn state_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_u64(&mut out, self.epoch);
        put_u64(&mut out, self.tick);
        match self.trial_state.lock().holder() {
            Some((p, id)) => {
                out.push(1);
                put_u16(&mut out, p);
                out.extend_from_slice(&id.0);
            }
            None => out.push(0),
        }
        for (&point, st) in &self.points {
            put_u16(&mut out, point);
            self.encode_point(point, st, &mut out);
        }
        out
    }

    #[cfg(test)]
    fn encode_point(&self, point: u16, st: &PointState, out: &mut Vec<u8>) {
        put_u64(out, st.decisions);
        let cooling = self.trial_state.cooling();
        put_u32(out, cooling.removals(point));
        put_u32(out, index_u32(cooling.blocks_held(point)));
        match cooling.point_blocked(point, self.tick) {
            Ok(Some(span)) => {
                out.push(1);
                put_span(out, span);
            }
            Ok(None) => out.push(0),
            Err(_) => out.push(2),
        }
        out.push(self.trial_state.budget().used(point, self.epoch));
        match &st.incumbent {
            Some(inc) => {
                out.push(1);
                out.extend_from_slice(&inc.policy.id().0);
                out.extend_from_slice(&inc.sampler.commitment().0);
                inc.watch.encode_state(out);
            }
            None => out.push(0),
        }
        match &st.cand {
            Cand::Idle => out.push(0),
            Cand::Waiting(p) => {
                out.push(1);
                out.extend_from_slice(&p.id().0);
            }
            Cand::Shadow { policy, gate } => {
                out.push(2);
                out.extend_from_slice(&policy.id().0);
                put_u64(out, gate.fresh_from());
                put_u64(out, gate.contests());
                let drop = crate::shadow::ShadowVerdict::Drop;
                out.push(gate.verdict().map_or(0, |v| 1 + u8::from(v == drop)));
            }
            Cand::Trial {
                policy,
                plan,
                trial,
            } => {
                out.push(3);
                out.extend_from_slice(&policy.id().0);
                out.extend_from_slice(&plan.trial_id().0);
                out.extend_from_slice(&plan.commitment().0);
                put_u64(out, plan.epoch());
                put_u64(out, plan.deadline().first());
                trial.encode_state(out);
            }
        }
        put_u32(out, u32::try_from(st.pending.len()).unwrap_or(u32::MAX));
        for p in &st.pending {
            out.extend_from_slice(&p.id().0);
        }
        for e in self.admission.queue(point) {
            out.extend_from_slice(&e.id.0);
            out.extend_from_slice(&e.rank.0);
            put_u64(out, e.proposer);
        }
    }
}

/// Why [`replay`] refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayError {
    /// The node given has already handled events.
    NotFresh,
}

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("replay needs a fresh node")
    }
}

impl std::error::Error for ReplayError {}

/// Feed every event of `log` to `fresh` (a new node with the same
/// configuration, key and capability check) and return it with every
/// effect, in order.
///
/// # Errors
/// [`ReplayError::NotFresh`] if `fresh` has handled any event.
pub fn replay<C: CapabilityCheck>(
    mut fresh: Node<C>,
    log: &EventLog,
) -> Result<(Node<C>, Vec<Effect>), ReplayError> {
    if !fresh.log.is_empty() {
        return Err(ReplayError::NotFresh);
    }
    let mut effects = Vec::new();
    for e in log.events() {
        effects.extend(fresh.handle(e.clone()));
    }
    Ok((fresh, effects))
}

// ---- Encodings ----

fn put_u16(out: &mut Vec<u8>, x: u16) {
    out.extend_from_slice(&x.to_be_bytes());
}

fn put_u32(out: &mut Vec<u8>, x: u32) {
    out.extend_from_slice(&x.to_be_bytes());
}

fn put_u64(out: &mut Vec<u8>, x: u64) {
    out.extend_from_slice(&x.to_be_bytes());
}

fn put_opt_hash(out: &mut Vec<u8>, h: Option<Hash32>) {
    match h {
        Some(h) => {
            out.push(1);
            out.extend_from_slice(&h.0);
        }
        None => out.push(0),
    }
}

fn put_reveal(out: &mut Vec<u8>, r: &Reveal) {
    out.extend_from_slice(&r.trial_key);
    out.extend_from_slice(&r.trial_id.0);
    put_u32(out, r.rate.get());
}

fn put_span(out: &mut Vec<u8>, s: CoolingSpan) {
    put_u64(out, s.start());
    put_u64(out, s.ticks());
}

fn put_outcome(out: &mut Vec<u8>, o: Outcome) {
    match o {
        Outcome::Value(v) => {
            out.push(0);
            out.extend_from_slice(&v.to_be_bytes());
        }
        Outcome::Timeout => out.push(1),
    }
}

fn index_u32(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

impl Effect {
    /// Append the canonical bytes of this effect.
    pub fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Effect::Admitted { point, id } => {
                out.push(0);
                put_u16(out, *point);
                out.extend_from_slice(&id.0);
            }
            Effect::Reject { point, id, reason } => {
                out.push(1);
                match point {
                    Some(p) => {
                        out.push(1);
                        put_u16(out, *p);
                    }
                    None => out.push(0),
                }
                put_opt_hash(out, *id);
                out.push(u8::try_from(reason.len()).unwrap_or(u8::MAX));
                out.extend_from_slice(reason.as_bytes());
            }
            Effect::StartShadow {
                point,
                id,
                first_decision,
            } => {
                out.push(2);
                put_u16(out, *point);
                out.extend_from_slice(&id.0);
                put_u64(out, *first_decision);
            }
            Effect::StartTrial {
                point,
                id,
                trial_id,
                public,
                adopt_z_hundredths,
                successor,
            } => {
                out.push(3);
                put_u16(out, *point);
                out.extend_from_slice(&id.0);
                out.extend_from_slice(&trial_id.0);
                put_u16(out, public.point);
                put_u64(out, public.epoch);
                out.push(public.ordinal);
                out.extend_from_slice(&public.policy_id.0);
                put_u64(out, public.first);
                out.extend_from_slice(&public.commitment.0);
                put_u16(out, *adopt_z_hundredths);
                out.push(u8::from(*successor));
            }
            Effect::TrialEnded {
                point,
                id,
                feedback,
                reveal,
            } => {
                out.push(4);
                put_u16(out, *point);
                out.extend_from_slice(&id.0);
                out.push(feedback.verdict.code());
                put_u32(out, feedback.n);
                put_reveal(out, reveal);
            }
            Effect::Adopt {
                point,
                id,
                replaced,
                watch_commitment,
            } => {
                out.push(5);
                put_u16(out, *point);
                out.extend_from_slice(&id.0);
                put_opt_hash(out, *replaced);
                out.extend_from_slice(&watch_commitment.0);
            }
            Effect::Remove {
                point,
                id,
                cooling,
                watch_reveal,
            } => {
                out.push(6);
                put_u16(out, *point);
                out.extend_from_slice(&id.0);
                put_span(out, cooling.point);
                put_span(out, cooling.table);
                put_reveal(out, watch_reveal);
            }
            Effect::WatchPeriod { point, id, period } => {
                out.push(7);
                put_u16(out, *point);
                out.extend_from_slice(&id.0);
                put_u32(out, *period);
            }
            Effect::Picked {
                point,
                decision,
                chosen,
                decider,
                contested,
                sampled,
            } => {
                out.push(8);
                put_u16(out, *point);
                put_u64(out, *decision);
                match chosen {
                    Some(i) => {
                        out.push(1);
                        put_u32(out, index_u32(*i));
                    }
                    None => out.push(0),
                }
                out.push(decider.code());
                out.push(u8::from(*contested));
                out.push(u8::from(*sampled));
            }
            Effect::BandRefused { point, decision } => {
                out.push(9);
                put_u16(out, *point);
                put_u64(out, *decision);
            }
        }
    }
}

/// The canonical bytes of an effect sequence.
#[must_use]
pub fn encode_effects(effects: &[Effect]) -> Vec<u8> {
    let mut out = Vec::new();
    for e in effects {
        e.encode(&mut out);
    }
    out
}

/// Every input event, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventLog {
    events: Vec<Event>,
}

/// Why [`EventLog::decode`] refused its input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogDecodeError {
    /// Wrong magic bytes or version.
    BadHeader,
    /// The input ended early.
    Truncated,
    /// An unknown event or outcome tag.
    BadTag,
    /// A feature index outside the input space.
    BadFeatures,
    /// Bytes left after the last event.
    TrailingBytes,
}

impl std::fmt::Display for LogDecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            LogDecodeError::BadHeader => "bad_header",
            LogDecodeError::Truncated => "truncated",
            LogDecodeError::BadTag => "bad_tag",
            LogDecodeError::BadFeatures => "bad_features",
            LogDecodeError::TrailingBytes => "trailing_bytes",
        };
        f.write_str(s)
    }
}

impl std::error::Error for LogDecodeError {}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], LogDecodeError> {
        if self.bytes.len() < n {
            return Err(LogDecodeError::Truncated);
        }
        let (head, rest) = self.bytes.split_at(n);
        self.bytes = rest;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], LogDecodeError> {
        let mut a = [0u8; N];
        a.copy_from_slice(self.take(N)?);
        Ok(a)
    }

    fn u8(&mut self) -> Result<u8, LogDecodeError> {
        Ok(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> Result<u16, LogDecodeError> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    fn u32(&mut self) -> Result<u32, LogDecodeError> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    fn u64(&mut self) -> Result<u64, LogDecodeError> {
        Ok(u64::from_be_bytes(self.array()?))
    }

    fn i64(&mut self) -> Result<i64, LogDecodeError> {
        Ok(i64::from_be_bytes(self.array()?))
    }

    fn len(&mut self) -> Result<usize, LogDecodeError> {
        usize::try_from(self.u32()?).map_err(|_| LogDecodeError::Truncated)
    }
}

impl EventLog {
    /// A log of these events.
    #[must_use]
    pub fn from_events(events: Vec<Event>) -> Self {
        Self { events }
    }

    /// The events, in order.
    #[must_use]
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Number of events.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Whether the log is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// The canonical bytes: magic `CXEL`, version 1, event count (u64),
    /// then each event (big-endian integers).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(LOG_MAGIC);
        out.push(LOG_VERSION);
        put_u64(&mut out, self.events.len() as u64);
        for e in &self.events {
            encode_event(e, &mut out);
        }
        out
    }

    /// Strict inverse of [`Self::encode`].
    ///
    /// # Errors
    /// A [`LogDecodeError`] for anything [`Self::encode`] would not produce.
    pub fn decode(bytes: &[u8]) -> Result<Self, LogDecodeError> {
        let mut r = Reader { bytes };
        if r.take(4)? != LOG_MAGIC || r.u8()? != LOG_VERSION {
            return Err(LogDecodeError::BadHeader);
        }
        let count = r.u64()?;
        let mut events = Vec::new();
        for _ in 0..count {
            events.push(decode_event(&mut r)?);
        }
        if !r.bytes.is_empty() {
            return Err(LogDecodeError::TrailingBytes);
        }
        Ok(Self { events })
    }
}

fn encode_event(e: &Event, out: &mut Vec<u8>) {
    match e {
        Event::Proposal(bytes) => {
            out.push(0);
            put_u32(out, index_u32(bytes.len()));
            out.extend_from_slice(bytes);
        }
        Event::Decision(d) => {
            out.push(1);
            put_u16(out, d.point);
            put_u32(out, index_u32(d.candidates.len()));
            for c in &d.candidates {
                put_u32(out, c.id);
                put_u32(out, index_u32(c.features.index()));
            }
            out.extend_from_slice(&d.margin.to_be_bytes());
            put_outcome(out, d.outcome);
        }
        Event::Tick { epoch, tick } => {
            out.push(2);
            put_u64(out, *epoch);
            put_u64(out, *tick);
        }
    }
}

fn decode_event(r: &mut Reader<'_>) -> Result<Event, LogDecodeError> {
    match r.u8()? {
        0 => {
            let n = r.len()?;
            Ok(Event::Proposal(r.take(n)?.to_vec()))
        }
        1 => {
            let point = r.u16()?;
            let n = r.len()?;
            if r.bytes.len() / 8 < n {
                return Err(LogDecodeError::Truncated);
            }
            let mut candidates = Vec::with_capacity(n);
            for _ in 0..n {
                let id = r.u32()?;
                let idx = usize::try_from(r.u32()?).map_err(|_| LogDecodeError::BadFeatures)?;
                let features = Features::from_index(idx).ok_or(LogDecodeError::BadFeatures)?;
                candidates.push(Candidate { id, features });
            }
            let margin = r.i64()?;
            let outcome = match r.u8()? {
                0 => Outcome::Value(r.i64()?),
                1 => Outcome::Timeout,
                _ => return Err(LogDecodeError::BadTag),
            };
            Ok(Event::Decision(Decision {
                point,
                candidates,
                margin,
                outcome,
            }))
        }
        2 => Ok(Event::Tick {
            epoch: r.u64()?,
            tick: r.u64()?,
        }),
        _ => Err(LogDecodeError::BadTag),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admission::CapabilityFailure;
    use crate::lifecycle_gate::{audit_trial, derive_trial_id};
    use crate::proposal::{Kind, Origin, Proposal};
    use crate::repair::repair;
    use crate::shadow::{SHADOW_WINDOW, TRIAL_DEADLINE_DECISIONS};
    use crate::steps44::Steps44;
    use crate::trial::LOOKS;
    use policy_poc::rng::SplitMix64;
    use policy_poc::{Feature, PointsTable, Scorer, INPUT_SPACE, QUANT};
    use std::collections::{BTreeMap, BTreeSet};

    const LOCAL: u64 = 1;
    const MARGIN: i64 = 40 * QUANT;

    /// Test capability check: the "signature" is a public hash of the
    /// proposer and the unsigned bytes. Not a signature scheme.
    #[derive(Debug, Clone, Copy, Default)]
    struct TestCap;

    fn sig(proposer: u64, unsigned: &[u8]) -> Vec<u8> {
        let mut h = domain_hasher(b"node-test-sig");
        h.update(&proposer.to_be_bytes());
        h.update(unsigned);
        h.finish().0.to_vec()
    }

    impl CapabilityCheck for TestCap {
        fn verify(&self, p: &Proposal, unsigned: &[u8]) -> Result<(), CapabilityFailure> {
            if p.signature == sig(p.proposer, unsigned) {
                Ok(())
            } else {
                Err(CapabilityFailure::BadSignature)
            }
        }
    }

    fn proposal_bytes(table: &PointsTable, proposer: u64, point: u16) -> Vec<u8> {
        let mut p = Proposal {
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
            proposer,
            signature: Vec::new(),
        };
        p.signature = sig(proposer, &p.unsigned_bytes().unwrap());
        p.encode().unwrap()
    }

    fn new_node() -> Node<TestCap> {
        let cfg = NodeConfig {
            local_node: LOCAL,
            admission: AdmissionConfig::with_key(Hash32([9; 32])),
        };
        Node::new(cfg, TestCap, NodeKey::from_bytes([4; 32]).unwrap()).unwrap()
    }

    /// The fixed rule's steps with the rtt and loss steps replaced.
    fn weighted(rtt_quanta: i64, loss_quanta: i64) -> PointsTable {
        let mut t = Steps44::fixed_rule().table;
        for s in t.steps.of_mut(Feature::Rtt) {
            *s = -rtt_quanta * QUANT;
        }
        for s in t.steps.of_mut(Feature::Loss) {
            *s = -loss_quanta * QUANT;
        }
        t
    }

    /// Cares about loss more than the rule does: good in `World::Loss`.
    fn loss_heavy() -> PointsTable {
        weighted(4, 40)
    }

    /// Cares about rtt more than the rule does: bad in `World::Loss`.
    fn rtt_heavy() -> PointsTable {
        weighted(40, 1)
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum World {
        /// Loss matters far more than rtt.
        Loss,
        /// Rtt matters far more than loss.
        Rtt,
    }

    impl World {
        fn flip(self) -> Self {
            match self {
                World::Loss => World::Rtt,
                World::Rtt => World::Loss,
            }
        }

        fn outcome(self, f: Features, rng: &mut SplitMix64) -> Outcome {
            if rng.below(300) == 0 {
                return Outcome::Timeout;
            }
            let (rtt, loss) = (i64::from(f.rtt()), i64::from(f.loss()));
            let quality = match self {
                World::Loss => -(rtt + 8 * loss),
                World::Rtt => -(8 * rtt + loss),
            };
            Outcome::Value(40_000 + 300 * quality + rng.below(3_001) as i64 - 1_500)
        }
    }

    fn random_candidates(rng: &mut SplitMix64) -> Vec<Candidate> {
        let n = 2 + rng.below(6) as u32;
        (0..n)
            .map(|id| Candidate {
                id,
                features: Features::from_index(rng.below(INPUT_SPACE as u64) as usize).unwrap(),
            })
            .collect()
    }

    fn rule_pick(cands: &[Candidate], margin: i64) -> Option<usize> {
        band_pick(&FixedRule, None::<&FixedRule>, cands, margin).chosen
    }

    /// Drives a node with a simulated world and checks the invariants on
    /// every effect.
    struct Sim {
        node: Node<TestCap>,
        rng: SplitMix64,
        world: BTreeMap<u16, World>,
        checker: Checker,
        effects: Vec<Effect>,
    }

    impl Sim {
        fn new(seed: u64) -> Self {
            Self {
                node: new_node(),
                rng: SplitMix64::new(seed),
                world: BTreeMap::new(),
                checker: Checker::default(),
                effects: Vec::new(),
            }
        }

        fn world(&self, point: u16) -> World {
            self.world.get(&point).copied().unwrap_or(World::Loss)
        }

        fn apply(&mut self, event: Event, decision: Option<&Decision>) -> Vec<Effect> {
            let fx = self.node.handle(event);
            for e in &fx {
                self.checker.check(e, decision, &self.node);
            }
            assert_eq!(
                self.node.live_trial().map(|t| t.1),
                self.checker.live.map(|t| t.1)
            );
            self.effects.extend(fx.iter().cloned());
            fx
        }

        fn decide(&mut self, point: u16) -> Vec<Effect> {
            let cands = random_candidates(&mut self.rng);
            let margin = match self.rng.below(10) {
                0 => 0,
                1 => -(self.rng.below(1_000) as i64),
                _ => MARGIN,
            };
            let preview = self.node.preview(point, &cands, margin);
            let world = self.world(point);
            let outcome = match preview.chosen {
                Some(i) => world.outcome(cands[i].features, &mut self.rng),
                None => Outcome::Timeout,
            };
            let d = Decision {
                point,
                candidates: cands,
                margin,
                outcome,
            };
            let fx = self.apply(Event::Decision(d.clone()), Some(&d));
            let picked = fx.iter().find_map(|e| match e {
                Effect::Picked {
                    chosen, decider, ..
                } => Some((*chosen, *decider)),
                _ => None,
            });
            assert_eq!(picked, Some((preview.chosen, preview.decider)));
            fx
        }

        fn propose(&mut self, table: &PointsTable, proposer: u64, point: u16) -> Vec<Effect> {
            self.apply(
                Event::Proposal(proposal_bytes(table, proposer, point)),
                None,
            )
        }

        fn tick(&mut self, epochs: u64, ticks: u64) {
            let (e, t) = (self.node.epoch() + epochs, self.node.tick() + ticks);
            self.checker.epoch = e;
            self.apply(Event::Tick { epoch: e, tick: t }, None);
        }

        /// Decide at `point` until an effect matches, at most `limit` times.
        fn until(&mut self, point: u16, limit: usize, f: impl Fn(&Effect) -> bool) -> Effect {
            for _ in 0..limit {
                if let Some(e) = self.decide(point).into_iter().find(|e| f(e)) {
                    return e;
                }
            }
            panic!("no matching effect within {limit} decisions");
        }
    }

    /// Invariants (a) to (d) and (f), checked on each effect as it appears.
    #[derive(Default)]
    struct Checker {
        epoch: u64,
        live: Option<(u16, Hash32)>,
        starts: BTreeMap<(u64, u16), u32>,
        admitted: BTreeSet<Hash32>,
        shadow_first: BTreeMap<(u16, Hash32), u64>,
        trial: BTreeMap<u16, (Hash32, u64)>,
        publics: BTreeMap<u16, TrialPublic>,
        adopted_verdict: BTreeSet<(u16, Hash32)>,
        since_removal: BTreeMap<u16, bool>,
        trial_after_removal: BTreeSet<u16>,
        point_cooling: BTreeMap<u16, CoolingSpan>,
        reentries: u32,
        adoptions: u32,
        removals: u32,
        verdicts: [u32; 3],
        policy_picks: u64,
        successor_trials: u32,
    }

    impl Checker {
        fn check<C>(&mut self, e: &Effect, d: Option<&Decision>, node: &Node<C>)
        where
            C: CapabilityCheck,
        {
            match e {
                Effect::Admitted { id, .. } => {
                    self.admitted.insert(*id);
                }
                Effect::Reject { reason, .. } => {
                    // The fail-closed paths are never taken in normal runs.
                    assert_ne!(*reason, REASON_SHADOW_OUT_OF_ORDER);
                    assert_ne!(*reason, REASON_TRIAL_END_REFUSED);
                }
                Effect::StartShadow {
                    point,
                    id,
                    first_decision,
                } => {
                    assert!(self.admitted.contains(id));
                    self.assert_point_free(*point, node.tick());
                    self.shadow_first.insert((*point, *id), *first_decision);
                }
                Effect::StartTrial {
                    point,
                    id,
                    trial_id,
                    public,
                    successor,
                    ..
                } => {
                    // The public record names this trial.
                    assert_eq!((public.point, public.policy_id), (*point, *id));
                    assert_eq!(public.epoch, self.epoch);
                    let derived = derive_trial_id(
                        public.point,
                        public.epoch,
                        public.ordinal,
                        &public.policy_id,
                        public.first,
                    );
                    assert_eq!(derived, *trial_id);
                    self.publics.insert(*point, *public);
                    // (b) one live trial per node; at most 4 per point per epoch.
                    assert_eq!(self.live, None);
                    self.live = Some((*point, *trial_id));
                    let n = self.starts.entry((self.epoch, *point)).or_default();
                    *n += 1;
                    assert!(*n <= 4);
                    assert!(node.trials_this_epoch(*point) <= 4);
                    // (c) shadow first, over a full window.
                    let first = self.shadow_first[&(*point, *id)];
                    let seen = node.point_view(*point).decisions;
                    assert!(seen >= first + SHADOW_WINDOW, "{seen} {first}");
                    // The trial starts at the current decision.
                    self.trial.insert(*point, (*id, seen));
                    // (d) no trial starts inside a removal's point block.
                    self.assert_point_free(*point, node.tick());
                    if self.since_removal.get(point) == Some(&true) {
                        self.trial_after_removal.insert(*point);
                        self.reentries += 1;
                    }
                    self.successor_trials += u32::from(*successor);
                }
                Effect::TrialEnded {
                    point,
                    id,
                    feedback,
                    reveal,
                } => {
                    assert_eq!(self.live.map(|l| l.0), Some(*point));
                    self.live = None;
                    // The reveal opens the published record (an empty log
                    // checks the trial id and the commitment).
                    let public = self.publics.remove(point).unwrap();
                    assert!(audit_trial(&public, reveal, &[]));
                    // (f) only a coarse verdict and n.
                    let Feedback { verdict, n } = *feedback;
                    match verdict {
                        Verdict::Adopted => {
                            assert!(n >= 64 && LOOKS.contains(&n));
                            self.adopted_verdict.insert((*point, *id));
                        }
                        Verdict::StoppedWorse => assert!(LOOKS.contains(&n)),
                        Verdict::NotAdopted => assert!(n <= 4_096),
                    }
                    self.verdicts[usize::from(verdict.code())] += 1;
                    self.trial.remove(point);
                }
                Effect::Adopt { point, id, .. } => {
                    // (c) admission, shadow and an adopting trial came first.
                    assert!(self.admitted.contains(id));
                    assert!(self.shadow_first.contains_key(&(*point, *id)));
                    assert!(self.adopted_verdict.remove(&(*point, *id)));
                    self.since_removal.insert(*point, false);
                    self.trial_after_removal.remove(point);
                    self.adoptions += 1;
                }
                Effect::Remove { point, cooling, .. } => {
                    // A removal cools the whole point from the current tick,
                    // and the table at least as long.
                    assert!(cooling.point.covers(node.tick()));
                    assert!(cooling.table.ticks() >= cooling.point.ticks());
                    self.point_cooling.insert(*point, cooling.point);
                    self.since_removal.insert(*point, true);
                    self.trial_after_removal.remove(point);
                    self.removals += 1;
                }
                Effect::Picked {
                    point,
                    decision,
                    chosen,
                    decider,
                    ..
                } => self.check_pick(*point, *decision, *chosen, *decider, d),
                _ => {}
            }
        }

        fn assert_point_free(&self, point: u16, tick: u64) {
            if let Some(span) = self.point_cooling.get(&point) {
                assert!(!span.covers(tick), "point {point} cooling at {tick}");
            }
        }

        fn check_pick(
            &mut self,
            point: u16,
            decision: u64,
            chosen: Option<usize>,
            decider: Decider,
            d: Option<&Decision>,
        ) {
            let d = d.unwrap();
            let rule = rule_pick(&d.candidates, d.margin);
            if decider == Decider::Rule {
                assert_eq!(chosen, rule);
            } else {
                // (a) the Band bound for every pick under a policy.
                self.policy_picks += 1;
                let score = |i: usize| FixedRule.score(d.candidates[i].features);
                let best = (0..d.candidates.len()).map(score).max().unwrap();
                let got = score(chosen.unwrap());
                assert!(got >= best.saturating_sub(d.margin.max(0)));
            }
            if decider == Decider::Candidate {
                // Fresh samples only: after the shadow window.
                let (_, fresh) = self.trial[&point];
                assert!(decision >= fresh);
            }
            // (d) after a removal: the rule decides, except samples of a
            // live trial started after the removal, which cannot start
            // before the removal's point block ends (checked at its start).
            if self.since_removal.get(&point) == Some(&true) {
                assert_ne!(decider, Decider::Incumbent);
                if decider == Decider::Candidate {
                    assert!(self.trial_after_removal.contains(&point));
                }
            }
        }
    }

    /// Proposed tables: two good in the starting world, two bad, the rule
    /// itself (never contests, so its shadow drops it), and `random`
    /// repaired random tables. A random table is often close to the rule,
    /// so its trial can run to the last look or the deadline and hold the
    /// node's one trial slot for the rest of a short sequence; the default
    /// run uses none and the large run uses two.
    fn pool(rng: &mut SplitMix64, random: usize) -> Vec<PointsTable> {
        let mut out = vec![
            loss_heavy(),
            weighted(2, 30),
            rtt_heavy(),
            weighted(30, 3),
            Steps44::fixed_rule().table,
        ];
        for _ in 0..random {
            let mut t = PointsTable::zero();
            for f in Feature::ALL {
                for s in t.steps.of_mut(f) {
                    *s = rng.below(8_001) as i64 - 4_000;
                }
            }
            out.push(repair(&t));
        }
        out
    }

    /// Decisions at a point between changes of its world.
    const WORLD_PERIOD: u64 = 9_000;

    /// One random sequence. Admission's dense expansion dominates the cost
    /// in debug builds, so proposals are kept sparse and mostly local.
    fn run_sequence(seed: u64, events: usize, random_tables: usize) -> Sim {
        let mut sim = Sim::new(seed);
        let mut rng = SplitMix64::new(seed ^ 0x5EED);
        let tables = pool(&mut rng, random_tables);
        for _ in 0..events {
            let point = 1 + rng.below(2) as u16;
            match rng.below(10_000) {
                0..=9 => {
                    let k = rng.below(tables.len() as u64) as usize;
                    let proposer = if rng.below(4) == 0 {
                        2 + rng.below(3)
                    } else {
                        LOCAL
                    };
                    sim.propose(&tables[k], proposer, point);
                }
                10..=12 => sim.tick(1, 1 + rng.below(2)),
                _ => {
                    let seen = sim.node.point_view(point).decisions;
                    if seen > 0 && seen % WORLD_PERIOD == 0 {
                        let w = sim.world(point).flip();
                        sim.world.insert(point, w);
                    }
                    sim.decide(point);
                }
            }
        }
        sim
    }

    fn assert_replays(sim: &Sim) {
        let bytes = sim.node.log().encode();
        let log = EventLog::decode(&bytes).unwrap();
        assert_eq!(&log, sim.node.log());
        let (again, fx) = replay(new_node(), &log).unwrap();
        assert_eq!(encode_effects(&fx), encode_effects(&sim.effects));
        assert_eq!(fx, sim.effects);
        assert_eq!(again.state_bytes(), sim.node.state_bytes());
        // Cooling blocks, removed-policy history, budgets and lock.
        assert_eq!(again.trial_state(), sim.node.trial_state());
    }

    fn invariants_over(seeds: std::ops::Range<u64>, events: usize, random_tables: usize) {
        let mut total = Checker::default();
        for seed in seeds {
            let sim = run_sequence(seed, events, random_tables);
            let mut tally: BTreeMap<&str, u32> = BTreeMap::new();
            for k in kinds(&sim.effects) {
                *tally.entry(k).or_default() += 1;
            }
            println!("seed {seed}: {tally:?}");
            // (e) replay determinism.
            assert_replays(&sim);
            let c = &sim.checker;
            total.adoptions += c.adoptions;
            total.removals += c.removals;
            total.reentries += c.reentries;
            total.policy_picks += c.policy_picks;
            total.successor_trials += c.successor_trials;
            for i in 0..3 {
                total.verdicts[i] += c.verdicts[i];
            }
        }
        println!(
            "adoptions {} removals {} trials after a removal {} verdicts (stopped, \
             not adopted, adopted) {:?} successor trials {} policy picks {}",
            total.adoptions,
            total.removals,
            total.reentries,
            total.verdicts,
            total.successor_trials,
            total.policy_picks
        );
        // The invariants were exercised, not vacuous.
        assert!(total.adoptions > 0 && total.removals > 0 && total.verdicts[0] > 0);
        assert!(total.policy_picks > 0);
    }

    /// Invariants (a) to (f), tested (not proved) over seeded random event
    /// sequences: proposals from four proposers at two points, epoch ticks,
    /// world changes that turn adopted policies bad, and decisions.
    #[test]
    fn invariants_over_random_sequences() {
        invariants_over(0..4, 30_000, 0);
    }

    /// The same, larger, with random repaired tables too. Run with
    /// `--release -- --ignored`.
    #[test]
    #[ignore]
    fn invariants_over_random_sequences_large() {
        invariants_over(100..140, 120_000, 2);
    }

    fn kinds(fx: &[Effect]) -> Vec<&'static str> {
        fx.iter()
            .filter_map(|e| match e {
                Effect::Admitted { .. } => Some("admitted"),
                Effect::Reject { reason, .. } => Some(*reason),
                Effect::StartShadow { .. } => Some("shadow"),
                Effect::StartTrial { .. } => Some("trial"),
                Effect::TrialEnded { feedback, .. } => Some(match feedback.verdict {
                    Verdict::Adopted => "ended_adopted",
                    Verdict::StoppedWorse => "ended_stopped",
                    Verdict::NotAdopted => "ended_not_adopted",
                }),
                Effect::Adopt { .. } => Some("adopt"),
                Effect::Remove { .. } => Some("remove"),
                _ => None,
            })
            .collect()
    }

    /// The whole path at one point: admission, shadow, trial, adoption,
    /// removal by the Watch, cooling, and re-entry only through admission,
    /// shadow and a fresh live trial.
    #[test]
    fn lifecycle_adopt_remove_cool_reenter() {
        let mut sim = Sim::new(11);
        let fx = sim.propose(&loss_heavy(), LOCAL, 1);
        assert_eq!(kinds(&fx), ["admitted", "shadow"]);
        assert_eq!(sim.node.point_view(1).phase, Phase::Shadow);
        sim.until(1, 5_000, |e| matches!(e, Effect::StartTrial { .. }));
        assert_eq!(sim.node.point_view(1).phase, Phase::Trial);
        sim.until(1, 20_000, |e| matches!(e, Effect::Adopt { .. }));
        let view = sim.node.point_view(1);
        assert_eq!(view.phase, Phase::Adopted);
        assert_eq!(sim.node.live_trial(), None);

        // The world changes; the Watch removes the policy.
        sim.world.insert(1, World::Rtt);
        let removal = sim.until(1, 20_000, |e| matches!(e, Effect::Remove { .. }));
        let Effect::Remove { cooling, .. } = removal else {
            unreachable!()
        };
        // The whole point and the table, both for 7 ticks at a first removal.
        assert_eq!(cooling.point.start(), sim.node.tick());
        assert_eq!(cooling.point.until(), Some(sim.node.tick() + 7));
        assert_eq!(cooling.table, cooling.point);
        assert_eq!(sim.node.point_view(1).phase, Phase::Rule);
        for _ in 0..500 {
            let fx = sim.decide(1);
            assert!(fx.iter().any(|e| matches!(
                e,
                Effect::Picked {
                    decider: Decider::Rule,
                    ..
                }
            )));
        }

        // Same bytes again: admission's dedup refuses them.
        let fx = sim.propose(&loss_heavy(), LOCAL, 1);
        assert_eq!(kinds(&fx), ["duplicate_id"]);
        // Past admission's dedup but inside cooling: blocked before shadow,
        // and so is any other table at the point (point-wide cooling).
        sim.tick(8, 1);
        let fx = sim.propose(&loss_heavy(), LOCAL, 1);
        assert_eq!(kinds(&fx), ["admitted", "point_cooling"]);
        let fx = sim.propose(&rtt_heavy(), 2, 1);
        assert_eq!(kinds(&fx), ["admitted", "point_cooling"]);
        // Another point is not cooling.
        let fx = sim.propose(&rtt_heavy(), LOCAL, 2);
        assert_eq!(kinds(&fx), ["admitted", "shadow"]);
        // After cooling and dedup: only a new shadow and trial.
        sim.tick(8, 7);
        let fx = sim.propose(&loss_heavy(), LOCAL, 1);
        assert_eq!(kinds(&fx), ["admitted", "shadow"]);
        let mut seen = vec![];
        for _ in 0..30_000 {
            seen.extend(kinds(&sim.decide(1)));
            if seen.iter().any(|k| k.starts_with("ended_")) {
                break;
            }
        }
        assert_eq!(seen[0], "trial");
        assert!(!seen.contains(&"adopt"), "{seen:?}");
        assert_eq!(sim.node.point_view(1).incumbent, None);
    }

    /// Q10: with good candidates at two points, the second point waits for
    /// the node lock before it even starts its shadow.
    #[test]
    fn one_live_trial_across_points() {
        let mut sim = Sim::new(12);
        sim.propose(&loss_heavy(), LOCAL, 1);
        for _ in 0..SHADOW_WINDOW {
            sim.decide(1);
        }
        assert_eq!(sim.node.point_view(1).phase, Phase::Trial);
        let fx = sim.propose(&loss_heavy(), LOCAL, 2);
        assert_eq!(kinds(&fx), ["admitted"]);
        assert_eq!(sim.node.point_view(2).phase, Phase::Rule);
        assert!(sim.node.point_view(2).candidate.is_some());
        for _ in 0..200 {
            sim.decide(2);
        }
        assert_eq!(sim.node.point_view(2).phase, Phase::Rule);
        sim.until(1, 20_000, |e| matches!(e, Effect::TrialEnded { .. }));
        let fx = sim.decide(2);
        assert_eq!(kinds(&fx)[0], "shadow");
    }

    /// A successor trial keeps the incumbent deciding and, when it adopts,
    /// replaces it.
    #[test]
    fn successor_trial_runs_beside_the_incumbent() {
        let mut sim = Sim::new(13);
        sim.world.insert(1, World::Rtt);
        sim.propose(&rtt_heavy(), LOCAL, 1);
        sim.until(1, 30_000, |e| matches!(e, Effect::Adopt { .. }));
        let first = sim.node.point_view(1).incumbent.unwrap();
        sim.propose(&weighted(30, 3), 2, 1);
        let start = sim.until(1, 5_000, |e| matches!(e, Effect::StartTrial { .. }));
        assert!(matches!(
            start,
            Effect::StartTrial {
                successor: true,
                ..
            }
        ));
        let mut incumbent_picks = 0;
        let mut ended = None;
        for _ in 0..40_000 {
            for e in sim.decide(1) {
                match e {
                    Effect::Picked {
                        decider: Decider::Incumbent,
                        ..
                    } => incumbent_picks += 1,
                    Effect::TrialEnded { feedback, .. } => ended = Some(feedback),
                    Effect::Adopt { replaced, .. } => assert_eq!(replaced, Some(first)),
                    _ => {}
                }
            }
            if ended.is_some() {
                break;
            }
        }
        assert!(ended.is_some());
        assert!(incumbent_picks > 0);
    }

    /// One decision straight to the node (bypassing the `Sim` checker).
    fn raw_decide(node: &mut Node<TestCap>, rng: &mut SplitMix64, point: u16) -> Vec<Effect> {
        let candidates = random_candidates(rng);
        let preview = node.preview(point, &candidates, MARGIN);
        let outcome = match preview.chosen {
            Some(i) => World::Loss.outcome(candidates[i].features, rng),
            None => Outcome::Timeout,
        };
        node.handle(Event::Decision(Decision {
            point,
            candidates,
            margin: MARGIN,
            outcome,
        }))
    }

    /// The shadow gate takes only the next decision index. If the node's
    /// index and the gate's ever disagreed, the shadowed policy is dropped
    /// (`shadow_out_of_order`) and no trial starts.
    #[test]
    fn shadow_out_of_order_fails_closed() {
        let mut node = new_node();
        let fx = node.handle(Event::Proposal(proposal_bytes(&loss_heavy(), LOCAL, 1)));
        assert_eq!(kinds(&fx), ["admitted", "shadow"]);
        let mut rng = SplitMix64::new(21);
        for _ in 0..10 {
            raw_decide(&mut node, &mut rng, 1);
        }
        // Skip one index behind the gate's back.
        node.points.get_mut(&1).unwrap().decisions += 1;
        let fx = raw_decide(&mut node, &mut rng, 1);
        assert_eq!(kinds(&fx), [REASON_SHADOW_OUT_OF_ORDER]);
        assert_eq!(node.point_view(1).phase, Phase::Rule);
        assert_eq!(node.point_view(1).candidate, None);
        for _ in 0..SHADOW_WINDOW {
            let fx = raw_decide(&mut node, &mut rng, 1);
            assert!(kinds(&fx).is_empty(), "{fx:?}");
        }
        assert_eq!(node.live_trial(), None);
    }

    /// If `end_trial` hands the plan back (the node's state does not hold
    /// the trial's lock), the node fails closed: `trial_end_refused`, no
    /// verdict, no reveal, no adoption, and the state's lock untouched.
    #[test]
    fn trial_end_refused_fails_closed() {
        let mut sim = Sim::new(22);
        sim.propose(&loss_heavy(), LOCAL, 1);
        sim.until(1, 5_000, |e| matches!(e, Effect::StartTrial { .. }));
        let mut node = sim.node;
        // Another node's state: its lock is free, not held by this trial.
        node.trial_state = NodeTrialState::new();
        let mut rng = SplitMix64::new(23);
        let mut seen = Vec::new();
        for _ in 0..(TRIAL_DEADLINE_DECISIONS + 10) {
            let fx = raw_decide(&mut node, &mut rng, 1);
            seen.extend(kinds(&fx));
            if node.point_view(1).phase != Phase::Trial {
                break;
            }
        }
        assert_eq!(seen, [REASON_TRIAL_END_REFUSED], "{seen:?}");
        assert_eq!(node.point_view(1).phase, Phase::Rule);
        assert_eq!(node.point_view(1).incumbent, None);
        assert_eq!(node.trial_state(), &NodeTrialState::new());
    }

    #[test]
    fn bad_bytes_rejected_with_reason() {
        let mut sim = Sim::new(14);
        let fx = sim.apply(Event::Proposal(vec![1, 2, 3]), None);
        assert_eq!(kinds(&fx), ["malformed"]);
        let mut bytes = proposal_bytes(&loss_heavy(), LOCAL, 1);
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        let fx = sim.apply(Event::Proposal(bytes), None);
        assert_eq!(kinds(&fx), ["bad_signature"]);
        assert_eq!(sim.node.point_view(1).phase, Phase::Rule);
    }

    /// (d) and the policy-free state restored: after removal, the point's
    /// view and its picks are what they were before the first adoption.
    #[test]
    fn removal_restores_the_policy_free_point() {
        let mut sim = Sim::new(15);
        let before = sim.node.point_view(1);
        sim.propose(&loss_heavy(), LOCAL, 1);
        sim.until(1, 30_000, |e| matches!(e, Effect::Adopt { .. }));
        sim.world.insert(1, World::Rtt);
        sim.until(1, 30_000, |e| matches!(e, Effect::Remove { .. }));
        let after = sim.node.point_view(1);
        assert_eq!(
            (
                after.phase,
                after.incumbent,
                after.candidate,
                after.watch_period
            ),
            (
                before.phase,
                before.incumbent,
                before.candidate,
                before.watch_period
            )
        );
        let mut rng = SplitMix64::new(77);
        for _ in 0..2_000 {
            let c = random_candidates(&mut rng);
            let p = sim.node.preview(1, &c, MARGIN);
            assert_eq!(p.decider, Decider::Rule);
            assert_eq!(p.chosen, rule_pick(&c, MARGIN));
        }
    }

    #[test]
    fn replay_needs_a_fresh_node_and_log_decoding_is_strict() {
        let mut sim = Sim::new(16);
        sim.propose(&loss_heavy(), LOCAL, 1);
        for _ in 0..300 {
            sim.decide(1);
        }
        sim.tick(1, 1);
        assert_replays(&sim);
        let mut used = new_node();
        used.handle(Event::Tick { epoch: 1, tick: 1 });
        assert_eq!(
            replay(used, sim.node.log()).unwrap_err(),
            ReplayError::NotFresh
        );
        let bytes = sim.node.log().encode();
        assert_eq!(
            EventLog::decode(&bytes[..bytes.len() - 1]),
            Err(LogDecodeError::Truncated)
        );
        let mut extra = bytes.clone();
        extra.push(0);
        assert_eq!(EventLog::decode(&extra), Err(LogDecodeError::TrailingBytes));
        assert_eq!(EventLog::decode(b"XXXX"), Err(LogDecodeError::BadHeader));
        assert_eq!(EventLog::decode(b"CX"), Err(LogDecodeError::Truncated));
        let mut bad = bytes;
        bad[0] = b'Z';
        assert_eq!(EventLog::decode(&bad), Err(LogDecodeError::BadHeader));
        // Random bytes after a valid header never panic.
        let mut rng = SplitMix64::new(5);
        for _ in 0..2_000 {
            let n = rng.below(64) as usize;
            let mut b: Vec<u8> = LOG_MAGIC.to_vec();
            b.push(LOG_VERSION);
            b.extend((0..n).map(|_| rng.below(256) as u8));
            let _ = EventLog::decode(&b);
        }
    }

    /// What a proposer could be shown carries no z: `TrialEnded`'s
    /// feedback is the coarse type, and the node's `Debug` prints no state.
    #[test]
    fn proposer_visible_output_has_no_z() {
        let mut sim = Sim::new(17);
        sim.propose(&rtt_heavy(), LOCAL, 1);
        let e = sim.until(1, 30_000, |e| matches!(e, Effect::TrialEnded { .. }));
        let Effect::TrialEnded { feedback, .. } = e else {
            unreachable!()
        };
        let Feedback { verdict, n } = feedback;
        assert!(matches!(
            verdict,
            Verdict::StoppedWorse | Verdict::NotAdopted | Verdict::Adopted
        ));
        assert!(n <= 4_096);
        let dbg = format!("{:?}", sim.node);
        assert!(dbg.starts_with("Node { local_node: 1"), "{dbg}");
    }
}
