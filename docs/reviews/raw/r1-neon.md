## Summary verdicts

| PR | Verdict | One-line reason |
| --- | --- | --- |
| PR #1 (`lean-band-v1-3f0a`) | **MERGE AFTER SMALL FIXES** | Lean V1 theorems and proofs are sound and match docs, but `scripts/check_lean_sources.py` has a nested-brace parser bypass that can hide `debug.skipKernelTC`. |
| PR #2 (`band-verus-compare-f411`) | **MERGE AFTER SMALL FIXES** | Verus `band_core` is clean and well-proved, but `Compare.lean` is an unlinked second copy despite claiming to instrument `pickFrom`, and `check_verus_sources.py` is trivially bypassable. |
| PR #4 (`weights-v3-5fcc`) | **MERGE AFTER SMALL FIXES** | Structural V3 proofs are solid, but docs misstate inner partial-sum bounds (`-50900..56` omits `+20000`), `reference/src/table.rs` still claims "proved by the tests", and `AuditCmd.lean` needs tightening. |
| PR #5 (`checker-v2-5fcc`) | **MERGE AFTER SMALL FIXES** | V2 static-checker theorems hold for the Lean model, but `dump_check` (30 cases) omits `i64::MIN`/`MAX` and boundary tests, `checker.rs` leaves dead test wrappers, and V2 reading still awaits sign-off. |
| PR #7 (`trial-watch-v5-d6f6`) | **NOT READY** | Live watch bug (`TrialWatch.lean:397` drops `total'`), incomplete state machine, spec divergence, and a mostly ghost-only Verus crate (`cooling_blocks_point` drops quantifiers). |

---

## PR #1 (`wt/lean-band-v1-3f0a`, head `8f55d30`)

### Blocking

