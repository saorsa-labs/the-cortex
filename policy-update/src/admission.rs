//! Admission: spec §4 steps 1 to 6, run as the ten checks below, cheapest
//! first.
//!
//! [`Admission::admit`] runs, in order, stopping at the first failure:
//!
//! 1. size cap ([`MAX_PROPOSAL_BYTES`]), strict decode, and kind (only
//!    STEPS44; NETCAP is reserved and rejected, DEFAULTS-USED Q7);
//! 2. stale epoch: no epoch older than the newest one seen (free);
//! 3. signature and `propose` capability on the point, through an injected
//!    [`CapabilityCheck`] (real signatures are the kernel's job; this crate
//!    has only a test stub);
//! 4. id dedup: within the cooling period ([`SeenSet`], keyed by point),
//!    and against the point's queue;
//! 5. per-peer rate limit: one proposal per (proposer, point) per epoch,
//!    charged after the id dedup (so a replayed copy refused there does not
//!    use the proposer's slot) and before any table work (so a flood costs
//!    at most one checker run per peer, point and epoch);
//! 6. the V2 step checker (O(43));
//! 7. dense expansion and fingerprint, then fingerprint dedup (cooling
//!    period and the point's queue);
//! 8. the dense check by enumeration;
//! 9. Band guard readiness: a fixed probe set of decisions through
//!    [`decide`] must succeed;
//! 10. the bounded per-point queue (capacity 4 by default, at most half for
//!     remote proposals, deterministic eviction by a node-keyed hash of the
//!     fingerprint).
//!
//! Only a proposal that passes all ten is recorded in the [`SeenSet`]; a
//! rejected proposal leaves it and the queues unchanged, and an entry
//! evicted from the queue is forgotten again (it was never trialled). A
//! rejected proposal can change only the newest-epoch mark (step 2) and,
//! if it got past step 4, its proposer's rate slot for the epoch (step 5).
//!
//! The checker is fixed: admission always runs the checks in
//! [`crate::checker`]. There is no way to inject another one outside this
//! crate's own tests.
//!
//! The kernel never repairs a proposal: any failure is a rejection with a
//! stable [`Rejection::reason_code`].
//!
//! The spec lists fingerprint dedup before the checker. The fingerprint
//! needs the 65,536-point expansion, which costs far more than the 43-step
//! checker, so this pipeline dedups ids before the step checker and
//! fingerprints after it (DEFAULTS-USED D16).
//!
//! # Notes for the Trial work
//!
//! This crate has no Trial yet. Two properties of the current state matter
//! when it is added; neither breaks a guarantee this crate makes today.
//!
//! * The queue holds only [`QueueEntry`] values, while [`Admission::admit`]
//!   hands the [`AdmittedPolicy`] to the caller at once. A policy whose
//!   entry is later evicted, or is never popped, still passes [`decide`]:
//!   `decide` checks only the point and the Band bound. The Trial must keep
//!   the policy with its queue entry and run only a policy whose entry it
//!   has popped.
//! * Cooling runs from the epoch of admission (the enqueue), not from the
//!   pop. An entry that waits in the queue for longer than the cooling
//!   period can be admitted again as soon as it is popped. The Trial should
//!   record the id and fingerprint again at pop (or at trial end).

use std::collections::BTreeMap;

use policy_poc::{Candidate, Features, FixedRule, PointsTable, Scorer, INPUT_SPACE, QUANT};

use crate::band_guard::{decide, AdmittedPolicy};
use crate::checker::{self, CheckErrors, CheckReport, DenseFailure};
use crate::hash::{domain_hasher, Hash32};
use crate::proposal::{DecodeError, Kind, Proposal, MAX_PROPOSAL_BYTES};
use crate::steps44::{expand_dense, fingerprint, DenseTable};

/// Default per-point queue capacity (spec §4 step 6).
pub const DEFAULT_QUEUE_CAPACITY: usize = 4;
/// Default cooling period for id and fingerprint dedup, in epochs.
pub const DEFAULT_COOLING_EPOCHS: u64 = 7;
/// Default cap on remembered ids or fingerprints per point.
pub const DEFAULT_MAX_SEEN_PER_POINT: usize = 1024;
/// Largest queue capacity [`AdmissionConfig::validate`] accepts.
pub const QUEUE_CAPACITY_LIMIT: usize = 64;
/// Largest `max_seen_per_point` [`AdmissionConfig::validate`] accepts.
pub const MAX_SEEN_PER_POINT_LIMIT: usize = 65_536;

const QUEUE_ORDER_DOMAIN: &[u8] = b"cortex-queue-order-v1";

/// Why a signature or capability check failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityFailure {
    /// The signature does not verify for the claimed proposer.
    BadSignature,
    /// The proposer holds no `propose` capability on this point.
    NoCapability,
}

/// Signature and capability check, injected by the kernel.
///
/// # Replay
///
/// The signed bytes carry no epoch or nonce, so anyone holding a signed
/// proposal can submit it again. Two effects follow:
///
/// * While the copy is queued, or within the cooling period, the id dedup
///   refuses it. That check runs before the rate limit, so the refused copy
///   does not use the proposer's rate slot for the epoch.
/// * Once the copy is off the queue and its cooling period has passed, it
///   is admitted as a fresh submission. That uses the proposer's rate slot
///   for the epoch: the proposer's own new proposal for the same point in
///   the same epoch is then refused as `rate_limited`.
///
/// This crate does not prevent either. Binding a signature to an epoch or nonce, and
/// refusing a signature already used, is the kernel's job (its
/// signature scheme and its `decide` path), out of scope here. Under
/// DEFAULTS-USED Q8 (only the node's own operator may propose) and Q12 (no
/// gossip) the exposure is small, but an implementation of this trait for
/// anything wider must handle it.
pub trait CapabilityCheck {
    /// Check `proposal.signature` over `unsigned` (the canonical bytes with
    /// an empty signature) and the proposer's capability on the point.
    ///
    /// # Errors
    /// The failure found.
    fn verify(&self, proposal: &Proposal, unsigned: &[u8]) -> Result<(), CapabilityFailure>;
}

/// The checks admission runs. Outside this crate's tests they are always
/// [`checker::check_steps`], [`checker::check_dense`] and the Band guard
/// probe with [`FixedRule`].
#[derive(Default)]
struct Checks {
    #[cfg(test)]
    test: tests::Hooks,
}

impl std::fmt::Debug for Checks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Checks").finish_non_exhaustive()
    }
}

impl Checks {
    fn check_steps(&mut self, table: &PointsTable) -> Result<CheckReport, CheckErrors> {
        #[cfg(test)]
        {
            self.test.steps_calls += 1;
            if self.test.lenient_steps {
                return Ok(CheckReport {
                    tie_spread: 0,
                    max_primary_step: 0,
                    max_tie_step: 0,
                });
            }
        }
        checker::check_steps(table)
    }

    fn check_dense(&mut self, dense: &DenseTable) -> Result<(), DenseFailure> {
        #[cfg(test)]
        {
            self.test.dense_calls += 1;
        }
        checker::check_dense(dense)
    }

    fn band_guard_ready(&self, policy: &AdmittedPolicy) -> Result<(), Rejection> {
        #[cfg(test)]
        if let Some(rule) = &self.test.probe_rule {
            return band_guard_ready(&tests::DynRule(rule.as_ref()), policy);
        }
        band_guard_ready(&FixedRule, policy)
    }
}

