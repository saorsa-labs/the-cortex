//! # cortex-policy-update
//!
//! Off-kernel policy updates for the Cortex policy plane, following
//! `docs/specs/POLICY-UPDATE-MECHANISMS.md`: the shared proposal format
//! (§3), the admission steps that fit this build (§4), off-kernel repair,
//! mechanism A (seeded integer evolution, §6) and the mechanism B adapter
//! for LLM-written weights (§7, [`llm_source`]). It also has the gates
//! before a Trial starts (§5 and §8): [`budget`], [`cooling`], [`sampler`],
//! [`shadow`] and [`lifecycle_gate`]. Tables only: the NETCAP kind is
//! reserved and rejected (`DEFAULTS-USED.md`, Q7).
//!
//! ## What is proved and what is tested
//!
//! **Proved** (Lean 4, accepted by this repository's CI): only V1,
//! `bandPick_sound`. It holds for every policy function, so whatever this
//! crate admits, a pick through `policy_poc::band_pick` has a rule score of
//! at least the rule's best minus `max(margin, 0)`. It is a statement about
//! the Lean model; the Rust `band_pick` is linked to it only by a
//! differential test.
//!
//! **Tested only** (unit and property tests in this crate, with seeded
//! random inputs; none of this is proved):
//!
//! * SHA-256 matches the FIPS 180-4 example vectors ([`hash`]).
//! * The PRF is deterministic, agrees with a direct block computation,
//!   matches a regression pin (values this implementation printed once, not
//!   an independent vector), and [`prf::Prf::below`] is roughly uniform on
//!   small ranges ([`prf`]).
//! * Proposal encoding round-trips, encoding refuses every field the
//!   decoder would refuse, decoding is strict and did not panic on random or
//!   mutated bytes, and the id ignores origin, proposer, parent, signature
//!   and base ([`proposal`]).
//! * Dense expansion equals the table's score everywhere on the tables
//!   tried; the fixed rule written as a table equals the fixed rule
//!   everywhere; a base shift or a strictly increasing remap kept the
//!   fingerprint; equal fingerprints (from remaps, base shifts and one pair
//!   of different tables) gave identical `band_pick` results on random
//!   candidate sets ([`steps44`]).
//! * The step checker reproduces the V2 spec's sanity examples; the fixed
//!   rule passes both checks; step-checker acceptance implied dense-check
//!   acceptance on random tables; non-additive tables are rejected by the
//!   dense check ([`checker`]).
//! * Repair output passed the step checker on 100,000 seeded hostile
//!   inputs, repair was idempotent on them, and it left the two valid
//!   canonical tables tried unchanged ([`repair`]).
//! * Every pick through [`band_guard::decide`] satisfied the Band bound on
//!   random admitted policies, candidates and margins, and `decide` refuses
//!   a policy admitted for another point ([`band_guard`]).
//! * Evolution output is a pure function of its inputs, every parameter
//!   changes it, and a forged origin or tampered body is caught by replay
//!   ([`evolve`]).
//! * Each admission rejection code is triggered through `admit` by a
//!   crafted input. Two need a test-only hook, because the real checks
//!   never produce them on their own: `band_guard_not_ready` needs a
//!   test-only probe rule, and `dense_check_failed` needs a test-only
//!   lenient step checker (with the real step checker it was not reached,
//!   since step-checker acceptance implied dense-check acceptance on every
//!   table tried). Rejected proposals leave the dedup state unchanged;
//!   cheap failures, and an id or fingerprint already queued, never reach
//!   the checker or the dense check; and flooding work is bounded
//!   ([`admission`]).
//! * Mechanism B ([`llm_source`]): the prompt render matches a byte-exact
//!   pin, is deterministic, and its hash changed when any input integer
//!   changed (counts start below the render cap, since counts above it
//!   render as the cap); the parser accepted the positive cases, returned the expected
//!   error on each negative case and did not panic on seeded random bytes;
//!   every harness output that admission accepted passed both checker
//!   checks and kept the Band bound through [`band_guard::decide`] on random
//!   candidate sets; admission's decisions over a stateful sequence and
//!   every id stayed the same when the origin was swapped (including a bogus
//!   mechanism A claim); hostile outputs gave a typed error or a proposal
//!   that a fresh admission accepted (both checker checks); the same
//!   recorded output and inputs gave byte-identical proposal bytes; and a
//!   recording made for another prompt was refused.
//! * Trial lifecycle, part 1 ([`budget`], [`cooling`], [`sampler`],
//!   [`shadow`], [`lifecycle_gate`]): over random sequences of epochs
//!   (including regressions), points and start requests, no point got more
//!   than 4 starts in an epoch and starts got the ladder thresholds in
//!   order; the ladder is strictly increasing; the node never held two
//!   trial locks; a removal cooled the whole point for its point block and
//!   the table for its longer block; over random removals no removed table
//!   was unblocked inside its returned block, eviction never removed point
//!   coverage, and no point held more than the block cap; cooling blocked
//!   one-entry changes within the L1 radius and not beyond it, doubled per
//!   repeat removal up to the cap, deduplicated repeat removals, refused
//!   older ticks, did not saturate at `u64::MAX`, and kept points apart;
//!   sampling hit within ±10% of 1/k over 100,000 indices, was
//!   deterministic, a reveal opened its commitment and a wrong key did not,
//!   and an audit caught a forged flag, a duplicate, a reordering and an
//!   out-of-window index; the shadow gate's verdicts at the contest floors,
//!   no shadow gate or deadline whose window passes `u64::MAX`, and trial
//!   samples only from the trial's start to its deadline; a delayed start
//!   got the full window from its start, a start past the staleness limit
//!   and a second start from one gate were refused; every gate refusal
//!   through [`lifecycle_gate::start_trial`], including precedence when
//!   several apply, and that none used a budget slot, took the lock, spent
//!   the gate or moved the cooling clock; over random sequences at two
//!   points (with coverage asserted) the gate's invariants held.
//!
//! The checker (V2) and the pipeline invariant (V5) are spec only. Nothing
//! here is a harm bound: a table that passes every check can still cost a
//! lot, which is what the Trial and Watch are for. This crate has the gates
//! around the Trial (budgets, cooling, keyed sampling, shadow, deadline);
//! the Trial's z statistics and the Watch are not in it yet.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod admission;
pub mod band_guard;
pub mod budget;
pub mod checker;
pub mod cooling;
pub mod evolve;
pub mod hash;
pub mod lifecycle_gate;
pub mod llm_source;
pub mod prf;
pub mod proposal;
pub mod repair;
pub mod sampler;
pub mod shadow;
pub mod steps44;

pub use admission::{Admission, AdmissionConfig, AdmissionCtx, Admitted, ConfigError, Rejection};
pub use band_guard::{decide, AdmittedPolicy, BandFailure, BandViolation, DecideError};
pub use hash::{sha256, Hash32};
pub use proposal::{EncodeError, Kind, Origin, Proposal, MAX_PROPOSAL_BYTES};
pub use steps44::{expand_dense, fingerprint, DenseTable, Steps44};
