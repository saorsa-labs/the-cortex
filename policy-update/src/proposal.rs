//! The proposal format shared by mechanisms A and B (spec §3).
//!
//! # Canonical encoding, version 1
//!
//! All integers are big-endian. Variable-length fields carry a length prefix.
//!
//! ```text
//! u8   version            = 1
//! u16  point
//! u8   kind               1 = STEPS44, 2 = NETCAP (reserved)
//! [32] parent
//! u16  body_len           STEPS44: exactly 44; NETCAP: at most MAX_BODY_INTS
//! i64  body[body_len]
//! u8   origin tag         1 = A, 2 = B
//!   A: u32 algo_ver, [32] seed, u32 generation, u32 member, [32] log_hash
//!   B: u16 len + model_id bytes (<= MAX_MODEL_ID_BYTES), [32] prompt_hash,
//!      [32] output_hash, u8 has_generator (0 or 1), [32] generator_hash if 1
//! u64  proposer           node id
//! u16  sig_len + signature bytes (<= MAX_SIGNATURE_BYTES)
//! ```
//!
//! Decoding is strict: inputs longer than [`MAX_PROPOSAL_BYTES`], unknown
//! version or tags, booleans other than 0 or 1, over-long fields, a STEPS44
//! body of the wrong length and trailing bytes are all rejected. Decoding
//! never panics (tested on random and mutated bytes).
//!
//! The id is `hash_domain("cortex-proposal-id-v1", kind || canonical body)`.
//! It excludes the parent, origin, proposer and signature: origin is
//! informational only, and the same table proposed twice is the same policy.

use crate::hash::{domain_hasher, Hash32};
use crate::steps44::{Steps44, STEPS44_LEN};

/// Encoding version written and accepted by this crate.
pub const PROPOSAL_VERSION: u8 = 1;
/// Hard cap on encoded proposal size; admission rejects anything larger
/// before parsing.
pub const MAX_PROPOSAL_BYTES: usize = 4096;
/// Largest body (in integers) the decoder accepts for any kind.
pub const MAX_BODY_INTS: usize = 256;
/// Largest model id accepted in a mechanism B origin.
pub const MAX_MODEL_ID_BYTES: usize = 64;
/// Largest signature accepted.
pub const MAX_SIGNATURE_BYTES: usize = 128;

const ID_DOMAIN: &[u8] = b"cortex-proposal-id-v1";

/// What the body encodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// A points table: base plus 43 steps.
    Steps44,
    /// Reserved for capped small nets. This build supports tables only
    /// (DEFAULTS-USED Q7); admission rejects this kind.
    Netcap,
}

impl Kind {
    const fn tag(self) -> u8 {
        match self {
            Kind::Steps44 => 1,
            Kind::Netcap => 2,
        }
    }

    const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Kind::Steps44),
            2 => Some(Kind::Netcap),
            _ => None,
        }
    }
}

/// Where a proposal says it came from. Informational only: no admission rule
/// depends on it, and it is excluded from the id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// Mechanism A, seeded integer evolution.
    A {
        /// Version of the generating algorithm.
        algo_ver: u32,
        /// The evolution seed (hash of the seed inputs).
        seed: Hash32,
        /// Generation counter.
        generation: u32,
        /// Index of the chosen child in its generation.
        member: u32,
        /// Hash of the fitness log the children were scored on.
        log_hash: Hash32,
    },
    /// Mechanism B, LLM-written weights. Kept for audit only.
    B {
        /// Model identifier bytes.
        model_id: Vec<u8>,
        /// Hash of the canonical prompt bytes.
        prompt_hash: Hash32,
        /// Hash of the raw model output.
        output_hash: Hash32,
        /// Hash of a generator program, if one emitted the body.
        generator_hash: Option<Hash32>,
    },
}

/// A policy-update proposal (spec §3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    /// Decision point the proposal is for.
    pub point: u16,
    /// Body kind.
    pub kind: Kind,
    /// Hash of the incumbent it was derived from.
    pub parent: Hash32,
    /// Integers only. STEPS44: base then 43 steps.
    pub body: Vec<i64>,
    /// Informational origin claim.
    pub origin: Origin,
    /// Proposer node id.
    pub proposer: u64,
    /// Opaque signature bytes; checked by an injected capability check.
    pub signature: Vec<u8>,
}

