MERGE: YES

## BLOCKING

None.

## Answers

1. **Does the change keep the gate fail-closed?**
   Yes. Under `set -euo pipefail` ([.github/workflows/lean.yml:112](review-workspace/wt/pr8-60d1e81/.github/workflows/lean.yml#L112)), `mapfile -t mods` loads the module list up front, empty lists exit `1` ([.github/workflows/lean.yml:144-148](review-workspace/wt/pr8-60d1e81/.github/workflows/lean.yml#L144-L148)), `leanchecker` runs with `< /dev/null`, non-`139` non-zero codes exit immediately, and three `139` crashes exit `139` ([.github/workflows/lean.yml:157-174](review-workspace/wt/pr8-60d1e81/.github/workflows/lean.yml#L157-L174)). Both [scripts/check_artifact.py:66-70](review-workspace/wt/pr8-60d1e81/scripts/check_artifact.py#L66-L70) and [trusted/ReplayCheck.lean:300-304](review-workspace/wt/pr8-60d1e81/trusted/ReplayCheck.lean#L300-L304) strictly tighten path checks to reject empty segments (e.g., `Band/.olean`, `.olean`) and fail closed.

2. **Can any crash, skipped module or unchecked declaration now pass?**
   No false or unchecked declaration can pass CI. Crashes fail closed (`139` after 3 attempts; all other non-zero exits immediately). Reading `mods` into an array with `< /dev/null` closes the stdin-consumption skip bug. `Band` is the only skipped module in `leanchecker`, and [trusted/ReplayCheck.lean:368-374](review-workspace/wt/pr8-60d1e81/trusted/ReplayCheck.lean#L368-L374) enforces that `Band.olean` has zero `constants` and `constNames`, while `Band/.olean` can no longer collapse to `Band`. One non-blocking caveat for `leanchecker` alone: crafted filenames with literal `.` or `\n` under `Band/` can still alias/split in `mods.txt` (see should-fix #2), but [trusted/ReplayCheck.lean:294-320](review-workspace/wt/pr8-60d1e81/trusted/ReplayCheck.lean#L294-L320) and [:431](review-workspace/wt/pr8-60d1e81/trusted/ReplayCheck.lean#L431) still walk and kernel-replay every `.olean` file directly.

3. **Do the fixtures really exercise the new rejections?**
   - **Empty segment (`Band/.olean`)**: Yes, in both [scripts/test_artifact.py:54-62](review-workspace/wt/pr8-60d1e81/scripts/test_artifact.py#L54-L62) and [scripts/test_replay_fixtures.sh:134-138](review-workspace/wt/pr8-60d1e81/scripts/test_replay_fixtures.sh#L134-L138); the replay fixture copies `$artbase`, isolating `empty path segment: Band/.olean` as the sole failure.
   - **Banned scanner stems**: Yes; [scripts/test_lean_scan.py:213-229](review-workspace/wt/pr8-60d1e81/scripts/test_lean_scan.py#L213-L229) exercises all 14 identifiers against `TOKEN` in [scripts/check_lean_sources.py:20-26](review-workspace/wt/pr8-60d1e81/scripts/check_lean_sources.py#L20-L26).
   - **Bare `where`**: Yes; [scripts/test_parse.py:154-162](review-workspace/wt/pr8-60d1e81/scripts/test_parse.py#L154-L162) has no attributes, so `nodeProblem` ([trusted/ParseCheck.lean:96-148](review-workspace/wt/pr8-60d1e81/trusted/ParseCheck.lean#L96-L148)) rejects it on the allowlist miss `Lean.Parser.Term.whereDecls` (absent from [trusted/syntax-kinds.txt](review-workspace/wt/pr8-60d1e81/trusted/syntax-kinds.txt)).
   - **Band root with declarations & missing Band olean**: Partially; [scripts/test_replay_fixtures.sh:116-132](review-workspace/wt/pr8-60d1e81/scripts/test_replay_fixtures.sh#L116-L132) trigger [trusted/ReplayCheck.lean:372-374](review-workspace/wt/pr8-60d1e81/trusted/ReplayCheck.lean#L372-L374) and [:478-480](review-workspace/wt/pr8-60d1e81/trusted/ReplayCheck.lean#L478-L480) and assert their stderr strings, but neither isolates that check from unrelated failures (see should-fix #3).

4. **Are there regressions?**
   No. The bash arithmetic assignments (`checked=$((checked + 1))`, `skipped=$((skipped + 1))`) are `set -e`-safe, Lean 4.36 API usage (`dropEnd`, `splitOn`) matches existing code, no new tokens violate `check_lean_sources.py`, and valid package paths (`Band`, `Band/*`, `BandDiff`, `Spec`) remain accepted.

## should-fix

- **Tautological count assertion and uncapped `skipped`** ([.github/workflows/lean.yml:149-180](review-workspace/wt/pr8-60d1e81/.github/workflows/lean.yml#L149-L180)): Every loop iteration increments either `skipped` or `checked` (or exits), so `$((checked + skipped)) -ne ${#mods[@]}` is a tautology and never enforces `skipped -eq 1` (the single omitted root claimed at line 142 and [docs/proofs/V1-band.md:3](review-workspace/wt/pr8-60d1e81/docs/proofs/V1-band.md#L3)) or `checked -gt 0`. Assert `[[ $skipped -eq 1 && $checked -gt 0 && $((checked + skipped)) -eq ${#mods[@]} ]]`.
- **Segment characters and duplicate modules in artifact listing** ([scripts/check_artifact.py:34-56](review-workspace/wt/pr8-60d1e81/scripts/check_artifact.py#L34-L56), [trusted/ReplayCheck.lean:213-236](review-workspace/wt/pr8-60d1e81/trusted/ReplayCheck.lean#L213-L236)): `empty_segment` catches `Band/.olean`, but segments containing `.` (e.g. `Band/A.B.olean` colliding with `Band/A/B.olean`) or `\n` (e.g. `Band/Basic\nBand.olean` splitting across lines in `mods.txt` and incrementing `skipped` twice) are not rejected, and `check_artifact.py` does not reject duplicate names in `found`. Reject non-identifier segment characters and duplicates so `leanchecker` cannot be bypassed on crafted artifacts even in defense-in-depth.
- **Unisolated replay fixtures and loose needle** ([scripts/test_replay_fixtures.sh:116-132](review-workspace/wt/pr8-60d1e81/scripts/test_replay_fixtures.sh#L116-L132)): `$work/rootdecl` and `$work/noband` don't copy `$artbase` and define `marker` outside `namespace Band`, so they also fail for `marker is outside Band and BandDiff` and missing required theorems—meaning they would still pass if `ReplayCheck.lean` logged the line without setting `moduleFailed`/`failed := true`. Also `"Band has"` at line 123 matches unrelated messages (`ReplayCheck.lean:376, 400, 403`); tighten to `"Band has 1 declarations"` and base both fixtures on a copy of `$artbase` (replacing `Band.olean` with `def Band.marker` / removing `Band.*`).

## nits

- **Wording on retries and stdin** ([.github/workflows/lean.yml:137-140,157](review-workspace/wt/pr8-60d1e81/.github/workflows/lean.yml#L137-L140), [docs/proofs/V1-band.md:3](review-workspace/wt/pr8-60d1e81/docs/proofs/V1-band.md#L3)): `for attempt in 1 2 3` is 3 attempts total (2 retries), not 3 retries; `< /dev/null` redirects stdin to `/dev/null` rather than closing fd 0.
- **Diagnostic message omits `skipped`** ([.github/workflows/lean.yml:178](review-workspace/wt/pr8-60d1e81/.github/workflows/lean.yml#L178)): prints `$checked of ${#mods[@]}` without `$skipped`.
- **Redundant suffix lookup** ([trusted/ReplayCheck.lean:216-224](review-workspace/wt/pr8-60d1e81/trusted/ReplayCheck.lean#L216-L224)): `allowedRel` calls `stemOf rel` and then `artifactSuffix rel` again.
- **Stale summary message** ([scripts/test_replay_fixtures.sh:140](review-workspace/wt/pr8-60d1e81/scripts/test_replay_fixtures.sh#L140)): still echoes `"replay rejects implemented_by and extern"`.
