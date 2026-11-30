## G items

No Lean toolchain is installed here, so Lean-side behaviour (lexing, Lake, search path) is from reading and memory, not executed. Scanner results come from running `strip_lean` on my own strings; nothing in the PR was built or edited.

| item | status | evidence (file:line) |
|---|---|---|
| G1 nested braces | FIXED | `check_lean_sources.py:117-131` now counts `brace_depth`. Chars, strings, comments and guillemets inside a hole are consumed before their braces are seen. Tested at `test_lean_scan.py:34-39`. |
| G2 prime vs char literal | PARTLY | `:167-172` handles the original `f'"'`, but the rule "previous char is an id char means prime" is wrong after a number or a char literal. `def g : Nat := f 2'"'` or `h 'a''"'`, followed by `set_option debug.skipKernelTC true in theorem bad : False := sorry -- "`, returns 0 hits (run). Lean should lex `2` then the char `'"'`; the scanner emits a prime and opens a string. |
| G3 other interpolated forms | PARTLY | `:204-216` sends every `ident!"` to the interpolation parser, which fixes `f!"`. But `!` is an identifier character in Lean, so `foo!"{"` is the identifier `foo!` applied to a plain string. With `def foo! (s : String) : Nat := 0`, then `def x := foo!"{"`, then `#eval … -- "}"`, the `#eval` is hidden (run). |
| G4 imports and metaprogramming | PARTLY | Allowlist at `:242-247` and tokens at `:28-31` are added. `IMPORT` (`:35-37`) is anchored to line start, so `import Band.Basic import Lean` reports only `Band.Basic`, and `prelude import Lake` reports nothing (run). The `.olean` import check (`ReplayCheck.lean:115-118`) does catch this, but only after the build has run. With `Lean` imported, `@[command_elab Lean.Parser.Command.check] def …` runs IO at build time and matches no `META` token. |
| G5 `#eval` ban | PARTLY | Ban exists at `:34` and is applied at `:267`. It is only as strong as the scanner, and the G2 and G3 bypasses each hide `#eval`; G4 gives a route that needs no `#eval`. |
| G6 lakefile | PARTLY | `check_lakefile.py:15-32` pins `lakefile.toml` exactly. It does not reject a root `lakefile.lean`, which I believe Lake prefers when both exist; the only guard is the import scan, which `prelude import Lake` passes. `lean-toolchain` is pinned nowhere. |

## Replay job trace

1. **Checkout** (`lean.yml:73-74`): the PR merge ref. So `trusted/ReplayCheck.lean`, `scripts/check_axioms.py`, `lean-toolchain`, the workflow itself, and any committed `.lake/` all come from the PR. There is no CODEOWNERS and no hash or base-ref pin.
2. **Toolchain** (`:76-84`): elan is hash-pinned, but with `--default-toolchain none` the toolchain is whatever the PR's `lean-toolchain` says. elan accepts `owner/repo:tag`, so a PR can swap in its own `lean` and `leanchecker`.
3. **Oleans** (`:86-90`): built by PR code in the `build` job (`:46-54`) and downloaded on top of the checkout. The whole `.lake/build/lib/lean` directory is uploaded, not just the package modules.
4. **Replay** (`:97-103`): no `lake build`, and the only file elaborated is `trusted/ReplayCheck.lean`. `finalizeImport … false false` (`ReplayCheck.lean:94`) does not load extensions, so I see no way for PR initialisers to run. That part is sound.
5. **The hole**: `LEAN_PATH` puts the artifact directory before the toolchain libdir (`:97`). Lean resolves a module to the first root that has its top-level directory, so an `Init/` or `Lean/` tree in the artifact shadows the toolchain's.
   - `ReplayCheck` only looks at `isPackage` modules (`:14-15, :106`) and accepts any `Init.*` import (`:18`); the source scan does too (`check_lean_sources.py:247`).
   - Imports are loaded without replay (`:93-94`), and `leanchecker` with module arguments also trusts imports.
   - So a copy of `Init` with one extra module holding an unchecked `theorem cheat : False`, imported as `Init.Cheat`, should pass every step with no axioms reported.
   - A shadow `Lean/` would also replace the library the checker itself imports.
   - Such files get there either by committing `.lake/` in the PR (nothing checks `git ls-files .lake`) or by build-time IO through the G2 to G6 gaps.
