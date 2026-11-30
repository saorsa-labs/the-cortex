**MERGE: YES**, provided the `kernel replay and axiom audit` job goes green. It was still pending on both runs when I checked, so the `ReplayCheck.lean` change and the three new shell fixtures have not yet run in CI. The build job passed, which covers `test_parse.py`, `test_lean_scan.py` and `test_artifact.py`. No Lean toolchain is installed locally, so I ran nothing myself; the rest is from reading the code.

## BLOCKING

None.

## Answers

**1. Fail-closed: yes.**
- **Loop exits:** every path through the loop either checks the module, skips `Band`, or exits non-zero (`lean.yml:151-176`). An empty list exits 1 (`lean.yml:145-148`), and a `check_artifact.py` failure aborts under `set -e` (`lean.yml:134`).
- **Stdin:** `mapfile` plus `< /dev/null` removes the stdin-consumption gap (`lean.yml:144,159`).
- **Empty segments:** `Band/.olean` is rejected in both layers, at `check_artifact.py:68-70` and `ReplayCheck.lean:300-304`. Both `module_of` and `moduleOfOLean` now return nothing instead of collapsing the name (`check_artifact.py:53-55`, `ReplayCheck.lean:230-232`).

**2. Crash, skipped module or unchecked declaration: none that passes.**
- **Crash:** only exit 0 sets `ok=1`. Three 139s exit 139, and any other non-zero exits immediately (`lean.yml:162-174`).
- **Skipped module:** only the literal `Band` is skipped. `ReplayCheck` requires it to exist and hold zero constants (`ReplayCheck.lean:368-374`, `:478-480`).
- **Unchecked declaration:** `ReplayCheck` kernel-replays every artifact module itself (`ReplayCheck.lean:431`, `replayOne` at `:266-289`). A module that `leanchecker` misses is therefore still kernel-checked, which is why the should-fix items below are not blocking.

**3. Fixtures: mostly real.**
- **Root with declarations** (`test_replay_fixtures.sh:116-123`): reaches `ReplayCheck.lean:373`.
- **Missing root** (`:125-132`): reaches `ReplayCheck.lean:479`.
- **Empty segment** (`:134-138`): uses a real artifact plus one file, so it isolates the new message. The old code would have reported "duplicate module Band" instead.
- **Python empty segment** (`test_artifact.py:54-62`): asserts the specific message.
- **Scanner stems** (`test_lean_scan.py:213-229`): covers all 14 stems in the regex at `check_lean_sources.py:21-24`.
- **Bare `where`** (`test_parse.py:154-162`): `whereDecls` is absent from `trusted/syntax-kinds.txt`, where only `whereStructInst` is listed at line 31. This fixture confirms existing behaviour.
- **Workflow loop:** nothing exercises the retry, stdin or count logic; it is inline YAML with no test.

**4. Regressions: none found.**
- The `allowedRel` refactor (`ReplayCheck.lean:216-224`) is equivalent to the old logic plus the empty-segment test.
- `mapfile` is fine on the runner's bash.
- Normal Lake output has no dotfiles, so real artifacts are unaffected.

## Should-fix

1. **The count assertion cannot fire** (`lean.yml:177-180`). Every iteration increments `checked` or `skipped`, or exits, so `checked + skipped == ${#mods[@]}` always holds. It does not assert that `Band` appears exactly once or that names are unique. The doc sentence in `docs/proofs/V1-band.md` presents it as a real check. Replace it with `skipped -eq 1` plus a uniqueness check on `mods`, or soften the doc.
2. **Dotted path segments make the two layers disagree.**
   - **Mismatch:** `Band/A.B.olean` becomes `Band.A.B` in Python (`check_artifact.py:56`) but ``Band.«A.B»`` in Lean (`ReplayCheck.lean:233-235`).
   - **Consequence:** if `Band/A/B.olean` also exists, the list holds `Band.A.B` twice. `leanchecker` then checks one file twice and never sees the other, and neither layer reports a duplicate.
   - **Why not blocking:** `ReplayCheck` still replays both files, and producing such a file needs build-time code.
   - **Fix:** reject a `.` inside a segment in both layers. `badName` exists (`ReplayCheck.lean:25-29`) but is applied only to imports, not in `collectOLeans`, and `badComponent` does not catch an inner dot.
3. **Wait for the kernel-replay job.** A Lean compile error in `ReplayCheck.lean` would fail closed, but nothing has compiled it yet.

## Nits

- **Loose needle:** `"Band has"` (`test_replay_fixtures.sh:123`) also matches `Band has a module header` and `Band has … entries` (`ReplayCheck.lean:376,400`). Use `Band has 1 declarations` or a digit pattern.
- **Stale message:** the final echo still says "replay rejects implemented_by and extern" (`test_replay_fixtures.sh:140`).
- **Doc wording:** the doc says "input closed", but stdin is redirected from `/dev/null`, not closed.
- **Missing Python fixtures:** nothing covers a root-level `.olean` or a sibling kind such as `Band/.ilean`. Both are rejected by `check_artifact.py:66-70`.
- **Redundant check:** `allowed()` repeats the empty-segment test (`check_artifact.py:44-45`), which is unreachable from `modules()` after line 68.
- **Hidden files on upload:** if the pinned `upload-artifact` is a v4.4+ release, as I believe, it drops hidden files by default. `Band/.olean` would then never reach the replay job through the artifact, and the new rejection is defence in depth. I did not confirm the pinned version.
