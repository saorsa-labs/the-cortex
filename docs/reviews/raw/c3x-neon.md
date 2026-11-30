### Reviewer F

**F1. AGREE-BLOCKING**
- In [check_lean_sources.py:30](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L30), `EXEC` matches `#eval(?![\w])` (and `#exit(?![\w])`), so `strip_lean` outputs `#evalgo` verbatim ([check_lean_sources.py:284-300](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L284-L300)) and `EXEC` misses it because `g` satisfies `\w`.
- In Lean 4's lexer (`tokenFnAux`), `#` is neither `isIdFirst` nor `«`, so Lean does not scan an identifier at `#`; it matches the longest prefix in the token table (`#eval`) and then lexes `go` as the argument identifier.
- Thus `def go : IO Unit := ...` followed by `#evalgo` compiles cleanly and executes arbitrary build-time IO during `lake build` (and `#exitfoo` has the same lookahead bug).

**F2. AGREE-SHOULD-FIX**
- [check_lean_sources.py:30](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L30) omits `#guard` (as well as `dbgTrace`/`dbgSleep`), and [check_lean_sources.py:21](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L21) matches `\bunsafe\b` rather than `unsafeBaseIO`/`unsafeIO`, while `#guard` compiles and runs its term in the Lean VM via `evalExpr` at build time.
- However, `TOKEN` ([check_lean_sources.py:21](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L21)) already bans `unsafe`, `implemented_by`, and `extern`, and `Lean.Meta.evalExpr` defaults to `DefinitionSafety.safe` (rejecting references to `unsafeBaseIO` unless Lean 4.36's `elabGuard` explicitly passes `.unsafe`, which cannot be executed here).
- Even under `safety := .safe`, `#guard` still allows build-time VM execution (including safe `dbgTrace`/`dbgSleep`), so `#guard` (without a `(?![\w])` lookahead), `unsafeBaseIO`/`unsafeIO`, and `dbgTrace`/`dbgSleep` should be banned in [check_lean_sources.py:20-30](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L20-L30).

**F3. AGREE-BLOCKING**
- In [lean.yml:47-66](review-workspace/wt/pr1-20f0b33/.github/workflows/lean.yml#L47-L66), both `cargo test` (line 58) and the differential test (`lake exe banddiff < cases.band` / `test "$out" = "compared 70011"`, lines 60–66) run inside the untrusted `build` job *after* `lake build` (line 48), in the same workspace; any build-time code execution during `lake build` can tamper with `.lake/build/bin/banddiff`, `cases.band`, or `reference/` to forge `compared 70011`.
- In [lean.yml:101-128](review-workspace/wt/pr1-20f0b33/.github/workflows/lean.yml#L101-L128), `kernel-replay` only downloads the `oleans` artifact from `build` without reading `proofs/*.lean`, never checks `BandDiff` ([Statements.lean:4-31](review-workspace/wt/pr1-20f0b33/trusted/Statements.lean#L4-L31)), and never re-runs the differential test against the verified modules.
- Under the repo's own threat model ([V1-band.md:3](review-workspace/wt/pr1-20f0b33/docs/proofs/V1-band.md#L3): the source scan is only defence in depth), pinning all `Band.*` definitions in `trusted/` closes the source-tie gap for kernel proofs, but the differential test ([PROOF-SPEC-V1-BAND.md:256](review-workspace/specs/PROOF-SPEC-V1-BAND.md#L256)) still needs to be isolated from `lake build` and tied to the replayed `Band.bandPick`.

---

### Reviewer N

**N1. AGREE-BLOCKING**
- In [check_lean_sources.py:279-283](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L279-L283) and [check_lean_sources.py:309-316](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L309-L316), `_raw_at(text, i)` has no preceding-dot check (unlike `INTERP` at [check_lean_sources.py:291-293](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L291-L293) and [test_lean_scan.py:137-140](review-workspace/wt/pr1-20f0b33/scripts/test_lean_scan.py#L137-L140)).
- In Lean 4, `x.r"\""` lexes `x.r` as one hierarchical identifier (`isIdCont` sees `.r`) followed by the normal string `"\""` (escaped quote inside quotes), ending at the final `"`.
- `strip_lean` instead enters `parse_raw` at `r`, stops at the first `"` inside `\"` ([check_lean_sources.py:116-121](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L116-L121)), and then treats the trailing `"` as opening a new normal string ([check_lean_sources.py:269-273](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L269-L273)), swallowing a subsequent `#eval` until a closing `"` in a comment.

**N2. AGREE-BLOCKING**
- In [check_lean_sources.py:34](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L34) and [check_lean_sources.py:67-70](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L67-L70), `'!'` is in `OPERATORS` and `opens_comment` returns `False` whenever `text[j - 1] in OPERATORS`.
- When `strip_lean` scans `s!/- -/"{ let _ := '"'; 0 }"` or `s!-- \n"{ let _ := '"'; 0 }"`, `word = "s!"` ends on `'!'` and calls `skip_gap(i)` ([check_lean_sources.py:294](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L294)); with no whitespace before `/-` or `--`, `opens_comment` returns `False` ([check_lean_sources.py:76,80](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L76-L80)), so `skip_gap` stops before the comment and `parse_interpolated` is skipped.
- The following `"` is then scanned as a normal string ([check_lean_sources.py:269-273](review-workspace/wt/pr1-20f0b33/scripts/check_lean_sources.py#L269-L273)) that terminates on the `"` inside `'"'`, causing the real closing `"` to open a string that hides a following `#eval` (missed by [test_lean_scan.py:163](review-workspace/wt/pr1-20f0b33/scripts/test_lean_scan.py#L163) because it had a space after `s!`).

**N3. AGREE-SHOULD-FIX**
- [ReplayCheck.lean:248-251](review-workspace/wt/pr1-20f0b33/trusted/ReplayCheck.lean#L248-L251) loops only over `data.constants` and queries `Compiler.getImplementedBy?` / `isExtern`, both of which use `ParametricAttribute.getParam?` (`getModuleIdxFor?` + `Array.binSearch`), so unsorted entries or entries for non-`data.constants` names (cross-module or `extraConstNames`, unchecked in [ReplayCheck.lean:170-193](review-workspace/wt/pr1-20f0b33/trusted/ReplayCheck.lean#L170-L193)) in a crafted `.olean` evade lines 248–251.
- Kernel proof soundness is unaffected (the kernel ignores `implemented_by`/`extern`), and for unsorted or plain cross-module entries without `extraConstNames` Lean's compiler uses the same `getModuleIdxFor?` + `binSearch` lookup.
- Still, rejecting any non-empty `implementedByAttr`/`externAttr` entry directly in `data.entries` (matching [ReplayCheck.lean:242-245](review-workspace/wt/pr1-20f0b33/trusted/ReplayCheck.lean#L242-L245)) is strictly tighter, removes the redundant `importModulesCore`/`finalizeImport` at [ReplayCheck.lean:246-247](review-workspace/wt/pr1-20f0b33/trusted/ReplayCheck.lean#L246-L247), and prevents `extraConstNames`/crafted-`.olean` evasion if compiled modules are executed downstream.

**N4. AGREE-SHOULD-FIX**
- [lean.yml:119](review-workspace/wt/pr1-20f0b33/.github/workflows/lean.yml#L119) exports `LEAN_PATH="$sysroot:$art:$trust"`, placing the untrusted artifact `$art` ahead of `$trust/trusted/Statements.olean` ([lean.yml:117](review-workspace/wt/pr1-20f0b33/.github/workflows/lean.yml#L117)), which [ReplayCheck.lean:6](review-workspace/wt/pr1-20f0b33/trusted/ReplayCheck.lean#L6) imports before `main` checks `allowedRel` ([ReplayCheck.lean:210-216](review-workspace/wt/pr1-20f0b33/trusted/ReplayCheck.lean#L210-L216)).
- In CI this is currently mitigated only because [check_artifact.py:14-44](review-workspace/wt/pr1-20f0b33/scripts/check_artifact.py#L14-L44) runs first at [lean.yml:120](review-workspace/wt/pr1-20f0b33/.github/workflows/lean.yml#L120) and rejects non-`Band`/`BandDiff` `.olean`s; swapping to `$sysroot:$trust:$art` in both [lean.yml:119](review-workspace/wt/pr1-20f0b33/.github/workflows/lean.yml#L119) and [test_replay_fixtures.sh:34](review-workspace/wt/pr1-20f0b33/scripts/test_replay_fixtures.sh#L34) makes trusted-first resolution hold by construction.

CROSS-CHECK DONE
