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
//! A point never holds an adopted policy and a candidate in shadow or trial
//! at the same time: this build runs no successor trials (see "No
//! successor trials" below).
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
//!   the caller; so a caller cannot forge a sample.
//! * [`Event::Tick`]: the epoch (budgets) and the cooling tick. Both only
//!   move forward, each by at most [`CLOCK_MAX_JUMP`] per event (a larger
//!   jump is clamped, [`Effect::ClockClamped`]); an older value is ignored.
//!   The tick is passed on to [`NodeTrialState::observe_tick`], and a trial
//!   running for [`TRIAL_MAX_TICKS`] ticks or more is ended "not adopted"
//!   (see "Quiet points" below).
//! * [`Event::OversizedProposal`]: the log's marker (length only) for
//!   proposal bytes longer than [`MAX_PROPOSAL_BYTES`]. The node reads only
//!   the length of such bytes (no hash, no copy), logs this marker instead,
//!   and rejects both the same way (`too_large`), so a replay gives the
//!   same effects. The bytes are in memory before the node sees them: a
//!   caller that wants bounded I/O must bound its transport's read size.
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
//! (verdict, the decision deadline, or the tick limit), which releases the
//! lock and gives the reveal.
//!
//! * The node runs **live** trials only (one contested decision in ten), so
//!   re-entry after a removal is always through a live trial, as the study
//!   requires, and the gate's `reentry_needs_live` refusal never applies
//!   to it. Trials on copies exist in [`crate::trial`] but need a second
//!   send path the node does not model.
//! * **Arms of a live trial.** Over the trial's window, every decision
//!   where the candidate's pick differs from the rule's (a contested
//!   decision) goes to exactly one arm: if the trial's keyed sampler picks
//!   it, the candidate decides and the outcome is a counted candidate
//!   sample (n); otherwise the rule decides and the outcome is a rule-arm
//!   sample (up to [`crate::trial::OTHER_ARM_CAP`]). Both arms are drawn
//!   from the same population, the contested decisions, split by the keyed
//!   sampler alone. Uncontested decisions feed neither arm (tested).
//! * Before starting a shadow, the node checks read-only, cheapest first:
//!   that no policy is adopted at the point ([`REASON_SUCCESSOR_REFUSED`]),
//!   that the shadow's decision indices, and a trial deadline from the end
//!   of the window, fit (`decision_index_overflow`, O(1)), then waits while
//!   the node lock is held, then checks the point's budget, point cooling
//!   (`point_cooling`), live-only re-entry (always live here) and the table
//!   block (`cooling_blocked`), in the gate's order and with its reason
//!   codes. A refusal rejects at once, so no shadow window is wasted, and
//!   makes no trial-state change: no shadow gate, budget slot, lock or
//!   cooling entry. It runs after [`Admission::admit`] succeeded, so
//!   admission's dedup entry (id and fingerprint) and the proposer's rate
//!   slot are still spent: the same bytes are refused as `duplicate_id`
//!   until `cooling_epochs` have passed since admission (tested).
//!   [`start_trial`] still runs every gate check. A rejected policy is not
//!   kept.
//! * **Dedup runs from admission** (an accepted limitation; admission is
//!   part 1 and unchanged). Admission's id and fingerprint dedup lasts
//!   `cooling_epochs` from the admission epoch, not from the pop or the
//!   trial's end. A policy that waits, shadows, trials or stays adopted
//!   longer than that can be admitted again under the same id while the
//!   node still holds it (it then waits in the queue behind the held one),
//!   and a policy stopped as worse can be proposed and trialled again
//!   `cooling_epochs` after its admission, not after its trial (the
//!   budget and, after a removal, cooling still apply).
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
//! * **No successor trials.** A trial starts only at a policy-free point
//!   (V5 P2, `pointStep_start_only_from_fixed`). A policy that reaches the
//!   head of the queue at a point where a policy is adopted is rejected
//!   with [`REASON_SUCCESSOR_REFUSED`] in the read-only precheck, before
//!   any shadow gate, budget slot or lock (tested: no trial-state change,
//!   only admission's dedup entry and rate slot are spent, and the adopted
//!   policy keeps deciding); [`Node`] checks it again just before
//!   [`start_trial`] (tested with a planted shadow). The reason: beside an incumbent, the decisions the
//!   rule decides are only the Watch's control samples, so a trial's rule
//!   arm and candidate arm (and its incumbent arm) would come from
//!   different decision populations and the comparison would be
//!   confounded. A sound successor trial needs both arms drawn from one
//!   population by keyed randomisation; that is future work, not built.
//!   [`Trial::live`] keeps its successor mode for that work; the node does
//!   not use it. Refusing every successor trial departs from the mechanisms
//!   spec section 5 successor rule. It is the conservative choice, not one
//!   of the owner-accepted defaults, and was signed off by David Irvine,
//!   8 Dec 2026.
//! * **Removal.** The Watch removes the incumbent: the point goes back to
//!   the fixed rule and [`NodeTrialState::on_removal`] records it. The
//!   removal cools the **whole point** for its point block (no trial of any
//!   policy starts there, and no shadow either) and the removed table and
//!   its L1 neighbours for the longer table block; both are in
//!   [`Effect::Remove`], with the reveal of the Watch's control sampler.
//!   Removal is the only way an adopted policy is retired, so every
//!   removed policy's Watch commitment is opened; a policy that is never
//!   removed never opens its commitment, and there is no per-period Watch
//!   reveal (not built). On each decision the Watch (and a
//!   running trial) are fed, and any removal done, before the shadow is
//!   fed, so a removal cools the point before a shadow completing on the
//!   same decision could start a trial (that start is refused with
//!   `point_cooling`, spending no budget). "Pre-adoption state" here means
//!   the policy-free state of the point (V5 R2, R4): every later decision
//!   is the fixed rule's pick until a new adoption, apart from the sampled
//!   decisions of a new live trial, which can start only after the point
//!   block ends.
//! * **Quiet points.** A trial's decision deadline counts only its own
//!   point's decisions, so a point that goes quiet would hold the node's
//!   single trial lock for ever. On each [`Event::Tick`], a trial that
//!   started [`TRIAL_MAX_TICKS`] or more ticks ago is ended "not adopted"
//!   through [`end_trial`] (tested). The length is this crate's choice and
//!   needs simulation. This needs ticks to keep coming and to stay below
//!   `u64::MAX`: a tick moves by at most [`CLOCK_MAX_JUMP`] per event, so a
//!   single far-future tick cannot leave later trials with a start tick
//!   that no later tick passes (tested). Within its window a trial also
//!   ends on its last decision, not on the next one.
//!
//! ## Replay
//!
//! Every event handled is appended to the node's [`EventLog`], except a
//! caller-supplied [`Event::OversizedProposal`] not over
//! [`MAX_PROPOSAL_BYTES`], which is refused ([`REASON_MARKER_NOT_OVERSIZED`])
//! and neither logged nor counted (tested). [`replay`]
//! feeds a log to a fresh node built with the same configuration, key and
//! capability check, and gives the same effects and the same final state.
//! [`EventLog::encode`] and [`EventLog::decode`] give the log as bytes.
//! [`Node::take_log`] drains the log so it does not grow without bound;
//! replay then needs every drained log, in order, from the node's first
//! event (this build has no checkpoint of node state to replay from).
//!
//! **Caller obligation: drain the log.** The log keeps the bytes of every
//! proposal of at most [`MAX_PROPOSAL_BYTES`] (4,096) it handled,
//! including those admission rejected, until [`Node::take_log`]: up to
//! about 4 KiB per proposal event since the last drain. Rejected bytes
//! cannot be replaced by a marker, because a rejected proposal can still
//! change admission state (the newest-epoch mark, and the proposer's rate
//! slot once it got past the id dedup), and replay rebuilds that state
//! only by running admission on the same bytes.
//!
//! ## What is tested
//!
//! Over seeded random event sequences (see the tests): every pick under an
//! installed policy satisfies the Band bound and no pick is refused; at
//! most one live trial per node and at most 4 trial starts per point per
//! epoch; adoption only after admission, shadow and trial; no shadow or
//! trial at a point with an adopted policy; after a removal the point
//! decides as the fixed rule until a new adoption, apart from samples of a
//! new live trial, and no shadow or trial starts there inside the
//! removal's point block; every trial's sample flags over its contested
//! decisions, and every removed policy's Watch control flags, match the
//! published commitment and reveal; neither fail-closed path is taken;
//! replay gives the same effects (byte for byte), the same encoded node
//! state (the test-only `state_bytes`: clock, lock, and per point the
//! decision count, cooling and budget use, incumbent with Watch sums,
//! candidate with shadow or Trial sums, pending policies and admission's
//! queue; not admission's dedup set or rate-limit counters) and an equal
//! [`NodeTrialState`]; and the proposer-visible verdict carries no z.
//! Tested, not proved.

