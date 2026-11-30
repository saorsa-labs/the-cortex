# Round 3 review: PR #7 at 55095ac

I worked from the supplied text only and ran nothing. There is no Lean toolchain source on this machine, so the importer behaviour behind B7-9 below is from my memory of `Lean/Environment.lean` and needs a fixture to confirm.

## A. Round-2 items

| Item | Status | Evidence |
|---|---|---|
| 1. B7-7 exact allowance | **Mostly done; one hole (B7-9)** | see below |
| 2. B7-8 axiom audit of `_impl` | **DONE** | `trusted/ReplayCheck.lean:570-579` |
| 3. Doc line 73 | **DONE** | `docs/proofs/V5-trial-watch.md:73` |
| 4. S7-2 fixtures | **NOT DONE (2 of 3)** | `scripts/test_replay_fixtures.sh` hunk `+158..` |
| 5. Verus count | **DONE** | `.github/workflows/lean.yml:91-92`, `scripts/check_verus_proved.py`, `verified-trial/proved.txt` |

**Item 1.**
- **(a) Shadowing: fixed.** Entries come from `data`, read by path from the artifact directory (`ReplayCheck.lean:469`, `:535`, `:246-251`). The `importModulesCore #[{module := modName}]` lookup is gone.
- **(b) Cross-module: fixed.** `implFault?` rejects a `decl` that is not in the module's own table (`:210-211`) and a target that is not in it (`:218-219`). The table is built from `data.constants` only (`:531-533`).
- **(c) Shape: fixed.**
  - The last component must be exactly `"ctorIdx"` (`:214`).
  - The target must equal `decl ++ "_impl"` (`:215-217`).
  - The parent must be `.inductInfo` (`:221-222`).
  - The face must be a safe, non-partial `defnInfo` (`:225-226`).
  - `unsafe` is tolerated only for names in `acceptedImpl`, which holds only accepted targets (`:538`, `:544`).
  - An opaque or axiom `_impl` is still rejected (`:547`).
- **Hole:** `implementedByEntries` returns the first array named `Lean.Compiler.implementedByAttr` and stops (`:248-250`). That is not "every entry"; see B7-9.

**Item 2.** Accepted `_impl` names go through `auxAxioms env allConsts ci` (`:571-573`), which reads the body from the olean (`:175-183`) and applies `allowedAx` (`:576-579`). The `axiom-body` fixture expects `TrialWatch.Verdict.ctorIdx._impl uses sorryAx`, and CI is green with fixtures run at `lean.yml:243`.

**Item 3.** The reworded paragraph matches the code: same-module inductive, exact target, artifact entries, `auxAxioms`. The sentence "The only `implemented_by` entry the replay accepts…" becomes fully true once B7-9 is closed.

**Item 4.**
- **Present:** cross-module plant into a module with real `ctorIdx` entries (`Band.plantedFace: cross-module implemented_by entry`), and the `sorryAx` body.
- **Present, not asked for:** wrong-target, parent-not-inductive, dropped theorem, weakened theorem, missing `TrialWatch`.
- **Missing:** the suffix-only name (`ofNat_ctorIdx`). No fixture reaches the `.notCtorIdx` branch (`:231`, message at `:236`), and none reaches `.unsafeFace` (`:226`). The code handles the suffix case correctly by structural match; only the test is absent.

**Item 5.** The script requires `verified == 44`, `errors == 0`, `success is True`, and the sorted `trial_watch::` keys of `func-details` to equal the 23 pinned names. It fails closed on missing or malformed JSON. The names prove presence, not per-function status; the pinned count and zero errors cover that.

## B. New ways past the checker

**B7-9: repeated extension entry in a crafted olean.** `data.entries` is an array of `(Name, Array EnvExtensionEntry)` and nothing stops a name appearing twice.
- **Attack:** an olean carries `[(implementedByAttr, #[]), (implementedByAttr, #[(Band.f, Band.evil)])]`, or a valid `ctorIdx` array first and a planted one second.
- **Why it passes:** line `:505` skips the empty one, line `:507` only sets `sawImplAttr`, and `implementedByEntries` returns the first array, so `implFault?` never sees the plant.
- **Why it takes effect:** as I recall, Lean's `setImportedEntries` does `importedEntries.set! modIdx entries` per pair, so the last array wins and a downstream import sees the planted edge.
- **Regression:** main rejected this, because any non-empty `…implementedByAttr` array failed via `attrEntry`.
- **Fix:** check every array whose name matches (or reject a repeated extension name outright), and add a mutate-mode fixture.
- **Impact:** limited to compiled behaviour; kernel-checked theorems are unaffected. It is the same class as B7-7(b), which was treated as blocking.

