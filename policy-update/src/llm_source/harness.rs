//! The mechanism B harness (spec §7): prompt, source, parse, repair, build,
//! sign, encode.
//!
//! [`Harness::propose`] runs, in order:
//!
//! 1. cheap refusals, before the model is called: a signer for another node
//!    than the one the harness was made for, the rate gate (at most one
//!    proposal per point per epoch from this harness, and no epoch older
//!    than the last one it used for that point), and a model id over
//!    [`MAX_MODEL_ID_BYTES`];
//! 2. [`CanonicalPrompt::build`] from the parent table, histograms and
//!    verdicts;
//! 3. the source;
//! 4. [`parse_output`], then the edit (if any) applied to the parent;
//! 5. [`repair`], then [`check_steps`] as a guard (repair output is tested
//!    to pass it; a failure is a typed error, not a panic);
//! 6. refusal of a table equal to the parent up to base (it would only spend
//!    trial budget);
//! 7. a [`Proposal`] whose parent is `steps44_id(parent)` (derived, never
//!    supplied, so it always names the table the model saw and edited),
//!    with origin B `{model_id, prompt_hash, output_hash, generator_hash:
//!    None}`, signed over its unsigned bytes by the injected [`Signer`],
//!    then encoded.
//!
//! `prompt_hash` is domain-separated ([`prompt_hash`]) because it hashes a
//! render this crate defines. `output_hash` is plain `sha256(raw output)`,
//! so anyone holding the raw output (a recording without its header line)
//! can recompute it with a standard SHA-256 tool. With a
//! [`FileSource`](super::FileSource), a recording labelled for another
//! prompt is refused; the label is written by whoever wrote the file, so
//! nothing binds the output bytes to the prompt.
//!
//! **The rate gate is per harness instance.** It lives in memory and is not
//! persisted: a new [`Harness`], or a restart, starts with no history. It
//! only saves model calls. The limit that is enforced is admission's per
//! peer, point and epoch, which ignores origin as the gate does. Errors do
//! not use up the epoch's slot, but they may use up source output: a
//! [`FileSource`](super::FileSource) consumes a recording it refuses, so a
//! retry gets the next recording.
//!
//! Replay starts at the proposal bytes: model output is not reproducible,
//! so the origin hashes are kept for audit only. What is reproducible is
//! the step from a recorded raw output to bytes: for the same raw output and
//! inputs the harness output is byte-identical (tested).

use std::collections::BTreeMap;

use super::parse::{parse_output, ParseError};
use super::prompt::{prompt_hash, CanonicalPrompt, LevelHistograms, PromptInput, VerdictCounts};
use super::source::{ProposalSource, SourceError};
use crate::checker::{check_steps, CheckErrors};
use crate::hash::sha256;
use crate::proposal::{steps44_id, EncodeError, Kind, Origin, Proposal, MAX_MODEL_ID_BYTES};
use crate::repair::repair;
use crate::steps44::Steps44;

/// A signer failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignError;

impl std::fmt::Display for SignError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("signer failed")
    }
}

impl std::error::Error for SignError {}

/// Signs proposals for this node. Injected: real keys are the operator's
/// (DEFAULTS-USED Q8); this crate has only a test stub.
pub trait Signer {
    /// This node's id, written as the proposer.
    fn node_id(&self) -> u64;

    /// Sign `unsigned` (the canonical proposal bytes with an empty
    /// signature).
    ///
    /// # Errors
    /// [`SignError`] if no signature can be made.
    fn sign(&self, unsigned: &[u8]) -> Result<Vec<u8>, SignError>;
}

/// Why the harness produced no proposal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HarnessError {
    /// The signer's node id is not the one this harness was made for.
    WrongSigner,
    /// This harness already made a proposal for this point this epoch.
    RateLimited,
    /// The epoch is older than the last one used for this point.
    StaleEpoch,
    /// The source failed.
    Source(SourceError),
    /// The raw output did not parse.
    Parse(ParseError),
    /// The repaired table failed the step checker (not expected: repair
    /// output is tested to pass).
    RepairFailed(CheckErrors),
    /// The repaired table equals the parent up to base.
    NoChange,
    /// The proposal could not be encoded (e.g. model id too long).
    Encode(EncodeError),
    /// The signer failed.
    Sign(SignError),
}

