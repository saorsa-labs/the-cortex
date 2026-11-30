I read the checkout of 3d763cc directly (no cargo, Verus or Lean commands were run), so the points below are from source reading plus cargo's documented behaviour, not from executing anything.

## A. Blockers 1–5

1. **FIXED as stated, but the hermetic claim built on it is wrong.**
   - Root `Cargo.toml`, `.cargo` and `rust-toolchain*` are now rejected repo-wide (`scripts/check_verified_layout.py:34-41`, run at `lean.yml:80`).
   - The toolchain is forced by `scripts/verus_hermetic.sh:36`, and the copy at `:25` stops a root workspace or `[patch]` manifest from owning the lockfile.
   - The copy does not take root `.cargo/config.toml` off the search path; see D. Only the allowlist stops it.
2. **FIXED by removal.** The expanded-code scan is gone (`docs/proofs/V1-verus.md:47`: "There is no expanded-source scan"). Whether `--no-cheating` is an adequate replacement is blocker 3.
3. **NOT FIXED.** The fixtures show only a non-zero exit (see B), and the scanner is again an exact-form denylist with concrete bypasses (see C).
4. **FIXED, with limits.**
   - `verified` must equal the pin (`scripts/check_verus_json.py:47-49`), and `success`, `errors`, the error flags and whole-crate are checked (`:43-53`).
   - Unexpected names fail (`:64-66`), and four committed fixtures run in CI (`lean.yml:99`, `scripts/test_verus_json.py:20-26`).
   - Each negative fixture differs from `good.json` in exactly one field, so each fails for the intended reason.
   - Names are still presence-only in substance (see E).
5. **FIXED.** `README.md:52-65` matches the CI commands. Nit: `export RUSTUP_TOOLCHAIN=1.99.1` at `README.md:57` comes after the two `tools/verus_scan` commands at `:55-56`, which CI runs under 1.99.1.

## B. Negative fixtures

**Same path: yes.** `scripts/run_verus_fixtures.sh:23` calls `scripts/verus_hermetic.sh`, so the binary, `--no-cheating`, flags and wrapper are the same. The differences are a separate unpinned `tools/verus_fixtures/Cargo.lock` and a `CARGO_HOME` and target dir shared with the real run (`lean.yml:113-114`).

**Right reason: no.**
- `run_verus_fixtures.sh:37-42` accepts any non-zero exit as "REJECTED".
- Stderr goes to a temp file (`:23`) that is never read or printed, so the CI log cannot show why a fixture failed.
- The only controls are the two must-pass fixtures and the trivial crate in the wrapper test. They rule out a globally broken build, not a per-fixture wrong reason.
- There is no check that the expected nine fixture files exist; deleting one silently reduces coverage.

Per fixture:
- **`tracked_assume_new.rs:5`**: `let _t = Tracked::assume_new();` leaves the type parameter unconstrained. That is very likely an ordinary rustc "type annotations needed" error before any `--no-cheating` check runs. I could not confirm this without the log.
- **`assume_renamed.rs:2`, `admit_renamed.rs:2`**: if either `use … as` path does not resolve in this vstd, the failure is an unresolved import. Not checkable from the material.
- **`assume_false.rs`, `admit.rs`**: have no failing obligation, so they at least fail only if something rejects them. What rejects them is unobserved.
- **`external_body.rs`, `trigger_external.rs`, `extern_crate_verus.rs`, `bodiless_ensures_false.rs`**: use `ensures false`, so a non-zero exit shows the escape did not make the function pass. That is a valid outcome test, but it does not show the diagnostic the PR body and `V1-verus.md:47` assert ("Verus rejects …").

## C. Trust escapes in `verified/`

**At this head the crate is clean by text read** (not a checker result). `verified/src/lib.rs` has one `use` (`:9`) and one `verus!` block. Its only attributes are `#[trigger]` and `#[allow(unused_variables)]` (`:461`, `:507`). A grep for `unsafe`, `external`, `verifier`, `assume`, `admit`, `axiom`, `cfg`, `mod` and `macro` finds nothing.