/// Why admission refused a proposal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rejection {
    /// Larger than [`MAX_PROPOSAL_BYTES`].
    TooLarge {
        /// Byte length received.
        len: usize,
    },
    /// Not a valid encoding.
    Malformed(DecodeError),
    /// A kind this build does not admit (NETCAP).
    KindNotSupported(Kind),
    /// The signature does not verify.
    BadSignature,
    /// The proposer lacks a `propose` capability on the point.
    NoCapability,
    /// This proposer already submitted for this point this epoch.
    RateLimited,
    /// The epoch is older than the newest epoch admission has seen.
    StaleEpoch,
    /// The id was seen on this point within the cooling period, or is
    /// already queued on this point.
    DuplicateId(Hash32),
    /// The behaviour fingerprint was seen on this point within the cooling
    /// period, or is already queued on this point.
    DuplicateFingerprint(Hash32),
    /// The V2 step checker failed.
    CheckFailed(CheckErrors),
    /// The dense check failed.
    DenseCheckFailed(DenseFailure),
    /// The Band guard probe failed.
    BandGuardNotReady,
    /// The point's queue is full and this proposal lost the deterministic
    /// eviction order.
    QueueFull,
}

impl Rejection {
    /// A stable machine-readable reason code.
    #[must_use]
    pub const fn reason_code(&self) -> &'static str {
        match self {
            Rejection::TooLarge { .. } => "too_large",
            Rejection::Malformed(_) => "malformed",
            Rejection::KindNotSupported(_) => "kind_not_supported",
            Rejection::BadSignature => "bad_signature",
            Rejection::NoCapability => "no_capability",
            Rejection::RateLimited => "rate_limited",
            Rejection::StaleEpoch => "stale_epoch",
            Rejection::DuplicateId(_) => "duplicate_id",
            Rejection::DuplicateFingerprint(_) => "duplicate_fingerprint",
            Rejection::CheckFailed(_) => "check_failed",
            Rejection::DenseCheckFailed(_) => "dense_check_failed",
            Rejection::BandGuardNotReady => "band_guard_not_ready",
            Rejection::QueueFull => "queue_full",
        }
    }
}

impl std::fmt::Display for Rejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Rejection::Malformed(e) => write!(f, "malformed: {e}"),
            Rejection::CheckFailed(e) => write!(f, "check_failed: {e}"),
            Rejection::DenseCheckFailed(e) => write!(f, "dense_check_failed: {e}"),
            other => f.write_str(other.reason_code()),
        }
    }
}

impl std::error::Error for Rejection {}

/// Per-call context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdmissionCtx {
    /// Current epoch.
    pub epoch: u64,
    /// This node's id; proposals from it count as local for the queue.
    pub local_node: u64,
}

/// Admission parameters.
///
/// `Debug` prints every field except [`Self::queue_order_key`], which it
/// redacts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AdmissionConfig {
    /// Epochs an id or fingerprint stays blocked after it is admitted
    /// (at least 1).
    pub cooling_epochs: u64,
    /// Queue capacity per point (2 to [`QUEUE_CAPACITY_LIMIT`]). At most
    /// half of it may hold remote proposals; the rest is reserved for local
    /// ones.
    pub queue_capacity: usize,
    /// Cap on remembered ids, and separately fingerprints, per point (1 to
    /// [`MAX_SEEN_PER_POINT_LIMIT`]; the oldest admission is forgotten
    /// first, from both).
    pub max_seen_per_point: usize,
    /// This node's key for the queue order. Eviction and [`Admission::pop_next`]
    /// order entries by `hash_domain("cortex-queue-order-v1", key ||
    /// fingerprint)`, so a proposer cannot grind a table to the front
    /// without knowing the key. Deterministic given the key (replay keeps
    /// it).
    ///
    /// **Secret.** The key must stay on the node and out of logs, proposals
    /// and anything a proposer can read; a proposer who learns it can grind
    /// tables to the front of the queue. `Debug` redacts it. It is hashed by
    /// the in-crate SHA-256, which makes no constant-time claim (see
    /// [`crate::hash`]).
    pub queue_order_key: Hash32,
}

impl std::fmt::Debug for AdmissionConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdmissionConfig")
            .field("cooling_epochs", &self.cooling_epochs)
            .field("queue_capacity", &self.queue_capacity)
            .field("max_seen_per_point", &self.max_seen_per_point)
            .field("queue_order_key", &"<redacted>")
            .finish()
    }
}

impl AdmissionConfig {
    /// The default parameters with this node's queue order key.
    #[must_use]
    pub const fn with_key(queue_order_key: Hash32) -> Self {
        Self {
            cooling_epochs: DEFAULT_COOLING_EPOCHS,
            queue_capacity: DEFAULT_QUEUE_CAPACITY,
            max_seen_per_point: DEFAULT_MAX_SEEN_PER_POINT,
            queue_order_key,
        }
    }

    /// Check the ranges in the field docs.
    ///
    /// # Errors
    /// The first field out of range.
    pub const fn validate(&self) -> Result<(), ConfigError> {
        if self.cooling_epochs < 1 {
            return Err(ConfigError::CoolingEpochs);
        }
        if self.queue_capacity < 2 || self.queue_capacity > QUEUE_CAPACITY_LIMIT {
            return Err(ConfigError::QueueCapacity);
        }
        if self.max_seen_per_point < 1 || self.max_seen_per_point > MAX_SEEN_PER_POINT_LIMIT {
            return Err(ConfigError::MaxSeenPerPoint);
        }
        Ok(())
    }
}

/// An [`AdmissionConfig`] field out of range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    /// `cooling_epochs` is 0, which would disable dedup.
    CoolingEpochs,
    /// `queue_capacity` is below 2, which leaves no room for remote
    /// proposals, or above [`QUEUE_CAPACITY_LIMIT`].
    QueueCapacity,
    /// `max_seen_per_point` is 0, which would disable dedup, or above
    /// [`MAX_SEEN_PER_POINT_LIMIT`].
    MaxSeenPerPoint,
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::CoolingEpochs => f.write_str("cooling_epochs must be at least 1"),
            ConfigError::QueueCapacity => {
                write!(f, "queue_capacity must be in 2..={QUEUE_CAPACITY_LIMIT}")
            }
            ConfigError::MaxSeenPerPoint => write!(
                f,
                "max_seen_per_point must be in 1..={MAX_SEEN_PER_POINT_LIMIT}"
            ),
        }
    }
}

impl std::error::Error for ConfigError {}

/// When an id or fingerprint was recorded: the epoch, and a sequence
/// number shared by the id and fingerprint of one admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seen {
    epoch: u64,
    seq: u64,
}

/// Ids and fingerprints admitted per point, with the epoch admitted.
/// Keyed by decision point, never by proposer (DEFAULTS-USED Q6).
///
/// Over the per-point cap, the oldest admission is forgotten first, by a
/// monotonic insertion sequence that the id and fingerprint of one
/// admission share, so both maps forget the same admission and the entry
/// just recorded is never the one forgotten.
#[derive(Debug, Clone, Default)]
pub struct SeenSet {
    ids: BTreeMap<u16, BTreeMap<Hash32, Seen>>,
    fingerprints: BTreeMap<u16, BTreeMap<Hash32, Seen>>,
    next_seq: u64,
}

