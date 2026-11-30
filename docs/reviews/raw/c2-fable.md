## Round-1 items

Scanner results come from running `strip_lean` / `header_imports` at ff1f669 from a scratch script outside the repo. No Lean toolchain is installed here, so every claim about how Lean itself lexes an input, or about Lean internals, is from reading and memory, not from a run.

| item | status | evidence |
|---|---|---|
| G1 nested braces | FIXED | `check_lean_sources.py:173-186`; `test_lean_scan.py:35-40` |
| G2 `f 2'"'`, `h 'a''"'`, `f!'"'"`, `f?'"'"`, `f!r"\""` | FIXED for all five; class PARTLY | All five now report `sorry` (`:49-50`, `:136-154`, `:231-236`; tests `test_lean_scan.py:89-113`). New hole N2 below |
| G3 `foo!"{"`, `panic!"{/-"`, `s! "{…}"` | FIXED for all three; class PARTLY | Allowlist at `:32-33`, `:257-261`; tests `:114-123`. New hole N1 below |
| G4 imports: `import Band.Basic import Lean`, `import Init import Lean`, `prelude import Lake` | FIXED for all three; class PARTLY | `header_imports` `:291-377` returns `Lean` / `Lake` for each; tests `:126-133`. New hole N3 below |
| G4 `META` tokens | FIXED as listed | `:25-29`; tests `:124-125`. `notation`/`infix` are still absent (N4) |
| G5 `#eval` ban | PARTLY | `EXEC` at `:30` is fine, but N1, N2 and N4 hide a whole command from it |
| G6 / blocking 4: toolchain, `lakefile.lean`, tracked `.lake/` | FIXED | `check_lakefile.py:37-50`. It runs only in the build job; the replay job inherits it through `needs: build` (`lean.yml:69`) |
| Blocking 1: search path and artifact contents | FIXED | Sysroot first, `lean.yml:97-98`. Clean download directory, `:89`. Non-package files rejected, `check_artifact.py:14-21, 41-50` and again in `ReplayCheck.lean:83-85, 148-155`. `Init.*` must resolve under the sysroot, `ReplayCheck.lean:168-172` |
| Blocking 2: duplicate skip | FIXED | `ReplayCheck.lean:196-199` now fails; `check_axioms.py:64-67` also fails on duplicates |
| Blocking 3: scanner bypasses | PARTLY | Every listed input is closed and tested; the classes are not (N1 to N4) |
| Should-fix: CODEOWNERS | PARTLY | `.github/CODEOWNERS:1-3` exists but enforces nothing by itself (see below) |
| Should-fix: `leanchecker` list from the artifact | FIXED, with a flaw | `lean.yml:99-100`; see R2 |
| Should-fix: `implemented_by`/`extern` via the API | FIXED, untested | `ReplayCheck.lean:177-182`. No negative fixture shows it fires with `loadExts := false`. `metaExtension` (`:77-81`) still matches names as literals |
| Should-fix: exemptions limited to `trusted/ReplayCheck.lean` | FIXED | `check_lean_sources.py:286-287, 390, 402`; test `:87-88` |
| Should-fix: test `META`/`IMPORT` | FIXED | `test_lean_scan.py:124-133` |
| Nits: docstring, `BandDiff` mismatch, redundant build | FIXED | `check_lean_sources.py:1-11`; `ReplayCheck.lean:16-20`; `lean.yml:47` |

## New bypass hunt

**Scanner.** Each input below returns no hits from the scanner, while Lean should see a live `theorem bad : False := sorry` (or any other command) in the hidden region.

- **N1 (G3 class): interpolation macros that aren't tokens in a proof file.** `INTERP` (`:32-33`) includes `m!`, `throwError`, `throwErrorAt` and `v!`. Those are declared in `Lean.*`, which proofs can't import, so there they are plain identifiers followed by an ordinary string. The same applies to a dotted name such as `x.s!`, which Lean lexes as one identifier.
  ```
  def m! (s : String) := s
  def a := m!"{"
  theorem bad : False := sorry -- " } "
  ```
  The scanner opens a hole at `{` and reads `"…sorry -- "` as a string inside it. This is the round-1 `foo!"{"` hole with a different name.
- **N2 (G2 class): hex, octal and binary literals swallow letters.** `scan_number` (`:109-113`) consumes `isalnum()`, so `0x1r` is read as one number. Lean stops at `r` and starts a raw string.
  ```
  def a := f 0x1r"\"" " 
  theorem bad : False := sorry -- "
  ```
