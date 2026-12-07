//! Admission, steps 1 to 6 of spec §4, cheapest check first.
//!
//! [`Admission::admit`] runs, in order, stopping at the first failure:
//!
//! 1. size cap ([`MAX_PROPOSAL_BYTES`]), strict decode, and kind (only
//!    STEPS44; NETCAP is reserved and rejected, DEFAULTS-USED Q7);
//! 2. signature and `propose` capability on the point, through an injected
//!    [`CapabilityCheck`] (real signatures are the kernel's job; this crate
//!    ships only [`StubCapability`] for tests);
//! 3. per-peer rate limit: one proposal per (proposer, point) per epoch,
//!    charged before any table work, so a flood costs at most one check per
//!    peer, point and epoch;
//! 4. id dedup within the cooling period ([`SeenSet`], keyed by point);
//! 5. the V2 step checker (O(43));
//! 6. dense expansion and fingerprint, then fingerprint dedup;
//! 7. the dense check by enumeration;
//! 8. Band guard readiness: a fixed probe set of decisions through
//!    [`decide`] must succeed;
//! 9. the bounded per-point queue (capacity 4, at most half for remote
//!    proposals, deterministic eviction by fingerprint order).
//!
//! The kernel never repairs a proposal: any failure is a rejection with a
//! stable [`Rejection::reason_code`].
//!
//! The spec lists fingerprint dedup before the checker. The fingerprint
//! needs the 65,536-point expansion, which costs far more than the 43-step
//! checker, so this pipeline dedups ids before the step checker and
//! fingerprints after it.

use std::collections::{BTreeMap, BTreeSet};

use policy_poc::{Candidate, Features, FixedRule, PointsTable, INPUT_SPACE, QUANT};

use crate::band_guard::{decide, AdmittedPolicy};
use crate::checker::{self, CheckErrors, CheckReport, DenseFailure};
use crate::hash::{domain_hasher, Hash32};
use crate::proposal::{DecodeError, Kind, Proposal, MAX_PROPOSAL_BYTES};
use crate::steps44::{expand_dense, fingerprint, DenseTable};

/// Default per-point queue capacity (spec §4 step 6, Fable's suggestion).
pub const DEFAULT_QUEUE_CAPACITY: usize = 4;
/// Default cooling period for id and fingerprint dedup, in epochs.
pub const DEFAULT_COOLING_EPOCHS: u64 = 7;
/// Default cap on remembered ids or fingerprints per point.
pub const DEFAULT_MAX_SEEN_PER_POINT: usize = 1024;

/// Why a signature or capability check failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityFailure {
    /// The signature does not verify for the claimed proposer.
    BadSignature,
    /// The proposer holds no `propose` capability on this point.
    NoCapability,
}

/// Signature and capability check, injected by the kernel.
pub trait CapabilityCheck {
    /// Check `proposal.signature` over `unsigned` (the canonical bytes with
    /// an empty signature) and the proposer's capability on the point.
    ///
    /// # Errors
    /// The failure found.
    fn verify(&self, proposal: &Proposal, unsigned: &[u8]) -> Result<(), CapabilityFailure>;
}

/// The checker used by admission. Injectable so tests can count calls.
pub trait PolicyChecker {
    /// The V2 step checker.
    ///
    /// # Errors
    /// Every failure, in V2 order.
    fn check_steps(&self, table: &PointsTable) -> Result<CheckReport, CheckErrors>;
    /// The dense check by enumeration.
    ///
    /// # Errors
    /// The first failure found.
    fn check_dense(&self, dense: &DenseTable) -> Result<(), DenseFailure>;
}

/// The checks in [`crate::checker`].
#[derive(Debug, Clone, Copy, Default)]
pub struct StandardChecker;

impl PolicyChecker for StandardChecker {
    fn check_steps(&self, table: &PointsTable) -> Result<CheckReport, CheckErrors> {
        checker::check_steps(table)
    }

    fn check_dense(&self, dense: &DenseTable) -> Result<(), DenseFailure> {
        checker::check_dense(dense)
    }
}

const STUB_SIG_DOMAIN: &[u8] = b"cortex-stub-signature-v1";

