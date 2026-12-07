# cortex-policy-update

Off-kernel policy updates for the Cortex policy plane: the proposal format, the admission steps, repair, mechanism A (seeded integer evolution), the mechanism B adapter (LLM-written weights), and the gates before a Trial starts (budgets, cooling, keyed sampling, shadow and deadline) from [docs/specs/POLICY-UPDATE-MECHANISMS.md](../docs/specs/POLICY-UPDATE-MECHANISMS.md), and the Trial, the Watch and a node state machine following [docs/specs/PROOF-SPEC-V5-TRIAL-WATCH.md](../docs/specs/PROOF-SPEC-V5-TRIAL-WATCH.md). Nothing in V5 is proved; this crate's Trial and Watch are tested only. This build handles points tables (STEPS44) only. The NETCAP kind is reserved and rejected.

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
| `budget` | `TrialBudget`: at most 4 trial starts per decision point per epoch, the k-th with adoption threshold 3.09, 3.29, 3.48, 3.66 (`ADOPT_Z_LADDER`, hundredths); stop at z ≤ −2.33 and n ≥ 64 unchanged; keyed by point only; older epochs refused. `NodeTrialLock`: one live trial per node. No earn-back. |
| `cooling` | `Cooling`: after a Watch removal, blocks the whole point for 7 ticks, and the fingerprint and every table within L1 400 (43 steps, base ignored) at that point for 7, 14, 28 … ticks, doubling per repeat removal, capped at 180. Keyed by point only. Older ticks refused; at most 8 table blocks per point, with eviction moved into point cooling so no block ends early. |
| `sampler` | Keyed commit-and-reveal sampling: a per-trial key derived from the secret `NodeKey`, a commitment published at trial start, one-in-10 (live) or one-in-5 (copies) choice per decision (no other rate can be built), `Reveal`, `check_reveal` and `audit`. |
| `shadow` | `ShadowGate`: counts contests over 4,096 shadow decisions (the policy decides nothing) and drops a proposal with fewer than 32, or one that could not expect n = 64 samples before the deadline. One gate starts at most one trial and goes stale 65,536 decisions after its window. `TrialDeadline`: 65,536 decisions from the trial's start, then "not adopted". |
| `lifecycle_gate` | `start_trial`: shadow, freshness, node lock, budget and cooling checks, cheapest first, typed `StartRefusal`s with stable reason codes, and no state change on refusal. The trial starts at the point's current decision index. `TrialPlan` can be built only there and is ended only by `end_trial`, which releases the lock and returns the reveal. |
| `outcome` | `Outcome` (a value, larger is better, or a timeout), clamped into `[OUTCOME_MIN, OUTCOME_MAX]` = [1, 65,536]; a timeout or zero scores 1, the worst. `log2_fixed`: integer log2 with 8 fraction bits. `costs`: both measures as costs (typical `LOG_MAX − log2`, total `OUTCOME_MAX − v`). |
| `ztest` | Exact integer z tests of V5 §4.2 (paired and split, worse and better) with rational thresholds `num/den`, checked `i128` arithmetic and a typed `ZError::Overflow`. No square roots, no floats. |
| `trial` | `Trial`: live (split) or on copies (paired); looks 8 … 4,096 on the counted arm; stop (z ≤ −2.33 on either measure) before adopt (z ≥ the slot's ladder threshold on both, n ≥ 64); "not adopted" at 4,096 or on `expire`; the successor rule; other arms capped at 32,768. The proposer sees only `Feedback { verdict, n }`, and only after the end. |
| `watch` | `Watch`: periods of up to 4,096 control samples with the same looks, removal at z ≤ −2.33 on either measure with no minimum n, a fresh period otherwise. |
| `node` | `Node`: a pure state machine over decision points (rule, shadow, trial, adopted with its Watch). Events in (proposal bytes, decision with outcome, tick), effects out (admitted, reject with reason, start shadow, start trial with commitment, trial ended with feedback and reveal, adopt, remove with both cooling blocks, picked). Admission is the only way in; every policy pick goes through `band_guard::decide`; `start_trial` starts every trial and `end_trial` ends it. `EventLog` and `replay` rebuild the same effects and state. |

## Trial lifecycle notes (part 2)

- **Orientation.** Outcomes are "larger is better"; the z tests take costs, as the study's simulation does, so `outcome::costs` flips them. A z test is unchanged by a constant shift and flips sign with a negation, so nothing else changes.
- **Exact tests.** The integer forms need no square roots and no zero-variance special case: with zero variance the left side is 0, so the test fires on the sign of the mean, as the simulation's 1e-12 clamp does. The test that compares them with the float z counts mismatches in two classes, exact threshold ties and all others, and asserts 0 for the others. In its runs, both classes were 0 (800,000 paired and 800,000 split decisions).
- **Arm caps.** In a live trial the rule arm gets about nine samples per candidate sample (V5 §8 risk 5), and in the Watch the policy arm does. Those arms stop taking samples at 32,768 within a trial or period. With costs at most 2¹⁶ and the counted arm at most 4,096, every term of the split test stays below 2^126.3, inside `i128` (tested at the caps). An arithmetic error is still handled: it counts as "worse" (stop, remove) and never as "better".
- **Readiness.** A split look needs at least 8 samples on the other arm (the simulation's rule, V5 Q6). Paired looks are always ready.
- **Successor rule.** At an adopted point the candidate must still beat the fixed rule, and at the adopting look it must not be clearly worse than the incumbent (z > −2.33 on both measures, split test on the decisions where the two differ). Read literally, no evidence is "not clearly worse". It only blocks adoption; it does not stop the trial.
- **Node choices.** The node runs live trials only, so re-entry after a removal is always live. A queued policy starts its shadow only while the node lock is free, and before it starts the node checks budget, point cooling and the table block read-only (the gate's order and reason codes) so no shadow window is wasted. If another point took the lock first (`node_busy`), the policy waits and shadows again from scratch. A trial starts at the decision after its shadow window (the gate's `now`).
- **Point-wide cooling.** A Watch removal cools the whole point for its point block (7 ticks; longer if an evicted table block extended it): no shadow and no trial of any policy, however far from the removed one, starts there until it ends, and a policy proposed meanwhile is rejected with `point_cooling` (not kept). The removed table and its L1 neighbours stay blocked for the table block (7, 14, 28 … ticks), which outlasts the point block from the second removal on. `Effect::Remove` carries both blocks. So after a removal the point decides as the fixed rule until a new adoption, apart from the samples of a new live trial, and such a trial cannot start before the point block ends (tested over random sequences). A trial sample takes precedence over a Watch control sample on the same decision. Removal ends a running successor trial "not adopted". After a successor replaced a policy, removal goes back to the fixed rule, not to the older policy.
- **Flags computed, not trusted.** The decision event carries the candidates, margin and outcome; the node computes the picks, the contested flag and the sampled flag itself (reported in `Effect::Picked`). The task brief had the caller supply the flags; computing them means a caller cannot forge a sample. `Node::preview` gives the pick the next decision will make, so a caller can act before reporting the outcome.
- **No z for proposers.** `Feedback` holds a three-way verdict and n. Running sums are private, `Trial`'s and `Watch`'s `Debug` print no sums, and the node's state encoding used by the replay test is compiled in test builds only.
- **Constants that need simulation.** `OUTCOME_MIN` (1), `OUTCOME_MAX` (65,536), `LOG_FRAC_BITS` (8), `OTHER_ARM_CAP` (32,768). The module docs give the reasoning; nothing here shows they are right.
- **Not built.** Trials on copies at node level (the `trial` module has them), the Watch's live share for copies-adopted policies (V5 Q3), margin narrowing on removal (V5 Q9), the coverage clamp, earn-back, anytime-valid tests (Q3 keeps the study's z rules for now), persistence of node state (see "State is in memory" below).

## Trial lifecycle notes (part 1)

- **What is here.** The gates before and around a Trial (spec §5 and §8): budgets and the threshold ladder, cooling, keyed sampling, the shadow gate, the deadline, and the start seam. The Trial, the Watch and the node are in part 2 above.
- **No clock.** Every time is an input: `epoch` for budgets, `tick` for cooling, decision indices for shadow, deadline and sampling.
- **Order of a start.** All checks are read-only and run cheapest first; the bounded L1 cooling scan runs last. Only after all pass does the gate take the node lock, then the budget slot, then spend the shadow gate and record the tick. A refusal changes none of them.
- **Sampling key.** The revealed key is a per-trial key derived from the node key, so revealing it after one trial does not expose later trials. The commitment also binds the rate. Both are deviations from spec §5, which says the node "reveals the key". The in-crate SHA-256 is not claimed constant-time; the timing exposure of the node key this build accepts is stated in the `sampler` docs and D5. Nothing relies on peers being unable to tell samples apart; the keyed PRF only stops them predicting future samples.
- **State is in memory.** A restart that loses budget, cooling and lock state could re-derive an already revealed trial key; the trial state machine must persist that state.
- **Constants that need simulation.** `COOLING_L1_RADIUS` (400), `COOLING_POINT_TICKS` (7), `TRIAL_DEADLINE_DECISIONS` (65,536), `SHADOW_MAX_AGE_DECISIONS` (65,536). Each module's docs give the reasoning. Nothing here shows they are right.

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