**Smaller observations, not blocking:**
- **Name mismatch.** Line `:507` matches by `endsWith "implementedByAttr"` and line `:249` by exact name. A non-empty array under another name with that suffix is now neither rejected nor checked (main rejected it). Lean would not load it, so it is harmless, but the B7-9 fix should make the two agree.
- **Lost redundancy.** Main's second check through the loaded environment (`getImplementedBy?`, `isExtern`) is removed. Extern is still covered by the entry-name check (`:509`) and `exportAttr` by `:193`.
- **`_impl` body shape.** An accepted `_impl` body is only axiom-audited, not compared with the compiler's canonical form. It is unsafe code that no theorem can depend on, so this is acceptable.
- **Duplicate `main`.** The repeat still passes the unsafe/partial/opaque/axiom checks (`:543-549`), the replay (`:550`) and an axiom audit (`:558-563`). `main` cannot enter `acceptedImpl`, and `seen` still rejects every other duplicate, including a second `_impl` of the same name. No hole found.
- **`allConsts`.** It is last-writer-wins across modules (`:460-464`), but cross-module duplicates are rejected, so `auxAxioms` cannot be fed a substitute body unnoticed.
- **No new path found** for `axiom`, `opaque` (`:547`), `sorryAx` (axiom audit), or `partial`.

## C. Loosening against main 58428a2

- **PR #9 checks survived.** The diff against main touches `allowedRel` only to add the `TrialWatch` stems (`:305-306`). `emptySegment`, `dottedSegment`, `identSegment`/`badIdentSegment`, their messages (`:390-401`) and the `required` loop (`:613-619`) are untouched.
- **PR #10 timeouts are present.** `timeout-minutes: 20` (`lean.yml:112`), `timeout -k 20s 2m … < /dev/null` (`:201`), three attempts on 139/124 (`:199-216`), "no modules checked" (`:227-230`), and the list comparison (`:231-237`). I cannot confirm byte-identity because main's workflow text is not in the material; nothing in the head text contradicts it.
- **Intended loosenings:** the `TrialWatch`/`TrialWatchDiff` names, the `ctorIdx` allowance, the duplicate `main`, `unsafeCast` allowed in `ReplayCheck.lean` by `check_lean_sources.py`, and three more Unicode symbols.
- **Unintended loosening:** B7-9 and the suffix/exact mismatch above.
- **Not re-reviewed:** `trusted/syntax-kinds.txt` (+30) and `trusted/ParseCheck.lean` (+6) are not shown; I rely on round 2 for those.

## D. "Proved" / "verified" wording

Nothing wrong in the supplied sentences. Each "proved" is tied to green CI, Verus claims are limited to the paired module, and the differential and float comparisons are called tests. The PR description was not supplied, so it is unchecked.

Nit: the README's definition of the Verus half names `check_verus_sources.py` but not the new `check_verus_proved.py`.

## E. Other

Nothing else blocking. Open nits:
- Whether `docs/proofs/V1-band.md` still says repeated `main` is rejected (not visible here).
- `TrialWatch/` is allowlisted with no submodules.
- The regex Verus scanner misses `br"…"`/`cr"…"`.

## Blocking issues

1. **B7-9**: `implementedByEntries` (`trusted/ReplayCheck.lean:246-251`) checks only the first `Lean.Compiler.implementedByAttr` array. A crafted olean with a repeated extension name gets an unchecked `implemented_by` edge past the replay, which main rejected. Check all matching arrays or reject repeated names, and add a fixture.
2. **S7-2 incomplete**: add the suffix-only fixture (`ofNat_ctorIdx`, expecting `… is implemented_by or extern`), and ideally one for `ctorIdx face is unsafe or partial`. It is cheap and can ride with fix 1.

MERGE: NO
