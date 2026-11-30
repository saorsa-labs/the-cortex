**MERGE: YES**

### Blocking issues
None.

---

### Answers to review questions

#### a. Is the gate still fail-closed?
**Yes.** There is no path where a crash, skipped module, unchecked declaration, or malformed artifact passes:
- In [lean.yml](review-workspace/wt/pr9-39b9e03/.github/workflows/lean.yml#L155-L188), any non-139 `leanchecker` exit fails immediately, three signal-139 crashes exit `139`, only `Band` is skipped, `Band` must appear exactly once, and at least one non-root module must be checked.
- In [ReplayCheck.lean](review-workspace/wt/pr9-39b9e03/trusted/ReplayCheck.lean#L384-L390) and [ReplayCheck.lean](review-workspace/wt/pr9-39b9e03/trusted/ReplayCheck.lean#L496-L498), `Band.olean` is required to exist (`sawRoot`) and have zero `constants` and zero `constNames`.
- Changing `if moduleFailed || failed then` to `if moduleFailed then` at [ReplayCheck.lean](review-workspace/wt/pr9-39b9e03/trusted/ReplayCheck.lean#L428-L432) preserves fail-closed semantics: `failed` is strictly monotonic (never reset to `false`, and [line 506](review-workspace/wt/pr9-39b9e03/trusted/ReplayCheck.lean#L506-L508) exits `1` whenever `failed` is true). Even when a valid module is processed after `artBad` or a prior `moduleFailed`, both `finalizeImport` calls ([line 287](review-workspace/wt/pr9-39b9e03/trusted/ReplayCheck.lean#L287) and [line 434](review-workspace/wt/pr9-39b9e03/trusted/ReplayCheck.lean#L434)) pass `loadExts := false`, so untrusted artifact initializers/extensions are not executed.

#### b. Is the new count/set check real, not a tautology? Can it actually fail?
**Split verdict — the count checks are real, while the set comparison is still tautological over inputs:**
- **Real (can genuinely fail on bad `mods.txt`):**
  - `[[ ${#skipped[@]} -ne 1 ]]` ([lean.yml](review-workspace/wt/pr9-39b9e03/.github/workflows/lean.yml#L181-L184)): fails if `Band` is missing from `mods.txt` (`0` skipped) or appears more than once (`≥ 2` skipped).
  - `[[ ${#checked[@]} -eq 0 ]]` ([lean.yml](review-workspace/wt/pr9-39b9e03/.github/workflows/lean.yml#L185-L188)): fails if `mods.txt` contains only `Band`.
- **Still a tautology over all inputs (loop-invariant guard only):**
  - `[[ ${skipped[0]} != Band ]]` ([line 181](review-workspace/wt/pr9-39b9e03/.github/workflows/lean.yml#L181)): only `Band` can be appended to `skipped`.
  - The `expected=()` / `got != "$want"` comparison ([lean.yml](review-workspace/wt/pr9-39b9e03/.github/workflows/lean.yml#L189-L201)): in the first loop, every element of `"${mods[@]}"` either equals `Band` and `continue`s, exits the step on `leanchecker` failure, or is appended to `checked`. Immediately afterward, `expected` filters the exact same in-memory `"${mods[@]}"` array with `[[ $mod != Band ]]`. Thus `checked` and `expected` are guaranteed element-for-element identical for every possible input `mods` (even if `mods.txt` contained a duplicate non-`Band` line, because neither pipeline deduplicates with `sort -u`). It only guards against a future edit breaking the loop body.

#### c. Do the Python and Lean layers now agree on path rules?
**Yes.** [check_artifact.py](review-workspace/wt/pr9-39b9e03/scripts/check_artifact.py#L14-L108) and [ReplayCheck.lean](review-workspace/wt/pr9-39b9e03/trusted/ReplayCheck.lean#L198-L244) / [collectOLeans](review-workspace/wt/pr9-39b9e03/trusted/ReplayCheck.lean#L302-L336) now match across all path rules:
- **Newlines (`\n`, `\r`):** Checked first on every relative path (including non-artifact files) with identical `"newline in path: ..."` errors.
- **Suffix table:** Same 7 suffixes in the same priority order (`.olean.server`, `.olean.private`, `.olean.hash`, `.ilean.hash`, `.trace`, `.ilean`, `.olean`).
- **Empty & dotted segments:** Checked on the stem for all 7 artifact suffixes (`empty path segment: ...` then `dotted path segment: ...`), catching `Band/.olean`, `.olean`, `Band/A.B.olean`, `Band/.hidden/A.olean`, `Band/A.B.trace`, etc.
- **Allowlist:** Same rejection of `.olean.server`, `.olean.private`, unknown suffixes, and any stem outside `{"Band", "BandDiff", "Spec"}` or `Band/*` (`olean outside the package: ...`).
- **Module names & duplicates:** Excluding empty and dotted segments makes `parts ↔ ".".join(parts) ↔ foldl Name.str .anonymous parts` a bijection. Both reject duplicate module names (`duplicate module ...`) and empty module lists (`no package oleans in the artifact`).
- Only benign reporting/traversal differences remain: `check_artifact.py`'s `problems()` returns early on the first `path_fault`/duplicate while collecting `not allowed` errors (whereas `ReplayCheck.lean` prints all errors before failing), and `Path.is_file()` ignores broken symlinks whereas Lean's `walk`/`readPartAt` rejects them. Both fail closed on every invalid artifact.

#### d. Do the fixtures fail only for the intended rule?
- **`rootdecl` and `noband`:** **Yes.** In [test_replay_fixtures.sh](review-workspace/wt/pr9-39b9e03/scripts/test_replay_fixtures.sh#L52-L72) and [lines 138–156](review-workspace/wt/pr9-39b9e03/scripts/test_replay_fixtures.sh#L138-L156), both clone the full passing `$artbase` artifact and use `reject_only` to require stderr to be exclusively `"Band has 1 declarations"` or `"Band olean is missing"`. Because `rootdecl`'s `Band.lean` adds a single valid in-package `def Band.marker : Nat := 0` (which generates 1 kernel constant in `mod.constants`) and none of the other 8 modules import `Band`, breaking either rule causes `ReplayCheck.lean` to exit `0` and fail the fixture.
- **`emptyseg`, `dotted`, `newline`:** In [lines 158–175](review-workspace/wt/pr9-39b9e03/scripts/test_replay_fixtures.sh#L158-L175), all three clone `$artbase` and add only the single offending empty file; combined with the `if moduleFailed then` change, they emit only their intended diagnostic on stderr. They use `reject` (substring match) rather than `reject_only` and plant 0-byte files (so if `dottedSegment`/`hasNewline` were disabled everywhere, `readModuleData` would fail on the empty file with a different error rather than passing, which `reject` still catches because the expected message is absent).
- The pre-existing fixtures (`impl`, `ext`, `prelude`, `shadow`, `plant`, `plant-extern`) were not in PR #9's scope and remain single-module directories using substring `reject`.

#### e. Does `include-hidden-files: true` break anything or leak anything?
**No.**
- The pinned `actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02` (v4.6.2) supports `include-hidden-files: true` ([lean.yml](review-workspace/wt/pr9-39b9e03/.github/workflows/lean.yml#L53-L61)).
- On Lean 4.36.0 (`lake build` on `ubuntu-latest`), `.lake/build/lib/lean` contains only `<mod>.olean`, `<mod>.ilean`, `<mod>.olean.hash`, `<mod>.ilean.hash`, and `<mod>.trace` (no dotfiles).
- Upload scope is restricted to `.lake/build/lib/lean` created during the build in a job with `permissions: contents: read`, so no `.git`, `.github`, `.env`, or secrets are included. Any hidden file planted under `.lake/build/lib/lean` is now uploaded and rejected by `check_artifact.py` and `ReplayCheck.lean`.

#### f. Are there any regressions against `main` `e2e4067`?
**No regressions.**
- All Lean changes in [ReplayCheck.lean](review-workspace/wt/pr9-39b9e03/trusted/ReplayCheck.lean#L207-L244), [lines 308–320](review-workspace/wt/pr9-39b9e03/trusted/ReplayCheck.lean#L308-L320), and [lines 428–432](review-workspace/wt/pr9-39b9e03/trusted/ReplayCheck.lean#L428-L432) type-check cleanly and pass `scripts/check_lean_sources.py` (including `×` in `LEAN_UNICODE` and character literals `'\n'`, `'\r'`, `'.'`).
- All bash expansions in [lean.yml](review-workspace/wt/pr9-39b9e03/.github/workflows/lean.yml#L148-L201) and [test_replay_fixtures.sh](review-workspace/wt/pr9-39b9e03/scripts/test_replay_fixtures.sh#L52-L72) are safe under `set -euo pipefail` on Bash 5 (`ubuntu-latest`), with `local err` properly separated from `err=$(...)` so `$?` is preserved.
- [docs/proofs/V1-band.md](review-workspace/wt/pr9-39b9e03/docs/proofs/V1-band.md#L3) accurately reflects the implementation.
- Continuing the module loop after `artBad` adds a few seconds to the `emptyseg`/`dotted`/`newline` fixtures since valid modules are now replayed; acceptable and harmless.

---

### Non-blocking follow-up notes
1. **Non-tautological set check ([lean.yml](review-workspace/wt/pr9-39b9e03/.github/workflows/lean.yml#L189-L201)):** Computing `want` from `mods.txt` with `sort -u` (e.g., `want=$(grep -vx Band "${{ runner.temp }}/mods.txt" | sort -u)`)—or cross-checking against the `.olean` set directly from `$art` / `ReplayCheck.lean`—would independently catch duplicate non-`Band` entries and avoid re-deriving `expected` from the same `"${mods[@]}"` array.
2. **Guillemets in artifact filenames (pre-existing):** [ReplayCheck.lean](review-workspace/wt/pr9-39b9e03/trusted/ReplayCheck.lean#L21-L23) rejects `«`/`»` and `\` in `allowedImport` (`badComponent`), but neither `check_artifact.py` nor `ReplayCheck.lean` rejects them in artifact filenames under `Band/`. Because Lean's `String.toName` strips guillemets, a planted `Band/«Basic».olean` could cause `leanchecker` to check `Band.Basic` twice instead of `Band/«Basic».olean` (`ReplayCheck.lean` still independently replays `Band/«Basic».olean` by path and `allowedImport` blocks importing it, so soundness is preserved, but rejecting `«`/`»`/`\` in artifact segments would close that mismatch).
3. **Explicit `else` on `moduleOfOLean` ([ReplayCheck.lean](review-workspace/wt/pr9-39b9e03/trusted/ReplayCheck.lean#L327-L335)):** Currently unreachable when `allowedRel` and `isOLean` hold, but adding `else IO.eprintln ...; failed := true` would guarantee fail-closed behavior if `allowedRel` and `moduleOfOLean` ever diverge.
4. **Tighter assertions & docstring nits:** `emptyseg` and `dotted` in [test_replay_fixtures.sh](review-workspace/wt/pr9-39b9e03/scripts/test_replay_fixtures.sh#L158-L168) could also use `reject_only`; [check_artifact.py](review-workspace/wt/pr9-39b9e03/scripts/check_artifact.py#L86) says `"One error stops the list."` although `not allowed(rel)` continues collecting errors.
