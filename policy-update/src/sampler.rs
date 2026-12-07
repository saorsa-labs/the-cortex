//! Keyed commit-and-reveal sampling of trial decisions (spec §5
//! "Unpredictable sampling"; `DEFAULTS-USED.md` Q5).
//!
//! Which contested decisions are trial samples is decided by a keyed PRF,
//! so peers cannot predict them, yet anyone can recompute every choice
//! once the key is revealed:
//!
//! 1. The node holds a long-term secret [`NodeKey`]. For each trial it
//!    derives a per-trial key `hash_domain("cortex-trial-key-v1", node_key
//!    ‖ trial_id)`.
//! 2. At trial start it publishes [`commit`] = `hash_domain(
//!    "cortex-sample-commit-v1", trial_key ‖ trial_id ‖ rate)`.
//! 3. Decision `i` is a sample when the first 8 bytes (big-endian) of
//!    `hash_domain("cortex-sample-v1", trial_key ‖ trial_id ‖ i)` are
//!    `0 mod rate` ([`Sampler::decide`]): one in ten for live trials, one
//!    in five for trials on copies (V5 spec §2.1). The modulo bias over a
//!    64-bit word is below 2⁻⁶⁰ for these rates.
//! 4. After the trial, the replay log carries the [`Reveal`] (trial key,
//!    trial id, rate). [`verify_reveal`] checks it against the commitment
//!    and [`audit`] recomputes every logged sample flag.
//!
//! **Deviations from the task text.** (a) What is revealed is the per-trial
//! key, not the node key, so revealing one trial's key does not make the
//! node's later trials predictable; the node key is never revealed. (b) The
//! commitment also binds the sampling rate, so a node cannot claim another
//! rate after the trial. Hence `commit` takes the rate.
//!
//! **Assumption.** Peers may be able to tell which decisions are samples
//! while a trial runs (for example from copies being sent). Nothing here
//! relies on hiding that: the keyed PRF only stops peers predicting future
//! samples, and the reveal makes the choice auditable.
//!
//! The in-crate SHA-256 makes no constant-time claim (see [`crate::hash`]).
//! This build accepts that for the sampling key: the per-trial key is
//! revealed after the trial anyway, and the node key is only ever hashed.

use crate::hash::{domain_hasher, Hash32};

const TRIAL_KEY_DOMAIN: &[u8] = b"cortex-trial-key-v1";
const COMMIT_DOMAIN: &[u8] = b"cortex-sample-commit-v1";
const SAMPLE_DOMAIN: &[u8] = b"cortex-sample-v1";

/// A node's long-term sampling secret. Never printed and never revealed.
pub struct NodeKey([u8; 32]);

impl NodeKey {
    /// Wrap 32 secret bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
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
#[derive(Clone, PartialEq, Eq)]
struct TrialKey([u8; 32]);

/// One sample in `rate` contested decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleRate(u32);

impl SampleRate {
    /// Live trials: the policy decides one contested decision in ten.
    pub const LIVE: SampleRate = SampleRate(10);
    /// Trials on copies: one contested decision in five is sent both ways.
    pub const COPIES: SampleRate = SampleRate(5);

    /// A rate of one in `k`; `None` for `k = 0`.
    #[must_use]
    pub const fn new(k: u32) -> Option<Self> {
        if k == 0 {
            None
        } else {
            Some(Self(k))
        }
    }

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

/// The commitment published at trial start.
#[must_use]
pub fn commit(key: &NodeKey, trial_id: &Hash32, rate: SampleRate) -> Hash32 {
    commit_with(&key.trial_key(trial_id), trial_id, rate)
}

/// What the replay log carries after the trial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reveal {
    /// The per-trial key.
    pub trial_key: [u8; 32],
    /// The trial.
    pub trial_id: Hash32,
    /// The sampling rate.
    pub rate: SampleRate,
}

/// The reveal for `trial_id` at `rate`.
#[must_use]
pub fn reveal(key: &NodeKey, trial_id: &Hash32, rate: SampleRate) -> Reveal {
    Reveal {
        trial_key: key.trial_key(trial_id).0,
        trial_id: *trial_id,
        rate,
    }
}

/// Whether `reveal` opens `commitment`.
#[must_use]
pub fn verify_reveal(commitment: &Hash32, reveal: &Reveal) -> bool {
    commit_with(&TrialKey(reveal.trial_key), &reveal.trial_id, reveal.rate) == *commitment
}

/// Whether the reveal opens the commitment and every logged
/// `(decision index, sampled)` pair matches the recomputed choice.
#[must_use]
pub fn audit(commitment: &Hash32, reveal: &Reveal, observed: &[(u64, bool)]) -> bool {
    if !verify_reveal(commitment, reveal) {
        return false;
    }
    let key = TrialKey(reveal.trial_key);
    observed
        .iter()
        .all(|&(i, s)| decide_with(&key, &reveal.trial_id, reveal.rate, i) == s)
}

/// Decides which decisions of one trial are samples.
#[derive(Clone, PartialEq, Eq)]
pub struct Sampler {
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
    /// A sampler for `trial_id` at `rate`.
    #[must_use]
    pub fn new(key: &NodeKey, trial_id: Hash32, rate: SampleRate) -> Self {
        Self {
            key: key.trial_key(&trial_id),
            trial_id,
            rate,
        }
    }

