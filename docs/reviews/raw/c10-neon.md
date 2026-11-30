### Review of PR #10 (`cursor/leanchecker-timeout-3f0a`, `574b4a9..63ca914`)

Diff verified: 6 files, +105/-22, matching the expected scope.

---

#### (a) Timeout hardening & fail-closed behavior

- **Shell & error flags:** `kernel-replay` runs on `ubuntu-latest` with no `shell:` override, so GitHub Actions executes `run:` with `bash --noprofile --norc -eo pipefail`. The step also explicitly sets `set -euo pipefail` (`.github/workflows/lean.yml:116`). `set +e` is scoped strictly around `timeout ...` and `code=$?` (lines 166–169), and `set -e` is restored unconditionally before any branch; `-u` and `-o pipefail` stay enabled throughout.
- **Exit-code handling:**
  - `0` -> `ok=1; break` -> module recorded in `checked`.
  - `124` (GNU `timeout` expiry where `leanchecker` exits on `SIGTERM`) and `139` (`SIGSEGV`, `128+11`, preserved by GNU `timeout` via signal re-raise / `128+sig`) -> retried up to 3 attempts. If all 3 attempts fail, `ok` remains `0` and `code` is guaranteed to be `124` or `139` (never `0` or unset), so line 185 `exit "$code"` fails closed.
  - `137` (`128+9`, if `leanchecker` ignores `SIGTERM` and `-k 20s` escalates to `SIGKILL`, or on OOM kill): not in `{124, 139}`, so line 174 exits immediately with `137`. This **cannot** turn a hang into a pass (strictly fail-closed), though note the mismatch with the comment/goal: a `SIGTERM`-ignoring hang gets 1 attempt rather than 3 (which also avoids retrying OOM kills).
  - `125` (`timeout` internal error), `126` (not executable), `127` (not found), `1` (kernel rejection), and all other non-zero/signal exits -> exit immediately at line 175 with `exit "$code"`.
- **Job-level `timeout-minutes: 20`** (`.github/workflows/lean.yml:78`): In GitHub Actions, hitting a job-level timeout terminates the job with conclusion `cancelled` (not `success`, `skipped`, or `neutral`). That fails the workflow / blocks required status checks (fail-closed). *(Note: if you specifically want conclusion `failure` rather than `cancelled`, a step-level `timeout-minutes` on the replay step produces `failure`.)*

Nothing in (A) can turn a hang, crash, or timeout into a pass.

---

#### (b) Verification of PR #9 follow-up items

1. **Independent `want` set:** Done in `.github/workflows/lean.yml:197-199` (`want=$(grep -vx 'Band' "${{ runner.temp }}/mods.txt" | sort -u)`), with updated comments (lines 150–151) and docs (`docs/proofs/V1-band.md:3`).
2. **`[A-Za-z_][A-Za-z0-9_]*` segment rule in both layers + fixtures:**
   - Python: `SEGMENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*\Z")` and `bad_ident_segment` in `scripts/check_artifact.py:14,51-53,68-69`. Because character ranges in Python `re` are ASCII-only (unlike `\w`), this matches exact ASCII `[A-Za-z_][A-Za-z0-9_]*`. It runs after `empty_segment` and `dotted_segment` in `path_fault`, which guards `problems`, `allowed`, and `module_of`.
   - Lean: `identStart`, `identCont`, `identSegment`, `badIdentSegment` in `trusted/ReplayCheck.lean:224-237`, enforced in `allowedRel` (line 245), `moduleOfOLean` (line 256), and `collectOLeans` (lines 338–341). Extensionally identical to the Python regex.
   - Fixtures added in both `scripts/test_artifact.py:90-105` and `scripts/test_replay_fixtures.sh:177-201`.
3. **`moduleOfOLean` `none` fallthrough sets `failed := true`:** Done in `trusted/ReplayCheck.lean:348-360` (`match moduleOfOLean rel with ... | none => IO.eprintln s!"module name missing: {rel}"; failed := true`).
4. **`emptyseg` and `dotted` use `reject_only`:** Done in `scripts/test_replay_fixtures.sh:162,168`.
5. **Docstring fixed:** Done in `scripts/check_artifact.py:96-100`; now accurately states that out-of-package oleans continue scanning while path faults and duplicate module names stop the scan.
6. **Dead comparison in `reject_only` removed:** Done in `scripts/test_replay_fixtures.sh:67` (dropped `&& $err != "$exact"$'\n'`, which was unreachable because `$(...)` strips trailing newlines).
7. **Duplicate-module guard retained:** Verified present in `scripts/check_artifact.py:115-118`, `scripts/test_artifact.py:83-89`, and `trusted/ReplayCheck.lean:353-355`.

---

#### (c) Independence and edge cases of `want` / `mods.txt`

