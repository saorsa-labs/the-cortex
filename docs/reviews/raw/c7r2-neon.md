MERGE: NO

B7-6, the rebase onto `main` (`e2e4067`), all 33 V5 statements, and the Verus module are in good shape, and should-fixes 5–6 are cleanly closed. However, PR #7's edits to the shared TCB in `trusted/ReplayCheck.lean` weaken two existing replay-gate checks (`implemented_by` and `unsafe` axiom auditing) relative to `main`, and `docs/proofs/V5-trial-watch.md:73` makes a false claim about the helper's axiom audit.

---

## Blocking issues

### BLOCKING B7-7: `implemented_by` / `unsafe` allowance in `trusted/ReplayCheck.lean` weakens the `.olean` gate on `Spec.olean` and any module with a `ctorIdx`

In [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L197-L208) and [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L415-L460), PR #7 replaced `main`'s unconditional rejection of `implementedByAttr` entries with a per-constant check using `compilerCtorIdx` and `sawImplAttr && !ctorImpl`. That introduces three concrete gaps in the replay gate:

1. **`$art/Spec.olean` `implemented_by` check is shadowed by `$spec/Spec.olean`:** [lean.yml](review-workspace/wt/pr7-aab79dc/.github/workflows/lean.yml#L164) sets `LEAN_PATH="$sysroot:$trust:$spec:$art"`. When `ReplayCheck` inspects `modName == Spec`, [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L439-L440) runs `importModulesCore #[{module := modName}]`, which resolves `Spec` to the replay job's freshly compiled `$spec/Spec.olean`, **not** the artifact's `$art/Spec.olean`. Because `$spec/Spec.olean` has 7 legitimate `ctorIdx` constants (`Measure`, `Arm`, `Verdict`, `PeriodOutcome`, `TrialMode`, `Phase`, `Event`), `ctorImpl` becomes `true` while `Compiler.getImplementedBy? loaded ci.name` inspects `$spec/Spec.olean` rather than `$art/Spec.olean`. Any `implemented_by` planted in `$art/Spec.olean` (even on `Band.bandPick`, `TrialWatch.trialStep`, or a newly added constant; `ConstantInfo` equality in `packageCone` does not see environment extensions) is silently accepted.
2. **Planted / cross-module `implementedByAttr` bypass on any module with a `ctorIdx`:** For any module defining at least one multi-constructor `inductive` (now permitted by [syntax-kinds.txt](review-workspace/wt/pr7-aab79dc/trusted/syntax-kinds.txt#L20)), `ctorImpl` becomes `true` on that inductive's `ctorIdx`, and the loop at [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L443-L453) only iterates over `ci in data.constants`. Any additional `implementedByAttr` entry in `data.entries` targeting a constant outside `data.constants` (e.g. an imported `Spec` or `Init` declaration — the exact attack guarded by the `plant` fixture in [test_replay_fixtures.sh](review-workspace/wt/pr7-aab79dc/scripts/test_replay_fixtures.sh#L95-L110)) is never checked and passes because `sawImplAttr && !ctorImpl` is `false`.
3. **`compilerCtorIdx` is still looser than the compiler's `T.ctorIdx` / `T.ctorIdx._impl` pair:**
   - [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L200-L204) does not verify that the parent `T` is an `.inductInfo` in `table`.
   - [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L444-L446) only checks `(Compiler.getImplementedBy? loaded ci.name).isSome`, not that the target equals `some (ci.name ++ `_impl)`. It also accepts `implemented_by` on `T.ctorIdx._impl` itself and folds `isExtern` into `marked && compilerCtorIdx` (relying solely on `attrEntry` at line 421 to catch `extern`).
   - [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L458) allows `T.ctorIdx` itself (not only `T.ctorIdx._impl`) to be `unsafe` or `partial`.

*(Note: an adversarial proof file passing `ParseCheck.lean` cannot write `@[implemented_by]`, `unsafe`, or `partial`, so this does not break source-level soundness of PR #7's proofs. It weakens the independent `.olean` replay TCB that `ReplayCheck.lean` and `test_replay_fixtures.sh` enforce.)*

**Fix:** Inspect every `implementedByAttr` entry of the module loaded from `path` (without `$spec` shadowing `$art/Spec.olean`), require every entry to be `(T.ctorIdx, T.ctorIdx._impl)` where `T` is an `.inductInfo` in `table`, and permit `unsafe` only on `T.ctorIdx._impl` (never `partial`, never `T.ctorIdx` itself, and never `isExtern`).

### BLOCKING B7-8: Axiom audit is silently skipped for `unsafe` `ctorIdx._impl`, contradicting `docs/proofs/V5-trial-watch.md:73`

At [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L482-L486):
```lean
let axs :=
  if (ci.isUnsafe || ci.isPartial) && genuineAux table ci then
    auxAxioms env allConsts ci
  else
    axiomsIn env ci.name
```
Because `Lean.Replay.replay` skips unsafe declarations (which is why [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L159-L160) defines `auxAxioms` and [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L294-L296) skips `ci.isUnsafe` in `kenv.find?`), `T.ctorIdx._impl` is **not in `env`**. Since `genuineAux table ci` is `false` for `T.ctorIdx._impl`, line 486 calls `axiomsIn env ci.name`, which looks up a missing constant and unconditionally returns `#[]` without inspecting `ci`'s type or value.

An `.olean` with `unsafe def TrialWatch.Evil.ctorIdx._impl : Nat := sorryAx Nat false` passes `ReplayCheck.lean` and logs `'TrialWatch.Evil.ctorIdx._impl' does not depend on any axioms`. This directly contradicts [V5-trial-watch.md](review-workspace/wt/pr7-aab79dc/docs/proofs/V5-trial-watch.md#L73) ("The audit still checks the helper's axioms. It depends on none.").

**Fix:** Route allowed `unsafe` `ctorIdx._impl` constants through `auxAxioms env allConsts ci` (and in [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L180), also recurse on any unsafe constant in `table`, not only `isUnsafeRecName?`).

---

## Should-fix issues

- **SHOULD-FIX S7-1 (`scripts/check_verus_sources.py:56-63`): `raw_string_end` always returns `None` for `br` and `cr` raw strings.**
  In [check_verus_sources.py](review-workspace/wt/pr7-aab79dc/scripts/check_verus_sources.py#L56-L63), when `text[j]` is `'b'` or `'c'` followed by `'r'`, line 59 increments `j += 1`, and then line 62 checks `if j > 0 and _ident_char(text[j - 1]): return None`. Because `text[j - 1]` is `'b'` or `'c'`, `_ident_char` is always `True`, so `br"..."` and `cr"..."` are never detected as raw strings. Consequently, valid Rust such as:
  ```rust
  let _ = br#"\"#;
  assume(false);
  // "
  ```
  falls into the ordinary string scanner at [check_verus_sources.py](review-workspace/wt/pr7-aab79dc/scripts/check_verus_sources.py#L130-L143), treats `\"` as an escaped quote, and blanks `assume(false);` through the comment's `"`.
  *(Non-blocking because [lib.rs](review-workspace/wt/pr7-aab79dc/verified-trial/src/lib.rs) has zero raw strings, block comments, or trust escapes and PR #2 will replace the regex scan with a `syn` AST scanner — though fixing line 62 to check `i` instead of `j` is a one-line fix for code added in this PR, and [test_verus_scan.py](review-workspace/wt/pr7-aab79dc/scripts/test_verus_scan.py) should cover `br#` / `cr#`.)*

- **SHOULD-FIX S7-2 (`scripts/test_replay_fixtures.sh:17-21, 52`): `BadImpl` never exercises the new per-constant `implemented_by` check.**
  In [test_replay_fixtures.sh](review-workspace/wt/pr7-aab79dc/scripts/test_replay_fixtures.sh#L17-L21), `real` and `implFace` are not in `namespace Band`, so `ReplayCheck.lean` sets `moduleFailed := true` at [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L428-L430), prints the expected needle via the early branch at [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L434-L435), and `continue`s before reaching lines 439–453. Put `BadImpl` inside `Band`, and add replay fixtures for: (i) a suffix-only `ofNat_ctorIdx` name, (ii) a module with both a valid 2-constructor inductive (`ctorIdx`) and an illegal/planted `implemented_by`, and (iii) an `unsafe` `ctorIdx._impl` referencing `sorryAx`.

---

## Nits

- **NIT:** [Statements.lean](review-workspace/wt/pr7-aab79dc/trusted/Statements.lean#L3-L25) and lines [81–113](review-workspace/wt/pr7-aab79dc/trusted/Statements.lean#L81-L113) omit the readable summaries and `-- theorem ...` comments that lines 3–25 and 29–80 provide for `Band`.
- **NIT:** [V1-band.md](review-workspace/wt/pr7-aab79dc/docs/proofs/V1-band.md#L3) still states "It rejects a repeated constant name", without noting the `main` exception across executable modules (`BandDiff`, `TrialWatchDiff`) in [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L472-L477).
- **NIT:** [README.md](review-workspace/wt/pr7-aab79dc/README.md#L7) says "The band model is `trusted/Spec.lean`" (it now also contains the V5 model), and [README.md](review-workspace/wt/pr7-aab79dc/README.md#L25) still invokes `leanchecker` with all modules (including `Band`) in a single process despite [lean.yml](review-workspace/wt/pr7-aab79dc/.github/workflows/lean.yml#L166-L175).
- **NIT:** [V5-trial-watch.md](review-workspace/wt/pr7-aab79dc/docs/proofs/V5-trial-watch.md#L51) summarizes R3 as "A tick before the end leaves the point in cooling", whereas `pointStep_cooling_holds` actually covers samples and `startTrial` too.
- **NIT:** In [gen_tw_streams.py](review-workspace/wt/pr7-aab79dc/tests/gen_tw_streams.py#L15), `emit([])` prints a blank line skipped by both [TrialWatchDiff.lean](review-workspace/wt/pr7-aab79dc/proofs/TrialWatchDiff.lean#L72) and [main.rs](review-workspace/wt/pr7-aab79dc/verified-trial/driver/src/main.rs#L70); adding e.g. `[(0, 0)] * 4100` would also exercise post-`Rejected`/`PeriodEnd` absorption in `twdiff`.

---

## Answers to Questions 1–5

1. **Is B7-6 closed?**
   - **Yes for theorem and model pinning:** All 33 names (26 spec theorems + 3 `Lawful` lemmas + 4 reachable-state lemmas) are listed in [required.txt](review-workspace/wt/pr7-aab79dc/trusted/required.txt#L27-L59) with matching elaborated types in [Statements.lean](review-workspace/wt/pr7-aab79dc/trusted/Statements.lean#L81-L113).
   - **Model definitions pinned:** All V5 model definitions were moved identically into [Spec.lean](review-workspace/wt/pr7-aab79dc/trusted/Spec.lean#L155-L498). Every definition referenced by the spec (`looks`, `lastLook`, `minAdopt`, `minOtherArm`, `zStop`, `zAdopt`, `Sums`, `pairedWorse`, `pairedBetter`, `splitWorse`, `splitBetter`, `Test`, `Test.Lawful`, `pairedTest`, `splitTrialTest`, `splitWatchTest`, `lookVerdict`, `trialStep`, `runTrial`, `watchFires`, `periodStep`, `runPeriod`, `Point`, `pointStep`, `pointDecide`, `Point.origin`, `Reachable` + constructors/recursors, `removedOnTrialLive`) is reachable in `packageCone` ([ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L88-L119), including `zAdopt`/`splitTrialTest`/`minOtherArm` via the pinned `*_lawful` theorems) and compared for `ConstantInfo` equality against the freshly compiled `$spec/Spec.olean`. (Only the unused helper `Paired.get` at [Spec.lean](review-workspace/wt/pr7-aab79dc/trusted/Spec.lean#L213) is outside the cone.)
   - **`TrialWatch.olean` required & fixtures fail for the right reason:** [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L382-L386) and [L521–L523](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L521-L523) require `TrialWatch.olean` with non-zero declarations. [test_replay_fixtures.sh](review-workspace/wt/pr7-aab79dc/scripts/test_replay_fixtures.sh#L134-L153) verifies both `TrialWatch olean is missing` (after removing `TrialWatch.olean` and `TrialWatchDiff.olean`) and `TrialWatch.pointDecide_band: replayed type differs from the pinned statement` (with `TrialWatch.pointDecide_band : True := trivial`).
   - **Docs and PR body:** Both accurately enumerate all 33 pinned names and the pinned `Spec.lean` model ([V5-trial-watch.md](review-workspace/wt/pr7-aab79dc/docs/proofs/V5-trial-watch.md#L63-L71)), **except** [V5-trial-watch.md](review-workspace/wt/pr7-aab79dc/docs/proofs/V5-trial-watch.md#L73) falsely claims the helper's axioms are checked (B7-8).

2. **Are should-fixes 3–6 closed?**
   - **#3 (tighten `ctorIdx` allowance):** **Incomplete / regressed** — [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean#L200-L204) tightened the suffix match to exact `"ctorIdx"` / `"ctorIdx._impl"`, but the surrounding logic has the blocking gaps B7-7 and B7-8 plus fixture blind spot S7-2.
   - **#4 (Verus scan):** **Mostly closed, with one bug** — [check_verus_sources.py](review-workspace/wt/pr7-aab79dc/scripts/check_verus_sources.py#L23-L75) and [test_verus_scan.py](review-workspace/wt/pr7-aab79dc/scripts/test_verus_scan.py#L1-L50) (wired in [lean.yml](review-workspace/wt/pr7-aab79dc/.github/workflows/lean.yml#L71-L74)) cover `axiom`, `#[verifier(external*)]`, and `r"..."`/`r#"..."#`, but `br`/`cr` raw strings are broken by S7-1 ([check_verus_sources.py](review-workspace/wt/pr7-aab79dc/scripts/check_verus_sources.py#L56-L63)). Does not affect PR #7's clean crate [lib.rs](review-workspace/wt/pr7-aab79dc/verified-trial/src/lib.rs).
   - **#5 (`twdiff` coverage):** **Closed** — [gen_tw_streams.py](review-workspace/wt/pr7-aab79dc/tests/gen_tw_streams.py#L23-L26) adds `[(0, 0)] * 200` (running past look 128) and `[(0, 0)] * 4096` (`Rejected` and `PeriodEnd` at 4,096), documented as a test in [V5-trial-watch.md](review-workspace/wt/pr7-aab79dc/docs/proofs/V5-trial-watch.md#L89).
   - **#6 (W4 hypothesis on `splitWatchTest`):** **Closed** — documented why the stronger hypothesis is kept in [TrialWatch.lean](review-workspace/wt/pr7-aab79dc/proofs/TrialWatch.lean#L307-L317), [V5-trial-watch.md](review-workspace/wt/pr7-aab79dc/docs/proofs/V5-trial-watch.md#L45), and the PR body.

3. **Are any pinned statements vacuous or mismatched, and is reachable-state R5 genuinely about reachable states?**
   - **None are vacuous or mismatched.** The ~350 lines moved from `proofs/TrialWatch.lean` to [Spec.lean](review-workspace/wt/pr7-aab79dc/trusted/Spec.lean#L155-L498) are identical in meaning; replacing `(by omega)` with an explicit `Nat.lt_of_lt_of_le` proof term in `runPeriod_fires_by_look` ([TrialWatch.lean](review-workspace/wt/pr7-aab79dc/proofs/TrialWatch.lean#L467)) preserves the exact statement while making it pinnable.
   - **Reachable-state R5 is genuine:** `Point.origin` (`⟨.fixedOnly, [], 0⟩`), `Reachable` (inductive closure of `pointStep` from `Point.origin`), and `removedOnTrialLive` are all pinned in [Spec.lean](review-workspace/wt/pr7-aab79dc/trusted/Spec.lean#L484-L496). `reachable_removed_on_trial_live` ([TrialWatch.lean](review-workspace/wt/pr7-aab79dc/proofs/TrialWatch.lean#L1042-L1049)) proves that no reachable point has a removed policy on a copies trial, and `pointStep_reentry_live_reachable` ([TrialWatch.lean](review-workspace/wt/pr7-aab79dc/proofs/TrialWatch.lean#L1054-L1069)) drops `hfresh` on reachable states with clearly satisfiable premises (adopt a copies trial → remove → lift cooling → start live trial).

4. **Are the `trusted/` edits safe against an adversarial proof file?**
   - [ParseCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ParseCheck.lean), [syntax-kinds.txt](review-workspace/wt/pr7-aab79dc/trusted/syntax-kinds.txt), [Spec.lean](review-workspace/wt/pr7-aab79dc/trusted/Spec.lean), [Statements.lean](review-workspace/wt/pr7-aab79dc/trusted/Statements.lean), and [required.txt](review-workspace/wt/pr7-aab79dc/trusted/required.txt) are safe: all new syntax kinds (`inductive`, `ctor`, `grind`, `letrec`, `calc`, `allGoals`, `simpAll`, `tacticTry_`, operators, etc.) are kernel-checked; `ParseCheck` still blocks attributes, `unsafe`, `partial`, `native_decide`, `configItem`, `set_option`, `open scoped`, and metaprogramming, so an adversarial **source** file cannot exploit the `ReplayCheck` gaps.
   - [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean) is **not** safe against crafted `.olean`s because of B7-7 and B7-8.

5. **Is any gate weakened anywhere?**
   - Workflow ([lean.yml](review-workspace/wt/pr7-aab79dc/.github/workflows/lean.yml), including `main`'s `mapfile` / `< /dev/null` / count-checked `leanchecker` loop at lines 175–211), [check_lakefile.py](review-workspace/wt/pr7-aab79dc/scripts/check_lakefile.py), [lakefile.toml](review-workspace/wt/pr7-aab79dc/lakefile.toml), [check_artifact.py](review-workspace/wt/pr7-aab79dc/scripts/check_artifact.py), [check_axioms.py](review-workspace/wt/pr7-aab79dc/scripts/check_axioms.py), and [check_lean_sources.py](review-workspace/wt/pr7-aab79dc/scripts/check_lean_sources.py) are **not** weakened.
   - [ReplayCheck.lean](review-workspace/wt/pr7-aab79dc/trusted/ReplayCheck.lean) **is** weakened relative to `main` (`e2e4067`) by B7-7 (`implementedByAttr` check bypassed on `$art/Spec.olean` and on any module with a `ctorIdx`) and B7-8 (axiom audit skipped on `unsafe` `ctorIdx._impl`).