impl SeenSet {
    /// True if `id` is blocked on `point` at `epoch`.
    #[must_use]
    pub fn id_blocked(&self, point: u16, id: &Hash32, epoch: u64, cooling: u64) -> bool {
        blocked(self.ids.get(&point), id, epoch, cooling)
    }

    /// True if `fp` is blocked on `point` at `epoch`.
    #[must_use]
    pub fn fingerprint_blocked(&self, point: u16, fp: &Hash32, epoch: u64, cooling: u64) -> bool {
        blocked(self.fingerprints.get(&point), fp, epoch, cooling)
    }

    fn record(&mut self, point: u16, entry: &QueueEntry, epoch: u64, cfg: &AdmissionConfig) {
        let seen = Seen {
            epoch,
            seq: self.next_seq,
        };
        // 2^64 admissions are out of reach; saturating avoids any overflow
        // path (ties would then fall back to key order).
        self.next_seq = self.next_seq.saturating_add(1);
        record(self.ids.entry(point).or_default(), entry.id, seen, cfg);
        record(
            self.fingerprints.entry(point).or_default(),
            entry.fingerprint,
            seen,
            cfg,
        );
    }

    fn forget(&mut self, point: u16, entry: &QueueEntry) {
        if let Some(m) = self.ids.get_mut(&point) {
            m.remove(&entry.id);
        }
        if let Some(m) = self.fingerprints.get_mut(&point) {
            m.remove(&entry.fingerprint);
        }
    }

    /// Number of remembered ids on `point`.
    #[must_use]
    pub fn ids_on(&self, point: u16) -> usize {
        self.ids.get(&point).map_or(0, BTreeMap::len)
    }

    /// Number of remembered fingerprints on `point`.
    #[must_use]
    pub fn fingerprints_on(&self, point: u16) -> usize {
        self.fingerprints.get(&point).map_or(0, BTreeMap::len)
    }
}

/// True if an entry seen at `seen` still blocks at `epoch`. No overflow near
/// `u64::MAX`.
const fn cooling(seen: u64, epoch: u64, cooling: u64) -> bool {
    epoch < seen || epoch - seen < cooling
}

fn blocked(map: Option<&BTreeMap<Hash32, Seen>>, key: &Hash32, epoch: u64, period: u64) -> bool {
    map.and_then(|m| m.get(key))
        .is_some_and(|seen| cooling(seen.epoch, epoch, period))
}

fn record(map: &mut BTreeMap<Hash32, Seen>, key: Hash32, seen: Seen, cfg: &AdmissionConfig) {
    map.retain(|_, s| cooling(s.epoch, seen.epoch, cfg.cooling_epochs));
    map.insert(key, seen);
    while map.len() > cfg.max_seen_per_point {
        // Forget the oldest insertion. Sequence numbers are unique, so the
        // key never decides in practice; it keeps the order total.
        let oldest = map
            .iter()
            .min_by_key(|(k, s)| (s.seq, **k))
            .map(|(k, _)| *k);
        match oldest {
            Some(k) => {
                map.remove(&k);
            }
            None => break,
        }
    }
}

/// The queue order key of `fingerprint` under `key` (smaller goes first).
#[must_use]
pub fn queue_rank(key: &Hash32, fingerprint: &Hash32) -> Hash32 {
    let mut h = domain_hasher(QUEUE_ORDER_DOMAIN);
    h.update(&key.0);
    h.update(&fingerprint.0);
    h.finish()
}

/// An entry waiting in a point's queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueEntry {
    /// Proposal id.
    pub id: Hash32,
    /// Behaviour fingerprint.
    pub fingerprint: Hash32,
    /// [`queue_rank`] of the fingerprint under this node's key: the
    /// eviction and pop order (smaller first).
    pub rank: Hash32,
    /// Proposer node id.
    pub proposer: u64,
    /// True if proposed by this node.
    pub local: bool,
}

impl QueueEntry {
    /// The queue order: `(rank, fingerprint)`, smaller first. The
    /// fingerprint breaks a rank tie, so the order never depends on where
    /// an entry sits in the queue's storage (fingerprints in one queue are
    /// distinct).
    fn order(&self) -> (Hash32, Hash32) {
        (self.rank, self.fingerprint)
    }
}

/// A successful admission.
#[derive(Debug, Clone)]
pub struct Admitted {
    /// The admitted policy. It stays usable with [`decide`] even if its
    /// queue entry is later evicted or never popped; see the module's
    /// notes for the Trial work.
    pub policy: AdmittedPolicy,
    /// An entry evicted from the queue to make room, if any. Its id and
    /// fingerprint are forgotten by the [`SeenSet`].
    pub evicted: Option<QueueEntry>,
}

/// The admission pipeline and its bounded state.
#[derive(Debug)]
pub struct Admission<C> {
    cfg: AdmissionConfig,
    capability: C,
    checks: Checks,
    seen: SeenSet,
    rate: BTreeMap<(u64, u16), u64>,
    newest_epoch: Option<u64>,
    queues: BTreeMap<u16, Vec<QueueEntry>>,
}

impl<C: CapabilityCheck> Admission<C> {
    /// Admission with the standard checks.
    ///
    /// # Errors
    /// [`ConfigError`] if `cfg` fails [`AdmissionConfig::validate`].
    pub fn new(cfg: AdmissionConfig, capability: C) -> Result<Self, ConfigError> {
        cfg.validate()?;
        Ok(Self {
            cfg,
            capability,
            checks: Checks::default(),
            seen: SeenSet::default(),
            rate: BTreeMap::new(),
            newest_epoch: None,
            queues: BTreeMap::new(),
        })
    }

    /// The injected capability check (e.g. to change grants).
    pub fn capability_mut(&mut self) -> &mut C {
        &mut self.capability
    }

    /// The dedup state.
    pub fn seen(&self) -> &SeenSet {
        &self.seen
    }

    /// The queue for `point`, in storage order: insertion order, except
    /// that an entry admitted by eviction takes the evicted entry's slot.
    /// Use [`Self::pop_next`] for the queue order.
    pub fn queue(&self, point: u16) -> &[QueueEntry] {
        self.queues.get(&point).map_or(&[], Vec::as_slice)
    }

    /// Remove and return the queued entry first in the queue order
    /// (smallest `(rank, fingerprint)`).
    ///
    /// Popping does not touch the [`SeenSet`]: the id and fingerprint stay
    /// blocked until their cooling period, counted from admission, ends.
    pub fn pop_next(&mut self, point: u16) -> Option<QueueEntry> {
        let q = self.queues.get_mut(&point)?;
        let at = q
            .iter()
            .enumerate()
            .min_by_key(|(_, e)| e.order())
            .map(|(i, _)| i)?;
        Some(q.remove(at))
    }