6. **Coverage**: `leanchecker` has a hardcoded module list (`:98`), so a new `Band.Extra` is not replayed by it. `ReplayCheck` finds every package olean on the path and replays each (`:104-107, :134`), so coverage holds through that file.

So the job avoids building PR code, but it still trusts PR-controlled inputs: the toolchain file, the artifact's non-package contents, and the checker and workflow themselves.

## AuditCmd removal

Nothing was lost, and the new check is stronger, apart from one fail-open risk.

- **Axiom allowlist**: kept at `ReplayCheck.lean:34-35, :139-147`, and `check_axioms.py` is unchanged.
- **unsafe / partial**: kept at `:128-130`, with the same `_unsafe_rec` exemption (`:37-44`).
- **opaque / axiom**: kept at `:131-133`.
- **REQUIRED list**: the same 26 names at `:20-32, :154-157` and `check_axioms.py:14-41`.
- **implemented_by / extern**: changed from per-declaration API calls to matching extension names as literals (`:119-123`). If either name is wrong for 4.36, or changes later, the check passes silently. I could not verify the names without the toolchain source, and there is no negative fixture.
- **Better**: real kernel replay (`:92-98`), an olean-level import check, and the audit no longer elaborates PR code.
- **Small regression**: `seen` (`:137`) skips the axiom check for a name already reported by an earlier module. Two modules that are never imported together could exploit this; it should fail on duplicates.

## New blocking / should-fix / nits

**Blocking**
- **B1. Replay trusts non-package oleans and the search order.** Details in trace step 5. Fix: `rm -rf .lake` or fail if `git ls-files .lake` is non-empty; fail if the artifact has any file outside `Band.*`, `Band/**`, `BandDiff.*`; put the toolchain libdir first, or have `ReplayCheck` reject any import that resolves outside the sysroot or the package.
- **B2. `#eval` ban is bypassable (G5, via G2, G3 and G4).**
  - Decide char literals the way Lean does: a `'` at a token start that is not followed by `'`, including after a number or a char literal.
  - Treat only `s!`, `m!`, `f!` and the known interpolating macros as interpolated, or fail closed on any other `ident!"`.
  - Match `import` anywhere in the header and fail on any unrecognised header token.
  - Add `command_elab`, `term_elab`, `tactic` and `run_io`.
  - Add each of these as a case in `test_lean_scan.py`.
- **B3. Build configuration outside the gate (G6 residue).** Assert that `lean-toolchain` is exactly `leanprover/lean4:v4.36.0` and that no `lakefile.lean` exists.

B1 alone would turn B2 into a nuisance rather than a soundness break, but G5 was agreed as needed either way.

**Should-fix**
- Protect `trusted/`, `scripts/` and `.github/` with CODEOWNERS or branch protection, or take them from the base ref in the replay job.
- Add a negative fixture for the implemented_by / extern check.
- Fail on duplicate constant names instead of skipping them (`ReplayCheck.lean:137`).
- Derive the `leanchecker` module list from the artifact rather than hardcoding it (`lean.yml:98`).
- Any `.lean` under `trusted/` gets `unsafe` and `import Lean` (`check_lean_sources.py:245, :269`); restrict that to the one file.

**Nits**
- The docstring at `check_lean_sources.py:10-13` still names `proofs/AuditCmd.lean`.
- `test_lean_scan.py:13-17` never exercises `META` or `IMPORT` on stripped text.

## Final

PR #1 is not merge-ready. Blocking list:

1. **B1**: the replay job trusts non-package oleans placed first on `LEAN_PATH` (`lean.yml:97`, `ReplayCheck.lean:14-18, :93-94, :106`).
2. **B2**: scanner bypasses that hide `#eval` and imports (`check_lean_sources.py:167-172, :204-216, :35-37`), leaving G2, G3, G4 and G5 only partly fixed.
3. **B3**: `lean-toolchain` is unpinned and `lakefile.lean` is not rejected (`check_lakefile.py:29-37`), leaving G6 partly fixed.

FINAL PR #1 MERGE-READY: NO