/// A test stand-in for signatures and capabilities. **Not a signature
/// scheme**: the "signature" is a public hash anyone can compute. It exists
/// so the admission order and rejections can be tested.
#[derive(Debug, Clone, Default)]
pub struct StubCapability {
    grants: BTreeSet<(u64, u16)>,
}

impl StubCapability {
    /// No grants.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Grant `node` a `propose` capability on `point`.
    pub fn grant(&mut self, node: u64, point: u16) {
        self.grants.insert((node, point));
    }

    /// Revoke it.
    pub fn revoke(&mut self, node: u64, point: u16) {
        self.grants.remove(&(node, point));
    }

    /// The stub signature for `proposal` (over its unsigned bytes).
    #[must_use]
    pub fn signature(proposal: &Proposal) -> Vec<u8> {
        let mut h = domain_hasher(STUB_SIG_DOMAIN);
        h.update(&proposal.proposer.to_be_bytes());
        h.update(&proposal.unsigned_bytes());
        h.finish().0.to_vec()
    }

    /// Set the stub signature on `proposal`.
    pub fn sign(proposal: &mut Proposal) {
        proposal.signature = Self::signature(proposal);
    }
}

impl CapabilityCheck for StubCapability {
    fn verify(&self, proposal: &Proposal, unsigned: &[u8]) -> Result<(), CapabilityFailure> {
        let mut h = domain_hasher(STUB_SIG_DOMAIN);
        h.update(&proposal.proposer.to_be_bytes());
        h.update(unsigned);
        if proposal.signature != h.finish().0 {
            return Err(CapabilityFailure::BadSignature);
        }
        if !self.grants.contains(&(proposal.proposer, proposal.point)) {
            return Err(CapabilityFailure::NoCapability);
        }
        Ok(())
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
    /// The id was seen on this point within the cooling period.
    DuplicateId(Hash32),
    /// The behaviour fingerprint was seen on this point within the cooling
    /// period.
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdmissionConfig {
    /// Epochs an id or fingerprint stays blocked after it is first seen.
    pub cooling_epochs: u64,
    /// Queue capacity per point. At most half of it may hold remote
    /// proposals; the rest is reserved for local ones.
    pub queue_capacity: usize,
    /// Cap on remembered ids, and separately fingerprints, per point (oldest
    /// forgotten first).
    pub max_seen_per_point: usize,
}

impl Default for AdmissionConfig {
    fn default() -> Self {
        Self {
            cooling_epochs: DEFAULT_COOLING_EPOCHS,
            queue_capacity: DEFAULT_QUEUE_CAPACITY,
            max_seen_per_point: DEFAULT_MAX_SEEN_PER_POINT,
        }
    }
}

/// Ids and fingerprints seen per point, with the epoch first seen.
/// Keyed by decision point, never by proposer (DEFAULTS-USED Q6).
#[derive(Debug, Clone, Default)]
pub struct SeenSet {
    ids: BTreeMap<u16, BTreeMap<Hash32, u64>>,
    fingerprints: BTreeMap<u16, BTreeMap<Hash32, u64>>,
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

    fn record_id(&mut self, point: u16, id: Hash32, epoch: u64, cfg: &AdmissionConfig) {
        record(self.ids.entry(point).or_default(), id, epoch, cfg);
    }

    fn record_fingerprint(&mut self, point: u16, fp: Hash32, epoch: u64, cfg: &AdmissionConfig) {
        record(self.fingerprints.entry(point).or_default(), fp, epoch, cfg);
    }

    /// Number of remembered ids on `point`.
    #[must_use]
    pub fn ids_on(&self, point: u16) -> usize {
        self.ids.get(&point).map_or(0, BTreeMap::len)
    }
}

fn blocked(map: Option<&BTreeMap<Hash32, u64>>, key: &Hash32, epoch: u64, cooling: u64) -> bool {
    map.and_then(|m| m.get(key))
        .is_some_and(|&seen| epoch < seen.saturating_add(cooling))
}

fn record(map: &mut BTreeMap<Hash32, u64>, key: Hash32, epoch: u64, cfg: &AdmissionConfig) {
    map.retain(|_, seen| epoch < seen.saturating_add(cfg.cooling_epochs));
    map.insert(key, epoch);
    while map.len() > cfg.max_seen_per_point {
        // Forget the oldest; ties by key order. Deterministic.
        let oldest = map.iter().min_by_key(|(k, e)| (**e, **k)).map(|(k, _)| *k);
        match oldest {
            Some(k) => {
                map.remove(&k);
            }
            None => break,
        }
    }
}

/// An entry waiting in a point's queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueEntry {
    /// Proposal id.
    pub id: Hash32,
    /// Behaviour fingerprint (the eviction order key).
    pub fingerprint: Hash32,
    /// Proposer node id.
    pub proposer: u64,
    /// True if proposed by this node.
    pub local: bool,
}

/// A successful admission.
#[derive(Debug, Clone)]
pub struct Admitted {
    /// The admitted policy.
    pub policy: AdmittedPolicy,
    /// An entry evicted from the queue to make room, if any.
    pub evicted: Option<QueueEntry>,
}

/// The admission pipeline and its bounded state.
#[derive(Debug)]
pub struct Admission<C, K = StandardChecker> {
    cfg: AdmissionConfig,
    capability: C,
    checker: K,
    seen: SeenSet,
    rate: BTreeMap<(u64, u16), u64>,
    queues: BTreeMap<u16, Vec<QueueEntry>>,
}

impl<C: CapabilityCheck> Admission<C, StandardChecker> {
    /// Admission with the standard checker.
    pub fn new(cfg: AdmissionConfig, capability: C) -> Self {
        Self::with_checker(cfg, capability, StandardChecker)
    }
}

impl<C: CapabilityCheck, K: PolicyChecker> Admission<C, K> {
    /// Admission with an injected checker.
    pub fn with_checker(cfg: AdmissionConfig, capability: C, checker: K) -> Self {
        Self {
            cfg,
            capability,
            checker,
            seen: SeenSet::default(),
            rate: BTreeMap::new(),
            queues: BTreeMap::new(),
        }
    }