    /// Run the admission pipeline (see the module docs for the order).
    ///
    /// # Errors
    /// The first [`Rejection`] met.
    pub fn admit(&mut self, bytes: &[u8], ctx: AdmissionCtx) -> Result<Admitted, Rejection> {
        if bytes.len() > MAX_PROPOSAL_BYTES {
            return Err(Rejection::TooLarge { len: bytes.len() });
        }
        let proposal = Proposal::decode(bytes).map_err(Rejection::Malformed)?;
        if proposal.kind != Kind::Steps44 {
            return Err(Rejection::KindNotSupported(proposal.kind));
        }
        let steps = proposal
            .steps44()
            .ok_or(Rejection::Malformed(DecodeError::BadLength))?;
        // O(1); before the unsigned re-encode, so a stale epoch costs nothing.
        self.observe_epoch(ctx.epoch)?;

        // A decoded proposal is within every cap, so this cannot fail.
        let unsigned = proposal
            .unsigned_bytes()
            .map_err(|_| Rejection::Malformed(DecodeError::BadLength))?;

        self.capability
            .verify(&proposal, &unsigned)
            .map_err(|e| match e {
                CapabilityFailure::BadSignature => Rejection::BadSignature,
                CapabilityFailure::NoCapability => Rejection::NoCapability,
            })?;

        let point = proposal.point;
        let cooling = self.cfg.cooling_epochs;
        let id = proposal.id();
        if self.seen.id_blocked(point, &id, ctx.epoch, cooling)
            || self.queue(point).iter().any(|e| e.id == id)
        {
            return Err(Rejection::DuplicateId(id));
        }

        self.charge_rate(proposal.proposer, point, ctx.epoch)?;

        self.checks
            .check_steps(&steps.table)
            .map_err(Rejection::CheckFailed)?;

        let dense = expand_dense(&steps.table);
        let fp = fingerprint(&dense);
        if self
            .seen
            .fingerprint_blocked(point, &fp, ctx.epoch, cooling)
            || self.queue(point).iter().any(|e| e.fingerprint == fp)
        {
            return Err(Rejection::DuplicateFingerprint(fp));
        }

        self.checks
            .check_dense(&dense)
            .map_err(Rejection::DenseCheckFailed)?;

        let policy = AdmittedPolicy::new(point, id, fp, steps.table, dense);
        self.checks.band_guard_ready(&policy)?;

        let entry = QueueEntry {
            id,
            fingerprint: fp,
            rank: queue_rank(&self.cfg.queue_order_key, &fp),
            proposer: proposal.proposer,
            local: proposal.proposer == ctx.local_node,
        };
        let evicted = self.enqueue(point, entry)?;
        // Only now, with the proposal queued, is it recorded.
        if let Some(e) = &evicted {
            self.seen.forget(point, e);
        }
        self.seen.record(point, &entry, ctx.epoch, &self.cfg);
        Ok(Admitted { policy, evicted })
    }

    /// Refuse an epoch older than the newest seen, so an out-of-order epoch
    /// cannot reopen a rate slot. When the epoch advances, rate entries for
    /// older epochs are pruned.
    fn observe_epoch(&mut self, epoch: u64) -> Result<(), Rejection> {
        match self.newest_epoch {
            Some(newest) if epoch < newest => Err(Rejection::StaleEpoch),
            Some(newest) if epoch == newest => Ok(()),
            _ => {
                self.newest_epoch = Some(epoch);
                self.rate.retain(|_, e| *e >= epoch);
                Ok(())
            }
        }
    }

    /// One proposal per (proposer, point) per epoch. Runs after
    /// [`Self::observe_epoch`], so `epoch` is the newest epoch seen.
    fn charge_rate(&mut self, proposer: u64, point: u16, epoch: u64) -> Result<(), Rejection> {
        if self
            .rate
            .get(&(proposer, point))
            .is_some_and(|&e| e >= epoch)
        {
            return Err(Rejection::RateLimited);
        }
        self.rate.insert((proposer, point), epoch);
        Ok(())
    }

    /// Insert into the point's queue. Remote entries may hold at most half
    /// the capacity. When the entry's class is full, the entry last in the
    /// queue order in that class (old or new) loses. The caller has already
    /// refused an id or fingerprint queued on the point.
    ///
    /// An empty queue always has room (capacity is at least 2, so at least
    /// one remote slot), so a refusal here never leaves an empty queue
    /// behind.
    fn enqueue(&mut self, point: u16, entry: QueueEntry) -> Result<Option<QueueEntry>, Rejection> {
        let cap = self.cfg.queue_capacity;
        let remote_cap = cap / 2;
        let q = self.queues.entry(point).or_default();
        let remote = q.iter().filter(|e| !e.local).count();
        let has_room = q.len() < cap && (entry.local || remote < remote_cap);
        if has_room {
            q.push(entry);
            return Ok(None);
        }
        // Remote proposals never displace local ones.
        let rival = q
            .iter()
            .enumerate()
            .filter(|(_, e)| e.local == entry.local)
            .max_by_key(|(_, e)| e.order())
            .map(|(i, e)| (i, *e));
        match rival {
            Some((i, worst)) if worst.order() > entry.order() => {
                q[i] = entry;
                Ok(Some(worst))
            }
            _ => Err(Rejection::QueueFull),
        }
    }
}

