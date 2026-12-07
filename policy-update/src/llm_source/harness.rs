//! The mechanism B harness (spec §7): prompt, source, parse, repair, build,
//! sign, encode.
//!
//! [`Harness::propose`] runs, in order:
//!
//! 1. the rate gate: at most one LLM-origin proposal per (node, point) per
//!    epoch, and no epoch older than the last one used for that point
//!    (checked first, so a refused call never reaches the model);
//! 2. [`CanonicalPrompt::build`] from the parent table, histograms and
//!    verdicts;
//! 3. the source;
//! 4. [`parse_output`], then the edit (if any) applied to the parent;
//! 5. [`repair`], then [`check_steps`] as a guard (repair output is tested
//!    to pass it; a failure is a typed error, not a panic);
//! 6. refusal of a table equal to the parent up to base (it would only spend
//!    trial budget);
//! 7. a [`Proposal`] with origin B `{model_id, prompt_hash, output_hash =
//!    sha256(raw output), generator_hash: None}`, signed over its unsigned
//!    bytes by the injected [`Signer`], then encoded.
//!
//! The rate gate is the harness's own and does not look at any origin:
//! the harness always writes origin B, and admission's per-peer rate limit
//! ignores origin as well. Errors do not use up the epoch's slot.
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
use crate::hash::{sha256, Hash32};
use crate::proposal::{EncodeError, Kind, Origin, Proposal};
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
    /// This node already made an LLM-origin proposal for this point this
    /// epoch.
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
    /// The incumbent table the model sees and edits.
    pub parent: &'a Steps44,
    /// The incumbent's hash, written as the proposal's parent.
    pub parent_id: Hash32,
    /// Per-level histograms for the prompt.
    pub histograms: &'a LevelHistograms,
    /// Past verdict counts for the prompt.
    pub verdicts: &'a VerdictCounts,
}

/// The harness and its rate state.
#[derive(Debug, Clone, Default)]
pub struct Harness {
    last_epoch: BTreeMap<(u64, u16), u64>,
}

impl Harness {
    /// A harness with no history.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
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
        let key = (signer.node_id(), req.point);
        match self.last_epoch.get(&key) {
            Some(&last) if req.epoch < last => return Err(HarnessError::StaleEpoch),
            Some(&last) if req.epoch == last => return Err(HarnessError::RateLimited),
            _ => {}
        }
        let bytes = build_bytes(source, signer, req)?;
        self.last_epoch.insert(key, req.epoch);
        Ok(bytes)
    }
}

/// Steps 2 to 7, without the rate gate.
fn build_bytes(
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
        parent: req.parent_id,
        body: steps.to_body(),
        origin: Origin::B {
            model_id: source.model_id().to_vec(),
            prompt_hash: prompt_hash(&prompt),
            output_hash: sha256(&raw.0),
            generator_hash: None,
        },
        proposer: signer.node_id(),
        signature: Vec::new(),
    };
    let unsigned = proposal.unsigned_bytes().map_err(HarnessError::Encode)?;
    proposal.signature = signer.sign(&unsigned).map_err(HarnessError::Sign)?;
    proposal.encode().map_err(HarnessError::Encode)
}