/// Why a byte string is not a valid proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// Input longer than [`MAX_PROPOSAL_BYTES`].
    TooLong,
    /// Input ended inside a field.
    Truncated,
    /// Unknown encoding version.
    BadVersion,
    /// Unknown kind tag.
    BadKind,
    /// Unknown origin tag.
    BadOrigin,
    /// A boolean byte other than 0 or 1.
    BadBool,
    /// A body, model id or signature longer than its cap, or a STEPS44 body
    /// that is not exactly 44 integers.
    BadLength,
    /// Bytes left after the last field.
    TrailingBytes,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            DecodeError::TooLong => "input exceeds MAX_PROPOSAL_BYTES",
            DecodeError::Truncated => "input truncated",
            DecodeError::BadVersion => "unknown version",
            DecodeError::BadKind => "unknown kind tag",
            DecodeError::BadOrigin => "unknown origin tag",
            DecodeError::BadBool => "boolean byte not 0 or 1",
            DecodeError::BadLength => "field length out of range",
            DecodeError::TrailingBytes => "trailing bytes",
        };
        f.write_str(s)
    }
}

impl std::error::Error for DecodeError {}

/// Why a proposal cannot be encoded: a field breaks a cap the decoder
/// enforces, so the bytes would not decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeError {
    /// A STEPS44 body that is not exactly 44 integers, or a body longer than
    /// [`MAX_BODY_INTS`].
    BodyLength,
    /// A model id longer than [`MAX_MODEL_ID_BYTES`].
    ModelIdLength,
    /// A signature longer than [`MAX_SIGNATURE_BYTES`].
    SignatureLength,
    /// The encoding would exceed [`MAX_PROPOSAL_BYTES`].
    TooLarge,
}

impl std::fmt::Display for EncodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            EncodeError::BodyLength => "body length out of range for its kind",
            EncodeError::ModelIdLength => "model id exceeds MAX_MODEL_ID_BYTES",
            EncodeError::SignatureLength => "signature exceeds MAX_SIGNATURE_BYTES",
            EncodeError::TooLarge => "encoding exceeds MAX_PROPOSAL_BYTES",
        };
        f.write_str(s)
    }
}

impl std::error::Error for EncodeError {}

impl Proposal {
    /// Canonical bytes (see the module docs). Every cap the decoder enforces
    /// is enforced here, so whatever encodes also decodes.
    ///
    /// # Errors
    /// An [`EncodeError`] naming the first cap broken.
    pub fn encode(&self) -> Result<Vec<u8>, EncodeError> {
        let body_ok = match self.kind {
            Kind::Steps44 => self.body.len() == STEPS44_LEN,
            Kind::Netcap => self.body.len() <= MAX_BODY_INTS,
        };
        if !body_ok {
            return Err(EncodeError::BodyLength);
        }
        if self.signature.len() > MAX_SIGNATURE_BYTES {
            return Err(EncodeError::SignatureLength);
        }
        let mut out = Vec::with_capacity(128 + self.body.len() * 8);
        out.push(PROPOSAL_VERSION);
        out.extend_from_slice(&self.point.to_be_bytes());
        out.push(self.kind.tag());
        out.extend_from_slice(&self.parent.0);
        put_len(&mut out, self.body.len(), EncodeError::BodyLength)?;
        for v in &self.body {
            out.extend_from_slice(&v.to_be_bytes());
        }
        encode_origin(&mut out, &self.origin)?;
        out.extend_from_slice(&self.proposer.to_be_bytes());
        put_len(&mut out, self.signature.len(), EncodeError::SignatureLength)?;
        out.extend_from_slice(&self.signature);
        if out.len() > MAX_PROPOSAL_BYTES {
            return Err(EncodeError::TooLarge);
        }
        Ok(out)
    }

    /// The canonical bytes with an empty signature: what a signer signs.
    ///
    /// # Errors
    /// As [`Proposal::encode`].
    pub fn unsigned_bytes(&self) -> Result<Vec<u8>, EncodeError> {
        let mut p = self.clone();
        p.signature.clear();
        p.encode()
    }

