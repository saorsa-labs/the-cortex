### Review of PR #2 (`1d9b5f5` on `3325c15`)

---

### 1. Lean Cost Model & `trusted/` Edits

**Core problem: `costOutcome` and `costOutcome_eq_bandPick` are completely disconnected from the cost counters.**

- The counting primitives (`foldlCount`, `maxCount`, `filterCount`, `argminCount` in [Spec.lean](review-workspace/wt/pr2-1d9b5f5/trusted/Spec.lean#L161-L191)) are **not** defined from the bound: they step over lists and [Compare.lean](review-workspace/wt/pr2-1d9b5f5/proofs/Band/Compare.lean#L35-L113) proves non-trivial specs (`maxCount_spec`, `filterCount_spec`, `argminCount_spec`) and bounds (`bandPick_scoreComparisons_le`, `bandPick_compareSteps_le`).
- **However, the counters are never tied to `bandPick` or `bestIndex`:**
  - `ruleSelectCounts` ([Spec.lean](review-workspace/wt/pr2-1d9b5f5/trusted/Spec.lean#L193-L202)) and `policySelectCounts` ([Spec.lean](review-workspace/wt/pr2-1d9b5f5/trusted/Spec.lean#L204-L218)) discard the selected indices from `argminCount` / `taken` and return only `Nat × Nat`.
  - `selectionCounts` ([Spec.lean](review-workspace/wt/pr2-1d9b5f5/trusted/Spec.lean#L220-L235)) calls `bestIndex` separately to obtain `rc`, and adds `rs.length` directly at lines 231 and 235 instead of counting a `filterCount` for `eligible`.
  - `costOutcome` ([Spec.lean](review-workspace/wt/pr2-1d9b5f5/trusted/Spec.lean#L255-L271)) does **not** call `selectionCounts`, `ruleSelectCounts`, `policySelectCounts`, `maxCount`, `filterCount`, or `argminCount` at all—it is a verbatim copy of `bandPick` calling `bestIndex` directly.
  - Consequently, `costOutcome_eq_bandPick` ([Compare.lean](review-workspace/wt/pr2-1d9b5f5/proofs/Band/Compare.lean#L258-L262)) is proved by `unfold costOutcome bandPick; rfl`. You could replace `ruleSelectCounts` and `policySelectCounts` with `(0, 0)` and `costOutcome_eq_bandPick` would still pass.
  - Pinning this tautology in [Statements.lean](review-workspace/wt/pr2-1d9b5f5/trusted/Statements.lean#L68) and [required.txt](review-workspace/wt/pr2-1d9b5f5/trusted/required.txt#L22) while claiming in [README.md](review-workspace/wt/pr2-1d9b5f5/README.md#L12) and [V1-band.md](review-workspace/wt/pr2-1d9b5f5/docs/proofs/V1-band.md#L43-L49) that "`costOutcome_eq_bandPick` shows the model's outcome is `bandPick`" gives a false impression of linkage while adding ~120 lines to `trusted/Spec.lean`.
- **Modeling nuance left unchecked by the missing link:**
  - In `policySelectCounts` ([Spec.lean](review-workspace/wt/pr2-1d9b5f5/trusted/Spec.lean#L213-L218)), `tieSteps` is charged unconditionally even when `taken = true` (prefer hit), whereas `keySteps` is gated on `if taken then 0 else ...`. That is conservative for an upper bound (overcounts if `bestIndex` returns early on `prefer`), and would be forced to align if the counted function actually returned the outcome.
  - Note also that one `argminStep` counts as 1 key comparison in `compareSteps` even though `argminStep` performs up to 3 scalar comparisons (`idi < idj`, `idi == idj`, `i < j`); this is documented in [V1-band.md](review-workspace/wt/pr2-1d9b5f5/docs/proofs/V1-band.md#L45) and [Compare.lean](review-workspace/wt/pr2-1d9b5f5/proofs/Band/Compare.lean#L23-L25).
  - The cost model models Lean's `bandPick` only, not Rust's `band_core::band_pick` (which caches `band_mask` as `Vec<bool>` and skips pass 2 on a `prefer` hit).
- **Recommended fix:** Return `Option Nat × (Nat × Nat)` from `ruleSelectCounts` and `policySelectCounts`, return `PickOutcome × (Nat × Nat)` from a single `bandPickCost` (using `filterCount` for `eligible` too), define `costOutcome := (bandPickCost ...).1` and `selectionCounts := (bandPickCost ...).2`, and prove `costOutcome_eq_bandPick` using `maxCount_spec`, `filterCount_spec`, and `argminCount_spec`.

Other `trusted/` edits:
- Moving `argminStep` from [Sound.lean](review-workspace/wt/pr2-1d9b5f5/proofs/Band/Sound.lean#L45-L51) to [Spec.lean](review-workspace/wt/pr2-1d9b5f5/trusted/Spec.lean#L22-L32) preserves `argminIdThenIndex` definitionally.
- [ParseCheck.lean](review-workspace/wt/pr2-1d9b5f5/trusted/ParseCheck.lean#L29) only adds `Band.Compare` to `allowedImport` (confirm that `ParseCheck.lean` discovers `proofs/Band/Compare.lean` dynamically rather than via a hardcoded list).
- Minor hygiene in [Statements.lean](review-workspace/wt/pr2-1d9b5f5/trusted/Statements.lean#L65-L71): the 5 new theorem entries were inserted between the `-- theorem check_noPolicy_tie` comment and `Band.check_noPolicy_tie`.

---

### 2. Verus Proof & Rust Integration (`verified/` vs `reference/`)

- **Inside [verified/src/lib.rs](review-workspace/wt/pr2-1d9b5f5/verified/src/lib.rs):** Clean. No `assume`, `admit`, `assume_specification`, `verifier::external*`, `unsafe`, `cfg(...)`, `include*`, or custom axioms. Everything executable is inside `verus!`, checked by Verus `0.2026.11.02.8bf68ee` with `--no-cheating` and pinned `vstd = "=0.0.0-2026-11-01-0251"` ([verified/Cargo.toml](review-workspace/wt/pr2-1d9b5f5/verified/Cargo.toml#L10)).
- **Spec strength:** `band_core::band_pick`'s `ensures` ([verified/src/lib.rs](review-workspace/wt/pr2-1d9b5f5/verified/src/lib.rs#L502-L575)) uniquely determines all five fields of `PickOutcome` (empty-slice behavior, bounds, rule optimum + `(id, index)` tie-break, saturating floor, mathematical-`int` band soundness over all candidates, `eligible` prefix count, policy optimum + `prefer` tie-break + `(id, index)` tie-break) and proves panic/overflow freedom inside `verus!`. `saturating_sub`, `saturating_add`, `fixed_rule_score`, `saturating_prefix`, and `points_table_score` match the deleted formulas from the design-study reference in [rule.rs](review-workspace/wt/pr2-1d9b5f5/reference/src/rule.rs#L50-L95) and [table.rs](review-workspace/wt/pr2-1d9b5f5/reference/src/table.rs#L98-L163).
- **Wiring & remaining trust boundary:**
  - [reference/src/band.rs](review-workspace/wt/pr2-1d9b5f5/reference/src/band.rs#L15-L85) removes the duplicate `best_index` and delegates directly to `band_core::band_pick`. [rule.rs](review-workspace/wt/pr2-1d9b5f5/reference/src/rule.rs#L50-L93) and [table.rs](review-workspace/wt/pr2-1d9b5f5/reference/src/table.rs#L98-L162) delegate to `band_core::{fixed_rule_*, saturating_prefix, points_table_score}`.
  - As [V1-verus.md](review-workspace/wt/pr2-1d9b5f5/docs/proofs/V1-verus.md#L37-L51) notes, `ScoreAdapter` ([reference/src/band.rs](review-workspace/wt/pr2-1d9b5f5/reference/src/band.rs#L15-L21)) implements `band_core::Scorer<Features>` outside `verus!`, where `spec_score` is erased by Cargo; Verus does not check `reference/`. Thus `FnScorer` closures (interior mutability / panics) are unproved, and the thin glue in `reference/src/{band,rule,table,features}.rs` (candidate/outcome copying, `Features` bit unpacking, `Feature::ALL` ordering matching `points_table_score`'s non-associative saturating-add fold) is ordinary Rust tested by `cargo test` and `banddiff`, not proved by Verus.
  - Note on [replay_cases.rs](review-workspace/wt/pr2-1d9b5f5/reference/src/bin/replay_cases.rs): this is a test (not a proof), accurately labeled as such, though since `dump_cases` already runs `reference::band_pick` -> `band_core::band_pick`, `replay_cases` mostly cross-checks `band_core::band_pick` with `Table` against its own `cases.band` output (while `banddiff` compares against Lean).

---

### 3. Gates & Scanner Audit (`check_verus_sources.py`, CI, Lean Gates)

**Existing Lean gates:** Not weakened. [Statements.lean](review-workspace/wt/pr2-1d9b5f5/trusted/Statements.lean), [required.txt](review-workspace/wt/pr2-1d9b5f5/trusted/required.txt), [ParseCheck.lean](review-workspace/wt/pr2-1d9b5f5/trusted/ParseCheck.lean), and [.github/workflows/lean.yml](review-workspace/wt/pr2-1d9b5f5/.github/workflows/lean.yml) keep all prior checks intact (`ReplayCheck.lean` and `check_lean_sources.py` are untouched). Both `rustup-init` and `verus.zip` have pinned SHA-256 checksums.

**New Verus source gate ([check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/check_verus_sources.py)) has multiple concrete valid-Rust bypasses:**

1. **Unverified code outside `verus!` via string/comment confusion in `trivial_outside` ([check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/check_verus_sources.py#L312-L343)):**
   `outside_verus` keeps strings and comments, and `trivial_outside` strips `/* ... */` and `//` without parsing string literals. This valid Rust passes `scan_text` cleanly while defining arbitrary code outside `verus!`:
   ```rust
   #![doc = "/*"]
   pub fn evil() -> i64 { 42 }
   // */ ]
   use vstd::prelude::*;
   verus! { fn ok() {} }
   ```
   `trivial_outside` starts a block comment at `/*` inside `"/*"`, skips `evil()`, closes at `*/` inside `// */ ]`, and leaves `#![doc = "\n\n ]\nuse vstd::prelude::*;\n`, which matches `OUTSIDE` ([check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/check_verus_sources.py#L31-L34)). Fix: run `trivial_outside` on comment- and string-aware lexing (or reuse `strip_rust`'s scanner on `outside_verus`).

2. **`cfg` filter misses `not(...)` / `all(...)` / `any(...)` / `cfg!(...)` / `cfg_attr(...)` ([check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/check_verus_sources.py#L23)):**
   `TOKEN` only checks `cfg\s*\(\s*verus_`. It misses `#[cfg(not(verus_keep_ghost))]`, `#[cfg(all(verus_keep_ghost))]`, `#[cfg(not(verus_only))]`, `cfg!(verus_keep_ghost)`, and `#[cfg_attr(not(verus_keep_ghost), ...)]`. Because Verus compiles with `verus_keep_ghost` enabled, `#[cfg(not(verus_keep_ghost))]` is **completely invisible to `--no-cheating`**, allowing Cargo to build totally different code than Verus proves. Fix: ban `\bverus_\w*\b` (and ideally `cfg` / `cfg_attr` altogether inside `verified/`).

3. **Raw C-string literals (`cr"..."` / `cr#"..."#`, valid in Rust 1.99.1 edition 2021) desynchronize `strip_rust`, `_verus_span`, and `outside_verus` ([check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/check_verus_sources.py#L117-L149)):**
   `_raw_string` handles `r` and `br` but not `cr`. On `let _ = cr#"""#; assume(false); // ";`, `_ident_char('c')` makes `_raw_string` return `None`, `""` parses as an empty string, and the third `"` swallows `; assume(false); // "` (or `#[cfg(not(verus_keep_ghost))] ...`) as a normal string literal.

4. **Additional `TOKEN` regex bypasses ([check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/check_verus_sources.py#L24-L29)):**
   - `include !("other.rs")` (whitespace/comment before `!`, valid Rust) bypasses `\b(?:include|include_str|include_bytes)!` (needs `\s*!`).
   - `#[cfg_attr(all(), path = "hidden.rs")]` bypasses `#\s*\[\s*path\b`.
   - `#[cfg_attr(all(), verifier(external))]` (and `verifier(external_trait_specification)`) bypasses all `external` rules in `TOKEN`.

5. **Scanner walks `verified/target/` ([check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/check_verus_sources.py#L367), [test_check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/test_check_verus_sources.py#L99)):**
   `root.rglob("*.rs")` does not skip `verified/target/` (gitignored at [.gitignore](review-workspace/wt/pr2-1d9b5f5/.gitignore#L6)). After running `cargo verus verify`, re-running the scanner locally will scan build-script-generated `.rs` files in `verified/target/` and fail.

Non-blocking CI hardening notes:
- Unlike Lean's `check_lakefile.py` + `ReplayCheck.lean`, nothing in CI checks `verified/Cargo.toml` (e.g., `verify = true` and no extra verified dependencies that `--fwd-verus-args-to roots` would exclude from `--no-cheating`) or asserts a non-zero verified-item count from `cargo verus verify`.

---

MERGE: NO

### Blocking Issues

1. **Disconnected/tautological `costOutcome_eq_bandPick` in `trusted/`** ([Spec.lean](review-workspace/wt/pr2-1d9b5f5/trusted/Spec.lean#L193-L271), [Compare.lean](review-workspace/wt/pr2-1d9b5f5/proofs/Band/Compare.lean#L258-L262), [Statements.lean](review-workspace/wt/pr2-1d9b5f5/trusted/Statements.lean#L68), [required.txt](review-workspace/wt/pr2-1d9b5f5/trusted/required.txt#L22)): `costOutcome` does not call any of the `*Count` / `selectionCounts` definitions and is proved equal to `bandPick` by `rfl`. Couple the outcome and counts into one definition returning `PickOutcome × (Nat × Nat)` (using `filterCount` for `eligible` and returning the `argminCount`/prefer outcome from `ruleSelectCounts`/`policySelectCounts`) so `costOutcome_eq_bandPick` actually proves the counted execution computes `bandPick` (and check whether `tieSteps` should be skipped when `taken = true`).
2. **Valid-Rust bypasses in [check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/check_verus_sources.py)** (with hostile regression tests added to [test_check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/test_check_verus_sources.py)):
   - Fix `trivial_outside` ([check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/check_verus_sources.py#L312-L343)) so string literals cannot start fake comments (blocks `#![doc = "/*"] ... // */ ]` smuggling arbitrary unverified code outside `verus!`).
   - Fix `TOKEN` ([check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/check_verus_sources.py#L21-L30)) to catch `#[cfg(not(verus_keep_ghost))]` / `all(...)` / `any(...)` / `cfg!(...)` / `cfg_attr(...)`, whitespace before `!` in `include !`, and `cfg_attr(..., path = ...)` / `cfg_attr(..., verifier(external...))`.
   - Handle raw C-string literals (`cr"..."` / `cr#"..."#`) in `_raw_string` ([check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/check_verus_sources.py#L117-L149)).
   - Exclude `verified/target/` when enumerating `.rs` files in [check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/check_verus_sources.py#L367) and [test_check_verus_sources.py](review-workspace/wt/pr2-1d9b5f5/scripts/test_check_verus_sources.py#L99).
