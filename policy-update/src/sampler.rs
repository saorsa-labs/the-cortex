//! Keyed commit-and-reveal sampling of trial decisions (spec §5
//! "Unpredictable sampling"; `DEFAULTS-USED.md` D5).
//!
//! Which contested decisions are trial samples is decided by a keyed PRF,
//! so peers cannot predict them, yet anyone can recompute every choice
//! once the key is revealed:
//!
//! 1. The node holds a long-term secret [`NodeKey`]. For each trial it
//!    derives a per-trial key `hash_domain("cortex-trial-key-v1", node_key
//!    ‖ trial_id)`.
//! 2. At trial start it publishes the commitment `hash_domain(
//!    "cortex-sample-commit-v1", trial_key ‖ trial_id ‖ rate)`
//!    ([`crate::lifecycle_gate::TrialPlan::commitment`]).
//! 3. Decision `i` is a sample when the first 8 bytes (big-endian) of
//!    `hash_domain("cortex-sample-v1", trial_key ‖ trial_id ‖ i)` are
//!    `0 mod rate`: one in ten for live trials, one in five for trials on
//!    copies (V5 spec §2.1). The modulo bias over a 64-bit word is below
//!    2⁻⁶⁰ for these rates.
//! 4. After the trial, the replay log carries the [`Reveal`] (trial key,
//!    trial id, rate). [`check_reveal`] checks it against the commitment
//!    and [`crate::lifecycle_gate::audit_trial`] recomputes the trial id
//!    and every logged sample flag.
//!
//! **Who can get a key.** The per-trial key derivation, the sampler and the
//! reveal are crate-private. Through the public API the only way to get a
//! trial's [`Reveal`] is [`crate::lifecycle_gate::end_trial`], which
//! consumes the trial's plan and releases the node lock; the only way to
//! get a trial commitment is [`crate::lifecycle_gate::start_trial`], which
//! passes every gate first. (Code inside this crate can still derive keys;
//! that is the boundary this claim covers. [`crate::node::Node`] also
//! publishes a Watch sampler's commitment on adoption and its reveal on
//! removal, through the crate-private sampler; those are not trial
//! commitments.)
//!
//! **Deviations from spec §5** (which says the node "reveals the key").
//! (a) What is revealed is the per-trial key, not the node key, so
//! revealing one trial's key does not make the node's later trials
//! predictable; the node key is never revealed. (b) The commitment also
//! binds the sampling rate, so a node cannot claim another rate after the
//! trial.
//!
//! **Rates.** Only [`SampleRate::LIVE`] and [`SampleRate::COPIES`] exist;
//! there is no constructor for any other rate, so a trial cannot be given a
//! rate that lets the policy decide more often than V5 §2.1 allows.
//!
//! **Trial ids must be unique.** The per-trial key is a function of the
//! node key and the trial id only. Reusing a trial id (at any point or
//! epoch) reuses a key that was already revealed, so its samples are
//! predictable. [`crate::lifecycle_gate::derive_trial_id`] binds the point,
//! epoch, budget ordinal, policy id and first trial decision; within one
//! [`crate::lifecycle_gate::NodeTrialState`] no two trials share all five
//! (a lost or second state can repeat them; see the `lifecycle_gate` docs).
//!
//! **Assumption.** Peers may be able to tell which decisions are samples
//! while a trial runs (for example from copies being sent). Nothing here
//! relies on hiding that: the keyed PRF only stops peers predicting future
//! samples, and the reveal makes the choice auditable.
//!
//! **Exposure accepted in this build.** The in-crate SHA-256 makes no
//! constant-time claim (see [`crate::hash`]). Two secrets go through it
//! here, via `domain_hasher` (not [`crate::prf::Prf`]):
//!
//! * the long-lived [`NodeKey`], hashed with the trial id once per trial
//!   start. A peer that recovered it through a timing side channel could
//!   predict every sample of every later trial of the node, which defeats
//!   the unpredictability this module exists for. It could not forge
//!   anything: a reveal still has to open the commitment and the audit
//!   still recomputes every flag.
//! * the per-trial key, hashed once per decision while the trial runs. A
//!   peer that recovered it could predict the rest of that one trial's
//!   samples; it is revealed after the trial anyway.
//!
//! This build accepts both exposures. A deployment that must keep samples
//! unpredictable against a local timing attacker needs a reviewed
//! constant-time hash for these uses. No secret is compared with `==`:
//! the key types do not implement `PartialEq`.

use crate::hash::{domain_hasher, Hash32};
use crate::shadow::{TrialDeadline, TRIAL_DEADLINE_DECISIONS};

