//! # cortex-policy-update
//!
//! Off-kernel policy updates for the Cortex policy plane, following
//! `docs/specs/POLICY-UPDATE-MECHANISMS.md`: the shared proposal format
//! (§3), the admission steps that fit this build (§4), off-kernel repair,
//! mechanism A (seeded integer evolution, §6) and the mechanism B adapter
//! for LLM-written weights (§7, [`llm_source`]). It also has the gates
//! before a Trial starts (§5 and §8): [`budget`], [`cooling`], [`sampler`],
//! [`shadow`] and [`lifecycle_gate`], and the Trial, the Watch and the node
//! state machine that ties them together (V5 spec: [`outcome`], [`ztest`],
//! [`trial`], [`watch`], [`node`]). Tables only: the NETCAP kind is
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
//!   order, and no start went back to an older epoch; the ladder is
//!   strictly increasing; the node never held two trial locks; a removal
//!   cooled the whole point for its point block and the table for its
//!   longer block; over random removals at 3 points (40 seeded runs),
//!   at every tick from the current one to the end of each returned table
//!   span, the removed table was blocked wherever a returned span covered
//!   the tick, the point block was in force exactly when a returned point
//!   span covered the tick, no point held more than the block cap, and
//!   evictions happened (asserted); a targeted test filled a point past
//!   the cap and every evicted table stayed blocked through its span; the
//!   eviction choice did not depend on storage order; cooling blocked
//!   one-entry changes within the L1 radius and not beyond it, doubled per
//!   repeat removal up to the cap, deduplicated repeat removals, refused
//!   older ticks (and one far-future tick refused everything after it),
//!   did not saturate at `u64::MAX`, and kept points apart; a removed
//!   policy (by id or fingerprint) needed a live trial for ever after, at
//!   its point only, and a point whose removed-policy history overflowed
//!   needed live trials for every policy; sampling hit within ±10% of 1/k
//!   over 100,000 indices, was deterministic, a reveal opened its
//!   commitment and a wrong key did not, the all-zero node key was refused,
//!   and an audit caught a forged flag, a duplicate, a reordering, an
//!   out-of-window index, an oversized log, and a public record with a
//!   shifted window or another ordinal, epoch, point, policy or
//!   commitment; the shadow gate's verdicts at the contest floors, that it
//!   took only the next decision index in order, no shadow gate or
//!   deadline whose window passes `u64::MAX`, and trial samples only from
//!   the trial's start to its deadline; a delayed start got the full
//!   window from its start; over every combination of the faults
//!   [`lifecycle_gate::start_trial`] checks (4,608 combinations, each of
//!   the 14 refusal codes reported in some), the refusal reported was the
//!   first in the documented order, and a refusal left the whole node state
//!   (budget, lock, cooling blocks, removed-policy history and clock; the
//!   request's tick is past the newest, so a move would show, except in
//!   the combinations that test `stale_tick`) and the
//!   shadow gate unchanged; over random sequences at two points (with
//!   coverage asserted) no start fell inside a span a removal returned (an
//!   oracle kept by the test), no removed policy started on copies, the
//!   other gate invariants held and every refusal left the state unchanged.
//! * Trial lifecycle, part 2 ([`outcome`], [`ztest`], [`trial`], [`watch`],
//!   [`node`]): the fixed-point log is non-decreasing over the whole
//!   outcome range, exact at powers of two, and its lookup table equal to
//!   `floor(256 · log2 x)` (checked with exact integer powers, no floats)
//!   and to the bit-by-bit routine that
//!   builds it on every input of the clamped range; the exact integer z
//!   tests gave the same decision as a float z written to the simulation's
//!   formula on 200,000
//!   random paired and 200,000 random split samples (stop and adopt
//!   thresholds, 800,000 decisions each), with mismatches counted
//!   separately for exact threshold ties and asserted 0 otherwise; no
//!   overflow at the arm caps, and a typed error on overflow; the Trial
//!   matched a direct model of the spec's look rule (verdict and sample
//!   index; the model shares the z functions, so this checks bookkeeping)
//!   on random streams, including one that crosses the 32,768 cap on both
//!   other arms; the Watch removed at the first look with no minimum n,
//!   only at looks, started fresh periods and capped its policy arm; after
//!   a removal the gate refused every policy at the point during the point
//!   block and the removed one during a longer table block, and after both
//!   blocks refused the removed one on copies (`reentry_needs_live`) but
//!   started it live; over seeded random event sequences the node kept the
//!   Band bound on every policy pick with no pick refused, held at most one
//!   live trial and at most 4 starts per point per epoch, adopted only
//!   after admission, shadow and trial, never shadowed or trialled beside
//!   an adopted policy, decided as the fixed rule after a removal (apart
//!   from samples of a new live trial), started no shadow or trial at a
//!   point inside a removal's point block, published for every trial a
//!   [`lifecycle_gate::TrialPublic`] that the end's reveal opened with
//!   every sample flag over the trial's contested decisions matching
//!   ([`lifecycle_gate::audit_trial`]), opened every removed policy's Watch
//!   commitment with every control flag matching, never took a fail-closed
//!   path, and replayed to the same effects (byte for byte), the same
//!   encoded node state (not including admission's dedup set or rate-limit
//!   counters) and an equal [`lifecycle_gate::NodeTrialState`]; a live
//!   trial's arms were exactly its contested decisions split by the keyed
//!   sampler; a policy at an adopted point was refused before any shadow,
//!   budget slot or lock, with no trial-state change (no shadow gate,
//!   budget slot, lock or cooling entry), while admission's dedup entry and
//!   the proposer's rate slot were still spent, so the same bytes were
//!   refused as `duplicate_id` until `cooling_epochs` had passed; a shadow
//!   planted beside an incumbent and completed was refused the same way
//!   just before the start; a Watch removal on the decision that completed
//!   a planted shadow cooled the point first, so no budget was spent; a
//!   shadow whose trial deadline would pass `u64::MAX` was refused before
//!   it started; a trial with no verdict ended on its last window decision;
//!   a quiet trial ended on the tick limit, also after a far-future tick
//!   (clamped to `node::CLOCK_MAX_JUMP`); a drained log replayed only with
//!   every part; oversized proposals were logged as a length-only marker,
//!   and log decoding refused every malformed form tested (each
//!   `node::LogDecodeError` variant); proposers saw only a three-way verdict and n; and with the
//!   node's private state tampered with, an out-of-order shadow index
//!   dropped the policy and a trial whose lock the node's state did not
//!   hold ended with no verdict, no reveal and no adoption.
//!
//! The checker (V2) and the pipeline invariant (V5) are spec only. Nothing
//! here is a harm bound: a table that passes every check can still cost a
//! lot. The Trial and Watch are statistical tests: they adopt or remove when
//! their z tests say so, which says nothing about false adoptions or false
//! removals (V5 spec §8). Nothing here shows that the Watch catches bad
//! policies.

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
pub mod node;
pub mod outcome;
pub mod prf;
pub mod proposal;
pub mod repair;
pub mod sampler;
pub mod shadow;
pub mod steps44;
pub mod trial;
pub mod watch;
pub mod ztest;

pub use admission::{Admission, AdmissionConfig, AdmissionCtx, Admitted, ConfigError, Rejection};
pub use band_guard::{decide, AdmittedPolicy, BandFailure, BandViolation, DecideError};
pub use hash::{sha256, Hash32};
pub use node::{replay, Decision, Effect, Event, EventLog, Node, NodeConfig};
pub use outcome::Outcome;
pub use proposal::{EncodeError, Kind, Origin, Proposal, MAX_PROPOSAL_BYTES};
pub use steps44::{expand_dense, fingerprint, DenseTable, Steps44};
pub use trial::{Feedback, Verdict};