use std::collections::BTreeMap;

use policy_poc::{band_pick, Candidate, Features, FixedRule};

use crate::admission::{
    Admission, AdmissionConfig, AdmissionCtx, CapabilityCheck, ConfigError, Rejection,
};
use crate::band_guard::{decide, AdmittedPolicy};
use crate::cooling::{CoolingSpan, Removal};
use crate::hash::{domain_hasher, Hash32};
use crate::lifecycle_gate::{
    end_trial, start_trial, NodeTrialState, StartRefusal, StartRequest, TrialPlan, TrialPublic,
};
use crate::outcome::Outcome;
use crate::proposal::MAX_PROPOSAL_BYTES;
use crate::sampler::{NodeKey, Reveal, SampleRate, Sampler};
use crate::shadow::{DeadlineStatus, ShadowGate, TrialDeadline};
use crate::trial::{Feedback, LiveSample, Trial, Verdict};
use crate::watch::{Watch, WatchArm, WatchStep};

const WATCH_ID_DOMAIN: &[u8] = b"cortex-watch-id-v1";
const LOG_MAGIC: &[u8; 4] = b"CXEL";
/// No event log of any version has shipped on the main branch. Version 1
/// was an unmerged draft of this log without [`Event::OversizedProposal`];
/// version 2 is the first released format, and `decode` refuses every
/// other version (tested with 1).
const LOG_VERSION: u8 = 2;

/// A running trial is ended "not adopted" on the first [`Event::Tick`] at
/// least this many ticks after the tick at its start (one tick is one day
/// in the design). This crate's choice; needs simulation.
pub const TRIAL_MAX_TICKS: u64 = 7;

/// One [`Event::Tick`] moves the node's epoch and its tick forward by at
/// most this much each; a larger jump is clamped and reported with
/// [`Effect::ClockClamped`]. Without it one far-future tick (for example
/// `u64::MAX`) would give every later trial a start tick no later tick can
/// pass by [`TRIAL_MAX_TICKS`], so a quiet point could hold the node lock
/// for ever. A caller whose clock really moved further catches up with
/// several ticks. This crate's choice; needs simulation.
pub const CLOCK_MAX_JUMP: u64 = 30;

/// Reason code for an [`Event::OversizedProposal`] whose `len` is not over
/// [`MAX_PROPOSAL_BYTES`]. The node never logs such a marker: one supplied
/// by a caller is refused and changes nothing, not the state, not the log
/// and not [`Node::events_handled`].
pub const REASON_MARKER_NOT_OVERSIZED: &str = "marker_not_oversized";

/// Reason code when admission evicts a queued policy the node was holding.
pub const REASON_QUEUE_EVICTED: &str = "queue_evicted";