/// Run a fixed probe set of decisions through the Band guard.
fn band_guard_ready(rule: &impl Scorer, policy: &AdmittedPolicy) -> Result<(), Rejection> {
    let probes: Vec<Candidate> = (0u32..8)
        .filter_map(|k| {
            // Spread the probe inputs over the space deterministically.
            let index = (k as usize * 8_191 + 4_097) % INPUT_SPACE;
            Features::from_index(index).map(|features| Candidate { id: k, features })
        })
        .collect();
    for margin in [0, 10 * QUANT, i64::MAX] {
        for n in 1..=probes.len() {
            decide(rule, policy, policy.point(), &probes[..n], margin)
                .map_err(|_| Rejection::BandGuardNotReady)?;
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::checker::MAX_BASE;
    use crate::proposal::Origin;
    use crate::repair::repair;
    use crate::steps44::Steps44;
    use policy_poc::rng::SplitMix64;
    use policy_poc::Feature;
    use std::cell::Cell;
    use std::collections::BTreeSet;

    /// Test-only hooks inside [`Checks`].
    #[derive(Default)]
    pub(super) struct Hooks {
        pub(super) steps_calls: usize,
        pub(super) dense_calls: usize,
        pub(super) lenient_steps: bool,
        pub(super) probe_rule: Option<Box<dyn Scorer>>,
    }

    pub(super) struct DynRule<'a>(pub(super) &'a dyn Scorer);

    impl Scorer for DynRule<'_> {
        fn score(&self, f: Features) -> i64 {
            self.0.score(f)
        }
    }

    const STUB_SIG_DOMAIN: &[u8] = b"cortex-stub-signature-v1";

    /// A test stand-in for signatures and capabilities. **Not a signature
    /// scheme**: the "signature" is a public hash anyone can compute. Test
    /// builds only.
    #[derive(Debug, Clone, Default)]
    pub(crate) struct StubCapability {
        grants: BTreeSet<(u64, u16)>,
    }

    impl StubCapability {
        fn grant(&mut self, node: u64, point: u16) {
            self.grants.insert((node, point));
        }

        fn revoke(&mut self, node: u64, point: u16) {
            self.grants.remove(&(node, point));
        }

        fn digest(proposer: u64, unsigned: &[u8]) -> Vec<u8> {
            let mut h = domain_hasher(STUB_SIG_DOMAIN);
            h.update(&proposer.to_be_bytes());
            h.update(unsigned);
            h.finish().0.to_vec()
        }

        pub(crate) fn sign(proposal: &mut Proposal) {
            proposal.signature =
                Self::digest(proposal.proposer, &proposal.unsigned_bytes().unwrap());
        }
    }

    impl CapabilityCheck for StubCapability {
        fn verify(&self, proposal: &Proposal, unsigned: &[u8]) -> Result<(), CapabilityFailure> {
            if proposal.signature != Self::digest(proposal.proposer, unsigned) {
                return Err(CapabilityFailure::BadSignature);
            }
            if !self.grants.contains(&(proposal.proposer, proposal.point)) {
                return Err(CapabilityFailure::NoCapability);
            }
            Ok(())
        }
    }

    const LOCAL: u64 = 7;
    const POINT: u16 = 1;
    const KEY: Hash32 = Hash32([0x5A; 32]);

    fn cfg() -> AdmissionConfig {
        AdmissionConfig::with_key(KEY)
    }

    fn ctx(epoch: u64) -> AdmissionCtx {
        AdmissionCtx {
            epoch,
            local_node: LOCAL,
        }
    }

    fn proposal(table: &PointsTable, proposer: u64, point: u16) -> Proposal {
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
        StubCapability::sign(&mut p);
        p
    }

    fn bytes(table: &PointsTable, proposer: u64, point: u16) -> Vec<u8> {
        proposal(table, proposer, point).encode().unwrap()
    }

    fn granting(nodes: &[u64]) -> StubCapability {
        let mut cap = StubCapability::default();
        for n in nodes {
            cap.grant(*n, POINT);
            cap.grant(*n, POINT + 1);
        }
        cap
    }

    fn admission(c: AdmissionConfig, nodes: &[u64]) -> Admission<StubCapability> {
        Admission::new(c, granting(nodes)).unwrap()
    }

    /// Admit one table through a fresh pipeline (for other modules' tests).
    pub(crate) fn admit_table(table: &PointsTable, epoch: u64) -> AdmittedPolicy {
        admission(cfg(), &[LOCAL])
            .admit(&bytes(table, LOCAL, POINT), ctx(epoch))
            .unwrap()
            .policy
    }

    /// The point [`admit_table`] admits for.
    pub(crate) const ADMIT_POINT: u16 = POINT;

    fn random_valid_table(rng: &mut SplitMix64) -> PointsTable {
        let mut t = PointsTable::zero();
        for feature in Feature::ALL {
            for s in t.steps.of_mut(feature) {
                *s = rng.below(4_001) as i64 - 2_000;
            }
        }
        repair(&t)
    }

    fn calls(adm: &Admission<StubCapability>) -> (usize, usize) {
        (adm.checks.test.steps_calls, adm.checks.test.dense_calls)
    }

    fn code(r: Result<Admitted, Rejection>) -> &'static str {
        match r {
            Ok(_) => "ok",
            Err(e) => e.reason_code(),
        }
    }

    fn rank_of(t: &PointsTable) -> Hash32 {
        queue_rank(&KEY, &fingerprint(&expand_dense(t)))
    }

    #[test]
    fn fixed_rule_is_admitted() {
        let p = admit_table(&Steps44::fixed_rule().table, 0);
        assert_eq!(p.point(), POINT);
        assert_eq!(p.table(), &Steps44::fixed_rule().table);
    }

    #[test]
    fn config_is_validated() {
        assert_eq!(cfg().validate(), Ok(()));
        let bad = [
            (
                AdmissionConfig {
                    queue_capacity: 1,
                    ..cfg()
                },
                ConfigError::QueueCapacity,
            ),
            (
                AdmissionConfig {
                    cooling_epochs: 0,
                    ..cfg()
                },
                ConfigError::CoolingEpochs,
            ),
            (
                AdmissionConfig {
                    max_seen_per_point: 0,
                    ..cfg()
                },
                ConfigError::MaxSeenPerPoint,
            ),
            (
                AdmissionConfig {
                    queue_capacity: QUEUE_CAPACITY_LIMIT + 1,
                    ..cfg()
                },
                ConfigError::QueueCapacity,
            ),
            (
                AdmissionConfig {
                    max_seen_per_point: MAX_SEEN_PER_POINT_LIMIT + 1,
                    ..cfg()
                },
                ConfigError::MaxSeenPerPoint,
            ),
        ];
        for (c, e) in bad {
            assert_eq!(Admission::new(c, granting(&[])).err(), Some(e));
        }
        let at_limits = AdmissionConfig {
            queue_capacity: QUEUE_CAPACITY_LIMIT,
            max_seen_per_point: MAX_SEEN_PER_POINT_LIMIT,
            ..cfg()
        };
        assert_eq!(at_limits.validate(), Ok(()));
    }

    /// The queue order key never appears in `Debug` output, of the config
    /// or of the pipeline holding it.
    #[test]
    fn debug_redacts_the_queue_order_key() {
        // 0x5A = 90; none of the other fields print a 90.
        let key_byte = format!("{}", KEY.0[0]);
        let c = format!("{:?}", cfg());
        assert!(c.contains("<redacted>"), "{c}");
        assert!(!c.contains(&key_byte), "{c}");
        let a = format!("{:?}", admission(cfg(), &[LOCAL]));
        assert!(!a.contains(&key_byte), "{a}");
    }

    #[test]
    fn cheap_rejections_never_reach_the_checker() {
        let mut adm = admission(cfg(), &[LOCAL]);
        let rule = Steps44::fixed_rule().table;
        let good = proposal(&rule, LOCAL, POINT);

        assert_eq!(
            code(adm.admit(&vec![0; MAX_PROPOSAL_BYTES + 1], ctx(0))),
            "too_large"
        );
        assert_eq!(code(adm.admit(&[1, 2, 3], ctx(0))), "malformed");

        let mut netcap = good.clone();
        netcap.kind = Kind::Netcap;
        netcap.body = vec![1, 2, 3];
        StubCapability::sign(&mut netcap);
        assert_eq!(
            code(adm.admit(&netcap.encode().unwrap(), ctx(0))),
            "kind_not_supported"
        );

        let mut forged = good.clone();
        forged.signature[0] ^= 1;
        assert_eq!(
            code(adm.admit(&forged.encode().unwrap(), ctx(0))),
            "bad_signature"
        );

        assert_eq!(
            code(adm.admit(&bytes(&rule, 99, POINT), ctx(0))),
            "no_capability"
        );
        assert_eq!(
            code(adm.admit(&bytes(&rule, LOCAL, POINT + 7), ctx(0))),
            "no_capability"
        );
        assert_eq!(calls(&adm), (0, 0));

        // The first good one reaches both checks.
        assert_eq!(code(adm.admit(&good.encode().unwrap(), ctx(0))), "ok");
        assert_eq!(calls(&adm), (1, 1));

        // Same peer, point and epoch: rate limited before any check.
        let mut rng = SplitMix64::new(1);
        let other = bytes(&random_valid_table(&mut rng), LOCAL, POINT);
        assert_eq!(code(adm.admit(&other, ctx(0))), "rate_limited");
        // Same table next epoch: duplicate id before any check.
        assert_eq!(
            code(adm.admit(&good.encode().unwrap(), ctx(1))),
            "duplicate_id"
        );
        assert_eq!(calls(&adm), (1, 1));

        // Revoking the capability takes effect immediately.
        adm.capability_mut().revoke(LOCAL, POINT);
        assert_eq!(code(adm.admit(&other, ctx(2))), "no_capability");
        assert_eq!(calls(&adm), (1, 1));
    }

    #[test]
    fn duplicate_fingerprint_and_cooling() {
        let mut adm = admission(cfg(), &[LOCAL, 50]);
        let rule = Steps44::fixed_rule().table;
        assert_eq!(code(adm.admit(&bytes(&rule, LOCAL, POINT), ctx(0))), "ok");
        // Balance steps of 9 instead of 8 keep the lexicographic order (the
        // spread is 63 < QUANT), so the fingerprint is the same while the id
        // differs.
        let mut same_order = rule;
        same_order.steps.balance = [9; 7];
        let p = proposal(&same_order, LOCAL, POINT);
        assert_ne!(p.id(), proposal(&rule, LOCAL, POINT).id());
        assert_eq!(
            code(adm.admit(&p.encode().unwrap(), ctx(1))),
            "duplicate_fingerprint"
        );
        // Keyed to the point, not the proposer: another proposer is blocked
        // on the same point, and the same policy is fine on another point.
        assert_eq!(
            code(adm.admit(&bytes(&rule, 50, POINT), ctx(1))),
            "duplicate_id"
        );
        assert_eq!(code(adm.admit(&bytes(&rule, 50, POINT + 1), ctx(2))), "ok");
        // Exact boundary: blocked at cooling - 1, free at cooling (once the
        // queued copy has been taken off the queue).
        let last_blocked = ctx(DEFAULT_COOLING_EPOCHS - 1);
        assert_eq!(
            code(adm.admit(&bytes(&rule, LOCAL, POINT), last_blocked)),
            "duplicate_id"
        );
        assert!(adm.pop_next(POINT).is_some());
        let free = ctx(DEFAULT_COOLING_EPOCHS);
        assert_eq!(code(adm.admit(&bytes(&rule, LOCAL, POINT), free)), "ok");
    }

    /// Past cooling but still queued: the same id is refused before the
    /// checker, and the same fingerprint before the dense check.
    #[test]
    fn queued_entry_is_refused_before_expensive_work() {
        let mut adm = admission(cfg(), &[LOCAL]);
        let rule = Steps44::fixed_rule().table;
        assert_eq!(code(adm.admit(&bytes(&rule, LOCAL, POINT), ctx(0))), "ok");
        assert_eq!(calls(&adm), (1, 1));
        let later = ctx(DEFAULT_COOLING_EPOCHS + 1);
        assert_eq!(
            code(adm.admit(&bytes(&rule, LOCAL, POINT), later)),
            "duplicate_id"
        );
        assert_eq!(calls(&adm), (1, 1));
        // Same order (so same fingerprint), different id.
        let mut same_order = rule;
        same_order.steps.balance = [9; 7];
        assert_eq!(
            code(adm.admit(&bytes(&same_order, LOCAL, POINT), later)),
            "duplicate_fingerprint"
        );
        assert_eq!(calls(&adm), (2, 1));
        assert_eq!(adm.queue(POINT).len(), 1);
    }

    /// A replayed copy refused by the id dedup does not use its proposer's
    /// rate slot: the proposer's fresh proposal in the same epoch is fine.
    #[test]
    fn replay_refused_by_id_does_not_use_the_rate_slot() {
        let mut adm = admission(cfg(), &[LOCAL]);
        let mut rng = SplitMix64::new(0x5107);
        let old = bytes(&random_valid_table(&mut rng), LOCAL, POINT);
        let fresh = bytes(&random_valid_table(&mut rng), LOCAL, POINT);
        assert_eq!(code(adm.admit(&old, ctx(0))), "ok");
        assert_eq!(code(adm.admit(&old, ctx(1))), "duplicate_id");
        assert_eq!(code(adm.admit(&fresh, ctx(1))), "ok");
    }

    /// Over the cap, the id and fingerprint of the same (oldest) admission
    /// are forgotten, also when every admission is in the same epoch, and
    /// the entry just recorded is never the one forgotten.
    #[test]
    fn seen_cap_forgets_the_oldest_admission_from_both_maps() {
        let c = AdmissionConfig {
            max_seen_per_point: 2,
            ..cfg()
        };
        let mut seen = SeenSet::default();
        let mut rng = SplitMix64::new(0x5E9);
        // Each new id sorts before every older one, so a tie-break by key
        // would forget the entry just recorded.
        let entries: Vec<QueueEntry> = (0..6u8)
            .map(|i| {
                let fp = fingerprint(&expand_dense(&random_valid_table(&mut rng)));
                QueueEntry {
                    id: Hash32([200 - i; 32]),
                    fingerprint: fp,
                    rank: queue_rank(&KEY, &fp),
                    proposer: LOCAL,
                    local: true,
                }
            })
            .collect();
        for (i, e) in entries.iter().enumerate() {
            seen.record(POINT, e, 3, &c);
            let kept: Vec<bool> = entries[..=i]
                .iter()
                .map(|x| {
                    let id = seen.id_blocked(POINT, &x.id, 3, 7);
                    let fp = seen.fingerprint_blocked(POINT, &x.fingerprint, 3, 7);
                    assert_eq!(id, fp, "both maps agree");
                    id
                })
                .collect();
            let first_kept = i.saturating_sub(1);
            for (j, k) in kept.iter().enumerate() {
                assert_eq!(*k, j >= first_kept, "after {i}: entry {j}");
            }
        }
    }

    /// A rank tie is broken by fingerprint, whatever the storage order.
    #[test]
    fn rank_ties_break_by_fingerprint() {
        let entry = |fp: u8| QueueEntry {
            id: Hash32([fp; 32]),
            fingerprint: Hash32([fp; 32]),
            rank: Hash32::ZERO,
            proposer: 100,
            local: false,
        };
        let two = AdmissionConfig {
            queue_capacity: 2,
            ..cfg()
        };
        // Pop order, with both storage orders.
        for order in [[1u8, 2], [2, 1]] {
            let mut adm = admission(two, &[]);
            adm.queues
                .insert(POINT, order.iter().map(|&f| entry(f)).collect());
            assert_eq!(adm.pop_next(POINT).map(|e| e.fingerprint.0[0]), Some(1));
        }
        // Eviction: the one remote slot holds fp 3; fp 2, with an equal
        // rank, wins it; fp 4 then loses to fp 2.
        let mut adm = admission(two, &[]);
        adm.queues.insert(POINT, vec![entry(3)]);
        assert_eq!(adm.enqueue(POINT, entry(2)), Ok(Some(entry(3))));
        assert_eq!(adm.enqueue(POINT, entry(4)), Err(Rejection::QueueFull));
    }

    #[test]
    fn cooling_has_no_overflow_near_u64_max() {
        assert!(cooling(u64::MAX, u64::MAX, 7));
        assert!(cooling(u64::MAX - 3, u64::MAX, 7));
        assert!(!cooling(u64::MAX - 7, u64::MAX, 7));
        assert!(cooling(10, 5, 7), "a future entry still blocks");
    }

    /// Regression: the id zeroes the base, so an invalid-base proposal
    /// shares its id with the valid base-0 one. Rejecting the first must not
    /// block the second.
    #[test]
    fn invalid_base_does_not_poison_the_valid_id() {
        let mut adm = admission(cfg(), &[LOCAL]);
        let rule = Steps44::fixed_rule().table;
        let mut bad = rule;
        bad.base = MAX_BASE + 1;
        assert_eq!(
            proposal(&bad, LOCAL, POINT).id(),
            proposal(&rule, LOCAL, POINT).id()
        );
        assert_eq!(
            code(adm.admit(&bytes(&bad, LOCAL, POINT), ctx(0))),
            "check_failed"
        );
        assert_eq!(adm.seen().ids_on(POINT), 0);
        assert_eq!(code(adm.admit(&bytes(&rule, LOCAL, POINT), ctx(1))), "ok");
    }

    /// Regression: a QueueFull proposal is not recorded, so it can be
    /// resubmitted once the queue drains.
    #[test]
    fn queue_full_then_retry_after_drain() {
        let c = AdmissionConfig {
            queue_capacity: 2,
            ..cfg()
        };
        let mut adm = admission(c, &[LOCAL, 100, 101]);
        let mut rng = SplitMix64::new(0xF011);
        let mut a = random_valid_table(&mut rng);
        let mut b = random_valid_table(&mut rng);
        if rank_of(&a) > rank_of(&b) {
            std::mem::swap(&mut a, &mut b);
        }
        // One remote slot: a holds it, b ranks worse and loses.
        assert_eq!(code(adm.admit(&bytes(&a, 100, POINT), ctx(0))), "ok");
        assert_eq!(
            code(adm.admit(&bytes(&b, 101, POINT), ctx(0))),
            "queue_full"
        );
        assert_eq!(adm.seen().ids_on(POINT), 1);
        assert_eq!(adm.seen().fingerprints_on(POINT), 1);
        assert_eq!(adm.pop_next(POINT).map(|e| e.proposer), Some(100));
        assert_eq!(code(adm.admit(&bytes(&b, 101, POINT), ctx(1))), "ok");
    }

    /// Regression: a DuplicateFingerprint rejection does not record the new
    /// id, so it is free once the fingerprint's cooling ends.
    #[test]
    fn duplicate_fingerprint_does_not_extend_the_id_block() {
        let mut adm = admission(cfg(), &[LOCAL]);
        let rule = Steps44::fixed_rule().table;
        let mut same_order = rule;
        same_order.steps.balance = [9; 7];
        assert_eq!(code(adm.admit(&bytes(&rule, LOCAL, POINT), ctx(0))), "ok");
        assert!(adm.pop_next(POINT).is_some());
        let late = DEFAULT_COOLING_EPOCHS - 1;
        assert_eq!(
            code(adm.admit(&bytes(&same_order, LOCAL, POINT), ctx(late))),
            "duplicate_fingerprint"
        );
        assert_eq!(
            code(adm.admit(&bytes(&same_order, LOCAL, POINT), ctx(late + 1))),
            "ok"
        );
    }

    /// Regression: rejected proposals use no seen-set capacity, and the cap
    /// forgets the oldest admitted entry first.
    #[test]
    fn rejected_proposals_do_not_consume_seen_capacity() {
        let c = AdmissionConfig {
            max_seen_per_point: 2,
            ..cfg()
        };
        let mut adm = admission(c, &[LOCAL]);
        let mut rng = SplitMix64::new(0xCA9);
        for epoch in 0..20 {
            let mut bad = random_valid_table(&mut rng);
            bad.steps.rtt[0] = QUANT;
            assert_eq!(
                code(adm.admit(&bytes(&bad, LOCAL, POINT), ctx(epoch))),
                "check_failed"
            );
        }
        assert_eq!(adm.seen().ids_on(POINT), 0);
        assert_eq!(adm.seen().fingerprints_on(POINT), 0);

        let tables: Vec<PointsTable> = (0..3).map(|_| random_valid_table(&mut rng)).collect();
        for (i, t) in tables.iter().enumerate() {
            let epoch = 20 + i as u64;
            assert_eq!(code(adm.admit(&bytes(t, LOCAL, POINT), ctx(epoch))), "ok");
            assert!(adm.pop_next(POINT).is_some());
        }
        assert_eq!(adm.seen().ids_on(POINT), 2);
        // The oldest (tables[0]) was forgotten; the newest is still blocked.
        assert_eq!(
            code(adm.admit(&bytes(&tables[2], LOCAL, POINT), ctx(23))),
            "duplicate_id"
        );
        assert_eq!(
            code(adm.admit(&bytes(&tables[0], LOCAL, POINT), ctx(24))),
            "ok"
        );
    }

    /// An entry evicted from the queue was never trialled, so it is
    /// forgotten and may be proposed again.
    #[test]
    fn evicted_entry_is_forgotten() {
        let c = AdmissionConfig {
            queue_capacity: 2,
            ..cfg()
        };
        let mut adm = admission(c, &[LOCAL, 100, 101]);
        let mut rng = SplitMix64::new(0xE71C);
        let mut a = random_valid_table(&mut rng);
        let mut b = random_valid_table(&mut rng);
        if rank_of(&a) < rank_of(&b) {
            std::mem::swap(&mut a, &mut b);
        }
        // a ranks worse; b evicts it.
        assert_eq!(code(adm.admit(&bytes(&a, 100, POINT), ctx(0))), "ok");
        let r = adm.admit(&bytes(&b, 101, POINT), ctx(0)).unwrap();
        assert_eq!(r.evicted.map(|e| e.proposer), Some(100));
        assert_eq!(adm.seen().ids_on(POINT), 1);
        assert!(adm.pop_next(POINT).is_some());
        assert_eq!(code(adm.admit(&bytes(&a, 100, POINT), ctx(1))), "ok");
    }

    /// Epochs 5, 4, 5: the out-of-order 4 is refused and cannot reopen
    /// epoch 5's slot.
    #[test]
    fn out_of_order_epoch_cannot_reopen_the_rate_limit() {
        let mut adm = admission(cfg(), &[LOCAL]);
        let mut rng = SplitMix64::new(0x545);
        let t: Vec<PointsTable> = (0..3).map(|_| random_valid_table(&mut rng)).collect();
        assert_eq!(code(adm.admit(&bytes(&t[0], LOCAL, POINT), ctx(5))), "ok");
        assert_eq!(
            code(adm.admit(&bytes(&t[1], LOCAL, POINT), ctx(4))),
            "stale_epoch"
        );
        assert_eq!(
            code(adm.admit(&bytes(&t[2], LOCAL, POINT), ctx(5))),
            "rate_limited"
        );
        assert_eq!(code(adm.admit(&bytes(&t[2], LOCAL, POINT), ctx(6))), "ok");
    }

    #[test]
    fn checker_rejections() {
        let mut adm = admission(cfg(), &[LOCAL]);
        let mut bad = Steps44::fixed_rule().table;
        bad.steps.rtt[0] = 100;
        match adm.admit(&bytes(&bad, LOCAL, POINT), ctx(0)) {
            Err(Rejection::CheckFailed(e)) => assert!(matches!(
                e.first(),
                Some(checker::CheckFailure::Direction { .. })
            )),
            other => panic!("{other:?}"),
        }

        // A table only the dense check catches, behind a lenient step check.
        let mut adm = admission(cfg(), &[LOCAL]);
        adm.checks.test.lenient_steps = true;
        let mut t = PointsTable::zero();
        t.steps.delivery[0] = QUANT;
        t.steps.balance[0] = 2 * QUANT;
        assert_eq!(
            code(adm.admit(&bytes(&t, LOCAL, POINT), ctx(0))),
            "dense_check_failed"
        );
    }

    /// The Band guard probe, triggered through `admit` with a rule that
    /// scores differently on every call (so `decide`'s recomputation
    /// disagrees with `band_pick`).
    #[test]
    fn band_guard_not_ready_through_admit() {
        struct Drifting(Cell<i64>);
        impl Scorer for Drifting {
            fn score(&self, _f: Features) -> i64 {
                let v = self.0.get();
                self.0.set(v - 1_000);
                v
            }
        }
        let mut adm = admission(cfg(), &[LOCAL]);
        adm.checks.test.probe_rule = Some(Box::new(Drifting(Cell::new(0))));
        let rule = Steps44::fixed_rule().table;
        assert_eq!(
            code(adm.admit(&bytes(&rule, LOCAL, POINT), ctx(0))),
            "band_guard_not_ready"
        );
        assert_eq!(adm.seen().ids_on(POINT), 0);
        assert!(adm.queue(POINT).is_empty());
    }

    fn shuffle<T>(v: &mut [T], rng: &mut SplitMix64) {
        for i in (1..v.len()).rev() {
            let j = rng.below(i as u64 + 1) as usize;
            v.swap(i, j);
        }
    }

    /// Submit `tables` from distinct remote peers in the given order and
    /// return the ranks left in the queue.
    fn survivors(key: Hash32, tables: &[(u64, PointsTable)]) -> Vec<Hash32> {
        let peers: Vec<u64> = tables.iter().map(|(p, _)| *p).collect();
        let mut adm = admission(AdmissionConfig::with_key(key), &peers);
        for (peer, t) in tables {
            let r = adm.admit(&bytes(t, *peer, POINT), ctx(0));
            assert!(matches!(code(r), "ok" | "queue_full"));
            assert!(adm.queue(POINT).len() <= 2, "remote share capped at half");
        }
        let mut kept: Vec<Hash32> = adm.queue(POINT).iter().map(|e| e.rank).collect();
        kept.sort();
        kept
    }

    #[test]
    fn queue_bounds_reservation_and_deterministic_eviction() {
        let mut rng = SplitMix64::new(0x0E0E);
        let mut tables: Vec<(u64, PointsTable)> = (100..140)
            .map(|peer| (peer, random_valid_table(&mut rng)))
            .collect();
        let mut ranks: Vec<Hash32> = tables.iter().map(|(_, t)| rank_of(t)).collect();
        ranks.sort();
        // The two smallest ranks survive, in every submission order tried.
        for _ in 0..5 {
            shuffle(&mut tables, &mut rng);
            assert_eq!(survivors(KEY, &tables), ranks[..2].to_vec());
        }
        // The order depends on the node key, not the raw fingerprint.
        let by_fp = {
            let mut fps: Vec<(Hash32, Hash32)> = tables
                .iter()
                .map(|(_, t)| {
                    let fp = fingerprint(&expand_dense(t));
                    (fp, queue_rank(&KEY, &fp))
                })
                .collect();
            fps.sort();
            let mut r = vec![fps[0].1, fps[1].1];
            r.sort();
            r
        };
        assert_ne!(by_fp, ranks[..2].to_vec());

        // Local proposals still have their reserved half.
        let mut adm = admission(cfg(), &(100..140).chain([LOCAL]).collect::<Vec<_>>());
        for (peer, t) in &tables {
            let _ = adm.admit(&bytes(t, *peer, POINT), ctx(0));
        }
        for epoch in 0..2 {
            let t = random_valid_table(&mut rng);
            assert_eq!(code(adm.admit(&bytes(&t, LOCAL, POINT), ctx(epoch))), "ok");
        }
        assert_eq!(adm.queue(POINT).len(), 4);
        // A third local proposal competes only with local entries.
        let t = random_valid_table(&mut rng);
        let _ = adm.admit(&bytes(&t, LOCAL, POINT), ctx(2));
        let q = adm.queue(POINT);
        assert_eq!(q.len(), 4);
        assert_eq!(q.iter().filter(|e| e.local).count(), 2);
        // pop_next drains in rank order.
        let first = adm.pop_next(POINT).unwrap();
        assert!(adm.queue(POINT).iter().all(|e| e.rank > first.rank));
    }

    #[test]
    fn flooding_work_is_bounded() {
        let mut adm = admission(cfg(), &[LOCAL, 200]);
        let mut rng = SplitMix64::new(0xF100D);
        // One authorised peer sends 300 distinct tables in one epoch: one
        // reaches the checker.
        for _ in 0..300 {
            let t = random_valid_table(&mut rng);
            let _ = adm.admit(&bytes(&t, 200, POINT), ctx(5));
        }
        assert_eq!(calls(&adm), (1, 1));
        // 300 unauthorised peers: none reach the checker.
        for peer in 1_000..1_300 {
            let t = random_valid_table(&mut rng);
            let r = adm.admit(&bytes(&t, peer, POINT), ctx(5));
            assert_eq!(code(r), "no_capability");
        }
        assert_eq!(calls(&adm), (1, 1));
        // Replays of one valid proposal over many epochs: dedup by id.
        let t = random_valid_table(&mut rng);
        let b = bytes(&t, 200, POINT);
        let mut ok = 0;
        for epoch in 6..6 + DEFAULT_COOLING_EPOCHS {
            if adm.admit(&b, ctx(epoch)).is_ok() {
                ok += 1;
            }
        }
        assert_eq!(ok, 1);
        assert_eq!(calls(&adm), (2, 2));
        assert_eq!(adm.queue(POINT).len(), 2);
        assert_eq!(adm.seen().ids_on(POINT), 2);
    }

    #[test]
    fn reason_codes_are_stable() {
        let all = [
            (Rejection::TooLarge { len: 0 }, "too_large"),
            (Rejection::Malformed(DecodeError::Truncated), "malformed"),
            (
                Rejection::KindNotSupported(Kind::Netcap),
                "kind_not_supported",
            ),
            (Rejection::BadSignature, "bad_signature"),
            (Rejection::NoCapability, "no_capability"),
            (Rejection::RateLimited, "rate_limited"),
            (Rejection::StaleEpoch, "stale_epoch"),
            (Rejection::DuplicateId(Hash32::ZERO), "duplicate_id"),
            (
                Rejection::DuplicateFingerprint(Hash32::ZERO),
                "duplicate_fingerprint",
            ),
            (Rejection::CheckFailed(CheckErrors(vec![])), "check_failed"),
            (
                Rejection::DenseCheckFailed(DenseFailure::ScoreBound { index: 0, score: 0 }),
                "dense_check_failed",
            ),
            (Rejection::BandGuardNotReady, "band_guard_not_ready"),
            (Rejection::QueueFull, "queue_full"),
        ];
        for (r, c) in all {
            assert_eq!(r.reason_code(), c);
        }
    }
}
