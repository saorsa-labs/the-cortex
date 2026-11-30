## Fix status

- **(a) Expanded-code allowlist: NOT DONE (partial).** The allowlists exist (`tools/verus_scan/src/lib.rs:15-17`, `check_expanded` at `:48`, `expand_crate` at `:211-215`) and the round-2 fixtures pass in CI. But the expansion is plain `cargo rustc` (`lib.rs:213`), so it is the ghost-erased crate, not what Verus sees. I infer that from `EXPANDED_ATTRS` containing no Verus attribute while `real_expansion_is_on_the_allowlist` passes. `use … as` is only rejected at crate top level (`lib.rs:30-34`); inside `verus!` it is accepted (blocking issue 2).
- **(b) Manifest hashes: DONE as written, but it does not hold.** `scripts/check_verified_layout.py:21-32` checks `trusted/verified-cargo.sha256`. The check only looks under `verified/`, and files at the repo root redirect cargo without touching those hashes (blocking issue 1).
- **(c) Verus JSON with pinned names: DONE.** `.github/workflows/lean.yml:92-93`, `scripts/check_verus_json.py:36-58`, `trusted/verus-functions.txt`; `check_verus_count.py` and `verus-verified.txt` are deleted. Caveats under question 2.
- **(d) Single `bestIndexCost` lemma: DONE.** `trusted/Spec.lean:202-222`; `bestIndexCost_fst_eq` at `proofs/Band/Compare.lean:191`, pinned at `trusted/Statements.lean:173` and `trusted/required.txt:22`. `bandPickCost` (`Spec.lean:238-260`) takes both index and counters from that one call.
- **(e) Policy-zero mutation: DONE.** `scripts/test_cost_mutation.sh:39-42,52`, run at `lean.yml:54`. The CI log shows the mutated spec compiling and `decide` reporting `… = (10, 0)` false.
- **(f) "Do not merge" line: DONE.** It is not in the PR body, README or docs.

## 1. New scanner bypasses

I ran the scanner and layout check locally on scratch copies. Verus and Lean are not installed here, so nothing below was run through Verus.

- **Repo root is unchecked.** I added a root `Cargo.toml` (`[workspace] members = ["verified"]`, with `[patch.crates-io] vstd = { path = … }` and a `[profile.dev]`), a root `.cargo/config.toml` and a root `rust-toolchain.toml`. `check_verified_layout.py` still printed "layout and manifest hashes match" and exited 0.
  - `cargo locate-project --workspace --manifest-path verified/Cargo.toml` then returned the root manifest, so the pinned `verified/Cargo.lock` is no longer the lock cargo uses.
  - `cargo metadata` took `target-dir` from the root config, and rustup took the toolchain from the root file.
  - CI runs `cargo verus verify` from the repo root (`lean.yml:92`), so root config and toolchain apply there; `verified/rust-toolchain.toml` does not govern that step.
  - A replaced `vstd` would be invisible to every gate: `--no-cheating` is not applied to it and the JSON check filters on `band_core::` (`check_verus_json.py:46`). I did not run that substitution end to end.
- **Inside `verus!` the scan is an exact-ident denylist.** `check_source` accepted all of these in my probe:
  - `use vstd::pervasive::unreached as ok;`
  - `assume_(false)` and `::verus_builtin::assume_(false)`
  - `vstd::pervasive::admit_()`
  - `Tracked::<int>::assume_new()`
  - `proof fn f() ensures false;` (no body)
  - `extern crate std as verus;`
  - an `unsafe` block
- **The expanded scan cannot see any of them.** Ghost code is erased before that scan runs, so `--no-cheating` is the only layer for these forms. No CI fixture runs the pinned Verus on a hostile input to show it rejects them, so I cannot say whether they are exploitable.
- **Top-level `use` paths are unrestricted** (`lib.rs:140`), so any `vstd` or `verus_builtin` item is nameable.
- **Closed:** `cfg`/`cfg_attr`, `path`, `include!`, `macro_rules!`, `build.rs`, `verified/.cargo`, proc macros and features (manifest pinned), `#[verifier::…]`, `#[verus::internal]`, `#[verus_verify]`, and `vstd::prelude::verus!` as a path macro.
- **False positive:** `a != b` inside `verus!` is rejected as "macro a" (`lib.rs:171`). It fails closed, but it will bite later.

## 2. Can the Verus JSON check be fooled?