/// Reason code when a policy would shadow or trial at a point where a
/// policy is already adopted. This build runs no successor trials: a trial
/// starts only from the policy-free phase (V5 P2), because beside an
/// incumbent the trial's arms would come from different decision
/// populations. The policy is dropped before any shadow gate, budget slot
/// or lock. Admission has already recorded its id and fingerprint and
/// spent the proposer's rate slot, so the same bytes are refused as
/// `duplicate_id` until `cooling_epochs` have passed since admission.
pub const REASON_SUCCESSOR_REFUSED: &str = "successor_refused";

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
    /// Proposal bytes arrive. Bytes longer than [`MAX_PROPOSAL_BYTES`] are
    /// logged as [`Event::OversizedProposal`].
    Proposal(Vec<u8>),
    /// The log's marker for proposal bytes longer than
    /// [`MAX_PROPOSAL_BYTES`]: their length only (the bytes are neither
    /// hashed nor kept). The node rejects it with admission's `too_large`,
    /// as it does the bytes themselves, and changes no state; a marker with
    /// `len` not over the cap is refused with
    /// [`REASON_MARKER_NOT_OVERSIZED`]. The node does only O(1) work on
    /// oversized bytes, but they are already in memory when
    /// [`Node::handle`] gets them: a caller that wants bounded I/O must
    /// bound the size its transport reads.
    OversizedProposal {
        /// Length of the bytes.
        len: u64,
    },
    /// A decision was made and its outcome observed.
    Decision(Decision),
    /// The epoch and the cooling tick. Each moves forward by at most
    /// [`CLOCK_MAX_JUMP`]; an older value is ignored.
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
        /// [`REASON_QUEUE_EVICTED`], [`REASON_SUCCESSOR_REFUSED`],
        /// [`REASON_SHADOW_OUT_OF_ORDER`], [`REASON_TRIAL_END_REFUSED`] or
        /// [`REASON_MARKER_NOT_OVERSIZED`]).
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
    /// A policy was adopted at a policy-free point and its Watch started.
    Adopt {
        /// Point.
        point: u16,
        /// Policy id.
        id: Hash32,
        /// Commitment of the Watch's control sampler; [`Effect::Remove`]
        /// carries its reveal.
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
        /// The chosen candidate differs from the rule's choice. This is
        /// about the pick acted on: a Watch control sample (decided by the
        /// rule) reports `false` here, although it was sampled because the
        /// adopted policy's pick differs from the rule's (the "contested"
        /// of V5 §2.1, which is about the policy's pick).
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
    /// An [`Event::Tick`] jumped more than [`CLOCK_MAX_JUMP`] on its epoch
    /// or its tick; the node's clock moved only this far.
    ClockClamped {
        /// The node's epoch after the event.
        epoch: u64,
        /// The node's tick after the event.
        tick: u64,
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
        /// The node's tick when the trial started ([`TRIAL_MAX_TICKS`]).
        started_tick: u64,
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

/// One point. Invariant: with an `incumbent`, `cand` is `Idle` or
/// `Waiting` (no successor trials; checked on every effect in the tests).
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
    /// Events handled since the node was built (drains do not reset it).
    handled: u64,
}

impl<C> std::fmt::Debug for Node<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Node")
            .field("local_node", &self.cfg.local_node)
            .field("epoch", &self.epoch)
            .field("tick", &self.tick)
            .field("points", &self.points.len())
            .field("events", &self.handled)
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
            handled: 0,
        })
    }

    /// Every event handled since the node was built or the last
    /// [`Self::take_log`].
    #[must_use]
    pub const fn log(&self) -> &EventLog {
        &self.log
    }

    /// Drain the log: return the events handled since the last drain and
    /// start an empty log. The node's state is unchanged. Replay from a
    /// fresh node needs every drained log in order (concatenated); this
    /// build has no checkpoint of node state to replay a later part from.
    pub fn take_log(&mut self) -> EventLog {
        std::mem::take(&mut self.log)
    }

    /// Events handled and logged since the node was built (drains do not
    /// reset it; a refused [`REASON_MARKER_NOT_OVERSIZED`] marker is not
    /// counted).
    #[must_use]
    pub const fn events_handled(&self) -> u64 {
        self.handled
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
        // Only the length of oversized bytes is read: they are never
        // hashed, copied or logged (O(1), as admission's size check).
        let event = match event {
            Event::Proposal(bytes) if bytes.len() > MAX_PROPOSAL_BYTES => {
                Event::OversizedProposal {
                    len: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
                }
            }
            other => other,
        };
        let mut fx = Vec::new();
        match &event {
            Event::Proposal(bytes) => self.on_proposal(bytes, &mut fx),
            Event::OversizedProposal { len } if *len <= MAX_PROPOSAL_BYTES as u64 => {
                // A marker the node never writes: refused, and neither
                // counted nor logged, so the log stays decodable.
                fx.push(Effect::Reject {
                    point: None,
                    id: None,
                    reason: REASON_MARKER_NOT_OVERSIZED,
                });
                return fx;
            }
            Event::OversizedProposal { len } => {
                // Admission's first check, which changes no state.
                let len = usize::try_from(*len).unwrap_or(usize::MAX);
                let reason = Rejection::TooLarge { len }.reason_code();
                fx.push(Effect::Reject {
                    point: None,
                    id: None,
                    reason,
                });
            }
            Event::Decision(d) => self.on_decision(d, &mut fx),
            Event::Tick { epoch, tick } => self.on_tick(*epoch, *tick, &mut fx),
        }
        self.handled = self.handled.saturating_add(1);
        self.log.events.push(event);
        fx
    }

    /// Move the clock forward, by at most [`CLOCK_MAX_JUMP`] per event on
    /// each of epoch and tick ([`Effect::ClockClamped`] if either was
    /// clamped); an older value is ignored. Then pass the tick to cooling
    /// and end a quiet trial.
    fn on_tick(&mut self, epoch: u64, tick: u64, fx: &mut Vec<Effect>) {
        let epoch_cap = self.epoch.saturating_add(CLOCK_MAX_JUMP);
        let tick_cap = self.tick.saturating_add(CLOCK_MAX_JUMP);
        self.epoch = self.epoch.max(epoch.min(epoch_cap));
        self.tick = self.tick.max(tick.min(tick_cap));
        if epoch > epoch_cap || tick > tick_cap {
            fx.push(Effect::ClockClamped {
                epoch: self.epoch,
                tick: self.tick,
            });
        }
        // Cooling only ever sees `self.tick`, which never goes back, so
        // this is never stale.
        let _ = self.trial_state.observe_tick(self.tick);
        self.end_quiet_trial(fx);
    }

    fn take_point(&mut self, point: u16) -> PointState {
        self.points.remove(&point).unwrap_or_default()
    }

    /// End the live trial "not adopted" if it started [`TRIAL_MAX_TICKS`]
    /// or more ticks ago.
    fn end_quiet_trial(&mut self, fx: &mut Vec<Effect>) {
        let Some((point, _)) = self.trial_state.lock().holder() else {
            return;
        };
        let Some(mut st) = self.points.remove(&point) else {
            return;
        };
        let quiet = matches!(
            &st.cand,
            Cand::Trial { started_tick, .. }
                if self.tick.saturating_sub(*started_tick) >= TRIAL_MAX_TICKS
        );
        if quiet {
            self.finish_trial(point, &mut st, fx);
        }
        self.points.insert(point, st);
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
                Cand::Waiting(policy) => match self.precheck(point, st, &policy) {
                    // The node lock is held: wait.
                    Ok(None) => {
                        st.cand = Cand::Waiting(policy);
                        return;
                    }
                    Ok(Some(gate)) => {
                        fx.push(Effect::StartShadow {
                            point,
                            id: policy.id(),
                            first_decision: st.decisions,
                        });
                        st.cand = Cand::Shadow { policy, gate };
                        return;
                    }
                    Err(reason) => fx.push(Effect::Reject {
                        point: Some(point),
                        id: Some(policy.id()),
                        reason,
                    }),
                },
                other => {
                    st.cand = other;
                    return;
                }
            }
        }
    }

    /// Read-only checks before a shadow, cheapest first: no adopted policy
    /// at the point (O(1)), the shadow's decision indices and a trial
    /// deadline from the end of the window fit (O(1), the gate's index
    /// checks), the node lock is free (`Ok(None)`: wait), then
    /// [`Self::gate_precheck`]. `Ok(Some(gate))`: start this shadow.
    fn precheck(
        &self,
        point: u16,
        st: &PointState,
        policy: &AdmittedPolicy,
    ) -> Result<Option<ShadowGate>, &'static str> {
        if st.incumbent.is_some() {
            return Err(REASON_SUCCESSOR_REFUSED);
        }
        let overflow = StartRefusal::DecisionIndexOverflow.reason_code();
        let gate = ShadowGate::new(policy, st.decisions, NODE_TRIAL_RATE).ok_or(overflow)?;
        // A trial right after the window must fit too, or the whole shadow
        // window would be spent only for `start_trial` to refuse it.
        TrialDeadline::new(gate.fresh_from()).ok_or(overflow)?;
        if self.trial_state.lock().is_held() {
            return Ok(None);
        }
        match self.gate_precheck(point, policy) {
            Some(r) => Err(r.reason_code()),
            None => Ok(Some(gate)),
        }
    }

    /// The gate's state checks, read-only, in its order and with its reason
    /// codes: budget, then point cooling, then live-only re-entry (never
    /// refused here: the node's trials are live), then the table block (the
    /// bounded scan, last).
    fn gate_precheck(&self, point: u16, policy: &AdmittedPolicy) -> Option<StartRefusal> {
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
        // A candidate is consulted only at a policy-free point (the
        // `PointState` invariant; with an incumbent it is ignored).
        let free = st.incumbent.is_none();
        let (trial_expired, trial_plan) = match &st.cand {
            Cand::Trial { plan, .. } if free => {
                let expired = plan.deadline_status(index) == DeadlineStatus::NotAdopted;
                (expired, (!expired).then_some(plan))
            }
            _ => (false, None),
        };
        let cand_policy = match &st.cand {
            Cand::Shadow { policy, .. } if free => Some(policy),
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
        let watch_sampled = inc_contested
            && st
                .incumbent
                .as_ref()
                .is_some_and(|inc| inc.sampler.decide(index));
        // Every contested decision of a live trial goes to one arm: the
        // candidate's if sampled, else the rule's (see `feed_trial`).
        let (decider, chosen) = match incumbent {
            Some(i) if !watch_sampled => (Decider::Incumbent, i),
            Some(_) => (Decider::Rule, rule),
            None if trial_sampled => (Decider::Candidate, candidate.unwrap_or(rule)),
            None => (Decider::Rule, rule),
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
        // Not reached while a trial ends on its last window decision
        // (below); kept so a trial past its window never decides.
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
        // The Watch, the trial and any removal first, the shadow last: a
        // removal on this decision cools the point before a shadow that
        // completes on it could start a trial (refused, no budget spent).
        let removed = Self::feed_watch(point, &mut st, &plan, d.outcome, fx);
        Self::feed_trial(&mut st, &plan, d.outcome);
        if removed {
            self.remove(point, &mut st, fx);
        }
        // A verdict, or this was the trial's last in-window decision: end
        // it now, so the lock is released without waiting for another
        // decision at this point.
        let next = st.decisions;
        if matches!(&st.cand, Cand::Trial { trial, plan, .. }
            if trial.is_finished() || plan.deadline_status(next) == DeadlineStatus::NotAdopted)
        {
            self.finish_trial(point, &mut st, fx);
        }
        self.feed_shadow(point, &mut st, &plan, fx);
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
        // The precheck refused this before the shadow; checked again so a
        // successor trial never starts (no budget slot, no lock).
        if st.incumbent.is_some() {
            fx.push(Effect::Reject {
                point: Some(point),
                id: Some(policy.id()),
                reason: REASON_SUCCESSOR_REFUSED,
            });
            return;
        }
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
                // Policy-free point: never a successor trial.
                let trial = Trial::live(plan.slot(), false);
                fx.push(Effect::StartTrial {
                    point,
                    id: policy.id(),
                    trial_id: plan.trial_id(),
                    public: plan.public(),
                    adopt_z_hundredths: plan.slot().adopt_z_hundredths(),
                });
                st.cand = Cand::Trial {
                    policy,
                    plan: Box::new(plan),
                    trial: Box::new(trial),
                    started_tick: self.tick,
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

    /// Feed a contested decision of the live trial (policy-free point) to
    /// its arm: the candidate's when the candidate decided (a sample,
    /// counted), the rule's otherwise. Uncontested decisions feed neither.
    fn feed_trial(st: &mut PointState, plan: &DecisionPlan, outcome: Outcome) {
        if st.incumbent.is_some() || !plan.candidate_contested() {
            return;
        }
        let Cand::Trial {
            plan: tp, trial, ..
        } = &mut st.cand
        else {
            return;
        };
        if !tp.deadline().in_trial(plan.index) {
            return;
        }
        let sample = match plan.decider {
            Decider::Candidate => LiveSample::Candidate {
                outcome,
                differs_from_incumbent: false,
            },
            Decider::Rule => LiveSample::Rule(outcome),
            Decider::Incumbent => return,
        };
        // A live trial never refuses a live sample.
        let _ = trial.observe_live(sample);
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
            ..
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
        // Trials run only at policy-free points, so no incumbent is here.
        // Were one here, it is kept with its Watch (never dropped without
        // its reveal) and nothing is adopted.
        if feedback.verdict != Verdict::Adopted || st.incumbent.is_some() {
            return;
        }
        let sampler = Sampler::new(&self.key, watch_id(&trial_id), SampleRate::LIVE);
        fx.push(Effect::Adopt {
            point,
            id: policy.id(),
            watch_commitment: sampler.commitment(),
        });
        st.incumbent = Some(Incumbent {
            policy,
            watch: Watch::new(),
            sampler,
        });
    }

    /// Watch removal: back to the fixed rule, cool the point and the table,
    /// publish the Watch sampler's reveal. The only place an incumbent is
    /// retired.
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
                started_tick,
            } => {
                out.push(3);
                out.extend_from_slice(&policy.id().0);
                out.extend_from_slice(&plan.trial_id().0);
                out.extend_from_slice(&plan.commitment().0);
                put_u64(out, plan.epoch());
                put_u64(out, plan.deadline().first());
                put_u64(out, *started_tick);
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
/// effect, in order. `log` must start at the first event of the node being
/// replayed; after [`Node::take_log`], concatenate every drained log.
///
/// # Errors
/// [`ReplayError::NotFresh`] if `fresh` has handled any event (even if its
/// log was drained).
pub fn replay<C: CapabilityCheck>(
    mut fresh: Node<C>,
    log: &EventLog,
) -> Result<(Node<C>, Vec<Effect>), ReplayError> {
    if fresh.handled != 0 {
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

/// A length or index as `u32`, saturating above `u32::MAX`. Saturation is
/// unreachable for logged proposal bytes (at most [`MAX_PROPOSAL_BYTES`];
/// longer ones are logged as [`Event::OversizedProposal`]) and for feature
/// indices (below `INPUT_SPACE`). A decision with more than `u32::MAX`
/// candidates, or a pick at such an index, would not round-trip: the
/// encodings are exact only below that bound.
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
                // At most 255 bytes of the reason, so the prefix always
                // matches the bytes written (the crate's codes are short).
                let r = reason.as_bytes();
                let r = r.get(..usize::from(u8::MAX)).unwrap_or(r);
                out.push(u8::try_from(r.len()).unwrap_or(u8::MAX));
                out.extend_from_slice(r);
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
                watch_commitment,
            } => {
                out.push(5);
                put_u16(out, *point);
                out.extend_from_slice(&id.0);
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
            Effect::ClockClamped { epoch, tick } => {
                out.push(10);
                put_u64(out, *epoch);
                put_u64(out, *tick);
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
    /// A proposal longer than [`MAX_PROPOSAL_BYTES`], or an oversized
    /// marker whose length is not over it: the node logs neither, and
    /// [`EventLog::from_events`] refuses both. From `from_events` only, also
    /// a decision with more than `u32::MAX` candidates.
    BadLength,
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
            LogDecodeError::BadLength => "bad_length",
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
    /// A log of these events, if every one is an event [`Self::decode`]
    /// accepts, so that `decode(&log.encode()) == Ok(log)` for every log
    /// built here (tested).
    ///
    /// # Errors
    /// [`LogDecodeError::BadLength`] for a proposal over
    /// [`MAX_PROPOSAL_BYTES`], an oversized marker not over it, or a
    /// decision with more than `u32::MAX` candidates.
    pub fn from_events(events: Vec<Event>) -> Result<Self, LogDecodeError> {
        for e in &events {
            check_event(e)?;
        }
        Ok(Self { events })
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

    /// The canonical bytes: magic `CXEL`, version 2, event count (u64),
    /// then each event (big-endian integers). Lengths are `u32`; see
    /// `index_u32` for the bound under which this is exact.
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

    /// Strict inverse of [`Self::encode`] for every log built by
    /// [`Self::from_events`] or by the node (tested). The one gap: a node
    /// that handled a decision with more than `u32::MAX` candidates (at
    /// least 4 Gi candidates in memory) would log one that does not
    /// round-trip; the node does not refuse such a decision.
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

/// The length rules [`EventLog::decode`] enforces, on a built event. Every
/// other field of an [`Event`] encodes exactly ([`Features`] are always
/// inside the input space).
fn check_event(e: &Event) -> Result<(), LogDecodeError> {
    let ok = match e {
        Event::Proposal(bytes) => bytes.len() <= MAX_PROPOSAL_BYTES,
        Event::OversizedProposal { len } => *len > MAX_PROPOSAL_BYTES as u64,
        Event::Decision(d) => u32::try_from(d.candidates.len()).is_ok(),
        Event::Tick { .. } => true,
    };
    if ok {
        Ok(())
    } else {
        Err(LogDecodeError::BadLength)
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
        Event::OversizedProposal { len } => {
            out.push(3);
            put_u64(out, *len);
        }
    }
}

fn decode_event(r: &mut Reader<'_>) -> Result<Event, LogDecodeError> {
    match r.u8()? {
        0 => {
            let n = r.len()?;
            if n > MAX_PROPOSAL_BYTES {
                return Err(LogDecodeError::BadLength);
            }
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
        3 => {
            let len = r.u64()?;
            if len <= MAX_PROPOSAL_BYTES as u64 {
                return Err(LogDecodeError::BadLength);
            }
            Ok(Event::OversizedProposal { len })
        }
        _ => Err(LogDecodeError::BadTag),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admission::CapabilityFailure;
    use crate::lifecycle_gate::{audit_trial, derive_trial_id};
    use crate::outcome::costs;
    use crate::proposal::{Kind, Origin, Proposal};
    use crate::repair::repair;
    use crate::sampler::{check_reveal, reveal_and_flags_ok};
    use crate::shadow::{SHADOW_WINDOW, TRIAL_DEADLINE_DECISIONS};
    use crate::steps44::Steps44;
    use crate::trial::{Split, LOOKS};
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

    /// A table's pick, computed outside the node.
    fn table_pick(t: &PointsTable, d: &Decision) -> Option<usize> {
        band_pick(&FixedRule, Some(t), &d.candidates, d.margin).chosen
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
            // No shadow or trial beside an adopted policy.
            for st in self.node.points.values() {
                if st.incumbent.is_some() {
                    assert!(matches!(st.cand, Cand::Idle | Cand::Waiting(_)));
                }
            }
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
            self.checker.proposed = Some(*table);
            let fx = self.apply(
                Event::Proposal(proposal_bytes(table, proposer, point)),
                None,
            );
            self.checker.proposed = None;
            fx
        }

        fn tick(&mut self, epochs: u64, ticks: u64) -> Vec<Effect> {
            let (e, t) = (self.node.epoch() + epochs, self.node.tick() + ticks);
            self.checker.epoch = e;
            self.apply(Event::Tick { epoch: e, tick: t }, None)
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

    /// Decision indices with their sample flags.
    type FlagLog = Vec<(u64, bool)>;

    /// Invariants (a) to (d) and (f), checked on each effect as it appears.
    #[derive(Default)]
    struct Checker {
        epoch: u64,
        live: Option<(u16, Hash32)>,
        starts: BTreeMap<(u64, u16), u32>,
        admitted: BTreeSet<(u16, Hash32)>,
        shadow_first: BTreeMap<(u16, Hash32), u64>,
        trial: BTreeMap<u16, (Hash32, u64)>,
        publics: BTreeMap<u16, TrialPublic>,
        adopted_verdict: BTreeSet<(u16, Hash32)>,
        since_removal: BTreeMap<u16, bool>,
        trial_after_removal: BTreeSet<u16>,
        point_cooling: BTreeMap<u16, CoolingSpan>,
        /// The table being proposed, and every admitted table by id.
        proposed: Option<PointsTable>,
        tables: BTreeMap<Hash32, PointsTable>,
        /// Per running trial: its contested decisions and sample flags.
        trial_log: BTreeMap<u16, FlagLog>,
        /// Per adopted policy: id, Watch commitment, and its contested
        /// decisions with control-sample flags.
        watch: BTreeMap<u16, (Hash32, Hash32, FlagLog)>,
        trial_flags_audited: u64,
        watch_flags_audited: u64,
        reentries: u32,
        adoptions: u32,
        removals: u32,
        verdicts: [u32; 3],
        policy_picks: u64,
    }

    impl Checker {
        fn check<C>(&mut self, e: &Effect, d: Option<&Decision>, node: &Node<C>)
        where
            C: CapabilityCheck,
        {
            match e {
                Effect::Admitted { point, id } => {
                    self.admitted.insert((*point, *id));
                    if let Some(t) = self.proposed {
                        self.tables.insert(*id, t);
                    }
                }
                Effect::Reject { reason, .. } => {
                    // The fail-closed paths are never taken in normal runs.
                    assert_ne!(*reason, REASON_SHADOW_OUT_OF_ORDER);
                    assert_ne!(*reason, REASON_TRIAL_END_REFUSED);
                }
                Effect::BandRefused { .. } => panic!("decide refused a pick: {e:?}"),
                Effect::StartShadow {
                    point,
                    id,
                    first_decision,
                } => {
                    assert!(self.admitted.contains(&(*point, *id)));
                    assert_eq!(node.point_view(*point).incumbent, None);
                    self.assert_point_free(*point, node.tick());
                    self.shadow_first.insert((*point, *id), *first_decision);
                }
                Effect::StartTrial {
                    point,
                    id,
                    trial_id,
                    public,
                    ..
                } => {
                    // Only at a policy-free point.
                    assert_eq!(node.point_view(*point).incumbent, None);
                    self.trial_log.insert(*point, Vec::new());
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
                }
                Effect::TrialEnded {
                    point,
                    id,
                    feedback,
                    reveal,
                } => {
                    assert_eq!(self.live.map(|l| l.0), Some(*point));
                    self.live = None;
                    // The reveal opens the published record, and every
                    // sample flag over the trial's contested decisions
                    // matches the revealed key.
                    let public = self.publics.remove(point).unwrap();
                    let log = self.trial_log.remove(point).unwrap();
                    assert!(audit_trial(&public, reveal, &log));
                    self.trial_flags_audited += log.len() as u64;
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
                Effect::Adopt {
                    point,
                    id,
                    watch_commitment,
                } => {
                    // (c) admission, shadow and an adopting trial came first.
                    assert!(self.admitted.contains(&(*point, *id)));
                    assert!(self.shadow_first.contains_key(&(*point, *id)));
                    assert!(self.adopted_verdict.remove(&(*point, *id)));
                    self.since_removal.insert(*point, false);
                    self.trial_after_removal.remove(point);
                    self.adoptions += 1;
                    let old = self
                        .watch
                        .insert(*point, (*id, *watch_commitment, Vec::new()));
                    assert!(old.is_none(), "an incumbent replaced unrevealed");
                }
                Effect::Remove {
                    point,
                    id,
                    cooling,
                    watch_reveal,
                } => {
                    // The Watch's reveal opens its commitment, and every
                    // control-sample flag matches the revealed key.
                    let (wid, commitment, log) = self.watch.remove(point).unwrap();
                    assert_eq!(wid, *id);
                    assert!(check_reveal(&commitment, watch_reveal));
                    assert!(reveal_and_flags_ok(&commitment, watch_reveal, &log));
                    self.watch_flags_audited += log.len() as u64;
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

        /// Log the sample flag of a decision contested by the trial's
        /// candidate (inside its window) or by the adopted policy, with the
        /// picks computed here from the admitted tables.
        fn log_flags(
            &mut self,
            point: u16,
            decision: u64,
            decider: Decider,
            d: &Decision,
            rule: Option<usize>,
        ) {
            if let (Some(&(id, first)), Some(log)) =
                (self.trial.get(&point), self.trial_log.get_mut(&point))
            {
                let in_window = decision >= first && decision - first < TRIAL_DEADLINE_DECISIONS;
                if in_window && table_pick(&self.tables[&id], d) != rule {
                    log.push((decision, decider == Decider::Candidate));
                }
            }
            if let Some((id, _, log)) = self.watch.get_mut(&point) {
                if table_pick(&self.tables[id], d) != rule {
                    log.push((decision, decider == Decider::Rule));
                }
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
            self.log_flags(point, decision, decider, d, rule);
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
                10..=12 => {
                    sim.tick(1, 1 + rng.below(2));
                }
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

    /// `full`: also assert that every verdict kind and a live trial after a
    /// removal were reached.
    fn invariants_over(
        seeds: std::ops::Range<u64>,
        events: usize,
        random_tables: usize,
        full: bool,
    ) {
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
            total.trial_flags_audited += c.trial_flags_audited;
            total.watch_flags_audited += c.watch_flags_audited;
            for i in 0..3 {
                total.verdicts[i] += c.verdicts[i];
            }
        }
        println!(
            "adoptions {} removals {} trials after a removal {} verdicts (stopped, \
             not adopted, adopted) {:?} policy picks {} trial flags audited {} \
             watch flags audited {}",
            total.adoptions,
            total.removals,
            total.reentries,
            total.verdicts,
            total.policy_picks,
            total.trial_flags_audited,
            total.watch_flags_audited
        );
        // The invariants were exercised, not vacuous.
        assert!(total.adoptions > 0 && total.removals > 0 && total.verdicts[0] > 0);
        assert!(total.policy_picks > 0);
        assert!(total.trial_flags_audited > 0 && total.watch_flags_audited > 0);
        if full {
            assert!(
                total.verdicts.iter().all(|&v| v > 0),
                "{:?}",
                total.verdicts
            );
            assert!(total.reentries > 0);
        }
    }

    /// Invariants (a) to (f), tested (not proved) over seeded random event
    /// sequences: proposals from four proposers at two points, epoch ticks,
    /// world changes that turn adopted policies bad, and decisions.
    #[test]
    fn invariants_over_random_sequences() {
        invariants_over(0..4, 30_000, 0, false);
    }

    /// The same, larger, with random repaired tables too, and every verdict
    /// kind and a live trial after a removal asserted reached. Run with
    /// `--release -- --ignored`.
    #[test]
    #[ignore]
    fn invariants_over_random_sequences_large() {
        invariants_over(100..140, 120_000, 2, true);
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

    /// No successor trials: a policy proposed at a point with an adopted
    /// policy is refused (`successor_refused`) at once, even while another
    /// point's trial holds the lock. The refusal makes no trial-state
    /// change (no shadow gate, budget slot, lock or cooling entry: equal
    /// `NodeTrialState` and the same encoded node state), but admission's
    /// dedup entry and the proposer's rate slot are spent: the id is in the
    /// dedup set, the same bytes are refused as `duplicate_id`, and another
    /// table from the same proposer at the point in the same epoch is
    /// refused as `rate_limited`. The adopted policy keeps deciding.
    #[test]
    fn successor_refusal_changes_no_trial_state_but_spends_admission() {
        let mut sim = Sim::new(13);
        sim.propose(&loss_heavy(), LOCAL, 1);
        sim.until(1, 30_000, |e| matches!(e, Effect::Adopt { .. }));
        let first = sim.node.point_view(1).incumbent.unwrap();
        let used = sim.node.trials_this_epoch(1);
        let before = sim.node.state_bytes();
        let trial_before = sim.node.trial_state().clone();
        let ids_before = sim.node.admission.seen().ids_on(1);
        let fx = sim.propose(&weighted(2, 30), 2, 1);
        assert_eq!(kinds(&fx), ["admitted", REASON_SUCCESSOR_REFUSED]);
        assert_eq!(sim.node.state_bytes(), before);
        assert_eq!(sim.node.trial_state(), &trial_before);
        assert_eq!(sim.node.trials_this_epoch(1), used);
        // Admission's side: the dedup entry and the rate slot are spent.
        let Effect::Admitted { id, .. } = fx[0] else {
            panic!("{fx:?}")
        };
        let cooling = sim.node.cfg.admission.cooling_epochs;
        let seen = sim.node.admission.seen();
        assert!(seen.id_blocked(1, &id, sim.node.epoch(), cooling));
        assert_eq!(seen.ids_on(1), ids_before + 1);
        let fx = sim.propose(&weighted(2, 30), 2, 1);
        assert_eq!(kinds(&fx), ["duplicate_id"]);
        let fx = sim.propose(&weighted(2, 31), 2, 1);
        assert_eq!(kinds(&fx), ["rate_limited"]);
        assert_eq!(sim.node.state_bytes(), before);
        assert_eq!(sim.node.trial_state(), &trial_before);
        // Once `cooling_epochs` have passed, the same bytes are admitted
        // again (and, the point still adopted, refused again).
        sim.tick(cooling, 0);
        let fx = sim.propose(&weighted(2, 30), 2, 1);
        assert_eq!(kinds(&fx), ["admitted", REASON_SUCCESSOR_REFUSED]);
        assert_eq!(sim.node.live_trial(), None);
        let view = sim.node.point_view(1);
        assert_eq!(
            (view.phase, view.incumbent, view.candidate),
            (Phase::Adopted, Some(first), None)
        );
        // Refused at once while point 2's trial holds the lock too.
        sim.propose(&loss_heavy(), LOCAL, 2);
        sim.until(2, 5_000, |e| matches!(e, Effect::StartTrial { .. }));
        let used = sim.node.trials_this_epoch(1);
        let fx = sim.propose(&weighted(3, 30), 3, 1);
        assert_eq!(kinds(&fx), ["admitted", REASON_SUCCESSOR_REFUSED]);
        assert_eq!(sim.node.trials_this_epoch(1), used);
        let mut incumbent_picks = 0;
        for _ in 0..2_000 {
            for e in sim.decide(1) {
                match e {
                    Effect::Picked {
                        decider: Decider::Incumbent,
                        ..
                    } => incumbent_picks += 1,
                    Effect::StartShadow { point: 1, .. } | Effect::StartTrial { point: 1, .. } => {
                        panic!("{e:?}")
                    }
                    _ => {}
                }
            }
        }
        assert!(incumbent_picks > 0);
        assert_eq!(sim.node.point_view(1).incumbent, Some(first));
    }

    /// The arm populations of a live (policy-free) trial: every contested
    /// decision (candidate's pick ≠ rule's, computed here from the table)
    /// in the trial goes to exactly one arm, the candidate arm (counted in
    /// n) when the candidate decided and the rule arm otherwise;
    /// uncontested decisions go to neither and are decided by the rule.
    /// The trial's arms equal arms built here from those rules, after every
    /// decision until the verdict.
    #[test]
    fn live_trial_arms_split_the_contested_decisions() {
        let mut sim = Sim::new(18);
        let table = weighted(2, 30);
        sim.propose(&table, LOCAL, 1);
        sim.until(1, 5_000, |e| matches!(e, Effect::StartTrial { .. }));
        let mut want = Split::default();
        loop {
            let candidates = random_candidates(&mut sim.rng);
            let preview = sim.node.preview(1, &candidates, MARGIN);
            let outcome = match preview.chosen {
                Some(i) => World::Loss.outcome(candidates[i].features, &mut sim.rng),
                None => Outcome::Timeout,
            };
            let d = Decision {
                point: 1,
                candidates,
                margin: MARGIN,
                outcome,
            };
            let (rule, cand) = (rule_pick(&d.candidates, MARGIN), table_pick(&table, &d));
            let fx = sim.apply(Event::Decision(d.clone()), Some(&d));
            let (chosen, decider) = fx
                .iter()
                .find_map(|e| match e {
                    Effect::Picked {
                        chosen, decider, ..
                    } => Some((*chosen, *decider)),
                    _ => None,
                })
                .unwrap();
            match (cand != rule, decider) {
                (true, Decider::Candidate) => {
                    assert_eq!(chosen, cand);
                    want.push_p(costs(outcome)).unwrap();
                }
                (true, Decider::Rule) => want.push_r_capped(costs(outcome)).unwrap(),
                (false, d) => assert_eq!(d, Decider::Rule),
                (true, Decider::Incumbent) => unreachable!(),
            }
            let Some(Cand::Trial { trial, .. }) = sim.node.points.get(&1).map(|s| &s.cand) else {
                break;
            };
            let (arms, n) = trial.live_arms().unwrap();
            assert_eq!(arms, &want);
            assert_eq!(u64::from(n), want.p_n());
        }
        assert!(want.p_n() >= 64 && want.r_n() > want.p_n(), "{want:?}");
    }

    /// Plant, beside point 1's incumbent (a state the node never builds
    /// itself), a shadow of another admitted policy that the next decision
    /// completes with every decision contested.
    fn plant_shadow_one_short(node: &mut Node<TestCap>) {
        // An admitted policy for point 1, from another node's shadow.
        let mut other = new_node();
        other.handle(Event::Proposal(proposal_bytes(&weighted(2, 30), 2, 1)));
        let Cand::Shadow { policy, .. } =
            std::mem::take(&mut other.points.get_mut(&1).unwrap().cand)
        else {
            panic!("no shadow")
        };
        let st = node.points.get_mut(&1).unwrap();
        assert!(st.incumbent.is_some());
        let first = st.decisions + 1 - SHADOW_WINDOW;
        let mut gate = ShadowGate::new(&policy, first, NODE_TRIAL_RATE).unwrap();
        for i in first..st.decisions {
            assert!(matches!(gate.observe(i, true), Ok(None)));
        }
        st.cand = Cand::Shadow { policy, gate };
    }

    /// The second successor check, just before `start_trial`: a shadow
    /// completed beside an incumbent that is not removed (planted) is
    /// refused with `successor_refused`, with no budget slot, no lock and
    /// no other trial-state change, and the incumbent keeps the point.
    #[test]
    fn completed_shadow_beside_a_kept_incumbent_is_refused() {
        let mut sim = Sim::new(15);
        sim.propose(&loss_heavy(), LOCAL, 1);
        sim.until(1, 30_000, |e| matches!(e, Effect::Adopt { .. }));
        let mut node = sim.node;
        let incumbent = node.point_view(1).incumbent;
        plant_shadow_one_short(&mut node);
        let used = node.trials_this_epoch(1);
        let trial_before = node.trial_state().clone();
        let fx = raw_decide(&mut node, &mut SplitMix64::new(31), 1);
        assert_eq!(kinds(&fx), [REASON_SUCCESSOR_REFUSED]);
        assert_eq!(node.trials_this_epoch(1), used);
        assert_eq!(node.trial_state(), &trial_before);
        assert_eq!(node.live_trial(), None);
        let view = node.point_view(1);
        assert_eq!(
            (view.phase, view.incumbent, view.candidate),
            (Phase::Adopted, incumbent, None)
        );
    }

    /// The precheck also checks that a trial deadline from the end of the
    /// shadow window fits, so a policy whose trial could not start is
    /// refused (`decision_index_overflow`) before its shadow, not after a
    /// whole window. At the last index that fits the shadow starts.
    #[test]
    fn shadow_refused_at_once_when_the_trial_deadline_would_overflow() {
        let last_ok = u64::MAX - SHADOW_WINDOW - TRIAL_DEADLINE_DECISIONS;
        for (decisions, want) in [
            (last_ok, "shadow"),
            (last_ok + 1, "decision_index_overflow"),
        ] {
            let mut node = new_node();
            node.points.entry(1).or_default().decisions = decisions;
            let fx = node.handle(Event::Proposal(proposal_bytes(&loss_heavy(), LOCAL, 1)));
            assert_eq!(kinds(&fx), ["admitted", want], "{decisions}");
            assert_eq!(node.trial_state(), &NodeTrialState::new());
        }
    }

    /// A trial with no verdict ends "not adopted" on the last decision of
    /// its window (the index moved there in the node's private state), so
    /// the lock is free at once rather than after one more decision.
    #[test]
    fn trial_ends_on_its_last_window_decision() {
        let mut sim = Sim::new(24);
        sim.propose(&loss_heavy(), LOCAL, 1);
        sim.until(1, 5_000, |e| matches!(e, Effect::StartTrial { .. }));
        let mut node = sim.node;
        let st = node.points.get_mut(&1).unwrap();
        let Cand::Trial { plan, .. } = &st.cand else {
            panic!("no trial")
        };
        let last = plan.deadline().first() + TRIAL_DEADLINE_DECISIONS - 1;
        st.decisions = last - 1;
        let mut rng = SplitMix64::new(25);
        let fx = raw_decide(&mut node, &mut rng, 1);
        assert!(kinds(&fx).is_empty(), "{fx:?}");
        assert_eq!(node.point_view(1).phase, Phase::Trial);
        let fx = raw_decide(&mut node, &mut rng, 1);
        assert_eq!(kinds(&fx), ["ended_not_adopted"]);
        assert!(fx.iter().any(|e| matches!(
            e,
            Effect::Picked { decision, .. } if *decision == last
        )));
        assert_eq!(node.live_trial(), None);
        assert_eq!(node.point_view(1).phase, Phase::Rule);
    }

    /// A far-future tick moves the clock by at most `CLOCK_MAX_JUMP`
    /// (`ClockClamped`), so a trial started afterwards still ends on the
    /// tick limit.
    #[test]
    fn far_future_tick_is_clamped_and_the_tick_limit_still_fires() {
        let mut sim = Sim::new(19);
        let far = Event::Tick {
            epoch: u64::MAX,
            tick: u64::MAX,
        };
        let fx = sim.apply(far, None);
        let clamped = Effect::ClockClamped {
            epoch: CLOCK_MAX_JUMP,
            tick: CLOCK_MAX_JUMP,
        };
        assert_eq!(fx, [clamped]);
        assert_eq!(sim.node.tick(), CLOCK_MAX_JUMP);
        sim.checker.epoch = sim.node.epoch();
        // A jump of exactly the cap is not clamped.
        let fx = sim.tick(CLOCK_MAX_JUMP, CLOCK_MAX_JUMP);
        assert!(fx.is_empty(), "{fx:?}");
        sim.propose(&loss_heavy(), LOCAL, 1);
        sim.until(1, 5_000, |e| matches!(e, Effect::StartTrial { .. }));
        let fx = sim.tick(0, TRIAL_MAX_TICKS - 1);
        assert!(kinds(&fx).is_empty());
        let fx = sim.tick(0, 1);
        assert_eq!(kinds(&fx), ["ended_not_adopted"]);
        assert_eq!(sim.node.live_trial(), None);
        assert_replays(&sim);
    }

    /// The same decision completes a shadow and makes the Watch remove the
    /// incumbent (a state the node never builds itself, planted here): the
    /// removal runs first and cools the point, so the trial start is
    /// refused with `point_cooling`, spending no budget slot and taking no
    /// lock.
    #[test]
    fn watch_removal_cools_the_point_before_a_shadow_on_the_same_decision() {
        let mut sim = Sim::new(15);
        sim.propose(&loss_heavy(), LOCAL, 1);
        sim.until(1, 30_000, |e| matches!(e, Effect::Adopt { .. }));
        sim.world.insert(1, World::Rtt);
        sim.until(1, 30_000, |e| matches!(e, Effect::Remove { .. }));
        let events = sim.node.log().events().to_vec();
        let (last, prefix) = events.split_last().unwrap();
        let prefix = EventLog::from_events(prefix.to_vec()).unwrap();
        let (mut node, _) = replay(new_node(), &prefix).unwrap();
        plant_shadow_one_short(&mut node);
        let used = node.trials_this_epoch(1);
        let fx = node.handle(last.clone());
        assert_eq!(kinds(&fx), ["remove", "point_cooling"]);
        assert_eq!(node.trials_this_epoch(1), used);
        assert_eq!(node.live_trial(), None);
        let view = node.point_view(1);
        assert_eq!(
            (view.phase, view.incumbent, view.candidate),
            (Phase::Rule, None, None)
        );
    }

    /// A trial at a point that goes quiet ends "not adopted" on the first
    /// tick `TRIAL_MAX_TICKS` after its start, which frees the node lock
    /// for a policy waiting at another point.
    #[test]
    fn quiet_trial_ends_on_the_tick_limit() {
        let mut sim = Sim::new(19);
        sim.propose(&loss_heavy(), LOCAL, 1);
        sim.until(1, 5_000, |e| matches!(e, Effect::StartTrial { .. }));
        let fx = sim.propose(&loss_heavy(), LOCAL, 2);
        assert_eq!(kinds(&fx), ["admitted"]);
        let fx = sim.tick(0, TRIAL_MAX_TICKS - 1);
        assert!(kinds(&fx).is_empty());
        assert_eq!(sim.node.point_view(1).phase, Phase::Trial);
        let fx = sim.tick(0, 1);
        assert_eq!(kinds(&fx), ["ended_not_adopted"]);
        assert_eq!(sim.node.live_trial(), None);
        assert_eq!(sim.node.point_view(1).phase, Phase::Rule);
        assert_eq!(kinds(&sim.decide(2))[0], "shadow");
        assert_replays(&sim);
    }

    /// The log drains, replay needs every drained part from the first
    /// event, a drained node is not fresh, and oversized proposal bytes
    /// are logged as a marker (length only) that replays the same.
    #[test]
    fn log_drains_and_oversized_proposals_are_markers() {
        let mut sim = Sim::new(20);
        sim.propose(&loss_heavy(), LOCAL, 1);
        for _ in 0..300 {
            sim.decide(1);
        }
        let big = vec![7u8; MAX_PROPOSAL_BYTES + 1];
        let fx = sim.apply(Event::Proposal(big.clone()), None);
        assert_eq!(kinds(&fx), ["too_large"]);
        let marker = Event::OversizedProposal {
            len: big.len() as u64,
        };
        assert_eq!(sim.node.log().events().last(), Some(&marker));
        let first = sim.node.take_log();
        assert!(sim.node.log().is_empty());
        assert_eq!(sim.node.events_handled(), first.len() as u64);
        for _ in 0..300 {
            sim.decide(1);
        }
        sim.tick(1, 1);
        let second = sim.node.take_log();
        let all = EventLog::from_events([first.events(), second.events()].concat()).unwrap();
        assert_eq!(EventLog::decode(&all.encode()).unwrap(), all);
        let (again, fx) = replay(new_node(), &all).unwrap();
        assert_eq!(fx, sim.effects);
        assert_eq!(again.state_bytes(), sim.node.state_bytes());
        assert_eq!(again.trial_state(), sim.node.trial_state());
        // The second part alone is not the node's history.
        let (part, _) = replay(new_node(), &second).unwrap();
        assert_ne!(part.state_bytes(), sim.node.state_bytes());
        let mut drained = new_node();
        drained.handle(Event::Tick { epoch: 1, tick: 1 });
        drained.take_log();
        assert_eq!(replay(drained, &all).unwrap_err(), ReplayError::NotFresh);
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

    /// A version-2 log of one event with these bytes.
    fn one_event(event: &[u8]) -> Vec<u8> {
        let mut b = LOG_MAGIC.to_vec();
        b.push(LOG_VERSION);
        b.extend_from_slice(&1u64.to_be_bytes());
        b.extend_from_slice(event);
        b
    }

    /// An oversized marker not over the cap (never logged by the node) is
    /// refused with its own reason and changes nothing: not the state, not
    /// the log, not the event count; the log still round-trips. A real
    /// oversized marker is logged and counted.
    #[test]
    fn marker_not_oversized_is_refused() {
        let mut node = new_node();
        node.handle(Event::Proposal(proposal_bytes(&loss_heavy(), LOCAL, 1)));
        assert_eq!(node.log().len(), 1);
        let before = node.state_bytes();
        let log_before = node.log().clone();
        for len in [0, MAX_PROPOSAL_BYTES as u64] {
            let fx = node.handle(Event::OversizedProposal { len });
            assert_eq!(kinds(&fx), [REASON_MARKER_NOT_OVERSIZED]);
            assert_eq!(node.state_bytes(), before);
            assert_eq!(node.log(), &log_before);
            assert_eq!(node.events_handled(), 1);
            assert_eq!(EventLog::decode(&node.log().encode()).unwrap(), *node.log());
        }
        let fx = node.handle(Event::OversizedProposal { len: u64::MAX });
        assert_eq!(kinds(&fx), ["too_large"]);
        assert_eq!(node.state_bytes(), before);
        assert_eq!(node.log().len(), 2);
        assert_eq!(node.events_handled(), 2);
        assert_eq!(EventLog::decode(&node.log().encode()).unwrap(), *node.log());
    }

    /// `from_events` refuses every event `decode` would refuse, with the
    /// same error, and every log it builds round-trips. (A decision with
    /// more than `u32::MAX` candidates is refused by the same check but is
    /// too large to build in a test.)
    #[test]
    fn from_events_refuses_what_decode_refuses() {
        let max = MAX_PROPOSAL_BYTES;
        for bad in [
            Event::Proposal(vec![0; max + 1]),
            Event::OversizedProposal { len: 0 },
            Event::OversizedProposal { len: max as u64 },
        ] {
            let ok = Event::Tick { epoch: 1, tick: 1 };
            assert_eq!(
                EventLog::from_events(vec![ok, bad.clone()]),
                Err(LogDecodeError::BadLength),
                "{bad:?}"
            );
            // The bytes encode_event writes for it, decoded, are refused
            // the same way.
            let mut e = Vec::new();
            encode_event(&bad, &mut e);
            assert_eq!(
                EventLog::decode(&one_event(&e)),
                Err(LogDecodeError::BadLength)
            );
        }
        let mut rng = SplitMix64::new(31);
        let log = EventLog::from_events(vec![
            Event::Proposal(vec![]),
            Event::Proposal(vec![9; max]),
            Event::Proposal(proposal_bytes(&loss_heavy(), LOCAL, 1)),
            Event::OversizedProposal {
                len: max as u64 + 1,
            },
            Event::OversizedProposal { len: u64::MAX },
            Event::Decision(Decision {
                point: 1,
                candidates: random_candidates(&mut rng),
                margin: MARGIN,
                outcome: Outcome::Value(-5),
            }),
            Event::Decision(Decision {
                point: u16::MAX,
                candidates: Vec::new(),
                margin: i64::MIN,
                outcome: Outcome::Timeout,
            }),
            Event::Tick {
                epoch: u64::MAX,
                tick: 0,
            },
        ])
        .unwrap();
        assert_eq!(EventLog::decode(&log.encode()).unwrap(), log);
        assert_eq!(
            EventLog::from_events(Vec::new()).unwrap(),
            EventLog::default()
        );
    }

    /// A reject reason longer than 255 bytes (the crate's own codes are
    /// short) is cut to 255 bytes, and the length prefix matches.
    #[test]
    fn long_reject_reason_keeps_its_prefix_exact() {
        let long: &'static str = Box::leak("r".repeat(300).into_boxed_str());
        let mut out = Vec::new();
        Effect::Reject {
            point: None,
            id: None,
            reason: long,
        }
        .encode(&mut out);
        let mut short = Vec::new();
        Effect::Reject {
            point: None,
            id: None,
            reason: "",
        }
        .encode(&mut short);
        // Same header, then a 255 prefix and exactly 255 reason bytes.
        assert_eq!(out.len(), short.len() + 255);
        assert_eq!(out[short.len() - 1], 255);
        assert_eq!(&out[short.len()..], &long.as_bytes()[..255]);
    }

    /// Every [`LogDecodeError`] variant, from hand-built logs.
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
        // Every other version, including 1, is refused.
        for v in [0, 1, LOG_VERSION + 1] {
            let mut b = LOG_MAGIC.to_vec();
            b.push(v);
            b.extend_from_slice(&0u64.to_be_bytes());
            assert_eq!(EventLog::decode(&b), Err(LogDecodeError::BadHeader), "{v}");
        }
        assert_eq!(
            EventLog::decode(&one_event(&[])),
            Err(LogDecodeError::Truncated)
        );
        // An unknown event tag; an unknown outcome tag.
        assert_eq!(
            EventLog::decode(&one_event(&[4])),
            Err(LogDecodeError::BadTag)
        );
        let decision = |feature: u32, outcome_tag: u8| {
            let mut e = vec![1];
            put_u16(&mut e, 1);
            put_u32(&mut e, 1);
            put_u32(&mut e, 7);
            put_u32(&mut e, feature);
            e.extend_from_slice(&0i64.to_be_bytes());
            e.push(outcome_tag);
            one_event(&e)
        };
        assert!(EventLog::decode(&decision(0, 1)).is_ok());
        assert_eq!(
            EventLog::decode(&decision(0, 2)),
            Err(LogDecodeError::BadTag)
        );
        // A feature index outside the input space.
        let past = u32::try_from(INPUT_SPACE).unwrap();
        assert!(EventLog::decode(&decision(past - 1, 1)).is_ok());
        assert_eq!(
            EventLog::decode(&decision(past, 1)),
            Err(LogDecodeError::BadFeatures)
        );
        // Lengths the node never writes: a proposal over the cap, and an
        // oversized marker not over it.
        let mut e = vec![0];
        put_u32(&mut e, index_u32(MAX_PROPOSAL_BYTES + 1));
        assert_eq!(
            EventLog::decode(&one_event(&e)),
            Err(LogDecodeError::BadLength)
        );
        let max = MAX_PROPOSAL_BYTES as u64;
        for (len, ok) in [(max, false), (max + 1, true), (u64::MAX, true)] {
            let mut e = vec![3];
            put_u64(&mut e, len);
            let got = EventLog::decode(&one_event(&e));
            assert_eq!(got.is_ok(), ok, "{len}");
            if !ok {
                assert_eq!(got, Err(LogDecodeError::BadLength));
            }
        }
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
    /// feedback is the coarse type, and the node's `Debug` prints only its
    /// id, clock and two counts (the whole string is checked).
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
        let n = &sim.node;
        let want = format!(
            "Node {{ local_node: 1, epoch: {}, tick: {}, points: {}, events: {}, .. }}",
            n.epoch(),
            n.tick(),
            n.points.len(),
            n.events_handled()
        );
        assert_eq!(format!("{n:?}"), want);
    }
}