    /// The injected capability check (e.g. to change grants in tests).
    pub fn capability_mut(&mut self) -> &mut C {
        &mut self.capability
    }

    /// The injected checker.
    pub fn checker(&self) -> &K {
        &self.checker
    }

    /// The dedup state.
    pub fn seen(&self) -> &SeenSet {
        &self.seen
    }

    /// The queue for `point`, in insertion order.
    pub fn queue(&self, point: u16) -> &[QueueEntry] {
        self.queues.get(&point).map_or(&[], Vec::as_slice)
    }

    /// Remove and return the queued entry with the smallest fingerprint.
    pub fn pop_next(&mut self, point: u16) -> Option<QueueEntry> {
        let q = self.queues.get_mut(&point)?;
        let at = q
            .iter()
            .enumerate()
            .min_by_key(|(_, e)| e.fingerprint)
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

        self.capability
            .verify(&proposal, &proposal.unsigned_bytes())
            .map_err(|e| match e {
                CapabilityFailure::BadSignature => Rejection::BadSignature,
                CapabilityFailure::NoCapability => Rejection::NoCapability,
            })?;

        self.charge_rate(proposal.proposer, proposal.point, ctx.epoch)?;

        let point = proposal.point;
        let id = proposal.id();
        if self
            .seen
            .id_blocked(point, &id, ctx.epoch, self.cfg.cooling_epochs)
        {
            return Err(Rejection::DuplicateId(id));
        }
        self.seen.record_id(point, id, ctx.epoch, &self.cfg);

        self.checker
            .check_steps(&steps.table)
            .map_err(Rejection::CheckFailed)?;

        let dense = expand_dense(&steps.table);
        let fp = fingerprint(&dense);
        if self
            .seen
            .fingerprint_blocked(point, &fp, ctx.epoch, self.cfg.cooling_epochs)
        {
            return Err(Rejection::DuplicateFingerprint(fp));
        }
        self.seen
            .record_fingerprint(point, fp, ctx.epoch, &self.cfg);

        self.checker
            .check_dense(&dense)
            .map_err(Rejection::DenseCheckFailed)?;

        let policy = AdmittedPolicy::new(point, id, fp, steps.table, dense);
        band_guard_ready(&policy)?;

        let entry = QueueEntry {
            id,
            fingerprint: fp,
            proposer: proposal.proposer,
            local: proposal.proposer == ctx.local_node,
        };
        let evicted = self.enqueue(point, entry)?;
        Ok(Admitted { policy, evicted })
    }

