### A. Round 3 Blockers (1–5)

1. **NOT FIXED** (layout allowlist added, but hermetic isolation and its test are broken, and the layout check regressed).
   - **Fixed part:** `scripts/check_verified_layout.py:27-42` with `trusted/layout-allow.txt:1-10` now walks the whole repository and rejects any non-allowlisted `Cargo.toml`, `Cargo.lock`, `.cargo/` directory/files, `rust-toolchain`, or `rust-toolchain.toml` (tested for root `.cargo/config.toml` by `scripts/test_layout_allow.py:15-26`). `scripts/verus_hermetic.sh:25,36` copies the crate to `$work/crate` outside the repo and sets `RUSTUP_TOOLCHAIN=1.99.1`.
   - **Unfixed parts:**
     - `scripts/verus_hermetic.sh:41` invokes `cargo verus verify --manifest-path "$work/crate/Cargo.toml"` **without `cd`ing into `$work/crate`**. Cargo searches for `.cargo/config.toml` upward from **CWD**, not `--manifest-path`, so when CI calls `bash scripts/verus_hermetic.sh verified "$json"` from the repo root (`.github/workflows/lean.yml:108`), a repo-root `.cargo/config.toml` is still on Cargo's search path.
     - `scripts/test_hermetic_wrapper.sh:32` never `cd`s into `$work/repo` (and has no positive control showing `$work/wrapper.sh` runs without the wrapper), so it does not actually test isolation from a CWD/repo-root `.cargo/config.toml`.
     - `scripts/verus_hermetic.sh:31-38` only unsets `RUSTC_WRAPPER`, leaving `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `RUSTC`, `RUSTC_WORKSPACE_WRAPPER`, `CARGO_*`, and `VERUS_*` inherited; `verus_hermetic.sh:25` preserves symlinks.
     - **Regression:** `scripts/check_verified_layout.py` dropped Round 3's rejection of `.rs` files in `verified/` outside `verified/src/` (only `verified/build.rs` is checked at `scripts/check_verified_layout.py:72`; compare the removed sentence in `docs/proofs/V1-verus.md:49` diff).

2. **NOT FIXED.**
   - Removing the expanded-code scan altogether (`docs/proofs/V1-verus.md:47`) only resolves Blocker 2 if `--no-cheating` plus the unexpanded `tools/verus_scan` catch all escapes after macro/`cfg` expansion. They do not: `--no-cheating` accepts `#[verifier::external]` and outside-`verus!` items (including `unsafe`), while `tools/verus_scan/src/lib.rs:51-76,92-108` inspects unexpanded syntax and is bypassed by `#[cfg_attr(all(), verifier::external)]`, `#[cfg(verus_only)]`/`#[cfg(not(verus_only))]`, `macro_rules!`, `include!`, `#[path = "../..."]`, `vstd::prelude::verus!`, `verus_!`, and `unsafe fn`/`unsafe impl`/`extern "C"` (details in C).

3. **NOT FIXED.**
   - `scripts/run_verus_fixtures.sh:36-43` accepts *any* non-zero exit code without inspecting stderr or JSON, so it does not show that pinned Verus rejected the fixtures for `--no-cheating` rather than compile/type/syntax errors or unprovable `ensures false` (e.g., `tools/verus_fixtures/cases/tracked_assume_new.rs:5` has an unconstrained generic type parameter and fails Rust type inference; `extern_crate_verus.rs:1-11` simply has an unprovable `ensures false` inside normal `verus!`; details in B).
   - For the escapes `--no-cheating` accepts (`#[verifier::external]` and `unsafe`), `tools/verus_scan/src/lib.rs:51-108` remains an exact-name syntactic denylist with trivial bypasses (details in C). `tools/verus_scan/tests/escapes.rs` is not pasted, so its coverage cannot be judged directly.