const TRIAL_KEY_DOMAIN: &[u8] = b"cortex-trial-key-v1";
const COMMIT_DOMAIN: &[u8] = b"cortex-sample-commit-v1";
const SAMPLE_DOMAIN: &[u8] = b"cortex-sample-v1";

/// A node's long-term sampling secret. Never printed and never revealed;
/// see the module docs for the timing exposure this build accepts.
pub struct NodeKey([u8; 32]);

impl NodeKey {
    /// Wrap 32 secret bytes; `None` for the all-zero key, which is never a
    /// real secret.
    #[must_use]
    pub fn from_bytes(bytes: [u8; 32]) -> Option<Self> {
        if bytes == [0u8; 32] {
            None
        } else {
            Some(Self(bytes))
        }
    }

    fn trial_key(&self, trial_id: &Hash32) -> TrialKey {
        let mut h = domain_hasher(TRIAL_KEY_DOMAIN);
        h.update(&self.0);
        h.update(&trial_id.0);
        TrialKey(h.finish().0)
    }
}

impl std::fmt::Debug for NodeKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NodeKey(<redacted>)")
    }
}

/// Per-trial key: secret while the trial runs, revealed afterwards.
struct TrialKey([u8; 32]);

/// One sample in `rate` contested decisions. Only the two V5 §2.1 rates
/// exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleRate(u32);

impl SampleRate {
    /// Live trials: the policy decides one contested decision in ten.
    pub const LIVE: SampleRate = SampleRate(10);
    /// Trials on copies: one contested decision in five is sent both ways.
    pub const COPIES: SampleRate = SampleRate(5);

    /// `k` in "one in `k`".
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

fn commit_with(key: &TrialKey, trial_id: &Hash32, rate: SampleRate) -> Hash32 {
    let mut h = domain_hasher(COMMIT_DOMAIN);
    h.update(&key.0);
    h.update(&trial_id.0);
    h.update(&rate.0.to_be_bytes());
    h.finish()
}

fn decide_with(key: &TrialKey, trial_id: &Hash32, rate: SampleRate, index: u64) -> bool {
    let mut h = domain_hasher(SAMPLE_DOMAIN);
    h.update(&key.0);
    h.update(&trial_id.0);
    h.update(&index.to_be_bytes());
    let digest = h.finish().0;
    let mut word = [0u8; 8];
    word.copy_from_slice(&digest[..8]);
    u64::from_be_bytes(word) % u64::from(rate.0) == 0
}

/// The commitment for `trial_id` at `rate` (test-only: outside tests a
/// commitment comes only from a started trial).
#[cfg(test)]
pub(crate) fn commit(key: &NodeKey, trial_id: &Hash32, rate: SampleRate) -> Hash32 {
    commit_with(&key.trial_key(trial_id), trial_id, rate)
}

/// What the replay log carries after the trial. Its key is public by then,
/// so comparing reveals with `==` leaks nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reveal {
    /// The per-trial key.
    pub trial_key: [u8; 32],
    /// The trial.
    pub trial_id: Hash32,
    /// The sampling rate.
    pub rate: SampleRate,
}

/// The reveal for `trial_id` at `rate` (test-only: outside tests a reveal
/// comes only from [`crate::lifecycle_gate::end_trial`]).
#[cfg(test)]
pub(crate) fn reveal(key: &NodeKey, trial_id: &Hash32, rate: SampleRate) -> Reveal {
    Reveal {
        trial_key: key.trial_key(trial_id).0,
        trial_id: *trial_id,
        rate,
    }
}

/// Whether `reveal` opens `commitment`.
#[must_use]
pub fn check_reveal(commitment: &Hash32, reveal: &Reveal) -> bool {
    commit_with(&TrialKey(reveal.trial_key), &reveal.trial_id, reveal.rate) == *commitment
}

/// The integer checks on a sampling log, before any hashing: at most
/// [`TRIAL_DEADLINE_DECISIONS`] entries (O(1)), then strictly increasing
/// indices with the first and last inside the window (O(n)). Strictly
/// increasing plus both ends inside means every index is inside.
pub(crate) fn log_shape_ok(deadline: &TrialDeadline, observed: &[(u64, bool)]) -> bool {
    let fits = u64::try_from(observed.len()).is_ok_and(|n| n <= TRIAL_DEADLINE_DECISIONS);
    if !fits {
        return false;
    }
    let ends_inside = match (observed.first(), observed.last()) {
        (Some(a), Some(b)) => deadline.in_trial(a.0) && deadline.in_trial(b.0),
        _ => true,
    };
    ends_inside && observed.windows(2).all(|w| w[0].0 < w[1].0)
}