- **B1-1** — [scripts/check_lean_sources.py:93-114](review-workspace/wt/lean-band-v1-3f0a/scripts/check_lean_sources.py#L93-L114) and [scripts/check_lean_sources.py:28-30](review-workspace/wt/lean-band-v1-3f0a/scripts/check_lean_sources.py#L28-L30)
  - **Issue:** `parse_interpolated` calls `scan(j + 1, end_on_brace=True)` without tracking nested `{ ... }` depth. In valid Lean 4 such as `s!"{ let _ : Candidate Nat := { id := 0, features := 0 }; let _ := '"'; 0 }"`, the inner `}` exits `scan`, the `"` inside `'"'` exits `parse_interpolated`, and the real closing `"` starts `parse_normal_string`, blanking all subsequent top-level commands until a trailing `"` (e.g., inside a comment). Separately, `META` (`\b(elab|macro_rules|macro|syntax|initialize|run_cmd)\b`) misses `elab_rules`, `builtin_initialize`, `declare_syntax_cat`, `run_meta`, and `run_elab`.
  - **Why blocking:** `AuditCmd.lean`'s `collectAxioms` does not catch `set_option debug.skipKernelTC true` (which skips kernel checking without introducing axioms), so `check_lean_sources.py` is security-critical TCB. A parser desync lets a source file hide `debug.skipKernelTC` or metaprograms from CI.
  - **Suggested fix:** Track brace nesting depth inside `scan(..., end_on_brace=True)` (increment on `{`, only exit on `}` at depth 0), reject `r"..."` with zero `#` in `parse_raw` (`lines 51-80`) so `r"\""` cannot desync escapes, and extend `META`/`TOKEN` with `elab_rules`, `builtin_initialize`, `declare_syntax_cat`, `run_meta`, `run_elab`, `csimp`, and `debug.proofAsSorry`.

### Should-fix

- [reference/src/table.rs:109-111](review-workspace/wt/lean-band-v1-3f0a/reference/src/table.rs#L109-L111): Inherited upstream doc comment claims `FixedRule` is `"exact (proved on all 65,536 inputs by the tests)"`, violating the project rule that tests are never called proofs.
- [proofs/Band/Traverse.lean:18-20](review-workspace/wt/lean-band-v1-3f0a/proofs/Band/Traverse.lean#L18-L20): Docstring states `` `bandPick` is this traversal with a pure step ``, whereas `bandPick` is defined separately and only proved extensionally equal via [`pickFrom_sub_eq`](review-workspace/wt/lean-band-v1-3f0a/proofs/Band/Traverse.lean#L56-L59). Align with [docs/proofs/V1-band.md:30](review-workspace/wt/lean-band-v1-3f0a/docs/proofs/V1-band.md#L30), which describes this accurately.

### Nits

- [proofs/Band/Sound.lean:530-537](review-workspace/wt/lean-band-v1-3f0a/proofs/Band/Sound.lean#L530-L537): [`bandPick_fields`](review-workspace/wt/lean-band-v1-3f0a/proofs/Band/Sound.lean#L530-L537) requires `hi : i < cs.length` as an extra hypothesis even though `chosen = some i` already implies it (documented in `V1-band.md:17`).
- [reference/src/table.rs:11](review-workspace/wt/lean-band-v1-3f0a/reference/src/table.rs#L11): Broken rustdoc link `[crate::twin]`.

### Answers to (a)-(d)

- **(a)** All 18 non-check theorems in `Band.Sound`, `Band.Policy`, `Band.Traverse`, and `Band.Saturating` are non-vacuous, universally quantified over `F`, `rule`, `policy`, `cs`, and `margin`, and match [docs/proofs/V1-band.md](review-workspace/wt/lean-band-v1-3f0a/docs/proofs/V1-band.md) and `prs/pr1.json`. `bandPick_policyOptimal` cleanly captures optimality, `rc` preference, and `(id, index)` tie-breaking. `bandPickSat_eq_bandPick` faithfully bridges saturating `i64` floors to mathematical `Int` floors for all `inI64` rule scores.
- **(b)** Trust gaps: **B1-1** in `check_lean_sources.py`; `AuditCmd.lean` (`lines 10-65`) properly audits all `Band`/`Band.*`/`BandDiff` constants (including `Checks.lean`), checks `unsafe`/`partial`/`opaque`/`axiom`/`implemented_by`/`extern`, and restricts `_unsafe_rec` to safe non-partial parents. No `native_decide`, extra axioms, or `implemented_by`/`extern` exist in the 9 Lean files. Model matches `reference/src/band.rs` on clamping (`max margin 0`), tie-breaking (`argminIdThenIndex` vs unique `(id, i)` `min_by_key`), empty lists, and `saturating_sub` (via `bandPickSat_eq_bandPick`); `bestIndex`'s extra `p < cs.length` guard is innocuous (`ruleChoice_inBand`). Rust link on PR #1 is differential testing only (70,011 cases), and panics/interior mutability in `Scorer` are unmodeled (both disclosed).
- **(c)** PR #1 body, `README.md`, and `V1-band.md` are disciplined about separating proofs from tests (`Checks.lean`, property tests, `banddiff`). Only the inherited comment at `reference/src/table.rs:110` says `"proved ... by the tests"`.
- **(d)** N/A (PR #5 only).

---

## PR #2 (`wt/band-verus-compare-f411`, head `e9efa8c`)

### Blocking

- **B2-1** — [proofs/Band/Compare.lean:6-11](review-workspace/wt/band-verus-compare-f411/proofs/Band/Compare.lean#L6-L11), [proofs/Band/Compare.lean:147-174](review-workspace/wt/band-verus-compare-f411/proofs/Band/Compare.lean#L147-L174), [proofs/Band/Compare.lean:239-265](review-workspace/wt/band-verus-compare-f411/proofs/Band/Compare.lean#L239-L265); [README.md:12](review-workspace/wt/band-verus-compare-f411/README.md#L12); [docs/proofs/V1-band.md:43](review-workspace/wt/band-verus-compare-f411/docs/proofs/V1-band.md#L43)
  - **Issue:** Docs and comments claim [`bandPick_scoreComparisons_le`](review-workspace/wt/band-verus-compare-f411/proofs/Band/Compare.lean#L307-L312) and [`bandPick_compareSteps_le`](review-workspace/wt/band-verus-compare-f411/proofs/Band/Compare.lean#L323-L328) are `"Proved in Lean on the pickFrom traversal"` and `"not a second copy of the selector"`. In fact, `pickFrom` never appears in any definition or theorem in `Compare.lean`. `ruleSelectCounts`, `policySelectCounts`, and `selectionCounts` are a standalone parallel copy that discards the selection result, hardcodes `+ rs.length` (`lines 250, 254`) and `+ 1` (`line 174`), and has no equivalence theorem connecting it to `bestIndex`, `pickFrom`, or `bandPick` (nor does it match `band_core::best_index`'s loop structure in `verified/src/lib.rs:166-248`).
  - **Why blocking:** The theorem statements do not establish a comparison bound on `pickFrom` or `bandPick`; changing `bestIndex` or `pickFrom` to do `O(n²)` work would not break `Compare.lean`.
  - **Suggested fix:** Instrument `bestIndex` and `pickFrom` to return `(PickOutcome, Counts)` and prove `.1 = bandPick ...` (mirroring `bandPickCounted_eq`), or revise the docs/comments to state clearly that `selectionCounts` is a separate cost model of Lean's `bestIndex` verified only by inspection and not applicable to `band_core::band_pick`.

- **B2-2** — [scripts/check_verus_sources.py:4-5](review-workspace/wt/band-verus-compare-f411/scripts/check_verus_sources.py#L4-L5), [scripts/check_verus_sources.py:20-30](review-workspace/wt/band-verus-compare-f411/scripts/check_verus_sources.py#L20-L30), [scripts/check_verus_sources.py:48-55](review-workspace/wt/band-verus-compare-f411/scripts/check_verus_sources.py#L48-L55), [scripts/check_verus_sources.py:72-85](review-workspace/wt/band-verus-compare-f411/scripts/check_verus_sources.py#L72-L85)
  - **Issue:** Three bypasses in the Verus source scan: (1) `strip_rust` treats `/* ... */` as non-nesting (`lines 4-5, 48-55`), whereas Rust block comments nest, so `/* /* */ " */ assume(false); // "` blanks active code; (2) raw strings (`r#"..."#`) are not parsed and unclosed strings do not error, so `let _ = r#"""#; assume(false); // "` blanks active code; (3) `TOKEN` omits parenthesized attributes `#[verifier(external_body)]`/`#[verifier(external)]`, `external_trait_specification`, `external_trait_extension`, `assume_termination`, `exec_allows_no_decreases_clause`, `unsafe`, and—crucially—`cfg(verus_keep_ghost)` / `cfg(verus_only)` (whitelisted in [verified/Cargo.toml:18-20](review-workspace/wt/band-verus-compare-f411/verified/Cargo.toml#L18-L20)).
  - **Why blocking:** While `verus --no-cheating` backstops `assume`/`admit`/`external_body`/`assume_specification`, neither `--no-cheating` nor `check_verus_sources.py` prevents `#[cfg(not(verus_keep_ghost))]` / `#[cfg(verus_only)]` from compiling different code in `cargo build` than Verus verifies, or a `pub fn` outside `verus!`.
  - **Suggested fix:** Implement nesting block comments, Rust raw/byte strings, and unclosed-literal errors in `strip_rust`; ban `verus_keep_ghost`, `verus_only`, `unsafe`, `external_trait_specification`, `external_trait_extension`, `assume_termination`, `exec_allows_no_decreases_clause`, and parenthesized `verifier(...)` forms.

- *(Also inherits **B1-1** in `scripts/check_lean_sources.py` from PR #1.)*

### Should-fix

- [reference/src/band.rs:15-21](review-workspace/wt/band-verus-compare-f411/reference/src/band.rs#L15-L21), [reference/src/band.rs:63-86](review-workspace/wt/band-verus-compare-f411/reference/src/band.rs#L63-L86); [README.md:18](review-workspace/wt/band-verus-compare-f411/README.md#L18); [docs/proofs/V1-verus.md:37](review-workspace/wt/band-verus-compare-f411/docs/proofs/V1-verus.md#L37), [51](review-workspace/wt/band-verus-compare-f411/docs/proofs/V1-verus.md#L51): `band_core::Scorer` has no Verus-verified implementations inside `verified/`; `ScoreAdapter` implements it outside Verus for `FixedRule` and `PointsTable` as well as `FnScorer`. Either add verified `band_core::Scorer` impls for fixed-rule and points-table types in `verified/`, or state clearly that all `reference/` adapters (`band.rs`, `rule.rs`, `table.rs`) sit outside Verus.
- [reference/src/bin/replay_cases.rs:27-34](review-workspace/wt/band-verus-compare-f411/reference/src/bin/replay_cases.rs#L27-L34), [79-83](review-workspace/wt/band-verus-compare-f411/reference/src/bin/replay_cases.rs#L79-L83): Accepts any negative index as `None` (unlike `BandDiff.lean`'s `-1`-only check) and any non-zero `has_policy`. Also note in [.github/workflows/lean.yml:59, 83](review-workspace/wt/band-verus-compare-f411/.github/workflows/lean.yml#L59-L83) that `dump_cases` already calls `band_core::band_pick` via `reference::band_pick`, so `replay_cases` mainly tests the `reference` adapter (`banddiff` provides the independent Lean oracle).

### Nits

- [docs/proofs/V1-verus.md:33](review-workspace/wt/band-verus-compare-f411/docs/proofs/V1-verus.md#L33): Says `best_index` proves indexes in range `"before unwrap"`, whereas `best_index` uses `let Some(...) = best else { return None; }`; only `rule_choice` (`line 487`) and `policy_choice` (`line 551`) call `Option::unwrap`.
- [reference/src/table.rs:11](review-workspace/wt/band-verus-compare-f411/reference/src/table.rs#L11): Broken rustdoc link `[crate::twin]`.

### Answers to (a)-(d)

- **(a)** Verus contracts in [`verified/src/lib.rs`](review-workspace/wt/band-verus-compare-f411/verified/src/lib.rs#L573-L1060) (`band_pick`, `band_pick_neg_margin`, `fixed_rule_score`, `fixed_rule_score_ignores_age`, `saturating_prefix`, `points_table_score`) accurately match `V1-verus.md` and `README.md:13-15`, including both saturating-floor and mathematical-`int` band guarantees. However, Lean `Compare.lean` fails (a): see **B2-1**.
- **(b)** `verified/src/lib.rs` itself contains zero trust escapes (all 1,062 lines are inside `verus!`, no `assume`/`admit`/`external*`/`unsafe`/`cfg`), and CI runs `--no-cheating` on `band_core` (`--fwd-verus-args-to roots`, trusting `vstd` pinned at `=0.0.0-2026-11-01-0251`). Remaining trust gaps: **B2-2** (`check_verus_sources.py`), **B1-1** (`check_lean_sources.py`), and unverified `reference/` adapters (`ScoreAdapter` in `band.rs`, plus `rule.rs`/`table.rs` wrappers). Functional Rust/Lean semantics match closely (`band_core::band_pick`, `fixed_rule_score`, `points_table_score` match Lean V1/V3 models on empty slices, tie-breaks, negative margins, fold order, and saturation); only the Lean comparison-count model diverges from `band_core::best_index`.
- **(c)** `README.md:12` overclaims `Compare.lean` as `"Proved in Lean on the pickFrom traversal"` (see **B2-1**). PR #2 properly fixes `reference/src/table.rs:105-107` to call `from_scorer_exact` a test, and clearly labels property and differential runs as tests.
- **(d)** N/A (PR #5 only).

---

## PR #4 (`wt/weights-v3-5fcc`, head `4496894`)

### Blocking

- None specific to PR #4's new proofs (inherits **B1-1** in `scripts/check_lean_sources.py` from PR #1).

### Should-fix

- [docs/proofs/V3-weights.md:9](review-workspace/wt/weights-v3-5fcc/docs/proofs/V3-weights.md#L9) and `prs/pr4.json`: Both claim `"every partial sum lies in −50900..56"`. That holds for the final score ([`fixedRule_bounds`](review-workspace/wt/weights-v3-5fcc/proofs/Weights/RuleAsWeights.lean#L212)) and outer `score` fold sums (`s1..s5`), but **not** for inner `contribution .delivery` partial sums, which reach `+20000` (`[5000, 11000, 1000, 1000, 800, 600, 600]`, [`delivery_contrib`](review-workspace/wt/weights-v3-5fcc/proofs/Weights/RuleAsWeights.lean#L174-L180)). Clarify outer (`-50900..56`) vs inner (`-22500..20000`) partial-sum bounds.
- [reference/src/table.rs:109-111](review-workspace/wt/weights-v3-5fcc/reference/src/table.rs#L109-L111): Still says `FixedRule` is `"exact (proved on all 65,536 inputs by the tests)"`, contradicting `specs/PROOF-SPEC-V3-RULE-AS-WEIGHTS.md:20`.
- [proofs/AuditCmd.lean:1-3, 15, 55-75](review-workspace/wt/weights-v3-5fcc/proofs/AuditCmd.lean#L55-L75): [`genuineCtorIdxImpl`](review-workspace/wt/weights-v3-5fcc/proofs/AuditCmd.lean#L55-L75) exempts `Ind.ctorIdx._impl` from `isUnsafe` and `isPartial` without checking `!parentInfo.isUnsafe` or verifying that `Ind.ctorIdx` actually has `implemented_by` pointing to `Ind.ctorIdx._impl`. Also, `packageModule` (`line 15`) lists `WeightsDiff` and `CheckDiff` even though `WeightsDiff` is not imported (duplicate `main` with `BandDiff`) and `CheckDiff` does not exist on this branch.
- `prs/pr4.json`: All Test plan checkboxes are unchecked (`- [ ]`) with no CI run URL cited; confirm green CI before merge.

### Nits

- [docs/proofs/V3-weights.md:31](review-workspace/wt/weights-v3-5fcc/docs/proofs/V3-weights.md#L31) vs [proofs/Weights/Additive.lean:95-101](review-workspace/wt/weights-v3-5fcc/proofs/Weights/Additive.lean#L95-L101): [`axisSteps_eq_diffs`](review-workspace/wt/weights-v3-5fcc/proofs/Weights/Additive.lean#L97-L101) simplifies `axisSteps` to plain differences rather than formally defining and comparing against Rust's running-`prev` fold (trivial by inspection since `with?` succeeds below `levels`).
- [proofs/WeightsDiff.lean:21](review-workspace/wt/weights-v3-5fcc/proofs/WeightsDiff.lean#L21): `tokensOf` skips `' '`, `'\n'`, `'\t'` but not `'\r'` (unlike `BandDiff.lean:30`).
- `specs/PROOF-SPEC-V3-RULE-AS-WEIGHTS.md:717`: Programme spec originally asked for V3 "by computation over 65,536 inputs"; PR #4 uses the structural route (strictly better mathematically and faster in CI; explicitly documented).

### Answers to (a)-(d)

- **(a)** All V3 theorems ([`fixedRule_as_weights`](review-workspace/wt/weights-v3-5fcc/proofs/Weights/RuleAsWeights.lean#L223-L224), `fixedRule_as_weights_all`, `features_all_{length,complete,nodup}`, `index_ofIndex`, `ofIndex_index`, `fixedRule_bounds`, `fixedRule_monotone_tieBounded`, `fixedRuleTable_numbers`, `fromScorer_exact_of_additive`, `additive_of_fromScorer_exact`, `fixedRule_additive`, `fixedRule_small`) are non-vacuous and match `V3-weights.md` and `prs/pr4.json`, except for the inner partial-sum bound wording (`-50900..56` vs `+20000`) and minor `axisSteps_eq_diffs` framing above.
- **(b)** Inherits **B1-1** (`check_lean_sources.py`). `AuditCmd.lean` audits all `Weights`/`Weights.*` declarations with standard axioms only (plus the `ctorIdx` hardening nit above); `WeightsDiff` is source-scanned only (acceptable for a test harness, though `packageModule:15` misleadingly lists it). Lean `Weights` model matches `reference/src/{features,rule,table}.rs` closely (`Fin` bounds match private validated `Features` fields; mixed-radix `index`/`ofIndex`, `Feature.all` fold order, `satAdd`/`satSub`/`satAbs` match Rust). No Verus link exists for V3; the Rust tie is `dump_weights`/`weightdiff` only (disclosed in `V3-weights.md:77`).
- **(c)** Docs and PR body properly label `dump_weights`/`weightdiff` as tests; only the inherited comment at `reference/src/table.rs:110` says `"proved ... by the tests"`.
- **(d)** N/A (PR #5 only).

---

## PR #5 (`wt/checker-v2-5fcc`, head `3bab4b3`)

### Blocking

- None specific to PR #5's Lean proofs (inherits **B1-1** in `scripts/check_lean_sources.py` from PR #1, and PR #5 explicitly notes its V2 reading still awaits sign-off).

### Should-fix

- [reference/src/bin/dump_check.rs:139-155](review-workspace/wt/checker-v2-5fcc/reference/src/bin/dump_check.rs#L139-L155) and [proofs/CheckDiff.lean:115-141](review-workspace/wt/checker-v2-5fcc/proofs/CheckDiff.lean#L115-L141): Differential test covers only 30 tables (`magnitude = rng.below(30_000)`), with **zero** `i64::MIN`/`i64::MAX` weights or bases and no boundary tables at `tie_spread ∈ {99, 100, 101}` or `±MAX_STEP`/`±MAX_TIE_STEP`/`±MAX_BASE` (all requested by `specs/PROOF-SPEC-V2-CHECKER.md:694`). Also, `CheckDiff.lean:115` treats any non-zero tag as error instead of checking `tag == 1`. Because this test is the sole link to `reference/src/checker.rs`, expand `dump_check` to include `i64::MIN`/`MAX` and exact boundary tables, and validate `tag ∈ {0, 1}`.
- [proofs/Weights/CheckSound.lean:218-220](review-workspace/wt/checker-v2-5fcc/proofs/Weights/CheckSound.lean#L218-L220) vs [docs/proofs/V2-checker.md:15, 21](review-workspace/wt/checker-v2-5fcc/docs/proofs/V2-checker.md#L15-L21): Docs claim `"no saturating addition in score clamps"`, whereas [`check_noSaturation`](review-workspace/wt/checker-v2-5fcc/proofs/Weights/CheckSound.lean#L218-L220) only states the final equality `t.score f = tablePrimary t f + tableTie t f ∧ (t.score f).natAbs ≤ 1580224` (intermediate non-clamping is proved only inside private lemmas `contribution_plain` and `s1..s5`). Expose `∀ k, t.contribution k (f.get k) = plainContribution t k (f.get k)` (and/or intermediate `inI64` bounds) in the theorem statement.
- [reference/src/checker.rs:421-435](review-workspace/wt/checker-v2-5fcc/reference/src/checker.rs#L421-L435): Adds three unused `pub fn *_for_test` wrappers (`spread_for_test`, `tie_pairs_for_test`, `count_strict_inversions_for_test`) that nothing calls; remove dead public API.
- [docs/proofs/V2-checker.md:39](review-workspace/wt/checker-v2-5fcc/docs/proofs/V2-checker.md#L39): Asserts without proof that Lean Euclidean `%` (`Int.emod`) and Rust toward-zero `%` (`Int.tmod`) share the same zeros for positive `QUANT`; prove `rust_rem_zero_iff` (`Int.tmod w QUANT = 0 ↔ w % QUANT = 0`) as suggested in `specs/PROOF-SPEC-V2-CHECKER.md:439`.
- Inherited from PR #4: `reference/src/table.rs:110` ("proved ... by the tests"), `AuditCmd.lean:55-75` (`!parentInfo.isUnsafe` + dead `WeightsDiff`/`CheckDiff` in `packageModule`), and unchecked Test plan boxes in `prs/pr5.json`.

### Nits

- [proofs/Weights/CheckSound.lean:220](review-workspace/wt/checker-v2-5fcc/proofs/Weights/CheckSound.lean#L220): Because `tieSpread < 100`, the tight score bound is `1,580,099` (`1,580,224` is a valid looser bound).
- [proofs/Weights/Checker.lean:60-67](review-workspace/wt/checker-v2-5fcc/proofs/Weights/Checker.lean#L60-L67): No theorem validates the returned `CheckReport` fields (`tieSpread`, `maxPrimaryStep`, `maxTieStep`) when `check t = .ok report` (not claimed in docs).

### Answers to (a)-(d)

- **(a)** [`check_directions`](review-workspace/wt/checker-v2-5fcc/proofs/Weights/CheckSound.lean#L302-L305), [`check_roles_tiePart`](review-workspace/wt/checker-v2-5fcc/proofs/Weights/CheckSound.lean#L585-L586), [`check_roles`](review-workspace/wt/checker-v2-5fcc/proofs/Weights/CheckSound.lean#L638-L639), and [`fixedRuleTable_checkOk`](review-workspace/wt/checker-v2-5fcc/proofs/Weights/CheckSound.lean#L353-L354) are non-vacuous and match `V2-checker.md` and `prs/pr5.json`. Notably, [`satAbs_le_nat`](review-workspace/wt/checker-v2-5fcc/proofs/Weights/CheckSound.lean#L12-L31) proves `checkOk t = true` forces every `Int` weight and `base` inside `[-MAX, MAX] ⊂ i64` without needing an unstated `inI64` precondition. Minor gap: `check_noSaturation`'s statement asserts final sum equality rather than intermediate non-clamping.
- **(b)** Inherits **B1-1** (`check_lean_sources.py`) and PR #4's `AuditCmd.lean` nits; `CheckDiff` is source-scanned only (disclosed in `prs/pr5.json`). `Weights.check` faithfully mirrors `reference/src/checker.rs:168-231` (constants, loop/failure order, `spread` fold, `satAbs`, `tie_spread`), modulo the unproved `Int.tmod`/`Int.emod` zero-equivalence. The main trust gap is the absence of a Verus proof of `Checker::check` combined with the thin 30-case `dump_check` harness.
- **(c)** Docs and PR body are transparent that `dump_check`/`checkdiff` is a test and that V2 is not a harm bound; only the inherited `reference/src/table.rs:110` comment remains.
- **(d)** **Assessment of the V2 "checker soundness" reading:**
  - *What is right:* V2-L (no overflow/saturation + score bound), V2-D (monotonicity in `rtt`/`loss`/`delivery`), V2-R (lexicographic tie-break isolation), and `fixedRuleTable_checkOk` (non-vacuity) are the **right semantic soundness core** for `Checker::check`. A **harm bound does NOT belong in V2**: monotone, bounded, lexicographic tables can still encode bad feature trade-offs (e.g., the design study's 62%-cost patch); harm control belongs to the band (V1) and trial/watch (V5).
  - *What is missing:*
    1. **Rust–Lean verification link (most important):** Because `Checker::check` is a security admission boundary ("trusts nothing a patch says"), proving `Checker::check` in Verus (as PR #2 did for `band_pick`) is the main gap between a model proof and a kernel guarantee.
    2. **Composition with V1 (`Band`):** `Weights` and `Band` are never connected—not even the 5-line bridge `checkOk t = true → ∀ f, Band.inI64 (t.score f)` (linking to `bandPickSat_eq_bandPick`) or a Pareto corollary for passing tables used as policies inside `bandPick`.
    3. **`Checker::diff` soundness (V2b/V2c):** `reference/src/checker.rs:236-276` exposes `Checker::diff` and `preserves_existing_preferences()`, which are completely unproved and untested differentially. If admission/operator review depends on `diff`, V2b belongs in V2 (or an explicit tracked follow-up).
    4. **Direction completeness & `CheckReport` soundness (secondary):** Direction completeness (`PROOF-SPEC-V2-CHECKER.md:562`) prevents spurious rejections (roles completeness is genuinely false since `spread` is conservative), and proving `CheckReport` fields match their definitions closes out `check`'s return type.

---

## PR #7 (`wt/trial-watch-v5-d6f6`, head `92f4b38`, lighter pass)

### Blocking

- **B7-1** — [proofs/TrialWatch.lean:383-399](review-workspace/wt/trial-watch-v5-d6f6/proofs/TrialWatch.lean#L383-L399) (specifically line 397)
  - **Issue:** In `nextMode`'s `.adopted` (watch) branch, after computing `let typical' := typical.push c.typical` and `let total' := total.push c.total`, line 397 returns `.adopted seen' typical' total` instead of `.adopted seen' typical' total'`, silently discarding `total'`.
  - **Why blocking:** Starting from `Acc.zero`, `total.n` remains `0` forever, so on every sampled step `total'.n = 1 < 2`, making `clearlyWorse cfg.zStopSq total'` permanently `false` (`pastSe` requires `2 ≤ n`, `line 149`). The watch is completely blind to the `total` measure. No theorem in `TrialWatch.lean` covered `.adopted` transitions, so the bug went undetected.
  - **Suggested fix:** Change line 397 to `.adopted seen' typical' total'` and prove watch invariants (`typical.n = total.n`) plus firing/non-firing theorems over multi-step watch runs.

- **B7-2** — [proofs/TrialWatch.lean:148-157](review-workspace/wt/trial-watch-v5-d6f6/proofs/TrialWatch.lean#L148-L157), [220-228](review-workspace/wt/trial-watch-v5-d6f6/proofs/TrialWatch.lean#L220-L228), [350-405](review-workspace/wt/trial-watch-v5-d6f6/proofs/TrialWatch.lean#L350-L405) vs [specs/PROOF-SPEC-V5-TRIAL-WATCH.md](review-workspace/specs/PROOF-SPEC-V5-TRIAL-WATCH.md)
  - **Issue:** The model omits core state-machine transitions and diverges from `PROOF-SPEC-V5-TRIAL-WATCH.md`: (1) `nextMode` never transitions `.trial` to `.adopted` or `.idle` on a terminal verdict (`lines 371-382`), never tracks `removedEver` / live-only re-entry (Spec R5/P1), and never calls `Band.bandPick` (Spec W1/W2/R2); (2) no multi-step trace theorems exist (no bounded termination T5/T6/W6, no watch firing/compliant-non-firing W3-W5/E3-E4, no `sums_bound` B1, no `oneInK_count` B2—most of the 27 theorems are 1-step unfoldings); (3) uses a different statistical test (`z=3`, strict sample-SE, paired-only, reversed sign) than the spec (`zStop=2.33`, `zAdopt=3.09`, non-strict population-SE, paired + split two-sample live tests).
  - **Why blocking:** Does not implement or verify the specified trial/watch lifecycle.
  - **Suggested fix:** Align with `PROOF-SPEC-V5-TRIAL-WATCH.md` (including trial promotion/rejection transitions, split live test, re-entry restriction, `Band` composition, and trace/bound theorems).

- **B7-3** — [verified/src/lib.rs:142-156](review-workspace/wt/trial-watch-v5-d6f6/verified/src/lib.rs#L142-L156), [371-467](review-workspace/wt/trial-watch-v5-d6f6/verified/src/lib.rs#L371-L467); [scripts/check_verus_sources.py](review-workspace/wt/trial-watch-v5-d6f6/scripts/check_verus_sources.py)
  - **Issue:** (1) `verified/src/lib.rs` contains only **one** executable function (`clearly_better_i`, `lines 405-467`, with narrow bounds `|sum| ≤ 10^6`, no `clearly_worse_i`, `push`, `judge`, or `step`); (2) `step_phase` (`lines 142-156`) is an identity no-op on `Trial` and `Adopted`, making `later_period_same_thresholds` (`lines 385-396`) vacuous with respect to watch periods; (3) [`cooling_blocks_point`](review-workspace/wt/trial-watch-v5-d6f6/verified/src/lib.rs#L371-L383) hardcodes `contested = false, seen = 0, live_every = 10, cooling_len = 1` instead of universally quantifying them; (4) `verified/` collides with PR #2's `band_core` crate path; (5) inherits **B2-2** (`check_verus_sources.py`) and **B1-1** (`check_lean_sources.py`), with no Lean-vs-Rust differential test.
  - **Why blocking:** Verus side does not verify an executable trial/watch module, has weakened spec lemmas, and conflicts with PR #2's crate layout.
  - **Suggested fix:** Implement executable `Sums::push`, `clearly_worse_i`, `Trial::step`, and `Period::step` in a separate crate (e.g., `verified/trial_watch/`), quantify all parameters in proof lemmas, add a Lean-vs-Rust differential test, and fix both source scanners.

### Should-fix

- [proofs/AuditCmd.lean:35-44, 64](review-workspace/wt/trial-watch-v5-d6f6/proofs/AuditCmd.lean#L35-L44): `genuineCtorIdxImpl` checks `!info.isUnsafe` on the parent inductive (better than PR #4/#5) but does not check `info matches .defnInfo _` on `n` itself.

### Nits

- [.github/workflows/lean.yml:44](review-workspace/wt/trial-watch-v5-d6f6/.github/workflows/lean.yml#L44): Step name still says `"Audit axioms of every Band declaration"` though it audits `TrialWatch` too.

### Answers to (a)-(d)

- **(a)** Docs accurately disclose Q1–Q12 assumptions and missing `moment_*_nonneg` in Verus, but `TrialWatch.lean` fails to preserve `total'` in `.adopted` (**B7-1**), `verified/src/lib.rs` drops quantifiers in `cooling_blocks_point` and stubs out `step_phase` (**B7-3**), and the model misses core V5 spec requirements (**B7-2**).
- **(b)** Inherits **B1-1** and **B2-2**; no Lean-vs-Rust differential test; `verified/src/lib.rs` itself uses no Verus trust escapes (`rlimit(50)` at `line 182` only raises solver budget), and `TrialWatch.lean`'s `grind` calls are standard kernel-checked tactics.
- **(c)** `docs/proofs/V5-trial-watch.md:7, 71` properly label `zcheck` as a test, not a proof. (Could not inspect `zcheck/tests/`—see Cross-cutting issues.)
- **(d)** N/A (PR #5 only).

---

## Cross-cutting issues

1. **Source-scanner TCB weaknesses across the whole stack:** `scripts/check_lean_sources.py` (**B1-1**) is identical across PRs #1, #2, #4, #5, #7; `scripts/check_verus_sources.py` (**B2-2**) is identical across PRs #2 and #7. Fix both once on the base branch before restacking.
2. **Audit and repository-layout drift:** `proofs/AuditCmd.lean` has diverged into three incompatible variants across PRs #1/#2, #4/#5, and #7, and diff-test executables (`WeightsDiff`, `CheckDiff`) are excluded from environment auditing due to top-level `main` collisions (moving their logic into library modules or making `AuditCmd` check each exe would close that cleanly). PRs #2 (`band_core`) and #7 (`trial_watch`) both claim `verified/`, and PRs #1/#4/#5 pin Rust `1.83.0` while PRs #2/#7 require `1.99.1` (for `vstd`/edition 2024).
3. **Disconnected proof modules & Rust–Lean gap:** `Band`, `Weights`, and `TrialWatch` do not compose (no Lean proof that `checkOk t` implies `Band.inI64 (t.score f)` for `bandPickSat_eq_bandPick`, and `TrialWatch` does not invoke `Band.bandPick`). Only PR #2 verifies shipped Rust (`band_core`); V3 (`from_scorer`), V2 (`Checker::check`/`diff`), and V5 (`Trial`/`Watch`) remain unverified in Rust.
4. **Items not checked (read-only headless limits):** No shell commands or builds were run, so `lake build`, `cargo verus verify`, `cargo test`, and differential binaries were not executed locally, and GitHub Actions logs for PRs #2/#4/#5/#7 were not checked. Without a directory-listing tool, `wt/trial-watch-v5-d6f6/zcheck/tests/` could not be listed (only `zcheck/src/lib.rs` was inspected, which contains no `#[test]` functions).