    fn charge_rate(&mut self, proposer: u64, point: u16, epoch: u64) -> Result<(), Rejection> {
        // Entries from earlier epochs no longer limit anything.
        self.rate.retain(|_, e| *e >= epoch);
        if self.rate.get(&(proposer, point)) == Some(&epoch) {
            return Err(Rejection::RateLimited);
        }
        self.rate.insert((proposer, point), epoch);
        Ok(())
    }

    /// Insert into the point's queue. Remote entries may hold at most half
    /// the capacity. When the entry's class is full, the entry with the
    /// largest fingerprint in that class (old or new) loses.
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
            .max_by_key(|(_, e)| e.fingerprint)
            .map(|(i, e)| (i, *e));
        match rival {
            Some((i, worst)) if worst.fingerprint > entry.fingerprint => {
                q[i] = entry;
                Ok(Some(worst))
            }
            _ => Err(Rejection::QueueFull),
        }
    }
}

/// Run a fixed probe set of decisions through the Band guard.
fn band_guard_ready(policy: &AdmittedPolicy) -> Result<(), Rejection> {
    let probes: Vec<Candidate> = (0u32..8)
        .filter_map(|k| {
            // Spread the probe inputs over the space deterministically.
            let index = (k as usize * 8_191 + 4_097) % INPUT_SPACE;
            Features::from_index(index).map(|features| Candidate { id: k, features })
        })
        .collect();
    for margin in [0, 10 * QUANT, i64::MAX] {
        for n in 1..=probes.len() {
            decide(&FixedRule, policy, &probes[..n], margin)
                .map_err(|_| Rejection::BandGuardNotReady)?;
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::proposal::Origin;
    use crate::repair::repair;
    use crate::steps44::Steps44;
    use policy_poc::rng::SplitMix64;
    use policy_poc::Feature;
    use std::cell::Cell;

    const LOCAL: u64 = 7;
    const POINT: u16 = 1;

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

    fn granting(nodes: &[u64]) -> StubCapability {
        let mut cap = StubCapability::new();
        for n in nodes {
            cap.grant(*n, POINT);
        }
        cap
    }

    /// Admit one table through a fresh pipeline (for other modules' tests).
    pub(crate) fn admit_table(table: &PointsTable, epoch: u64) -> AdmittedPolicy {
        let mut adm = Admission::new(AdmissionConfig::default(), granting(&[LOCAL]));
        adm.admit(&proposal(table, LOCAL, POINT).encode(), ctx(epoch))
            .unwrap()
            .policy
    }

    fn random_valid_table(rng: &mut SplitMix64) -> PointsTable {
        let mut t = PointsTable::zero();
        for feature in Feature::ALL {
            for s in t.steps.of_mut(feature) {
                *s = rng.below(4_001) as i64 - 2_000;
            }
        }
        repair(&t)
    }

    /// Counts calls so tests can see which proposals reached the checker.
    #[derive(Default)]
    struct CountingChecker {
        steps: Cell<usize>,
        dense: Cell<usize>,
        lenient_steps: bool,
    }

    impl PolicyChecker for CountingChecker {
        fn check_steps(&self, table: &PointsTable) -> Result<CheckReport, CheckErrors> {
            self.steps.set(self.steps.get() + 1);
            if self.lenient_steps {
                return Ok(CheckReport {
                    tie_spread: 0,
                    max_primary_step: 0,
                    max_tie_step: 0,
                });
            }
            checker::check_steps(table)
        }

        fn check_dense(&self, dense: &DenseTable) -> Result<(), DenseFailure> {
            self.dense.set(self.dense.get() + 1);
            checker::check_dense(dense)
        }
    }

    fn counting(nodes: &[u64]) -> Admission<StubCapability, CountingChecker> {
        Admission::with_checker(
            AdmissionConfig::default(),
            granting(nodes),
            CountingChecker::default(),
        )
    }

    fn calls(adm: &Admission<StubCapability, CountingChecker>) -> (usize, usize) {
        (adm.checker().steps.get(), adm.checker().dense.get())
    }

    fn code(r: Result<Admitted, Rejection>) -> &'static str {
        match r {
            Ok(_) => "ok",
            Err(e) => e.reason_code(),
        }
    }

    #[test]
    fn fixed_rule_is_admitted() {
        let p = admit_table(&Steps44::fixed_rule().table, 0);
        assert_eq!(p.point(), POINT);
        assert_eq!(p.table(), &Steps44::fixed_rule().table);
    }

    #[test]
    fn cheap_rejections_never_reach_the_checker() {
        let mut adm = counting(&[LOCAL]);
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
            code(adm.admit(&netcap.encode(), ctx(0))),
            "kind_not_supported"
        );

        let mut forged = good.clone();
        forged.signature[0] ^= 1;
        assert_eq!(code(adm.admit(&forged.encode(), ctx(0))), "bad_signature");

        let stranger = proposal(&rule, 99, POINT);
        assert_eq!(code(adm.admit(&stranger.encode(), ctx(0))), "no_capability");
        let other_point = proposal(&rule, LOCAL, POINT + 1);
        assert_eq!(
            code(adm.admit(&other_point.encode(), ctx(0))),
            "no_capability"
        );
        assert_eq!(calls(&adm), (0, 0));

        // The first good one reaches both checks.
        assert_eq!(code(adm.admit(&good.encode(), ctx(0))), "ok");
        assert_eq!(calls(&adm), (1, 1));

        // Same peer, point and epoch: rate limited before any check.
        let mut rng = SplitMix64::new(1);
        let other = proposal(&random_valid_table(&mut rng), LOCAL, POINT);
        assert_eq!(code(adm.admit(&other.encode(), ctx(0))), "rate_limited");
        // Same table next epoch: duplicate id before any check.
        assert_eq!(code(adm.admit(&good.encode(), ctx(1))), "duplicate_id");
        assert_eq!(calls(&adm), (1, 1));

        // Revoking the capability takes effect immediately.
        adm.capability_mut().revoke(LOCAL, POINT);
        assert_eq!(code(adm.admit(&other.encode(), ctx(2))), "no_capability");
        assert_eq!(calls(&adm), (1, 1));
    }

    #[test]
    fn duplicate_fingerprint_and_cooling() {
        let mut adm = Admission::new(AdmissionConfig::default(), granting(&[LOCAL]));
        let rule = Steps44::fixed_rule().table;
        assert_eq!(
            code(adm.admit(&proposal(&rule, LOCAL, POINT).encode(), ctx(0))),
            "ok"
        );
        // Balance steps of 9 instead of 8 keep the lexicographic order (the
        // spread is 63 < QUANT), so the fingerprint is the same while the id
        // differs.
        let mut same_order = rule;
        same_order.steps.balance = [9; 7];
        let p = proposal(&same_order, LOCAL, POINT);
        assert_ne!(p.id(), proposal(&rule, LOCAL, POINT).id());
        assert_eq!(
            code(adm.admit(&p.encode(), ctx(1))),
            "duplicate_fingerprint"
        );
        // After the cooling period the same table is admitted again.
        let later = ctx(DEFAULT_COOLING_EPOCHS + 1);
        assert_eq!(
            code(adm.admit(&proposal(&rule, LOCAL, POINT).encode(), later)),
            "ok"
        );
    }

    #[test]
    fn checker_rejections() {
        let mut adm = Admission::new(AdmissionConfig::default(), granting(&[LOCAL]));
        let mut bad = Steps44::fixed_rule().table;
        bad.steps.rtt[0] = 100;
        let r = adm.admit(&proposal(&bad, LOCAL, POINT).encode(), ctx(0));
        match r {
            Err(Rejection::CheckFailed(e)) => assert!(matches!(
                e.first(),
                Some(checker::CheckFailure::Direction { .. })
            )),
            other => panic!("{other:?}"),
        }

        // A table only the dense check catches, behind a lenient step check.
        let mut adm = Admission::with_checker(
            AdmissionConfig::default(),
            granting(&[LOCAL]),
            CountingChecker {
                lenient_steps: true,
                ..CountingChecker::default()
            },
        );
        let mut t = PointsTable::zero();
        t.steps.delivery[0] = QUANT;
        t.steps.balance[0] = 2 * QUANT;
        assert_eq!(
            code(adm.admit(&proposal(&t, LOCAL, POINT).encode(), ctx(0))),
            "dense_check_failed"
        );
    }

    #[test]
    fn queue_bounds_reservation_and_deterministic_eviction() {
        let peers: Vec<u64> = (100..140).collect();
        let mut all = peers.clone();
        all.push(LOCAL);
        let mut adm = Admission::new(AdmissionConfig::default(), granting(&all));
        let mut rng = SplitMix64::new(0x0E0E);
        let mut remote_fps = Vec::new();
        let mut full = 0;
        for &peer in &peers {
            let t = random_valid_table(&mut rng);
            let fp = fingerprint(&expand_dense(&t));
            match adm.admit(&proposal(&t, peer, POINT).encode(), ctx(0)) {
                Ok(_) => remote_fps.push(fp),
                Err(Rejection::QueueFull) => {
                    full += 1;
                    remote_fps.push(fp);
                }
                Err(e) => panic!("{e}"),
            }
            assert!(adm.queue(POINT).len() <= 2, "remote share capped at half");
        }
        assert!(full > 0);
        // The two smallest remote fingerprints survive, whatever the order.
        remote_fps.sort();
        let mut kept: Vec<Hash32> = adm.queue(POINT).iter().map(|e| e.fingerprint).collect();
        kept.sort();
        assert_eq!(kept, remote_fps[..2].to_vec());

        // Local proposals still have their reserved half.
        for epoch in 0..2 {
            let t = random_valid_table(&mut rng);
            let r = adm.admit(&proposal(&t, LOCAL, POINT).encode(), ctx(epoch));
            assert_eq!(code(r), "ok");
        }
        assert_eq!(adm.queue(POINT).len(), 4);
        // A third local proposal competes only with local entries.
        let t = random_valid_table(&mut rng);
        let _ = adm.admit(&proposal(&t, LOCAL, POINT).encode(), ctx(2));
        let q = adm.queue(POINT);
        assert_eq!(q.len(), 4);
        assert_eq!(q.iter().filter(|e| e.local).count(), 2);
        // pop_next drains in fingerprint order.
        let first = adm.pop_next(POINT).unwrap();
        assert!(adm
            .queue(POINT)
            .iter()
            .all(|e| e.fingerprint > first.fingerprint));
    }

    #[test]
    fn flooding_work_is_bounded() {
        let mut adm = counting(&[LOCAL, 200]);
        let mut rng = SplitMix64::new(0xF100D);
        // One authorised peer sends 300 distinct tables in one epoch: one
        // reaches the checker.
        for _ in 0..300 {
            let t = random_valid_table(&mut rng);
            let _ = adm.admit(&proposal(&t, 200, POINT).encode(), ctx(5));
        }
        assert_eq!(calls(&adm), (1, 1));
        // 300 unauthorised peers: none reach the checker.
        for peer in 1_000..1_300 {
            let t = random_valid_table(&mut rng);
            let r = adm.admit(&proposal(&t, peer, POINT).encode(), ctx(5));
            assert_eq!(code(r), "no_capability");
        }
        assert_eq!(calls(&adm), (1, 1));
        // Replays of one valid proposal over many epochs: dedup by id.
        let t = random_valid_table(&mut rng);
        let bytes = proposal(&t, 200, POINT).encode();
        let mut ok = 0;
        for epoch in 6..6 + DEFAULT_COOLING_EPOCHS {
            if adm.admit(&bytes, ctx(epoch)).is_ok() {
                ok += 1;
            }
        }
        assert_eq!(ok, 1);
        assert_eq!(calls(&adm), (2, 2));
        assert!(adm.queue(POINT).len() <= DEFAULT_QUEUE_CAPACITY);
        assert!(adm.seen().ids_on(POINT) <= DEFAULT_MAX_SEEN_PER_POINT);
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