/// After [`log_shape_ok`]: whether the reveal opens the commitment and
/// every logged flag matches the recomputed choice.
pub(crate) fn reveal_and_flags_ok(
    commitment: &Hash32,
    reveal: &Reveal,
    observed: &[(u64, bool)],
) -> bool {
    if !check_reveal(commitment, reveal) {
        return false;
    }
    let key = TrialKey(reveal.trial_key);
    observed
        .iter()
        .all(|&(i, s)| decide_with(&key, &reveal.trial_id, reveal.rate, i) == s)
}

/// Shape, then reveal and flags (test-only; the public audit is
/// [`crate::lifecycle_gate::audit_trial`], which also binds the window to
/// the trial id).
#[cfg(test)]
pub(crate) fn audit(
    commitment: &Hash32,
    reveal: &Reveal,
    deadline: &TrialDeadline,
    observed: &[(u64, bool)],
) -> bool {
    log_shape_ok(deadline, observed) && reveal_and_flags_ok(commitment, reveal, observed)
}

/// Decides which decisions of one trial are samples. Crate-private: a
/// [`crate::lifecycle_gate::TrialPlan`] holds one for its trial, and
/// [`crate::node`] holds one per adopted policy for its Watch's control
/// samples (revealed on removal).
pub(crate) struct Sampler {
    key: TrialKey,
    trial_id: Hash32,
    rate: SampleRate,
}

impl std::fmt::Debug for Sampler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sampler")
            .field("trial_id", &self.trial_id.to_string())
            .field("rate", &self.rate)
            .finish_non_exhaustive()
    }
}

impl Sampler {
    /// A sampler for `trial_id` at `rate`. `trial_id` must never have been
    /// used before by this node key (see the module docs).
    pub(crate) fn new(key: &NodeKey, trial_id: Hash32, rate: SampleRate) -> Self {
        Self {
            key: key.trial_key(&trial_id),
            trial_id,
            rate,
        }
    }

    /// Whether decision `index` is a sample.
    pub(crate) fn decide(&self, index: u64) -> bool {
        decide_with(&self.key, &self.trial_id, self.rate, index)
    }

    /// The commitment for this sampler.
    pub(crate) fn commitment(&self) -> Hash32 {
        commit_with(&self.key, &self.trial_id, self.rate)
    }

    /// The reveal for this sampler, consuming it, so a sampler cannot keep
    /// deciding once its key is out.
    pub(crate) fn into_reveal(self) -> Reveal {
        Reveal {
            trial_key: self.key.0,
            trial_id: self.trial_id,
            rate: self.rate,
        }
    }

    /// The trial.
    pub(crate) const fn trial_id(&self) -> Hash32 {
        self.trial_id
    }

