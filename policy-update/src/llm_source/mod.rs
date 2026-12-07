//! Mechanism B: LLM-written weights, from outside the kernel (spec §7).
//!
//! A model never talks to the kernel. The harness builds an integers-only
//! prompt, asks a [`ProposalSource`] for raw text, parses one directive line
//! strictly, repairs the table, and signs and encodes an ordinary
//! [`Proposal`](crate::Proposal) with origin B. From there it takes the same
//! admission path as any other proposal, and no rule depends on its origin.
//!
//! * [`prompt`]: [`PromptInput`] (integers only, by construction) and the
//!   deterministic [`CanonicalPrompt`] with its hash.
//! * [`source`]: the [`ProposalSource`] trait, [`StubSource`] and
//!   [`FileSource`]. No hosted-model client exists in this crate, and no
//!   live node data leaves the node (DEFAULTS-USED Q9).
//! * [`parse`]: the strict `TABLE:` / `EDIT:` parser.
//! * [`harness`]: [`Harness::propose`], the injected [`Signer`], and the
//!   one-per-point-per-epoch rate gate.
//!
//! Only table bytes leave the harness: there is no generator program path,
//! and `generator_hash` is always `None` (DEFAULTS-USED Q11).
//!
//! Tested, not proved: every harness output that admission accepted passed
//! the checker and kept the Band bound in [`decide`](crate::decide) on random
//! candidate sets; admission's decision and the id did not change when the
//! origin was swapped (including a bogus mechanism A claim); hostile outputs
//! gave a checker-valid table or a typed error; and the same recorded output
//! and inputs gave byte-identical proposals.

pub mod harness;
pub mod parse;
pub mod prompt;
pub mod source;

#[cfg(test)]
mod tests;

pub use harness::{Harness, HarnessError, ProposeRequest, SignError, Signer};
pub use parse::{parse_output, CellEdit, ParseError, ParsedOutput};
pub use prompt::{
    prompt_hash, CanonicalPrompt, LevelHistograms, PromptInput, Verdict, VerdictCounts,
};
pub use source::{FileSource, ProposalSource, RawOutput, SourceError, StubMode, StubSource};