    /// Strict decode (see the module docs).
    ///
    /// # Errors
    /// A [`DecodeError`] naming the first problem found.
    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        if bytes.len() > MAX_PROPOSAL_BYTES {
            return Err(DecodeError::TooLong);
        }
        let mut r = Reader { rest: bytes };
        if r.u8()? != PROPOSAL_VERSION {
            return Err(DecodeError::BadVersion);
        }
        let point = r.u16()?;
        let kind = Kind::from_tag(r.u8()?).ok_or(DecodeError::BadKind)?;
        let parent = r.hash()?;
        let body_len = usize::from(r.u16()?);
        let ok_len = match kind {
            Kind::Steps44 => body_len == STEPS44_LEN,
            Kind::Netcap => body_len <= MAX_BODY_INTS,
        };
        if !ok_len {
            return Err(DecodeError::BadLength);
        }
        let body = (0..body_len)
            .map(|_| r.i64())
            .collect::<Result<Vec<_>, _>>()?;
        let origin = decode_origin(&mut r)?;
        let proposer = r.u64()?;
        let sig_len = usize::from(r.u16()?);
        if sig_len > MAX_SIGNATURE_BYTES {
            return Err(DecodeError::BadLength);
        }
        let signature = r.take(sig_len)?.to_vec();
        if !r.rest.is_empty() {
            return Err(DecodeError::TrailingBytes);
        }
        Ok(Self {
            point,
            kind,
            parent,
            body,
            origin,
            proposer,
            signature,
        })
    }

    /// Canonical body integers: for STEPS44 the base is set to 0; other kinds
    /// are returned unchanged.
    #[must_use]
    pub fn canonical_body(&self) -> Vec<i64> {
        match self.kind {
            Kind::Steps44 => Steps44::from_body(&self.body)
                .map_or_else(|| self.body.clone(), |s| s.canonical().to_body()),
            Kind::Netcap => self.body.clone(),
        }
    }

    /// The proposal id: domain-separated hash of the kind and the canonical
    /// body. Origin, proposer, parent and signature do not affect it.
    #[must_use]
    pub fn id(&self) -> Hash32 {
        id_of(self.kind, &self.canonical_body())
    }

    /// The STEPS44 body, if this is a STEPS44 proposal of the right length.
    #[must_use]
    pub fn steps44(&self) -> Option<Steps44> {
        match self.kind {
            Kind::Steps44 => Steps44::from_body(&self.body),
            Kind::Netcap => None,
        }
    }
}

/// The id a STEPS44 proposal carrying `steps` would have (base ignored).
#[must_use]
pub fn steps44_id(steps: &Steps44) -> Hash32 {
    id_of(Kind::Steps44, &steps.canonical().to_body())
}

fn id_of(kind: Kind, canonical_body: &[i64]) -> Hash32 {
    let mut h = domain_hasher(ID_DOMAIN);
    h.update(&[kind.tag()]);
    for v in canonical_body {
        h.update(&v.to_be_bytes());
    }
    h.finish()
}

/// Write a `u16` length prefix, or fail with `err` if `len` does not fit.
fn put_len(out: &mut Vec<u8>, len: usize, err: EncodeError) -> Result<(), EncodeError> {
    let len = u16::try_from(len).map_err(|_| err)?;
    out.extend_from_slice(&len.to_be_bytes());
    Ok(())
}

fn encode_origin(out: &mut Vec<u8>, origin: &Origin) -> Result<(), EncodeError> {
    match origin {
        Origin::A {
            algo_ver,
            seed,
            generation,
            member,
            log_hash,
        } => {
            out.push(1);
            out.extend_from_slice(&algo_ver.to_be_bytes());
            out.extend_from_slice(&seed.0);
            out.extend_from_slice(&generation.to_be_bytes());
            out.extend_from_slice(&member.to_be_bytes());
            out.extend_from_slice(&log_hash.0);
        }
        Origin::B {
            model_id,
            prompt_hash,
            output_hash,
            generator_hash,
        } => {
            if model_id.len() > MAX_MODEL_ID_BYTES {
                return Err(EncodeError::ModelIdLength);
            }
            out.push(2);
            put_len(out, model_id.len(), EncodeError::ModelIdLength)?;
            out.extend_from_slice(model_id);
            out.extend_from_slice(&prompt_hash.0);
            out.extend_from_slice(&output_hash.0);
            match generator_hash {
                Some(g) => {
                    out.push(1);
                    out.extend_from_slice(&g.0);
                }
                None => out.push(0),
            }
        }
    }
    Ok(())
}