    /// Whether decision `index` is a sample.
    #[must_use]
    pub fn decide(&self, index: u64) -> bool {
        decide_with(&self.key, &self.trial_id, self.rate, index)
    }

    /// The commitment for this sampler.
    #[must_use]
    pub fn commitment(&self) -> Hash32 {
        commit_with(&self.key, &self.trial_id, self.rate)
    }

    /// The reveal for this sampler (publish only after the trial ends).
    #[must_use]
    pub fn reveal(&self) -> Reveal {
        Reveal {
            trial_key: self.key.0,
            trial_id: self.trial_id,
            rate: self.rate,
        }
    }

    /// The trial.
    #[must_use]
    pub const fn trial_id(&self) -> Hash32 {
        self.trial_id
    }

    /// The sampling rate.
    #[must_use]
    pub const fn rate(&self) -> SampleRate {
        self.rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::sha256;

    fn key(b: u8) -> NodeKey {
        NodeKey::from_bytes([b; 32])
    }

    #[test]
    fn rate_zero_refused() {
        assert_eq!(SampleRate::new(0), None);
        assert_eq!(SampleRate::new(10), Some(SampleRate::LIVE));
        assert_eq!(SampleRate::COPIES.get(), 5);
    }

    /// Loose bound: over 100,000 indices the share is within ±10% (relative)
    /// of 1/k, for k = 10 and k = 5.
    #[test]
    fn sampling_rate_near_one_in_k() {
        let n = 100_000u64;
        for rate in [SampleRate::LIVE, SampleRate::COPIES] {
            let s = Sampler::new(&key(1), sha256(b"t"), rate);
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
        let a = Sampler::new(&key(1), sha256(b"t"), SampleRate::LIVE);
        let b = Sampler::new(&key(1), sha256(b"t"), SampleRate::LIVE);
        let c = Sampler::new(&key(2), sha256(b"t"), SampleRate::LIVE);
        let d = Sampler::new(&key(1), sha256(b"u"), SampleRate::LIVE);
        let flags = |s: &Sampler| (0..2_000).map(|i| s.decide(i)).collect::<Vec<_>>();
        assert_eq!(flags(&a), flags(&b));
        assert_ne!(flags(&a), flags(&c));
        assert_ne!(flags(&a), flags(&d));
    }

    #[test]
    fn reveal_verifies_and_wrong_key_fails() {
        let id = sha256(b"t");
        let s = Sampler::new(&key(1), id, SampleRate::LIVE);
        let c = commit(&key(1), &id, SampleRate::LIVE);
        assert_eq!(c, s.commitment());
        assert_eq!(s.reveal(), reveal(&key(1), &id, SampleRate::LIVE));
        assert!(verify_reveal(&c, &s.reveal()));
        assert!(!verify_reveal(&c, &reveal(&key(2), &id, SampleRate::LIVE)));
        // Another rate or trial id does not open the commitment either.
        assert!(!verify_reveal(
            &c,
            &reveal(&key(1), &id, SampleRate::COPIES)
        ));
        let mut r = s.reveal();
        r.trial_id = sha256(b"u");
        assert!(!verify_reveal(&c, &r));
    }

    #[test]
    fn revealed_key_is_not_the_node_key_and_differs_per_trial() {
        let r1 = reveal(&key(1), &sha256(b"t1"), SampleRate::LIVE);
        let r2 = reveal(&key(1), &sha256(b"t2"), SampleRate::LIVE);
        assert_ne!(r1.trial_key, [1u8; 32]);
        assert_ne!(r1.trial_key, r2.trial_key);
    }

    #[test]
    fn audit_detects_forged_sample_flag() {
        let id = sha256(b"t");
        let s = Sampler::new(&key(1), id, SampleRate::LIVE);
        let mut log: Vec<(u64, bool)> = (0..500).map(|i| (i, s.decide(i))).collect();
        assert!(audit(&s.commitment(), &s.reveal(), &log));
        assert!(!audit(
            &s.commitment(),
            &reveal(&key(2), &id, SampleRate::LIVE),
            &log
        ));
        let forged = log.iter().position(|e| !e.1).unwrap();
        log[forged].1 = true;
        assert!(!audit(&s.commitment(), &s.reveal(), &log));
    }

    #[test]
    fn debug_never_prints_keys() {
        let k = NodeKey::from_bytes([0xAB; 32]);
        let s = Sampler::new(&k, sha256(b"t"), SampleRate::LIVE);
        let secret = format!("{:?}", s.reveal().trial_key);
        for text in [format!("{k:?}"), format!("{s:?}")] {
            assert!(!text.contains("171, 171"), "{text}");
            assert!(!text.to_lowercase().contains("abababab"), "{text}");
            assert!(!text.contains(&secret), "{text}");
        }
    }
}
