# cortex-policy-update

Off-kernel policy updates for the Cortex policy plane: the proposal format, the admission steps, repair, mechanism A (seeded integer evolution), the mechanism B adapter (LLM-written weights), and the gates before a Trial starts (budgets, cooling, keyed sampling, shadow and deadline) from [docs/specs/POLICY-UPDATE-MECHANISMS.md](../docs/specs/POLICY-UPDATE-MECHANISMS.md). This build handles points tables (STEPS44) only. The NETCAP kind is reserved and rejected.

The crate sits outside `trusted/` and the Lean proof gate. It depends on the read-only reference crate `policy-poc` in [../reference](../reference) for `band_pick`, `FixedRule`, `Features` and `PointsTable`, and its manifest names no other dependency. Through that path dependency, `Cargo.lock` still pulls the registry crates `reference` uses (serde, serde_json, thiserror and their own dependencies), at the same versions and checksums as `reference/Cargo.lock`.

## Modules

| Module | What it does |
|---|---|
| `hash` | SHA-256 (FIPS 180-4) written in the crate, `Hash32`, domain-separated hashing. |
| `prf` | Counter-mode PRF over SHA-256: `next_u64`, unbiased `below`, `signed_in`. |
| `proposal` | `Proposal` (spec §3), its versioned canonical encoding with strict decoding, and the id (kind plus canonical body, base 0). |
| `steps44` | STEPS44 body to and from `PointsTable`, dense expansion over all 65,536 inputs, and the behaviour fingerprint (hash of the dense rank vector). |
| `checker` | Port of the V2 step checker, and `check_dense`, which checks score bounds, additivity, directions and roles on the expanded table by enumeration. |
| `repair` | Off-kernel projection of any table onto the step checker's constraints. |
| `band_guard` | `AdmittedPolicy` (only admission can build one) and `decide`, which refuses a policy admitted for another decision point, runs `band_pick` and re-checks the Band bound, returning an error rather than panicking. |
| `evolve` | Mechanism A: antithetic integer perturbation on a sparse mask, repair, integer fitness on logged samples, no proposal unless the best child beats the parent on the log, one proposal per point per epoch, and byte-exact replay. |
| `admission` | Spec §4 steps 1 to 6 as ten checks, cheapest first, with a fixed checker, typed rejections and stable reason codes, a per-point dedup set written only on success, a rate limit per peer, point and epoch, and a bounded per-point queue ordered by a node-keyed hash. |
| `llm_source` | Mechanism B (spec §7), from outside the kernel. `prompt`: an integers-only `PromptInput` rendered into a fixed-template `CanonicalPrompt`, and its hash. `source`: the `ProposalSource` trait, a PRF-seeded `StubSource`, and a `FileSource` that replays recordings from an `OutputStore` (`FsStore` for one directory, `MemStore` in memory) and refuses a recording labelled for another prompt. `parse`: a strict parser for one `TABLE:` or `EDIT:` line. `harness`: prompt, source, parse, repair, origin B, sign through an injected `Signer`, encode; at most one proposal per point per epoch per harness instance. |
| `budget` | `TrialBudget`: at most 4 trial starts per decision point per epoch, the k-th with adoption threshold 3.09, 3.29, 3.48, 3.66 (`ADOPT_Z_LADDER`, hundredths); stop at z ≤ −2.33 and n ≥ 64 unchanged; keyed by point only; older epochs refused. `NodeTrialLock`: one live trial per node (built only inside the crate). Neither is `Clone`. No earn-back. |
| `cooling` | `Cooling`: after a Watch removal, blocks the whole point for 7 ticks, and the fingerprint and every table within L1 400 (43 steps, base ignored) at that point for 7, 14, 28 … ticks, doubling per repeat removal, capped at 180. Keyed by point only. Older ticks refused; at most 8 table blocks per point, with eviction moved into point cooling so no block ends early. Takes the removed `AdmittedPolicy`, not raw hashes. Remembers removed policies (id and fingerprint, up to 32 per point; on overflow the whole point becomes live-only) for the live-only re-entry rule (`requires_live`; spec §1, V5 R5). |
| `sampler` | Keyed commit-and-reveal sampling: a per-trial key derived from the secret `NodeKey`, a commitment published at trial start, one-in-10 (live) or one-in-5 (copies) choice per decision (no other rate can be built), `Reveal` and `check_reveal`. Key derivation, the sampler and the reveal are crate-private: through the public API a reveal comes only from `end_trial`. |
| `shadow` | `ShadowGate`: counts contests over 4,096 consecutive shadow decisions, taking each decision index in order (the policy decides nothing), and drops a proposal with fewer than 32, or one that could not expect n = 64 samples before the deadline. One gate starts at most one trial and goes stale 65,536 decisions after its window. `TrialDeadline`: 65,536 decisions from the trial's start, then "not adopted". |
| `lifecycle_gate` | `NodeTrialState` owns one node's cooling, budget and lock together. `start_trial`: shadow, freshness, node lock, budget, cooling and live-only re-entry checks, cheapest first, typed `StartRefusal`s with stable reason codes, and no state change on refusal. The trial starts at the point's current decision index. `TrialPlan` can be built only there and is ended (or aborted) only by `end_trial`, which releases the lock and returns the reveal. `audit_trial` checks a replay log against the trial's published `TrialPublic`, recomputing the trial id so the window cannot be shifted. |

## Trial lifecycle notes (part 1)