4. **FIXED** (for the specific Round 3 items, with a bug in `load()` and remaining gaps noted in E).
   - `scripts/check_verus_json.py:43-53` now requires `success is True`, `errors == 0`, `verified == 51` (`trusted/verus-verified-count.txt:1`), no `encountered-error`/`encountered-vir-error`, and `is-verifying-entire-crate is True`.
   - `scripts/check_verus_json.py:55-68` checks `failed_proof_notes` is empty, all 29 names in `trusted/verus-functions.txt` are present, and no unexpected `band_core::` names exist outside `verus-functions.txt ∪ verus-nonproof.txt`.
   - Committed `good.json` and 3 negative fixtures exist under `scripts/fixtures/verus_json/` and are run by `scripts/test_verus_json.py` (`.github/workflows/lean.yml:98-99`).
   - Remaining bug: `scripts/check_verus_json.py:33` (`"0 errors" not in line`) misses `"10 errors"`, `"20 errors"`, etc., and `"1 error"` (singular); see E.

5. **FIXED** (with a minor toolchain-order issue).
   - `README.md:52-65` replaces the stale Round 3 commands with the current layout, JSON fixture, `verus_scan`, hermetic Verus, negative fixture, wrapper, and cost-mutation commands.
   - Minor issue: `README.md:55-56` runs `cargo test`/`cargo run` on `tools/verus_scan/Cargo.toml` *before* `export RUSTUP_TOOLCHAIN=1.99.1` on `README.md:57`, unlike `.github/workflows/lean.yml:87-88` (and `tools/verus_scan/` has no `rust-toolchain.toml` in `trusted/layout-allow.txt:6-7`; `tools/verus_scan/Cargo.toml` and `README.md:28-51` are not pasted, so I cannot tell whether 1.83 builds `verus_scan` or whether earlier README commands match CI).

---

### B. Negative Fixtures: Execution Path & Failure Reasons

- **Same command and flags?** Mostly **yes**: `.github/workflows/lean.yml:111-116` runs `scripts/run_verus_fixtures.sh` with the same `VERUS_CARGO_HOME`, `VERUS_TARGET_DIR`, and `$PATH` (same pinned Verus `0.2026.11.02.8bf68ee`), and `scripts/run_verus_fixtures.sh:23` invokes `scripts/verus_hermetic.sh` (which runs `RUSTUP_TOOLCHAIN=1.99.1` and `cargo verus verify --locked --fwd-verus-args-to roots -- --no-cheating --triggers-mode silent --output-json`).
  - Minor differences: fixtures stage `tools/verus_fixtures/Cargo.toml` (same `vstd = "=0.0.0-2026-11-01-0251"` and `verify = true`, though not hash-pinned in `trusted/verified-cargo.sha256`) and `tools/verus_fixtures/Cargo.lock` (not pasted, so I cannot confirm it matches `verified/Cargo.lock`). For `external` and `unsafe_block` (`scripts/run_verus_fixtures.sh:28-35`), the runner only checks `$code -eq 0` and never inspects `$json`.
- **Does each fixture fail for the RIGHT reason?** **No.**
  - `scripts/run_verus_fixtures.sh:23` saves stderr into `$log/$name.err` and JSON into `$log/$name.json`, then lines `36-43` **never read either file** and accept *any* non-zero exit code (`$code -ne 0`) as `REJECTED`. A syntax error, unresolved import, type error, wrong path, or ordinary `ensures false` proof failure all count as a pass.
  - Concrete fixtures that are broken or ambiguous because diagnostics are ignored:
    1. `tools/verus_fixtures/cases/tracked_assume_new.rs:5`: `let _t = Tracked::assume_new();` leaves the generic type parameter `A` of `Tracked<A>` completely unconstrained, so rustc fails type inference (`E0282`) before Verus `--no-cheating` even checks the body.
    2. `tools/verus_fixtures/cases/extern_crate_verus.rs:1-11`: still imports `use vstd::prelude::*;` (`:3`) and puts `proof fn f() ensures false, {}` inside normal `verus!` (`:5-10`), which fails simply because `false` is unprovable (or from a name conflict) — it does not test aliasing `verus!` or prove `--no-cheating` rejects `extern crate ... as verus`.
    3. `tools/verus_fixtures/cases/trigger_external.rs:1-11`: puts `#[trigger(external)]` *inside* `verus!` on a `proof fn` with `ensures false`. Without checking stderr, there is no way to tell whether this failed from an unresolved import (`vstd::prelude::verus_verify`), invalid `#[trigger(...)]` syntax inside `verus!`, unprovable `ensures false`, or `--no-cheating`; and it never tests `#[verus_verify(external)]` *outside* `verus!`.
    4. `tools/verus_fixtures/cases/bodiless_ensures_false.rs:4-7`: without checking stderr, a parser/syntax error for a bodiless `proof fn` is indistinguishable from a `--no-cheating` rejection; Verus's `axiom fn` form is not tested at all.
    5. `tools/verus_fixtures/cases/admit_renamed.rs:2` and `assume_renamed.rs:2`: if the import path ever broke, a compile error would still report `REJECTED`.
    6. No fixture checks `assume_specification`, `external_fn_specification`, `external_type_specification`, `external_trait_specification`, `axiom fn`, or `#[verifier::external_body]` on an `exec fn`. Nor is there a positive control confirming the rejected fixtures compile/pass without `--no-cheating`.