fn decode_origin(r: &mut Reader<'_>) -> Result<Origin, DecodeError> {
    match r.u8()? {
        1 => Ok(Origin::A {
            algo_ver: r.u32()?,
            seed: r.hash()?,
            generation: r.u32()?,
            member: r.u32()?,
            log_hash: r.hash()?,
        }),
        2 => {
            let len = usize::from(r.u16()?);
            if len > MAX_MODEL_ID_BYTES {
                return Err(DecodeError::BadLength);
            }
            let model_id = r.take(len)?.to_vec();
            let prompt_hash = r.hash()?;
            let output_hash = r.hash()?;
            let generator_hash = match r.u8()? {
                0 => None,
                1 => Some(r.hash()?),
                _ => return Err(DecodeError::BadBool),
            };
            Ok(Origin::B {
                model_id,
                prompt_hash,
                output_hash,
                generator_hash,
            })
        }
        _ => Err(DecodeError::BadOrigin),
    }
}

struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        if self.rest.len() < n {
            return Err(DecodeError::Truncated);
        }
        let (head, tail) = self.rest.split_at(n);
        self.rest = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], DecodeError> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    fn u64(&mut self) -> Result<u64, DecodeError> {
        Ok(u64::from_be_bytes(self.array()?))
    }

    fn i64(&mut self) -> Result<i64, DecodeError> {
        Ok(i64::from_be_bytes(self.array()?))
    }

    fn hash(&mut self) -> Result<Hash32, DecodeError> {
        Ok(Hash32(self.array()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::sha256;
    use policy_poc::rng::SplitMix64;

    fn random_hash(rng: &mut SplitMix64) -> Hash32 {
        sha256(&rng.next_u64().to_be_bytes())
    }

    fn random_bytes(rng: &mut SplitMix64, max: u64) -> Vec<u8> {
        let n = rng.below(max + 1);
        (0..n).map(|_| rng.next_u64() as u8).collect()
    }

    pub(crate) fn random_proposal(rng: &mut SplitMix64) -> Proposal {
        let kind = if rng.below(4) == 0 {
            Kind::Netcap
        } else {
            Kind::Steps44
        };
        let len = match kind {
            Kind::Steps44 => STEPS44_LEN,
            Kind::Netcap => rng.below(MAX_BODY_INTS as u64 + 1) as usize,
        };
        let origin = if rng.below(2) == 0 {
            Origin::A {
                algo_ver: rng.next_u64() as u32,
                seed: random_hash(rng),
                generation: rng.next_u64() as u32,
                member: rng.next_u64() as u32,
                log_hash: random_hash(rng),
            }
        } else {
            Origin::B {
                model_id: random_bytes(rng, MAX_MODEL_ID_BYTES as u64),
                prompt_hash: random_hash(rng),
                output_hash: random_hash(rng),
                generator_hash: (rng.below(2) == 0).then(|| random_hash(rng)),
            }
        };
        Proposal {
            point: rng.next_u64() as u16,
            kind,
            parent: random_hash(rng),
            body: (0..len).map(|_| rng.next_u64() as i64).collect(),
            origin,
            proposer: rng.next_u64(),
            signature: random_bytes(rng, MAX_SIGNATURE_BYTES as u64),
        }
    }

    #[test]
    fn round_trip_random_proposals() {
        let mut rng = SplitMix64::new(0x5EED);
        for _ in 0..2_000 {
            let p = random_proposal(&mut rng);
            let bytes = p.encode().unwrap();
            assert!(bytes.len() <= MAX_PROPOSAL_BYTES);
            assert_eq!(Proposal::decode(&bytes), Ok(p));
        }
    }

    #[test]
    fn decode_never_panics_on_random_or_mutated_bytes() {
        let mut rng = SplitMix64::new(0xBAD);
        for _ in 0..5_000 {
            let junk = random_bytes(&mut rng, 600);
            let _ = Proposal::decode(&junk);
        }
        for _ in 0..5_000 {
            let mut bytes = random_proposal(&mut rng).encode().unwrap();
            match rng.below(4) {
                0 => {
                    let n = rng.below(bytes.len() as u64) as usize;
                    bytes.truncate(n);
                }
                1 => bytes.push(rng.next_u64() as u8),
                _ => {
                    for _ in 0..1 + rng.below(4) {
                        let i = rng.below(bytes.len() as u64) as usize;
                        bytes[i] ^= 1 << rng.below(8);
                    }
                }
            }
            if let Ok(p) = Proposal::decode(&bytes) {
                // Whatever decodes re-encodes to the same bytes.
                assert_eq!(p.encode(), Ok(bytes));
            }
        }
    }

    #[test]
    fn strictness() {
        let mut rng = SplitMix64::new(3);
        let p = random_proposal(&mut rng);
        let good = p.encode().unwrap();

        let mut trailing = good.clone();
        trailing.push(0);
        assert_eq!(Proposal::decode(&trailing), Err(DecodeError::TrailingBytes));

        let mut v = good.clone();
        v[0] = 2;
        assert_eq!(Proposal::decode(&v), Err(DecodeError::BadVersion));

        let mut k = good.clone();
        k[3] = 9;
        assert_eq!(Proposal::decode(&k), Err(DecodeError::BadKind));

        assert_eq!(
            Proposal::decode(&vec![1u8; MAX_PROPOSAL_BYTES + 1]),
            Err(DecodeError::TooLong)
        );
        assert_eq!(
            Proposal::decode(&good[..good.len() - 1]),
            Err(DecodeError::Truncated)
        );

        // The encoder refuses these, so build the bytes by hand: a NETCAP
        // body of 43 integers relabelled as STEPS44.
        let mut wrong_len = p.clone();
        wrong_len.kind = Kind::Netcap;
        wrong_len.body = vec![0; 43];
        let mut bytes = wrong_len.encode().unwrap();
        bytes[3] = Kind::Steps44.tag();
        assert_eq!(Proposal::decode(&bytes), Err(DecodeError::BadLength));

        // A signature length prefix one over the cap, with the bytes present.
        let mut big_sig = p.clone();
        big_sig.signature = vec![0; MAX_SIGNATURE_BYTES];
        let mut bytes = big_sig.encode().unwrap();
        let at = bytes.len() - MAX_SIGNATURE_BYTES - 2;
        let over = u16::try_from(MAX_SIGNATURE_BYTES + 1).unwrap();
        bytes[at..at + 2].copy_from_slice(&over.to_be_bytes());
        bytes.push(0);
        assert_eq!(Proposal::decode(&bytes), Err(DecodeError::BadLength));
    }

    /// Byte offset of `body_len` (version, point, kind, parent).
    const BODY_LEN_AT: usize = 1 + 2 + 1 + 32;

    #[test]
    fn decode_refuses_a_netcap_body_over_the_cap() {
        let mut p = random_proposal(&mut SplitMix64::new(21));
        p.kind = Kind::Netcap;
        p.body = vec![0; MAX_BODY_INTS];
        let good = p.encode().unwrap();
        assert!(Proposal::decode(&good).is_ok());
        // One over the cap, with the extra integer present.
        let mut bytes = good;
        let over = u16::try_from(MAX_BODY_INTS + 1).unwrap();
        bytes[BODY_LEN_AT..BODY_LEN_AT + 2].copy_from_slice(&over.to_be_bytes());
        let body_end = BODY_LEN_AT + 2 + MAX_BODY_INTS * 8;
        bytes.splice(body_end..body_end, [0u8; 8]);
        assert!(bytes.len() <= MAX_PROPOSAL_BYTES);
        assert_eq!(Proposal::decode(&bytes), Err(DecodeError::BadLength));
    }

    #[test]
    fn decode_refuses_a_model_id_over_the_cap() {
        let mut p = random_proposal(&mut SplitMix64::new(22));
        p.kind = Kind::Steps44;
        p.body = vec![0; STEPS44_LEN];
        p.origin = Origin::B {
            model_id: vec![b'm'; MAX_MODEL_ID_BYTES],
            prompt_hash: Hash32::ZERO,
            output_hash: Hash32::ZERO,
            generator_hash: None,
        };
        let good = p.encode().unwrap();
        assert!(Proposal::decode(&good).is_ok());
        // One over the cap, with the extra byte present.
        let mut bytes = good;
        let len_at = BODY_LEN_AT + 2 + STEPS44_LEN * 8 + 1;
        let over = u16::try_from(MAX_MODEL_ID_BYTES + 1).unwrap();
        bytes[len_at..len_at + 2].copy_from_slice(&over.to_be_bytes());
        bytes.insert(len_at + 2, b'm');
        assert_eq!(Proposal::decode(&bytes), Err(DecodeError::BadLength));
    }

    #[test]
    fn encode_enforces_the_decoder_caps() {
        let p = random_proposal(&mut SplitMix64::new(5));
        let mut steps = p.clone();
        steps.kind = Kind::Steps44;
        steps.body = vec![0; STEPS44_LEN + 1];
        assert_eq!(steps.encode(), Err(EncodeError::BodyLength));
        steps.body = vec![0; STEPS44_LEN - 1];
        assert_eq!(steps.encode(), Err(EncodeError::BodyLength));
        steps.body = Vec::new();
        assert_eq!(steps.encode(), Err(EncodeError::BodyLength));

        let mut net = p.clone();
        net.kind = Kind::Netcap;
        net.body = vec![0; MAX_BODY_INTS + 1];
        assert_eq!(net.encode(), Err(EncodeError::BodyLength));
        // Far past u16: refused, never written with a clamped prefix.
        net.body = vec![0; usize::from(u16::MAX) + 1];
        assert_eq!(net.encode(), Err(EncodeError::BodyLength));

        let mut sig = p.clone();
        sig.signature = vec![0; MAX_SIGNATURE_BYTES + 1];
        assert_eq!(sig.encode(), Err(EncodeError::SignatureLength));

        let mut model = p;
        model.origin = Origin::B {
            model_id: vec![0; MAX_MODEL_ID_BYTES + 1],
            prompt_hash: Hash32::ZERO,
            output_hash: Hash32::ZERO,
            generator_hash: None,
        };
        assert_eq!(model.encode(), Err(EncodeError::ModelIdLength));
    }

    #[test]
    fn bad_origin_tags_rejected() {
        let mut p = random_proposal(&mut SplitMix64::new(11));
        p.kind = Kind::Steps44;
        p.body = vec![0; STEPS44_LEN];
        p.origin = Origin::B {
            model_id: vec![],
            prompt_hash: Hash32::ZERO,
            output_hash: Hash32::ZERO,
            generator_hash: None,
        };
        let bytes = p.encode().unwrap();
        let origin_at = 1 + 2 + 1 + 32 + 2 + STEPS44_LEN * 8;
        let mut bad = bytes.clone();
        bad[origin_at] = 3;
        assert_eq!(Proposal::decode(&bad), Err(DecodeError::BadOrigin));
        // has_generator byte: tag, u16 len, 0 bytes id, two hashes.
        let mut bad_bool = bytes;
        bad_bool[origin_at + 1 + 2 + 64] = 2;
        assert_eq!(Proposal::decode(&bad_bool), Err(DecodeError::BadBool));
    }

    #[test]
    fn id_ignores_origin_signature_proposer_parent_and_base() {
        let mut rng = SplitMix64::new(0x1D);
        for _ in 0..200 {
            let p = random_proposal(&mut rng);
            let mut q = random_proposal(&mut rng);
            q.kind = p.kind;
            q.body = p.body.clone();
            assert_eq!(p.id(), q.id());
            if p.kind == Kind::Steps44 {
                q.body[0] = q.body[0].wrapping_add(1);
                assert_eq!(p.id(), q.id(), "base is not part of the id");
                q.body[1] = q.body[1].wrapping_add(1);
                assert_ne!(p.id(), q.id());
            }
        }
    }
}