- **What is here.** The gates before and around a Trial (spec §5 and §8): budgets and the threshold ladder, cooling, keyed sampling, the shadow gate, the deadline, and the start seam. The Trial's z statistics, the Watch, the successor rule, the coverage clamp and coarse feedback are not in this crate yet.
- **No clock.** Every time is an input: `epoch` for budgets, `tick` for cooling, decision indices for shadow, deadline and sampling.
- **Order of a start.** All checks are read-only and run cheapest first; the bounded L1 cooling scan runs last. Only after all pass does the gate take the node lock, then the budget slot, then spend the shadow gate and record the tick. A refusal changes none of them.
- **Sampling key.** The revealed key is a per-trial key derived from the node key, so revealing it after one trial does not expose later trials. The commitment also binds the rate. Both are deviations from spec §5, which says the node "reveals the key". The in-crate SHA-256 is not claimed constant-time; the timing exposure of the node key this build accepts is stated in the `sampler` docs and D5. Nothing relies on peers being unable to tell samples apart; the keyed PRF only stops them predicting future samples.
- **Live-only re-entry.** A policy the Watch removed (matched by id or fingerprint, at its point) may start again only with a live-rate shadow gate, for ever (`reentry_needs_live`; spec §1, V5 R5). The history is bounded at 32 per point; past that the point fails closed and every trial there must be live. Near tables with another id and fingerprint are covered only by the table block while it lasts.
- **Caller obligations.** One `NodeTrialState` per node. `end_trial` is also the abort path: every exit from a trial must go through it, or the node stays locked. Epochs and ticks come from the node's own clock: one far-future epoch or tick refuses every later start until the state is rebuilt (fails closed).
- **State is in memory.** A restart that loses budget, cooling and lock state could re-derive an already revealed trial key; the trial state machine must persist that state.
- **Choices that need simulation.** `COOLING_L1_RADIUS` (400), `COOLING_POINT_TICKS` (7), `TRIAL_DEADLINE_DECISIONS` (65,536), `SHADOW_MAX_AGE_DECISIONS` (65,536), `COOLING_MAX_REMOVED_PER_POINT` (32), and the table-block doubling, which counts every removal at the point (of any table) and never decays, stricter than spec §8's "each repeat removal". Each module's docs give the reasoning. Nothing here shows they are right.

## Mechanism B notes

- **No model client.** The crate contains no hosted-model client. No code in it, library or tests, makes network calls, uses `std::process`, reads the clock or reads the environment at run time. The only I/O is `FsStore`, which lists and reads regular files in one directory the caller names. One test reads committed fixtures under `tests/fixtures/llm_outputs/`, located with the compile-time `env!("CARGO_MANIFEST_DIR")` macro, and writes nothing. A model is reached only through `ProposalSource`. In a deployment, `FileSource`'s recordings would be written by a local model on the node, because no live node data leaves the node (Q9). In the prototype, a hosted model may be shown simulation data only.
- **Integers in.** `PromptInput` has only integer fields, integer arrays and a fieldless verdict enum, so peer strings cannot reach the prompt. A test destructures every field with its type, so adding a field or giving one a text type breaks the build of that test.
- **Table bytes out.** The harness parses one directive line (`TABLE:` with 44 integers, or `EDIT:` with `index=value` pairs applied to the parent), repairs the result, and ships only table bytes. The origin is `B {model_id, prompt_hash, output_hash = sha256(raw output), generator_hash: None}`, for audit only, and its parent is derived from the table the model saw. `prompt_hash` is domain-separated; `output_hash` is plain SHA-256, so anyone holding the raw output (the recording without its header line) can recompute it. Each `FileSource` recording starts with a `prompt-hash:` header, and a recording labelled for another prompt is refused; the label is written by whoever wrote the file, so nothing binds the output bytes to the prompt. Receivers never run generator programs (Q11).
- **Replay starts at the bytes.** Model output is not reproducible, so nothing depends on the origin. Admission's decision and the id are tested to stay the same when the origin is swapped, and a recorded output is tested to give the same proposal bytes on every run.
- **Rate.** A `Harness` is made for one node and refuses any other signer. It refuses a second proposal for the same point and epoch (and an older epoch) before it calls the model. That gate holds per harness instance only: it is in memory and not persisted, so a new harness or a restart starts fresh. The enforced limit is admission's per peer, point and epoch, which ignores origin.
- **Extra harness check.** The harness refuses a repaired table equal to the parent up to base (`HarnessError::NoChange`). It would only spend trial budget. The spec does not list this check.

## Proved and tested

Only V1 (`bandPick_sound`) is proved, by Lean in this repository's CI, and it is about the Lean model of `band_pick`. Everything this crate claims about its own code is **tested** by unit and property tests with seeded random inputs. None of it is proved. The crate docs (`src/lib.rs`) list each tested claim. A table that passes every check can still cost a lot: the checks describe how a table orders inputs. They do not bound harm.

## Run

```sh
cargo fmt --manifest-path policy-update/Cargo.toml --check
cargo clippy --manifest-path policy-update/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path policy-update/Cargo.toml --locked
# Larger property runs, kept out of the default run:
cargo test --manifest-path policy-update/Cargo.toml --locked --release -- --ignored
```

CI (`.github/workflows/policy-update.yml`) first checks file contents and names for the restricted name, then runs the first three on Rust 1.83.0.

## Defaults

The design choices the owner confirmed for this build, and where the code applies each one, are in [DEFAULTS-USED.md](DEFAULTS-USED.md).