---

### C. Trust Escapes in `verified/` & `tools/verus_scan` Coverage

- **Is the scanner run on `verified/` in CI?** Only on **`verified/src`**, not all of `verified/`: `.github/workflows/lean.yml:88` runs `tools/verus_scan` with argument `verified/src` (as does `scripts/check_verus_sources.py:22`).
- **Escapes that slip past BOTH `--no-cheating` and `tools/verus_scan`:**
  1. **Files outside `verified/src/` pulled in via `#[path]` or `include!`:** `scripts/check_verified_layout.py` no longer rejects `.rs` files in `verified/` outside `verified/src/` (only `verified/build.rs` at `:72`), `scripts/verus_hermetic.sh:25` copies all of `verified/`, and `tools/verus_scan` only scans `verified/src/`. So `#[path = "../evil.rs"] mod evil;` or `include!("../evil.rs");` in `verified/src/lib.rs` can place arbitrary `#[verifier::external]` and `unsafe` code in `verified/evil.rs` completely unseen by the scanner.
  2. **Proof-vs-runtime split via `#[cfg(verus_only)]` / `#[cfg(not(verus_only))]` (or `verus_keep_ghost`):** `tools/verus_scan/src/lib.rs` allows all `#[cfg(...)]` attributes, and `verified/Cargo.toml:16-19` explicitly defines `cfg(verus_only)`. A crate can present a proved `band_pick` under `#[cfg(verus_only)]` (passing Verus `--no-cheating` and `check_verus_json.py` with `verified: 51`) while compiling an unproved `#[cfg(not(verus_only))]` implementation for `reference/`.
  3. **`#[verifier::external]` via `#[cfg_attr(...)]` or macro indirection:**
     - `tools/verus_scan/src/lib.rs:52` and `:102` (via `attribute_key` at `:115-118`) only match the literal path `"verifier::external"`. `#[cfg_attr(all(), verifier::external)]` or `#[cfg_attr(verus_only, verifier::external)]` has path `"cfg_attr"` and passes both `visit_attribute` and `walk_tokens`, yet expands to `#[verifier::external]` (which `--no-cheating` accepts per `tools/verus_fixtures/cases/external.rs:4`).
     - `#[verus_verify(external)]` has path `"verus_verify"`, not `"verifier::external"`.
  4. **Alternative `verus!` macro spellings and `macro_rules!`:** `Walker::visit_macro` (`tools/verus_scan/src/lib.rs:71-76`) only calls `walk_tokens` when `path_key(&mac.path) == "verus"`. `vstd::prelude::verus! { ... }`, `verus_! { ... }`, `use vstd::prelude::verus as v; v! { ... }`, and `macro_rules!` expanding to `#[verifier::external]` or `unsafe {}` are completely unscanned.
  5. **Other `unsafe` forms and unverified items outside `verus!`:** Outside `verus!`, `Walker::visit_expr` (`tools/verus_scan/src/lib.rs:61-69`) only rejects `Expr::Unsafe(_)`. It allows:
     - `unsafe fn` (and `verified/Cargo.toml:4` is **edition 2021**, where an `unsafe fn` body allows unsafe operations without any `unsafe {}` block),
     - `unsafe trait`, `unsafe impl`, `extern "C" { ... }` FFI blocks, and unsafe linkage attributes (`#[no_mangle]`, `#[export_name]`, `#[link_section]`),
     - arbitrary plain Rust functions/items outside `verus!`, which Verus treats as external by default even without `#[verifier::external]` (as `tools/verus_fixtures/cases/unsafe_block.rs:1-3` illustrates).
  6. **Untested Verus attributes:** `tools/verus_scan` allows every Verus attribute except literal `verifier::external`; attributes like `external_fn_specification`, `assume_specification`, `external_type_specification`, `external_trait_specification`, and `exec_allows_no_decreases_clause` are neither scanned nor covered by negative fixtures (without Verus's source or fixtures, I cannot confirm which of those `--no-cheating` rejects).
- **Current `verified/src/lib.rs`:** The prompt lists all `#[` occurrences (`#[trigger]`, `#[allow(unused_variables)]`) and function signatures of `verified/src/lib.rs`, which show none of these attributes at `3d763cc`. Because the full 1062-line body of `verified/src/lib.rs` and the full directory listing of `verified/` are omitted, I cannot independently inspect `verified/` for non-attribute constructs (e.g., items outside `verus!`, `macro_rules!`, `include!`, or extra `verified/*.rs` files).

---

### D. Hermeticity of `scripts/verus_hermetic.sh`

The hermetic copy is **not truly isolated**:

1. **CWD and parent-directory `.cargo/config.toml`:** `scripts/verus_hermetic.sh:14,16` only `cd` inside `$(...)` subshells and **never `cd`s into `$work/crate`** before line 41 (`cargo verus verify --manifest-path "$work/crate/Cargo.toml" ...`). Cargo resolves `.cargo/config.toml` (and `.cargo/config`) by walking ancestors of **CWD** (plus `$CARGO_HOME`), not `--manifest-path`. In CI (`.github/workflows/lean.yml:108`) and `README.md:61`, CWD is the repo root, so a repo-root `.cargo/config.toml` (or any ancestor of the checkout, or ancestors of `$work` if it *did* `cd`, e.g., `/tmp/.cargo`) is still searched by Cargo.
   - `scripts/test_hermetic_wrapper.sh:32` fails to catch this because it places `.cargo/config.toml` in `$work/repo/.cargo/config.toml` while invoking `verus_hermetic.sh` from the caller's CWD (the real repo root), not `$work/repo`, and has no positive control showing the wrapper triggers without `verus_hermetic.sh`. (Additionally, we do not have `cargo-verus` source to know whether `cargo-verus` overrides `[build] rustc-wrapper` via env `RUSTC_WRAPPER`, which would also mask a wrapper-only test compared to `[build] rustflags` or `rustc-workspace-wrapper`.)
2. **Environment variables:** `scripts/verus_hermetic.sh:31-38` only sets `CARGO_HOME`, `RUSTUP_TOOLCHAIN=1.99.1`, `CARGO_TARGET_DIR`, and unsets `RUSTC_WRAPPER`. It leaves inherited:
   - `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `RUSTC`, `RUSTC_WORKSPACE_WRAPPER`,
   - all `CARGO_*` config overrides (`CARGO_BUILD_RUSTC*`, `CARGO_BUILD_RUSTFLAGS`, `CARGO_TARGET_*`, `CARGO_REGISTRIES_*`, `CARGO_SOURCE_*`, `CARGO_PATCH_*`, `CARGO_ENV_*`),
   - all `VERUS_*` vars (e.g., `VERUS_Z3_PATH`, etc.), `RUSTUP_HOME`, and `PATH`.
   - When `VERUS_CARGO_HOME` or `VERUS_TARGET_DIR` is supplied by the caller (`verus_hermetic.sh:31-32,37`), the script trusts them without checking for `$VERUS_CARGO_HOME/config.toml` or stale target artifacts (CI reuses both across three steps at `.github/workflows/lean.yml:105-120`, though `band_core` runs first). When `VERUS_CARGO_HOME` is unset, `verus_hermetic.sh:34` leaks the `mktemp -d` directory (never cleaned up at `:46`).
3. **Toolchain and rustup resolution:** `RUSTUP_TOOLCHAIN=1.99.1` (`verus_hermetic.sh:36`) overrides `rust-toolchain.toml` and `rustup override` when `cargo` is the rustup shim and `RUSTC` is unset, but the script never unsets `RUSTC` or checks the resolved `rustc --version`.
4. **Verus binary path:** `.github/workflows/lean.yml:90-96` checks the zip sha256, but runs `unzip -q verus.zip` (without `-o`) directly into `$PWD` (inside the repo checkout, not `${{ runner.temp }}`) and appends `$PWD/verus-x86-linux` to the *end* of `$GITHUB_PATH`. `verus_hermetic.sh:41` resolves `cargo verus` via `$PATH` rather than a pinned absolute path.
5. **Symlinks and copied contents:** `scripts/verus_hermetic.sh:25` runs `tar -C "$crate" --exclude target --exclude .cargo -cf - . | tar -C "$work/crate" -xf -`, which **preserves symlinks** (an absolute symlink in `verified/` stays live outside the temp dir; `check_verified_layout.py` also does not ban symlinks and `Path.rglob` does not recurse into symlinked directories). It also copies any `verified/*.rs` files outside `verified/src/`, which `tools/verus_scan` skips. (Minor: `--exclude target` / `--exclude .cargo` excludes nested dirs of those names too, while line 26 only checks top-level `$work/crate/.cargo`.)

---

### E. Count (`51`), Function Set, and `scripts/check_verus_json.py`

- **Derivation & honesty of `51` and the function sets:**
  - The 29 entries in `trusted/verus-functions.txt` match the 29 `exec` and `proof` functions with bodies in `verified/src/lib.rs`'s signature summary; the 16 entries in `trusted/verus-nonproof.txt` match the 13 `spec fn`s, `QUANT`, and the 2 bodiless `Scorer` trait methods (45 total items, matching the 192-line length of `good.json`: 45 × 4 + 12 lines).
  - The count `51` (`trusted/verus-verified-count.txt:1`) comes from Verus's `verification-results.verified` in `good.json` (real Verus output for `band_core`, where 29 functions plus separate decreases/termination/const/loop verification units sum to 51). Because the proof bodies of `verified/src/lib.rs` and the middle of `good.json` are omitted, I cannot independently break down the exact 51 units from the source.
  - **Can they be tuned to match a weaker proof?** Yes — even **without** editing `trusted/`: unlike Lean's `trusted/Statements.lean` + `ReplayCheck`, Verus JSON pins only function *names* and an aggregate count, **not** `requires`/`ensures` contracts. Weakening or deleting `ensures` clauses on `band_pick`, `fixed_rule_score`, or `points_table_score` (or adding `requires false`) keeps all 29 function names and `verified == 51` passing `check_verus_json.py`.
- **Can `scripts/check_verus_json.py` be fooled?**
  1. **Functions with no obligations:** Every entry visible in `top of good.json` has `"obligation_proof_notes": [], "failed_proof_notes": []`. An empty or vacuous function (`ensures true`) looks identical in `func-details` and still increments `verified`.
  2. **External functions and non-`band_core::` entries:** `#[verifier::external]` functions (and plain functions outside `verus!`) are omitted from `func-details`, so extra unverified functions are invisible to `check_verus_json.py` (though removing a pinned `band_core::` function is caught at `:62-63`). Line `55` (`if name.startswith("band_core::")`) ignores all non-`band_core::` keys in `func-details`.
  3. **The `nonproof` list:** `scripts/check_verus_json.py:60-68` checks `proof ⊆ found ⊆ proof ∪ nonproof` (`nonproof` items are not required to be present), and the JSON carries no item kind (`exec`/`proof`/`spec`), so the split relies entirely on manual curation of `trusted/verus-nonproof.txt` (e.g., giving `band_core::Scorer::score` a default body wouldn't flag an unexpected name, though it would shift `verified` unless offset).
  4. **Pre-JSON stdout parsing bug & forged stdout:**
     - `scripts/check_verus_json.py:33`: `if "errors" in line and "0 errors" not in line:` is broken by substring matching: `"10 errors"`, `"20 errors"`, `"100 errors"`, etc. all contain `"0 errors"` and pass, and `"1 error"` (singular) lacks `"errors"` and passes. (In CI, `verus_hermetic.sh` exiting non-zero is the backstop, but `check_verus_json.py` itself fails open on those lines.)
     - `scripts/check_verus_json.py:45`: `results.get("errors") != 0` accepts JSON `false` in Python (`False == 0`).
     - If an unisolated `RUSTC` / `RUSTC_WORKSPACE_WRAPPER` / CWD `.cargo/config.toml` wrapper ran instead of Verus, it could emit forged JSON matching `good.json` and pass `check_verus_json.py`.
  5. **Test fixture gaps:** `scripts/test_verus_json.py:20` only tests `verified_zero.json`, `missing_name.json`, and `extra_error.json` — no fixtures test an unexpected extra `band_core::` name, `success: false`, `is-verifying-entire-crate: false`, `encountered-error: true`, or non-empty `failed_proof_notes`.

---

### F. Main's Lean Gate

- **Unchanged (with one expected 1-token import addition):**
  - `trusted/ParseCheck.lean:29` adds `` `Band.Compare `` to `allowedImport` (no other diff shown).
  - `trusted/ReplayCheck.lean`, `scripts/check_artifact.py`, `scripts/check_axioms.py`, and `scripts/check_lean_sources` are reported unchanged by the empty changed-files list.
  - In `.github/workflows/lean.yml`, the full diff shows zero edits to the `leanchecker` step or the `kernel-replay` job (`lean.yml:132+`), and all newly added steps (`lean.yml:77-130`, including `test_cost_mutation.sh`) run *after* the Lean artifact upload (`lean.yml:64`).
  - Note on missing material: the full bodies of `ReplayCheck.lean`, `check_artifact.py`, `check_axioms.py`, `check_lean_sources`, `scripts/test_cost_mutation.sh`, and the `kernel-replay` YAML block are not pasted, so this relies on the provided empty gate-diff list and full `.github` diff.

---

### G. Caveats Honesty & Overclaims

- **"Still not a proof" caveats:** Stated honestly in the PR body (`ScoreAdapter` is ordinary Rust, tested not proved; `FnScorer` closures can capture `Cell` or panic and are unchecked by Verus; property tests and `compared 70011` differential tests are tests, not proofs, and are the only link between the Verus spec and Lean `bandPick`) and in `README.md:25,27` (for `decide` checks, differential tests, and `ScoreAdapter`). Note: `reference/src/band.rs`, `docs/proofs/V1-band.md`, and omitted lines of `docs/proofs/V1-verus.md` and `README.md` are not pasted, so I cannot confirm there are no overclaims in those omitted regions or that `reference/src/band.rs` matches the PR body's description.
- **Overclaims / inaccurate claims in the pasted material:**
  1. `docs/proofs/V1-verus.md:3` and PR body (Blocker 1): claim `cargo verus verify` runs *in* the temp dir and *"A `.cargo` or toolchain file at the repository root is not on that command's search path."* False: `scripts/verus_hermetic.sh:41` never `cd`s out of the repo root, so a repo-root `.cargo/config.toml` remains on Cargo's CWD search path, and `scripts/test_hermetic_wrapper.sh:32` does not test that path.
  2. `docs/proofs/V1-verus.md:47` and PR body (Blocker 2): claim Verus rejects `Tracked::assume_new`, `use vstd::prelude::verus_verify as trigger` with `#[trigger(external)]`, `extern crate vstd as verus`, and a bodiless `proof fn` with `ensures false`. Unsubstantiated: `scripts/run_verus_fixtures.sh:36-43` never inspects stderr/JSON, `tracked_assume_new.rs:5` fails Rust type inference, and `extern_crate_verus.rs` fails unprovable `ensures false`.
  3. PR body ("Shipped code is the proved code") and `README.md:27` ("`tools/verus_scan` rejects only `#[verifier::external]` and `unsafe`, which that command accepts" / "Ordinary `cargo test` erases the ghost code and runs the same functions Verus checks"): overstate CI enforcement, since `tools/verus_scan` does not reject `#[cfg(verus_only)]`/`#[cfg(not(verus_only))]`, `#[cfg_attr(all(), verifier::external)]`, `unsafe fn`/`unsafe impl`/`extern "C"`, `vstd::prelude::verus!`, `verus_!`, `macro_rules!`, or `#[path = "../..."]`.
  4. `README.md:27`, `docs/proofs/V1-verus.md:51`, and PR body (Blocker 4): describe `check_verus_json.py` as checking that "the exec and proof functions with bodies" equal `trusted/verus-functions.txt`, whereas `check_verus_json.py:60-66` cannot inspect item kinds in JSON and checks `PROOF ⊆ found ⊆ PROOF ∪ NONPROOF` on `band_core::` keys only.

---

## Blocking issues

- `scripts/verus_hermetic.sh:41` never `cd`s into `$work/crate`, leaving a repo-root `.cargo/config.toml` on Cargo's CWD search path (contradicting `docs/proofs/V1-verus.md:3`), and `scripts/test_hermetic_wrapper.sh:32` never `cd`s into `$work/repo` (nor runs a positive control), making the wrapper isolation test vacuous.
- `scripts/verus_hermetic.sh:25,31-38` leaves `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `RUSTC`, `RUSTC_WORKSPACE_WRAPPER`, `CARGO_*`, and `VERUS_*` unsanitized, preserves symlinks via `tar`, and leaks temp `CARGO_HOME` (`:34`); `.github/workflows/lean.yml:95-96` unzips Verus into `$PWD` instead of `${{ runner.temp }}` and appends to the end of `$GITHUB_PATH`.
- `scripts/run_verus_fixtures.sh:36-43` ignores stderr and JSON and treats any non-zero exit code as a Verus rejection; `tools/verus_fixtures/cases/tracked_assume_new.rs:5` fails Rust type inference (`E0282`), `extern_crate_verus.rs:1-11` fails unprovable `ensures false`, and `trigger_external.rs:1-11` / `bodiless_ensures_false.rs:4-7` have unverified failure causes.
- `tools/verus_scan/src/lib.rs:51-76,92-108` allows `#[cfg(verus_only)]`/`#[cfg(not(verus_only))]` (diverging proved vs shipped code), `#[cfg_attr(all(), verifier::external)]`, `vstd::prelude::verus!`, `verus_!`, aliased `verus!`, `macro_rules!`, `unsafe fn` (edition 2021), `unsafe trait`/`unsafe impl`, `extern "C"`, and arbitrary unverified functions outside `verus!`.
- `scripts/check_verified_layout.py:27-42,72` regressed by allowing `.rs` files in `verified/` outside `verified/src/`, while `.github/workflows/lean.yml:88` and `scripts/check_verus_sources.py:22` scan only `verified/src`, letting `#[path = "../..."]` or `include!("../...")` bypass `tools/verus_scan` completely.
- `scripts/check_verus_json.py:33` substring check (`"0 errors" not in line`) misses `"10 errors"`, `"20 errors"`, `"100 errors"`, etc., and `"1 error"` (singular) in pre-JSON output, and `scripts/check_verus_json.py:45` accepts boolean `false` for `errors`.
- `README.md:55-57` runs `tools/verus_scan` before `export RUSTUP_TOOLCHAIN=1.99.1` (unlike `.github/workflows/lean.yml:87-88`), and `docs/proofs/V1-verus.md:3,47` overstate what `verus_hermetic.sh` and `run_verus_fixtures.sh` enforce.

MERGE: NO