**The scanner runs in CI** on `verified/src` (`lean.yml:85-88`) and in `tools/verus_scan/tests/escapes.rs:13`.

**Forms it still allows:**
- `#[cfg_attr(all(), verifier::external)]`: the key is `cfg_attr`, not `verifier::external` (`tools/verus_scan/src/lib.rs:52`, `:102`). Rustc expands it before Verus sees it.
- `#[verifier(external)]` and `#[verus_verify(external)]`: different keys. Whether the pinned Verus honours them is unknown; there is no fixture.
- `vstd::prelude::verus! { … }`, or a renamed import of the macro: `lib.rs:72` matches only the bare path `verus`, so the token walk never runs.
- `unsafe fn`, `unsafe impl`, `unsafe extern` outside `verus!`: `lib.rs:62` matches only `Expr::Unsafe`.
- Anything inside `macro_rules!` or another macro's tokens, and `include!` of a non-`.rs` file (`lib.rs:137` collects only `.rs`).
- Every other `verifier::` attribute, such as `external_fn_specification`, `external_type_specification`, `exec_allows_no_decreases_clause` and `loop_isolation`.

**The untested escape that matters most:** `assume_specification` (or `axiom fn`, if this release has it) over a std function with `ensures false`. `#[verifier::external]` alone only hides a function. A specification asserted for external code is what makes a false fact callable. Round 3's doc said `--no-cheating` rejects it; that sentence was removed (`V1-verus.md:51`), and there is neither a fixture nor a scanner rule.

## D. Hermetic isolation

