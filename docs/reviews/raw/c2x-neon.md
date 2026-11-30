### Cross-Check

- **N1 — AGREE (BLOCKING):** [`INTERP`](review-workspace/wt/pr1-ff1f669/scripts/check_lean_sources.py#L32-L33) includes `Lean.*`-only macros (`m!`, `throwError`, `throwErrorAt`, `v!`), plain identifiers under `Init`, and [`strip_lean`](review-workspace/wt/pr1-ff1f669/scripts/check_lean_sources.py#L252-L262) lacks a preceding-`.` guard (`x.s!"{"`, plus `x.r"\""` at [`:247`](review-workspace/wt/pr1-ff1f669/scripts/check_lean_sources.py#L247)).
- **N4 — AGREE (BLOCKING):** [`META`](review-workspace/wt/pr1-ff1f669/scripts/check_lean_sources.py#L25-L29) omits `notation`/`infix`/`infixl`/`infixr`/`prefix`/`postfix`. Under `Init`, `local notation` defines tokens with `"` or `/-` that desync the scanner without [`metaExtension`](review-workspace/wt/pr1-ff1f669/trusted/ReplayCheck.lean#L77-L81) entries.
- **N5 — AGREE (BLOCKING):** [`strip_lean`](review-workspace/wt/pr1-ff1f669/scripts/check_lean_sources.py#L196-L204) matches `--`/`/-` unconditionally; `Init` tokens `<-` and `//` eat the first char in `<--` (line desync, `:196`) and `//-` (`{ x : Int //-x = 0 }`, multi-line, `:204`).
- **R1 — AGREE (BLOCKING):** [`replayOne`](review-workspace/wt/pr1-ff1f669/trusted/ReplayCheck.lean#L133-L134) zips `constNames`/`constants` without checking equal sizes, uniqueness, or `name == ci.name`. Audit ([`:195-214`](review-workspace/wt/pr1-ff1f669/trusted/ReplayCheck.lean#L195-L214)) walks `data.constants` via [`axiomsIn`](review-workspace/wt/pr1-ff1f669/trusted/ReplayCheck.lean#L65-L66) (`collectAxioms`), which returns `#[]` on missing constants—marking forged/unreplayed theorems axiom-free and `seen`.
- **R2 — AGREE (SHOULD-FIX):** [`lean.yml:99`](review-workspace/wt/pr1-ff1f669/.github/workflows/lean.yml#L99) (`mapfile -t mods < <(...)`) drops `check_artifact.py`'s exit status under `pipefail`, running `leanchecker` with empty `mods`. [`ReplayCheck.lean:148-159`](review-workspace/wt/pr1-ff1f669/trusted/ReplayCheck.lean#L148-L159) repeats these checks, failing closed.

### Advisory-Scanner View

**Conditionally accept (David's call), with one caveat:** a Python lexer will keep lagging Lean, so replay should be the primary boundary. However, fixing R1 alone doesn't make replay independent of build-time code execution—[`ReplayCheck.lean`](review-workspace/wt/pr1-ff1f669/trusted/ReplayCheck.lean#L22-L34) checks theorem *names* and axioms, not *statements*. Hidden `#eval` (N1/N2/N4/N5) can still write a valid `True := trivial` `.olean` under a required name (and forge `banddiff`). Downgrading N1–N5 to should-fix is viable only if David relies on human review against obfuscated `#eval` (or checks theorem types in replay).

### Merged Blocking List

1. **R1 ([`ReplayCheck.lean`](review-workspace/wt/pr1-ff1f669/trusted/ReplayCheck.lean#L129-L214)):** Enforce `constNames.size == constants.size`, unique `constNames`, `constNames[i] == constants[i].name`, and `env.contains ci.name` for non-`genuineAux` constants.
2. **N1 ([`check_lean_sources.py:32-33,247-262`](review-workspace/wt/pr1-ff1f669/scripts/check_lean_sources.py#L32-L33)):** Restrict `INTERP` to `Init` macros (`s!`, `f!`, `println!`), drop `v!`, guard interpolation/raw strings after `.`.
3. **N2 ([`:109-113`](review-workspace/wt/pr1-ff1f669/scripts/check_lean_sources.py#L109-L113)):** Consume only valid radix digits in `0x`/`0o`/`0b` literals.
4. **N4 ([`:25-29`](review-workspace/wt/pr1-ff1f669/scripts/check_lean_sources.py#L25-L29)):** Ban `notation`, `infix`, `infixl`, `infixr`, `prefix`, `postfix` in `META`.
5. **N5 ([`:196,204`](review-workspace/wt/pr1-ff1f669/scripts/check_lean_sources.py#L196-L204)):** Don't open `--`/`/-` comments directly after operator/symbol characters (or fail closed).
6. Add N1/N2/N4/N5 tests to [`test_lean_scan.py`](review-workspace/wt/pr1-ff1f669/scripts/test_lean_scan.py) (2–6 become should-fix if scanner is advisory).

FINAL PR #1 MERGE-READY: NO