    /// The sampling rate.
    pub(crate) const fn rate(&self) -> SampleRate {
        self.rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::sha256;

    fn key(b: u8) -> NodeKey {
        NodeKey::from_bytes([b; 32]).unwrap()
    }

    fn sampler(k: u8, id: &[u8], rate: SampleRate) -> Sampler {
        Sampler::new(&key(k), sha256(id), rate)
    }

    #[test]
    fn only_the_two_rates() {
        assert_eq!(SampleRate::LIVE.get(), 10);
        assert_eq!(SampleRate::COPIES.get(), 5);
    }

    #[test]
    fn all_zero_node_key_refused() {
        assert!(NodeKey::from_bytes([0; 32]).is_none());
        let mut b = [0u8; 32];
        b[31] = 1;
        assert!(NodeKey::from_bytes(b).is_some());
    }

    /// Loose bound: over 100,000 indices the share is within ±10% (relative)
    /// of 1/k, for k = 10 and k = 5.
    #[test]
    fn sampling_rate_near_one_in_k() {
        let n = 100_000u64;
        for rate in [SampleRate::LIVE, SampleRate::COPIES] {
            let s = sampler(1, b"t", rate);
            let hits = (0..n).filter(|&i| s.decide(i)).count() as u64;
            let expect = n / u64::from(rate.get());
            assert!(
                hits * 10 >= expect * 9 && hits * 10 <= expect * 11,
                "{hits}"
            );
        }
    }

    #[test]
    fn deterministic_and_keyed() {
        let a = sampler(1, b"t", SampleRate::LIVE);
        let b = sampler(1, b"t", SampleRate::LIVE);
        let c = sampler(2, b"t", SampleRate::LIVE);
        let d = sampler(1, b"u", SampleRate::LIVE);
        let flags = |s: &Sampler| (0..2_000).map(|i| s.decide(i)).collect::<Vec<_>>();
        assert_eq!(flags(&a), flags(&b));
        assert_ne!(flags(&a), flags(&c));
        assert_ne!(flags(&a), flags(&d));
    }

    #[test]
    fn reveal_opens_commitment_and_wrong_key_does_not() {
        let id = sha256(b"t");
        let s = Sampler::new(&key(1), id, SampleRate::LIVE);
        let c = commit(&key(1), &id, SampleRate::LIVE);
        assert_eq!(c, s.commitment());
        let r = s.into_reveal();
        assert_eq!(r, reveal(&key(1), &id, SampleRate::LIVE));
        assert!(check_reveal(&c, &r));
        assert!(!check_reveal(&c, &reveal(&key(2), &id, SampleRate::LIVE)));
        // Another rate or trial id does not open the commitment either.
        assert!(!check_reveal(&c, &reveal(&key(1), &id, SampleRate::COPIES)));
        let mut r = r;
        r.trial_id = sha256(b"u");
        assert!(!check_reveal(&c, &r));
    }

    #[test]
    fn revealed_key_is_not_the_node_key_and_differs_per_trial() {
        let r1 = reveal(&key(1), &sha256(b"t1"), SampleRate::LIVE);
        let r2 = reveal(&key(1), &sha256(b"t2"), SampleRate::LIVE);
        assert_ne!(r1.trial_key, [1u8; 32]);
        assert_ne!(r1.trial_key, r2.trial_key);
    }

    #[test]
    fn audit_detects_forged_flag_duplicates_disorder_and_out_of_window() {
        let id = sha256(b"t");
        let s = Sampler::new(&key(1), id, SampleRate::LIVE);
        let c = s.commitment();
        let d = TrialDeadline::new(100).unwrap();
        let log: Vec<(u64, bool)> = (100..600).map(|i| (i, s.decide(i))).collect();
        let r = s.into_reveal();
        assert!(audit(&c, &r, &d, &log));
        assert!(!audit(
            &c,
            &reveal(&key(2), &id, SampleRate::LIVE),
            &d,
            &log
        ));
        let mut forged = log.clone();
        let at = forged.iter().position(|e| !e.1).unwrap();
        forged[at].1 = true;
        assert!(!audit(&c, &r, &d, &forged));
        let mut dup = log.clone();
        dup.insert(1, dup[0]);
        assert!(!audit(&c, &r, &d, &dup));
        let mut swapped = log.clone();
        swapped.swap(0, 1);
        assert!(!audit(&c, &r, &d, &swapped));
        // Indices before the window, or at the deadline, are refused even
        // with the correct flag, alone or at either end of a valid log.
        let key1 = TrialKey(r.trial_key);
        for i in [99, 100 + TRIAL_DEADLINE_DECISIONS] {
            let flag = decide_with(&key1, &id, SampleRate::LIVE, i);
            assert!(!audit(&c, &r, &d, &[(i, flag)]));
            let mut l = log.clone();
            if i < 100 {
                l.insert(0, (i, flag));
            } else {
                l.push((i, flag));
            }
            assert!(!audit(&c, &r, &d, &l));
        }
        // Gaps (uncontested decisions) are allowed, and so is an empty log.
        let sparse: Vec<(u64, bool)> = log.iter().copied().step_by(3).collect();
        assert!(audit(&c, &r, &d, &sparse));
        assert!(audit(&c, &r, &d, &[]));
    }

    /// The shape checks are integer-only and run before any hashing: a log
    /// longer than the window, or out of order, or outside it, is refused
    /// by `log_shape_ok` alone, whatever the reveal.
    #[test]
    fn audit_shape_is_bounded_and_checked_first() {
        let d = TrialDeadline::new(0).unwrap();
        let full: Vec<(u64, bool)> = (0..TRIAL_DEADLINE_DECISIONS).map(|i| (i, false)).collect();
        assert!(log_shape_ok(&d, &full));
        let mut over = full.clone();
        over.push((TRIAL_DEADLINE_DECISIONS, false));
        assert!(!log_shape_ok(&d, &over));
        // Oversized by count even with repeated in-window indices.
        let flood = vec![(5u64, false); TRIAL_DEADLINE_DECISIONS as usize + 1];
        assert!(!log_shape_ok(&d, &flood));
        assert!(!log_shape_ok(&d, &[(3, false), (2, false)]));
        let late = TrialDeadline::new(10).unwrap();
        assert!(!log_shape_ok(&late, &[(9, false), (10, false)]));
    }

    #[test]
    fn debug_never_prints_keys() {
        let k = key(0xAB);
        let s = Sampler::new(&k, sha256(b"t"), SampleRate::LIVE);
        let text_s = format!("{s:?}");
        let secret = format!("{:?}", s.into_reveal().trial_key);
        for text in [format!("{k:?}"), text_s] {
            assert!(!text.contains("171, 171"), "{text}");
            assert!(!text.to_lowercase().contains("abababab"), "{text}");
            assert!(!text.contains(&secret), "{text}");
        }
    }
}