- **Cargo config: not isolated.** Cargo discovers `.cargo/config.toml` from the current directory and its ancestors, not from `--manifest-path`. `verus_hermetic.sh:41` never changes directory, and CI calls it from the repo root (`lean.yml:108`). So `<repo>/.cargo/config.toml` is still read, and `V1-verus.md:3` ("not on that command's search path") is false for `.cargo`.
- **The wrapper test is vacuous.** `scripts/test_hermetic_wrapper.sh:11,23` plants the config in a temp tree that is an ancestor of neither the working directory nor the copy. It would pass with line 25 of the wrapper deleted.
- **Env: only `RUSTC_WRAPPER` is unset** (`verus_hermetic.sh:38`). `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `RUSTC`, `RUSTC_WORKSPACE_WRAPPER`, `CARGO_BUILD_*`, `CARGO_TARGET_*`, `CARGO_REGISTRIES_*` and any `VERUS_*` pass through. In CI these can only come from the workflow or `$GITHUB_ENV`, so this is hardening.
- **Verus binary path: inside the checkout.** `lean.yml:96-97` unzips into `$PWD` and prepends `$PWD/verus-x86-linux` to `PATH`. A committed `verus-x86-linux/cargo` (or `python3`, `bash`) would shadow the real tool in every later step, and no check looks for it. This is the same class as old blocker 1. The zip hash at `lean.yml:95` does not cover the directory.
- **Toolchain: fine.** `RUSTUP_TOOLCHAIN` overrides any toolchain file.
- **`CARGO_HOME`:** a job-fresh path in CI, shared across three steps.
- **Symlinks:** `tar` at `verus_hermetic.sh:25` keeps them as links, so an absolute link would reach back into the checkout. Nothing rejects symlinks under `verified/`.
- **Copied:** everything in the crate dir except `target` and `.cargo`.

## E. Count and function set

- **Set:** 29 proof names plus 16 nonproof names equals the 45 `func-details` entries in `good.json`, with none missing or extra (I checked this with a script).
- **Count:** 51 cannot be derived from anything in the repo; it is what Verus printed. CI recomputes it live, so it is an honest regression pin, not independent evidence.
- **Tuning:** both pins can be matched by a weaker proof. They bind names and a count, not statements. The contract at `verified/src/lib.rs:579-612` is not pinned under `trusted/`, unlike the Lean statements. Deleting an `ensures` clause likely leaves both pins unchanged.
- **No per-function evidence:** every entry, spec functions and `QUANT` included, has empty `obligation_proof_notes`. Presence means "Verus listed it".
- **Kind is not checked:** the README says "exec and proof functions with bodies equal to" the list. The check is `proof ⊆ found ⊆ proof ∪ nonproof` (`check_verus_json.py:62-66`), and the JSON carries no kind or body information.
- **External functions:** whether an external function still appears in `func-details` cannot be judged from the material.
- **Forged stdout:** needs a proc-macro dependency, and `verified/Cargo.toml` and `Cargo.lock` are hash-pinned. `load` fails closed on trailing data (`:36`).

## F. Lean gate

Unchanged apart from disclosed edits.
- `trusted/ReplayCheck.lean`, `check_artifact.py`, `check_axioms.py`, `check_lean_sources.py`, `check_lakefile.py` and the syntax-kind list have no diff against main.
- `trusted/ParseCheck.lean:29` gains one import, `Band.Compare`.
- The workflow diff is two hunks, both in the build job. The `kernel-replay` job (`lean.yml:132` onward), including the leanchecker step, is untouched.
- `trusted/Spec.lean`, `Statements.lean` and `required.txt` changed as the PR body lists; round 3 accepted them.

## G. Caveats and wording

The "Still not a proof" section is honest: `ScoreAdapter` (`reference/src/band.rs:15-18`) and `FnScorer` are stated as tested, not proved, and both differential comparisons are called tests. "Proved" for `band_core` matches the project definition, since Verus accepted it in CI.

Overstatements:
- PR body item 2 and `V1-verus.md:47`: "Verus rejects … `Tracked::assume_new`" and the rest. Only an exit code was observed.
- `V1-verus.md:3`: the `.cargo` search-path sentence, and "The checks below are exactly what CI enforces".
- PR body item 1: the wrapper test "checks the wrapper does not run". True, but it shows nothing about the copy.
- README: "functions with bodies equal to" (see E).
- PR heading "Shipped code is the proved code": the shipped `reference::band_pick` includes the unproved adapter. The body says so two sections later; the heading should not outrun it.

## Blocking issues

- `scripts/run_verus_fixtures.sh:23,37-42`: any non-zero exit counts as a rejection and stderr is discarded; require a specific diagnostic per fixture and print the log.
- `tools/verus_fixtures/cases/tracked_assume_new.rs:5`: very likely fails on type inference, not `--no-cheating`; `assume_renamed.rs:2` and `admit_renamed.rs:2` are unconfirmed for the same reason.
- `scripts/verus_hermetic.sh:41`: cargo runs from the caller's working directory, so repo-root `.cargo/config.toml` is still on the search path; `cd` into the temp dir and scrub the environment.
- `scripts/test_hermetic_wrapper.sh:11,32`: the planted config is on no search path with or without the copy; plant it in an ancestor of the working directory.
- `docs/proofs/V1-verus.md:3` and `:47`, PR body items 1–2: claims about the search path and about what Verus rejects exceed what CI demonstrates.
- `tools/verus_scan/src/lib.rs:52,62,72,102`: `cfg_attr(…, verifier::external)`, `verifier(external)`, a path-qualified or renamed `verus!`, `unsafe fn`/`unsafe impl`, and macro bodies all pass.
- `tools/verus_fixtures/cases/`: no fixture and no scanner rule for `assume_specification` or the external-specification attributes; the earlier doc claim was dropped, not demonstrated.
- `.github/workflows/lean.yml:96-97`: Verus is unpacked inside the checkout and that directory is prepended to `PATH`; unpack under `runner.temp` or reject a committed `verus-x86-linux/`.

MERGE: NO