impl std::fmt::Display for HarnessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HarnessError::WrongSigner => f.write_str("signer is for another node"),
            HarnessError::RateLimited => f.write_str("one LLM proposal per point per epoch"),
            HarnessError::StaleEpoch => f.write_str("epoch older than the last proposal's"),
            HarnessError::Source(e) => write!(f, "source: {e}"),
            HarnessError::Parse(e) => write!(f, "parse: {e}"),
            HarnessError::RepairFailed(e) => write!(f, "repair output failed the checker: {e}"),
            HarnessError::NoChange => f.write_str("repaired table equals the parent"),
            HarnessError::Encode(e) => write!(f, "encode: {e}"),
            HarnessError::Sign(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for HarnessError {}

/// One proposal request.
#[derive(Debug, Clone, Copy)]
pub struct ProposeRequest<'a> {
    /// Decision point.
    pub point: u16,
    /// Current epoch.
    pub epoch: u64,
    /// The incumbent table the model sees and edits. The proposal's parent
    /// is its id, `steps44_id(parent)`.
    pub parent: &'a Steps44,
    /// Per-level histograms for the prompt.
    pub histograms: &'a LevelHistograms,
    /// Past verdict counts for the prompt.
    pub verdicts: &'a VerdictCounts,
}

/// The harness for one node, and its in-memory rate state (see the module
/// docs: per instance, not persisted). The state holds one epoch per point,
/// so at most 65,536 entries. Not `Clone`: a clone would carry its own copy
/// of the rate state.
#[derive(Debug)]
pub struct Harness {
    node: u64,
    last_epoch: BTreeMap<u16, u64>,
}

impl Harness {
    /// A harness with no history for node `node`; it refuses any other
    /// signer.
    #[must_use]
    pub fn new(node: u64) -> Self {
        Self {
            node,
            last_epoch: BTreeMap::new(),
        }
    }

    /// Produce signed proposal bytes (see the module docs for the steps).
    ///
    /// # Errors
    /// The first [`HarnessError`] met. Errors do not use up the slot.
    pub fn propose(
        &mut self,
        source: &mut impl ProposalSource,
        signer: &impl Signer,
        req: &ProposeRequest<'_>,
    ) -> Result<Vec<u8>, HarnessError> {
        if signer.node_id() != self.node {
            return Err(HarnessError::WrongSigner);
        }
        match self.last_epoch.get(&req.point) {
            Some(&last) if req.epoch < last => return Err(HarnessError::StaleEpoch),
            Some(&last) if req.epoch == last => return Err(HarnessError::RateLimited),
            _ => {}
        }
        if source.model_id().len() > MAX_MODEL_ID_BYTES {
            return Err(HarnessError::Encode(EncodeError::ModelIdLength));
        }
        let bytes = build_bytes(self.node, source, signer, req)?;
        self.last_epoch.insert(req.point, req.epoch);
        Ok(bytes)
    }
}

/// Steps 2 to 7, without the rate gate. The proposer is `node`, the id the
/// signer was checked against, never a second `node_id()` call.
fn build_bytes(
    node: u64,
    source: &mut impl ProposalSource,
    signer: &impl Signer,
    req: &ProposeRequest<'_>,
) -> Result<Vec<u8>, HarnessError> {
    let input = PromptInput::new(req.point, req.parent, *req.histograms, *req.verdicts);
    let prompt = CanonicalPrompt::build(&input);
    let raw = source.next_output(&prompt).map_err(HarnessError::Source)?;
    let parsed = parse_output(&raw.0).map_err(HarnessError::Parse)?;
    let table = repair(&parsed.apply(req.parent).table);
    check_steps(&table).map_err(HarnessError::RepairFailed)?;
    let steps = Steps44::new(table);
    if steps.canonical() == req.parent.canonical() {
        return Err(HarnessError::NoChange);
    }
    let mut proposal = Proposal {
        point: req.point,
        kind: Kind::Steps44,
        parent: steps44_id(req.parent),
        body: steps.to_body(),
        origin: Origin::B {
            model_id: source.model_id().to_vec(),
            prompt_hash: prompt_hash(&prompt),
            output_hash: sha256(&raw.0),
            generator_hash: None,
        },
        proposer: node,
        signature: Vec::new(),
    };
    let unsigned = proposal.unsigned_bytes().map_err(HarnessError::Encode)?;
    proposal.signature = signer.sign(&unsigned).map_err(HarnessError::Sign)?;
    proposal.encode().map_err(HarnessError::Encode)
}