- **N3 (G4 class): letter-like characters in the header.** `_id_first`/`_id_rest` use Python's `isalpha`/`isalnum`, which exclude characters Lean accepts in identifiers (U+2100 to U+214F, for example `℮` and `℃`). `import Band.A℮ import Lean` returns `['Band.A']`: the loop breaks silently at `℮` (`:357-359`) and never sees `import Lean`. The replay still rejects the import at `ReplayCheck.lean:165`, so the impact is low.
- **N4: `notation`/`infix` aren't in `META`, and they add tokens.** `local notation "q\"" => (1 : Nat)` followed by `def a := q"` makes the scanner open a string that Lean doesn't. An atom such as `"a/-"` does the same with a block comment. Being local, it should leave no parser entry for `metaExtension` to find.
- **N5: `--` inside a token run.** In `let x <--none`, Lean should lex `<-` then `-`. The scanner (`:196`) blanks the rest of the line, including any command that follows on it. I'm least sure of this one.
- **Not exploitable:** the scan skips any path with a `.lake` component (`:385`), not only the root one, while `check_lakefile.py:45` checks only the root. Importing such a module needs `«.lake»`, which fails closed at `:368`.

**Replay job.**

- **R1: `constNames` and `constants` are never checked against each other.** `replayOne` (`ReplayCheck.lean:133-134`) zips the two arrays, so a crafted `.olean` with a short or duplicated `constNames` leaves constants out of the replay. The audit loop (`:195-214`) still walks `data.constants`. As I recall, `collectAxioms` returns nothing for a constant missing from the environment, so it would print "does not depend on any axioms" and add the name to `seen`. I believe `leanchecker` zips the same way.
  - Crafting the file needs code execution during `lake build`, before the upload; N1, N2 and N4 are what would supply that.
  - Fix: require equal sizes and `constNames[i] == constants[i].name`, and fail if an audited constant is absent from the replayed environment.
- **R2: `check_artifact.py` can't fail the job.** `mapfile … < <(python3 …)` (`lean.yml:99`) discards the exit status even under `pipefail`. On rejection `mods` is empty and `leanchecker` runs with no arguments. `ReplayCheck.lean:148-151` repeats the check, so this still fails closed overall.
- **What the PR still controls.** The workflow, `trusted/`, `scripts/` and `lean-toolchain` all come from the PR checkout (`lean.yml:73`). The toolchain is pinned only by a PR-owned script. `lake-manifest.json` isn't pinned.
- **CODEOWNERS.** The file is valid, but it only requests a review. It blocks nothing until `main` has branch protection that requires code-owner review, makes both jobs required checks, and doesn't let admins bypass. That is a repo-settings follow-up for David, not a reason to hold this PR. Until it's set, a green run on #2, #4 or #7 means little if that PR touches `trusted/`, `scripts/` or `.github/`.

## Blocking / should-fix / nits

**Blocking, by the round-1 standard (item 3 isn't closed):**
1. N1: restrict `INTERP` to tokens that exist under `Init` (`s!`, `f!`, `println!`), and don't treat a name preceded by `.` as a macro.
2. N2: consume only valid digits in `0x`/`0o`/`0b` literals.
3. N4 and N5: ban `notation`, `infix`, `infixl`, `infixr`, `prefix` and `postfix`, and stop treating `--` or `/-` as a comment when it directly follows an operator character (or fail closed there).
4. R1: add the three checks above. This is what turns a scanner bypass into a forged required theorem, and it makes the replay independent of the scanner.

Add each input as a case in `test_lean_scan.py`, and confirm the Lean side on the pinned toolchain.

The scanner has now been rewritten twice and still disagrees with Lean's lexer. If R1 is fixed and the scanner is documented as advisory, I'd accept N1 to N5 as should-fix; that is David's call.

**Should-fix:**
- N3: use Lean's identifier ranges and raise on any header character that isn't recognised.
- R2: capture the script's output and status before calling `leanchecker`.
- Add a negative fixture for the `implemented_by`/`extern` check.
- Turn on branch protection with code-owner review, or take `trusted/`, `scripts/` and the workflow from the base ref.

**Nits:**
- Pin `lake-manifest.json`.
- Make the `.lake`/`.git` scan exclusion root-only.
- `peeked[0].startswith("#")` at `check_lean_sources.py:358` is dead code.
- The replay checks the names and axioms of the 26 theorems, not their statements; that stays with human review.

## Final

FINAL PR #1 MERGE-READY: NO