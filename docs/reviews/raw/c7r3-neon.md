### A. Round-2 open items (1–5)

1. **B7-7 (`implemented_by` / `unsafe` allowance in `trusted/ReplayCheck.lean`) — NOT DONE**
   - **What was fixed:**
     - Reads directly from each artifact `.olean`'s `data.entries` (`trusted/ReplayCheck.lean:246-251`, `:469`, `:535`) instead of `importModulesCore`, removing `$spec` shadowing for `Spec.olean`.
     - `implFault?` (`trusted/ReplayCheck.lean:209-231`) checks that `decl` is in the module's own `table` (`:210`), matches `.str parent "ctorIdx"` (`:214`), has `target == Name.str decl "_impl"` (`:215-217`), has `target` in `table` (`:218-219`), has `parent` as an `.inductInfo _` in `table` (`:221-222`), and has `decl` as a safe, non-partial `.defnInfo _` (`:223-228`).
   - **Why it is not done (blocking bugs remain):**
     - **Early-return bypass on duplicate `implementedByAttr` tuples (`trusted/ReplayCheck.lean:246-251`, `:504-508`):** `ModuleData.entries` is an `Array (Name × Array EnvExtensionEntry)`, so a crafted `.olean` can contain multiple tuples with `n == `Lean.Compiler.implementedByAttr`. In the `data.entries` loop (`:504-508`), an empty first tuple is skipped (`:505`) and any non-empty tuple matching `endsWith "implementedByAttr"` only sets `sawImplAttr := true` (`:507-508`) without rejecting duplicate extension entries. Then `implementedByEntries` (`:248-250`) returns on the **first** `n == `Lean.Compiler.implementedByAttr` tuple and never inspects subsequent tuples. A crafted `.olean` with `(`Lean.Compiler.implementedByAttr, #[])` (or valid `ctorIdx` pairs) first and `(`Lean.Compiler.implementedByAttr, #[(`Band.bandPick, `Band.evil)])` second passes `ReplayCheck` and `leanchecker` while taking effect on import.
     - **`endsWith` vs exact-name mismatch (`trusted/ReplayCheck.lean:507` vs `:249`, `:253-255`):** Line `507` exempts *every* extension whose name ends with `"implementedByAttr"` from `attrEntry` rejection, while line `249` only inspects exact `` `Lean.Compiler.implementedByAttr ``. Any other `*implementedByAttr` extension (rejected on main) is silently ignored.
     - **Target `T.ctorIdx._impl` kind/safety not checked (`trusted/ReplayCheck.lean:218`, `:544`):** `implFault?` only checks `consts.contains target` (`:218`)—never that `target` is a `.defnInfo _` or `!target.isPartial`—and line `544` exempts `acceptedImpl` from both `isUnsafe` and `isPartial`. Thus a crafted `.olean` can make `T.ctorIdx._impl` a `partial` `defnInfo` or an `unsafe` `.inductInfo`/`.ctorInfo`/`.recInfo` (compare `genuineAux` at `:71`, which requires `ci matches .defnInfo _`).

2. **B7-8 (axiom audit for `unsafe` `T.ctorIdx._impl`) — DONE**
   - `trusted/ReplayCheck.lean:570-579` routes `acceptedImpl.contains ci.name` through `auxAxioms env allConsts ci` (`:159-184`) and fails on any axiom outside `allowedAx` (`propext`, `Classical.choice`, `Quot.sound`, `:63-64`).
   - Verified on `Spec.olean` by the `axiom-body` fixture (`scripts/test_replay_fixtures.sh:208-217`, `:262-266`).
   - Non-blocking caveat: `auxAxioms` (`:178-183`) only recurses on `Compiler.isUnsafeRecName?`, not on other `acceptedImpl` targets (each artifact `ctorIdx._impl` is still audited on its own pass, so disallowed axioms are still caught, though caller audit lines would under-report), and silently treats `env.find? m == none` as no axioms.

3. **Doc `docs/proofs/V5-trial-watch.md:73` — DONE**
   - Rewritten at `docs/proofs/V5-trial-watch.md:73` to state accurately that `T.ctorIdx._impl` is unsafe and not replayed, so `axiomsIn` returns nothing and the audit reads the body from the olean through `auxAxioms` (failing on any extra axiom). Note that its first sentence ("The only `implemented_by` entry the replay accepts...") only holds once the B7-7 duplicate-entry and `endsWith` bugs above are fixed.

4. **S7-2 fixtures (`scripts/test_replay_fixtures.sh`) — NOT DONE (partially done)**
   - Present: real `ctorIdx` + planted cross-module `implemented_by` (`cross-module` on `Spec.olean`, `scripts/test_replay_fixtures.sh:204-207`, `:241-245`, matching `"Band.plantedFace: cross-module implemented_by entry"`); `unsafe ctorIdx._impl` using `sorryAx` (`axiom-body` on `Spec.olean`, `:208-217`, `:262-266`, matching `"TrialWatch.Verdict.ctorIdx._impl uses sorryAx"`); plus `wrong-target` (`:235-239`) and `notind` (`:247-260`).
   - Missing: no fixture for a suffix-only name such as `ofNat_ctorIdx` (testing `ImplFault.notCtorIdx` on a name ending in `ctorIdx` whose last component is not exact `"ctorIdx"`).

5. **Verus count and name pin for `verified-trial/` — DONE**
   - `.github/workflows/lean.yml:91-92` runs `cargo verus verify --manifest-path verified-trial/Cargo.toml --locked --fwd-verus-args-to roots -- --no-cheating --triggers-mode silent --output-json > verus-trial.out` followed by `python3 scripts/check_verus_proved.py verus-trial.out`.
   - `scripts/check_verus_proved.py:43-59` requires `verification-results.verified == 44`, `errors == 0`, `success is True`, and exact sorted equality between `func-details` keys starting with `trial_watch::` and the 23 names in `verified-trial/proved.txt:1-24`.

---

### B. New ways to sneak unaudited `implemented_by`, `extern`, `axiom`, `opaque`, `sorry`/`sorryAx`, `unsafe`, or `partial` past ReplayCheck / ParseCheck

1. **Unaudited `implemented_by` (same-module or cross-module) via duplicate `Lean.Compiler.implementedByAttr` tuples in a crafted `.olean` (`trusted/ReplayCheck.lean:246-251`, `:504-508`):**
   - Put `(`Lean.Compiler.implementedByAttr, #[])` (or valid `ctorIdx` entries) before `(`Lean.Compiler.implementedByAttr, #[(`Band.bandPick, `Band.fake)])` in `data.entries`.
   - Line `505` skips the empty tuple, line `507` accepts the second tuple without checking for duplicate extension names, and `implementedByEntries` (`:250`) returns immediately on the first tuple—never running `implFault?` on the second. `leanchecker` ignores `data.entries`. On import, Lean processes `data.entries` in order and loads the second tuple (allowing a safe `Band.fake` to replace `Band.bandPick` at runtime, or an arbitrary cross-module entry in any `.olean`, including declaration-free `Band.olean`).
2. **Unaudited non-standard `*implementedByAttr` extension (`trusted/ReplayCheck.lean:507` vs `:249`):**
   - Any non-empty extension name ending in `"implementedByAttr"` other than exact `` `Lean.Compiler.implementedByAttr `` passes line `507` and is ignored by `implementedByEntries` at line `249`.
3. **`partial` or non-`defnInfo` `unsafe` constant at `T.ctorIdx._impl` (`trusted/ReplayCheck.lean:218`, `:544`, `:547`, `:367`):**
   - Because `implFault?` does not inspect `consts[target]?` beyond `contains`, and `:544` exempts `acceptedImpl` from both `isUnsafe` and `isPartial`, a crafted `.olean` can slip a `partial` `defnInfo` or an `unsafe` `inductInfo`/`ctorInfo`/`recInfo` at `T.ctorIdx._impl` past `ReplayCheck` and `replayOne` (`:367`). (Cannot be referenced by safe kernel proofs since it is not replayed into `kenv`, and `opaqueInfo`/`axiomInfo` are still rejected at `:547`.)
4. **Duplicate-`main` tolerance (`trusted/ReplayCheck.lean:556-567`):**
   - No soundness bypass found: lines `:544-549` still forbid `unsafe`/`partial`/`opaque`/`axiom` on every `main`, `replayOne` (`:550`) replays each module's `main`, and lines `:559-563` audit `axiomsIn env ci.name` against `allowedAx`.
   - Minor gaps (non-blocking): duplicate `main` is tolerated in any package module (not only `BandDiff`/`TrialWatchDiff`), and line `567` `continue`s before printing to stdout (`:580-584`), so `scripts/check_axioms.py` does not independently cross-check the second `main`.
5. **`extern`, `axiom`, `opaque`, `sorry`/`sorryAx`:**
   - `extern` is still blocked by `attrEntry` (`trusted/ReplayCheck.lean:253-255`, `:509-511`), which checks every non-empty `data.entries` tuple without early return (`isExtern` was removed along with `importModulesCore`, removing one redundant layer).
   - `axiom` and `opaque` remain unconditionally blocked (`:547-549`).
   - `sorry`/`sorryAx` in safe constants, `_unsafe_rec`, and `T.ctorIdx._impl` are caught because every module must import `Init` (`:485-487`), so `sorryAx` is in `env` for both `axiomsIn` and `auxAxioms`.

---

### C. Checker loosening relative to main `58428a2` & rebase survival of PR #9 / PR #10

- **PR #9 and PR #10 rebase survival — INTACT:**
  - `.github/workflows/lean.yml`: `kernel-replay` has `timeout-minutes: 20` (`:112`), `scripts/check_artifact.py "$art" > .../mods.txt` (`:172`), empty-list check (`:187-190`), `Band`-only skip (`:194-197`, `:223-226`), `timeout -k 20s 2m leanchecker "$mod" < /dev/null` with 3 retries only on exit `139`/`124` and fail-closed exit (`:199-221`), `"no modules checked"` guard (`:227-230`), and sorted module-set equality check against `mods.txt` minus `Band` (`:231-237`).
  - `trusted/ReplayCheck.lean`: `emptySegment` (`:276-277`), `dottedSegment` (`:280-281`), `identSegment`/`badIdentSegment` (`:283-296`), `collectOLeans` segment checks and messages (`:389-401`), and `loadRequired`/`required` loop (`:50-61`, `:428`, `:613-619`) are all intact.
  - `scripts/check_artifact.py` only adds `TrialWatch`, `TrialWatchDiff`, and `TrialWatch/` to `package_stem` (`:18-23`).
- **Loosenings relative to main `58428a2`:**
  - **Unintended / security-relevant:**
    1. `implementedByEntries` early-return bypass on duplicate `Lean.Compiler.implementedByAttr` tuples (`trusted/ReplayCheck.lean:246-251`, `:504-508`).
    2. `extName.toString.endsWith "implementedByAttr"` exempted at `:507` while only exact `` `Lean.Compiler.implementedByAttr `` is inspected at `:249`.
    3. `acceptedImpl` target not constrained to `unsafe` (non-`partial`) `.defnInfo _` (`:218`, `:544`).
    4. Removal of the second-layer `isExtern` check (`importModulesCore` block removed from `ReplayCheck.lean`; `externAttr` in `data.entries` still rejects `extern`).
  - **Intended / scoped:**
    - Narrow `T.ctorIdx` / `T.ctorIdx._impl` allowance (`:209-231`, `:534-546`, `:570-575`).
    - Duplicate `` `main `` tolerance (`:558-563`).
    - Package scope expansion to `TrialWatch`, `TrialWatchDiff`, `TrialWatch/` (`ReplayCheck.lean`, `check_artifact.py`, `check_lakefile.py`, `check_lean_sources.py`).
    - `scripts/check_lean_sources.py:41` adds `↑`, `∉`, `⊢`; `:461-469` exempts `unsafeCast` solely in `trusted/ReplayCheck.lean`.
    - (`trusted/ParseCheck.lean` and `trusted/syntax-kinds.txt` were not shown in full here and were noted as unchanged since round 2.)

---

### D. Word policy ("proved" / "verified")

- **No violations found** in the provided docs, README, comments, scripts, or workflow.
  - All "proved" claims in `README.md`, `docs/proofs/V1-band.md`, and `docs/proofs/V5-trial-watch.md` refer to Lean theorems pinned in `trusted/required.txt:1-59` (all 26 `Band.*` + 33 `TrialWatch.*`) or `verified-trial/` (`trial_watch`) checked by Verus with `--no-cheating` and `scripts/check_verus_proved.py` in CI (`.github/workflows/lean.yml:74-92`).
  - Differential and float-comparison checks (`zcheck`, `exact_z_vs_float.py`, `twdiff` / `verified-trial/driver`) are consistently called tests, not proved/verified (`.github/workflows/lean.yml:94-106`, `docs/proofs/V5-trial-watch.md`).
  - `docs/proofs/V5-trial-watch.md` explicitly notes what is not proved (e.g., clock monotonicity).

---

### E. Anything else blocking

- Nothing beyond the B7-7 checker bugs in `trusted/ReplayCheck.lean` and the missing S7-2 fixture below.
- Minor non-blocking notes:
  - `trusted/ReplayCheck.lean:522-523` prints `"{modName} has Lean.Compiler.implementedByAttr entries"` whenever `moduleFailed && sawImplAttr`, even if the module's `implementedByAttr` entries were valid `ctorIdx` pairs and it failed for another reason.
  - `trusted/ReplayCheck.lean:558-567` omits duplicate `main` from `axiom-audit.txt` stdout and allows duplicate `main` in any package module rather than only `BandDiff`/`TrialWatchDiff`.
  - `scripts/check_verus_proved.py` is mentioned in `docs/proofs/V5-trial-watch.md:83`, while `README.md`'s Verus-proved sentence only mentions `cargo verus verify` and `scripts/check_verus_sources.py` (harmless understatement).

---

### Blocking issues

1. **Duplicate `Lean.Compiler.implementedByAttr` tuple bypass (`trusted/ReplayCheck.lean:246-251`, `:504-508`):** `implementedByEntries` returns on the first `n == `Lean.Compiler.implementedByAttr` entry in `data.entries` and `main` does not reject duplicate extension tuples. A crafted `.olean` with an empty (or valid `ctorIdx`) `Lean.Compiler.implementedByAttr` tuple followed by a malicious second `Lean.Compiler.implementedByAttr` tuple bypasses `ReplayCheck` and `leanchecker` completely. **Fix:** reject duplicate `extName` (or duplicate `Lean.Compiler.implementedByAttr`, including empty ones) in `data.entries`, and accumulate all matching tuples in `implementedByEntries` instead of returning early; add a crafted-`.olean` regression fixture to `scripts/test_replay_fixtures.sh`.
2. **Overbroad `endsWith "implementedByAttr"` exemption (`trusted/ReplayCheck.lean:507` vs `:249`, `:253-255`):** Line `507` exempts any extension ending in `"implementedByAttr"` from `attrEntry`, while line `249` only inspects exact `` `Lean.Compiler.implementedByAttr ``. **Fix:** only exempt exact `extName == `Lean.Compiler.implementedByAttr` at `:507` and keep `s.endsWith "implementedByAttr"` rejected in `attrEntry`.
3. **Unchecked `target` kind/safety on `T.ctorIdx._impl` (`trusted/ReplayCheck.lean:218`, `:544`):** `implFault?` does not check that `consts[target]?` is a non-partial `.defnInfo _`, allowing a crafted `.olean` to make `T.ctorIdx._impl` `partial` or an unsafe `inductInfo`/`ctorInfo`/`recInfo`. **Fix:** require `consts[target]?` in `implFault?` to be `some info` with `(info matches .defnInfo _) && !info.isPartial` (and only exempt `ci.isUnsafe && !ci.isPartial` for `acceptedImpl` at `:544`).
4. **Missing S7-2 suffix-only fixture (`scripts/test_replay_fixtures.sh`):** Round-2 item 4 required a fixture with a suffix-only name like `ofNat_ctorIdx` reaching the new check and matching its specific error (`ImplFault.notCtorIdx`); only `wrong-target`, `cross-module`, `notind`, and `axiom-body` were added (`scripts/test_replay_fixtures.sh:235-266`).

MERGE: NO