- **Scope of independence:** Re-reading `${{ runner.temp }}/mods.txt` makes `want` independent of the in-memory `mods` array, `mapfile` parsing, and the `for` loop's control flow. It is **not** independent of `check_artifact.py` (both reads consume the same file), though `ReplayCheck.lean` (line 204) independently walks `$art` and replays every `.olean` in the kernel anyway.
- **Staleness / tampering:** Line 138 truncates and writes `${{ runner.temp }}/mods.txt` via `>` in the same step before line 152 reads it (and `set -e` aborts if `check_artifact.py` fails). Between lines 138 and 198, only `leanchecker` runs; an attacker who already had code execution inside `leanchecker` in `kernel-replay` could tamper with any script/artifact in the job, so `mods.txt` is not an additional exposure.
- **Attacker-shaped filenames:** If `check_artifact.py` exits 0, every line in `mods.txt` strictly matches `^(Band|BandDiff|Spec|Band(\.[A-Za-z_][A-Za-z0-9_]*)+)$` with no newlines, whitespace, or duplicates. `grep -vx 'Band'` uses whole-line matching on a literal pattern, matching the exact same predicate as `[[ $mod == Band ]]`. Both `sort` and `sort -u` run under the same locale, and `"$want"` is quoted in `[[ $got != "$want" ]]` (literal comparison, not pattern matching).
- **Specific edge cases:**
  - **Duplicate non-`Band` entry in `mods.txt`:** `check_artifact.py` already rejects duplicates. Even if one slipped into `mods.txt`, the normal loop adds it twice to `checked`, so `got` (`sort`, no `-u`) has two lines while `want` (`sort -u`) has one -> `got != want` -> **fails closed**. *(Only a simultaneous duplicate-guard bypass plus a buggy deduplicating loop could make them agree, in which case `leanchecker` still checked the module.)*
  - **Duplicate or missing `Band`:** Caught at line 189 (`${#skipped[@]} -ne 1`), which fails closed even though `grep -vx 'Band'` removes all `Band` lines.
  - **Empty `mods.txt`:** `check_artifact.py` exits 1 if no package oleans exist; line 153 (`${#mods[@]} -eq 0`) also exits 1. Even if `mods.txt` became empty before line 198, `grep -vx 'Band'` exits 1 and `set -euo pipefail` aborts the step.
  - **`mods.txt` containing only `Band`:** Line 193 (`${#checked[@]} -eq 0`) exits 1 with `"no modules checked"` before reaching `grep`. Even if reached, `grep -vx 'Band'` exits 1 on 0 matches and `set -euo pipefail` fails closed.

---

#### (d) Fixture quality and regression detection

- **`test_artifact.py` (lines 90–105) and `test_replay_fixtures.sh` (lines 177–201):** All 5 cases (`foo bar`, `a\tb`, `«x»`, `a\b`, `-x`) are valid package paths under every other rule (proper `.olean` suffix, under `Band/`, no newline, no empty segment, no dot in stem). In `test_replay_fixtures.sh`, each plants one file into a full copy of `$artbase` and asserts `reject_only` with the exact `bad path segment: ...` stderr line. Because `collectOLeans` rejects and `continue`s before `readPartAt`, the 0-byte file does not trigger an unrelated `readModuleData` failure, and removing `badIdentSegment` causes either acceptance (`test_artifact.py`) or a different error (`readModuleData` / `olean outside the package`, caught by `reject_only`).
- **`emptyseg` and `dotted` (`test_replay_fixtures.sh:162,168`):** Switching to `reject_only` ensures each fails exclusively for `emptySegment` / `dottedSegment` and would catch a regression where either fell through to `badIdentSegment`.
- **Minor coverage gap (non-blocking):** None of the 5 fixtures tests a **leading digit** (e.g., `Band/0x.olean`) or a bad **intermediate directory segment** (e.g., `Band/foo bar/X.olean`). A regression changing `[A-Za-z_][A-Za-z0-9_]*` to `[A-Za-z0-9_]+` would not be caught by the current fixtures.

---

#### (e) Regressions against `main` (`574b4a9`)

No functional or security regressions found. All valid package paths (`Band`, `BandDiff`, `Spec`, `Band/<Ident>`) and Lake sibling files pass the new segment check and the `got`/`want` comparison.

---

#### Non-blocking notes

1. **`trusted/ReplayCheck.lean:255-256` (lambda precedence in `moduleOfOLean`):**
   `parts.any fun part => part.toList.any (· == '.') || parts.any fun part => !identSegment part` parses the second `parts.any` *inside* the body of the first `fun part =>`, shadowing `part` and evaluating `parts.any (!identSegment ·)` on each iteration of the outer `any`. Because `parts.isEmpty` short-circuits first, `∃ p ∈ parts, P p ∨ Q` is extensionally equivalent to `(∃ p ∈ parts, P p) ∨ Q`, so behavior is unaffected — but parenthesizing `(parts.any fun ...)` (or simplifying to `parts.isEmpty || parts.any (!identSegment ·)`, which subsumes empty and dotted checks) would be cleaner.
2. **`.github/workflows/lean.yml:167,174` (`137` on `-k 20s`):** If `leanchecker` ignores `SIGTERM` and `-k 20s` fires `SIGKILL`, `timeout` exits `137` and fails immediately on attempt 1 rather than retrying 3 times (fail-closed, just slightly stricter than the comment's wording).
3. **`scripts/test_artifact.py:90-96` and `scripts/test_replay_fixtures.sh:181-187`:** Adding a leading-digit case (e.g. `0x.olean`) would cover the `identStart` vs `identCont` boundary.
4. **`scripts/test_replay_fixtures.sh:183,196,199`:** The manifest uses `\t` as field delimiter while the `tab` fixture's message itself contains `\t`. This works today in `while IFS=$'\t' read -r dir message` because `message` is the last variable and has no leading/trailing tab, so bash preserves internal tabs; NUL-delimiting would avoid depending on that.
5. **`docs/proofs/V1-band.md:3`:** "read back from that file" has no antecedent mention of `mods.txt` in that paragraph, and the rejected-path sentence could also mention segments outside `[A-Za-z_][A-Za-z0-9_]*`.

---

## Blocking issues

none

MERGE: YES
