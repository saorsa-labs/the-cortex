Waiting on the second CI run for the PR head before I give the verdict; the first one failed in the replay job.

# Review of PR #10 (head 63ca914, base 574b4a9)

No blocking code issues. The diff matches the brief (6 files, +105/-22), and nothing in it can turn a hang, timeout or crash into a pass.

One thing to do before merging: the head commit has one red check. The `push` run's replay job failed in 55 s, and the `pull_request` run on the same SHA passed in 7m08s. Re-run the failed job (run 45350005003).

## CI state on the head

- **Failed run:** `lean … ReplayCheck.lean` at `lean.yml:204` was SIGKILLed and the step exited 143, about 17 s after the parse step. The leanchecker loop had already passed. I could not identify what sent the signal; it was not `timeout`, and the job was not cancelled. It failed closed.
- **Not the same as the other branches' failures:** those (`checker-v2`) are three consecutive 139s on `leanchecker Weights`.
- **Passing run:** 304 declarations checked, fixtures passed.

## a. Timeout handling (fail-closed: yes)

I measured the exit codes with GNU `timeout` 9.11 locally (the runner's coreutils version may differ):

| Case | Exit code | Loop behaviour |
| --- | --- | --- |
| Timeout, child dies on TERM | 124 | retried, then `exit 124` |
| Child ignores TERM, `-k` KILL fires | 137 | immediate `exit 137`, no retry |
| Child segfaults | 139 | retried, then `exit 139` |
| Child SIGKILLed externally | 137 | immediate exit |
| Command missing | 127 | immediate exit |

- **Retry loop (`lean.yml:165-186`):** `ok=1` is set only on exit 0, and `checked+=` is reached only when `ok=1`. After three failed attempts `code` is 124 or 139, so the final `exit "$code"` is never 0.
- **Shell options:** the step runs under `bash -e {0}` (confirmed in the log), which has no pipefail by default, but the script sets `set -euo pipefail` at `lean.yml:116`. `set -e` is restored after each attempt.
- **Job limit:** exceeding `timeout-minutes: 20` ends the job as failed or cancelled; I did not confirm which. Neither is success, skipped or neutral, so a required check stays unsatisfied.
- **Budget:** the passing job took 7m08s. One module timing out three times adds about 7 minutes and still fits in 20.

Non-blocking points:
- The 137 path is not retried, so a leanchecker that ignores TERM fails on the first attempt. That is stricter than the comment at `lean.yml:143` and the docs say, but safe.
- A leanchecker that itself exits 124 would be logged as "timed out". It still fails.
- The new fixtures took the fixture phase from about 2m54s to 5m45s. That is now most of the job; keep an eye on it against the 20-minute limit.

## b. B items

1. **Independent `want`:** done at `lean.yml:198`; the `expected` array is gone.
2. **Segment rule:** done in both layers.
   - Python: `check_artifact.py:14,51-53,68`. `fullmatch` on an ASCII class is correct; the `\Z` is redundant.
   - Lean: `ReplayCheck.lean:224-237`, applied in `allowedRel` (245), `moduleOfOLean` (255-256) and `collectOLeans` (338).
   - All existing modules conform.
   - Style nit at `ReplayCheck.lean:255-256`: the `||` and the second `parts.any` parse inside the first lambda. The result is the same because `parts` is never empty, but parentheses would make it say what it means.
3. **`none` sets `failed`:** done at `ReplayCheck.lean:358-360`. It is unreachable after `allowedRel`, which is fine as defence. The Python analogue at `check_artifact.py:113-114` still does `continue`; that is needed for non-olean files and unreachable for oleans.
4. **`reject_only` for emptyseg and dotted:** done at `test_replay_fixtures.sh:162,168`, and passed in CI.
5. **Docstring:** done at `check_artifact.py:96-100`, and it matches the code.
6. **Dead comparison:** removed at `test_replay_fixtures.sh:67`. This is correct because `$(...)` strips trailing newlines.

The duplicate-module guard is kept in both layers.

## c. How independent is `want`?

It is independent of the loop's logic, not of the loop's input. `got` and `want` both come from `mods.txt`, which `check_artifact.py` writes at `lean.yml:138` in the same step. So the check catches a loop bug such as a dropped or doubled module, but not a wrong list. The docs wording ("read back from that file") is accurate.

- **Stale or rewritten file:** it is written fresh in the same step under `runner.temp`. Only a memory-unsafe olean load in leanchecker could rewrite it, and the docs already disclaim that.
- **Attacker-shaped names:** names are now limited to `[A-Za-z_][A-Za-z0-9_]*` segments under the fixed roots. A line equal to `Band` can only come from `Band.olean`, so `grep -vx 'Band'` cannot be made to drop anything else.
- **Real cross-check:** `ReplayCheck` walks the artifact itself and replays every olean.
- **Duplicates:** rejected upstream. If one did reach the file, `got` would have two lines and `sort -u` one, so the check fails. A duplicate `Band` fails the skipped-count test at `lean.yml:189`.
- **Empty file:** `check_artifact.py` exits 1, and `lean.yml:153` also catches it.
- **Band only:** stopped at `lean.yml:193` before the `grep`. Had it reached the `grep`, the worst case is a non-zero exit under pipefail, which is still a failure.

Optional strengthening: derive `want` from `find "$art" -name '*.olean'` so it does not share a source with `got`.

## d. Fixtures

- **Lean fixtures:** all five use `reject_only`, which requires stderr to be exactly the one line. Removing the rule from any of its three sites changes the message or lets the module through, so each fixture catches a regression. The manifest's tab-separated `read -r` keeps the tab and backslash in the message; this passed in CI.
- **Python fixtures:** they check for a non-zero exit and the specific `bad path segment:` message, which only the new rule produces. `test_artifact.py` passes locally.
- **Coverage gaps (non-blocking):** nothing tests a digit-leading segment (`1x`), a non-ASCII letter (`é`), or a bad character after a valid start (`a-b`). A regression that let digits start a segment, or that switched to Unicode `isalpha`, would pass unnoticed.

## e. Regressions against main

None found. The 139 detection survives the `timeout` wrapper, the final exit code is still non-zero, and no legitimate artifact file is newly rejected (the passing run confirms this).

## Blocking issues

none

MERGE: YES