- **Zero obligations pass.** I fed it `success: true, errors: 0, verified: 0`, the 45 names each mapped to `{}`, and a junk line before the `{`. It printed "verus json matched 45 band_core functions" and exited 0. The `verified` field is never read.
- **Names are presence only.** The pin includes the bodiless trait declarations `Scorer::score` and `Scorer::spec_score` (`trusted/verus-functions.txt:2-3`) and spec functions, so a listed name does not mean a body was checked. An `external_body` function would very likely still be listed; I could not confirm that without Verus.
- **`failed_proof_notes` may be dead code.** `check_verus_json.py:48` uses `.get(...) or []`, so a wrong field name silently passes. No sample JSON is committed and there is no `test_check_verus_json.py` or layout test.
- **`is-verifying-entire-crate`** only tells you no module or function filter was used.
- **Stdout forgery** from inside `band_core` is not possible as the crate stands (no `build.rs`, no proc macros, trailing data rejected at `:32`). It becomes possible if issue 1 is used to swap a dependency.
- **`vstd`** is not under `--no-cheating`. That is disclosed and acceptable only if its identity is pinned, which issue 1 breaks.

## 3. Lean cost model

- **Index and counters are now tied.** `bestIndexCost` takes `idx`, `mopt` and `tied` from `filterCount`/`maxCount`/`argminCount`, and the three `*_spec` lemmas pin each piece exactly. `bandPickCost_fst_eq` (`Compare.lean:248`) goes through `bestIndexCost_fst_eq`. The round-1 "true by construction" defect is gone.
- **How the pieces are summed is pinned only by upper bounds and three `decide` points.** All three points have key count 0: `(5, 0)`, `6 = 1+5+0`, `(10, 0)`. The policy point has `taken = true`.
- **So a wrong key counter still passes everything.** Zeroing `counted.2` (`Spec.lean:215,221`) or `rulePick.2.2 + policyCounter.2` (`:260`) would satisfy every pinned statement. That is by reading; Lean is not installed here.
- **The not-taken prefer branch and any tie with more than one index are not exercised.**
- **The mutation fixture does exercise the policy score counter** (10 becomes 5). It checks a text copy of the statement in the script, not the pinned one, and only tests for a non-zero exit.
- **The docs describe this accurately**: bounds are "arithmetic over list lengths" and the `fst_eq` lemmas "do not mention the counters".

## 4. `trusted/` edits and gates

- **No gate is weakened relative to main.** `ReplayCheck.lean`, `check_lean_sources.py`, `check_artifact.py`, `check_axioms.py`, `check_lakefile.py`, `syntax-kinds.txt`, `env_add.c` and `test_replay_fixtures.sh` are byte-identical to `e2e4067`. The kernel-replay job has zero changed lines.
- **`ParseCheck.lean:29`** adds only `Band.Compare`.
- **`Statements.lean`**: existing entries are unchanged, with blank lines and new entries added. Three new strings use `↦` where old ones use `=>`. That is harmless: `ReplayCheck.lean:119-139` parses and elaborates the string and compares the resulting term.
- **`Spec.lean:22-32`** hoists `argminStep` out of `proofs/Band/Sound.lean`, and `argminIdThenIndex` now folds the named function. This changes a trusted definition but is meaning-preserving, and every prior theorem still replays against it in CI.
- **`required.txt`** only adds names.

## 5. Wording

- I found nothing tested that is called proved. The differential tests, `ScoreAdapter`, `FnScorer` closures and `from_scorer_exact` are all labelled as tests or not proved (README table, `docs/proofs/V1-verus.md:55-65`, `reference/src/table.rs:172`).
- The PR heading "Shipped code is the proved code" is slightly stronger than its own body, since the adapter is ordinary Rust. The body and the "Still not a proof" section say so.
- `README.md:52-54` is stale. It omits `check_verified_layout.py`, runs Verus without `--output-json`, and never calls `check_verus_json.py`, so the local recipe is not the CI gate. `V1-verus.md:3` quotes the same old command.
- `V1-verus.md` says `--no-cheating` rejects `assume`, `admit`, `external_body` and `assume_specification`. No CI fixture exercises that.
- `verified/Cargo.toml:16-19` documents a `verus_only` cfg the scanner forbids the source from using.

## Housekeeping

One of my probe commands made rustup start auto-installing 1.99.1 on your machine. I stopped it and removed the partial toolchain and the two partial downloads. Probe files are in `review-workspace/scratch-r3c`; the worktree is untouched.

## Blocking issues

- `scripts/check_verified_layout.py:33-51` — only inspects `verified/`; a repo-root `Cargo.toml` workspace, `.cargo/config.toml` or `rust-toolchain.toml` redirects lockfile, patches, config and toolchain while the check passes (reproduced locally).
- `tools/verus_scan/src/lib.rs:17,164-173` — inside `verus!`, `use … as`, `assume_`, `admit_`, `Tracked::assume_new` and a bodiless `proof fn … ensures false;` are accepted; the expanded scan (`:213`) runs on erased code and cannot see them; no CI fixture shows the pinned Verus rejecting them.
- `scripts/check_verus_json.py:36-58` — passes with `verified: 0` and empty per-function entries (reproduced); it should require a non-zero `verified` and have negative fixtures plus a committed sample of the real JSON.

MERGE: NO
