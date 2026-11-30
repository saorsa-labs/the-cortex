I ran the scanner's `strip_lean` on each disputed input. Lean is not installed on this machine, so the claims about how Lean itself lexes these inputs are from my knowledge of the lexer, not from a run.

## Reviewer F

**F1 — AGREE-BLOCKING**
- `check_lean_sources.py:30` uses `#eval(?![\w])`. Feeding `#evalgo` through the scanner gave no hits; the stripped text still contains `#evalgo`.
- `#` is not an identifier start, so Lean matches `#eval` from the token table with no word-boundary requirement and then reads `go` as an identifier.
- The same lookahead on `#exit(?![\w])` has the same weakness. Drop the lookaheads and match the `#eval` and `#exit` prefixes.

**F2 — AGREE-SHOULD-FIX**
- `#guard` is in no pattern (`check_lean_sources.py:20-30`); `#guard decide (1 = 1)` gave no hits.
- It does run compiled code at build time, but reaching IO needs `unsafe`, `implemented_by` or `extern`, which `TOKEN` bans (lines 21-22). So on its own it is not an escape.
- It becomes one when combined with any stripper desync (S4, N1, N2), for example `#guard` over a term whose `unsafe` is hidden in an unseen interpolation hole. Ban it with the same prefix rule as F1.

**F3 — AGREE-SHOULD-FIX**
- The replay job downloads the artifact by name only (`lean.yml:101-105`). Nothing in `lean.yml:107-128` hashes it or compares it to the checked-out source.
- The differential result is a stdout string compare inside the build job (`lean.yml:64-66`), so any build-time execution in that job can forge it.
- I rate it below blocking because it is not independently exploitable: it needs F1, S4, N1 or N2 for execution. The source-to-artifact gap is also the already agreed "no `Band.*` definition is pinned" finding seen from the other side. Once definitions are pinned and the execution holes are closed, what remains is hardening.

## Reviewer N

**N1 — AGREE-BLOCKING**
- `_raw_at` (`check_lean_sources.py:309-316`) and its call site (line 279) do not check for a preceding dot. The `INTERP` path does have that guard (lines 291-293).
- Input `def y := x.r"\"" ⏎ #eval evil -- "` stripped to `def y := x.` plus blanks, with no hits. The control `x.r "a" ⏎ #eval evil -- "` did flag `#eval`.
- Lean reads `x.r` as one identifier followed by the ordinary string `"\""`, so the `#eval` is live and the trailing `-- "` is a comment.

**N2 — AGREE-BLOCKING**
- `!` is in `OPERATORS` (line 34), so `opens_comment` (lines 67-70) returns False right after `s!`. `skip_gap` (lines 72-94) then stops at `/` or `-`, and the string is treated as a normal literal and blanked whole (lines 269-273).
- `s!/- -/"a{by native_decide}b"` and `s!-- ⏎"a{by native_decide}b"` both gave no hits. The spaced control `s! /- -/"…"` flagged `native_decide`.
- This is the same root cause as the agreed S4 regression and should be fixed with it. Holes hold only terms, so the kernel replay still catches a hidden `sorry` or `native_decide`; the source-scan requirement is what fails.

**N3 — AGREE-SHOULD-FIX (not blocking)**
- `ReplayCheck.lean:248-251` does look up only `data.constants`, through `getImplementedBy?` and `isExtern`. For an imported declaration these binary-search the entries of the declaration's own module.
- For compiler-produced oleans that is sound: entries are sorted and same-module, and the fixtures in `test_replay_fixtures.sh:15-23,51-52` cover the honest path.
- The crafted-olean scenario does not make it blocking. Someone who can craft the olean can simply omit the entry, so rejecting non-empty entries proves nothing more about a hostile artifact. The attribute also only affects compiled code, not what the kernel replay establishes.
- The proposed fix is still worth taking: it is simpler, stricter and consistent with the direct `data.entries` scan at lines 242-245.

**N4 — AGREE-SHOULD-FIX**
- `lean.yml:119` puts `$art` before `$trust`, so an artifact containing `trusted/Statements.olean` would shadow the pinned statements that `ReplayCheck.lean:6` imports.
- Today `check_artifact.py` (`allowed`/`package_stem`, run at `lean.yml:120` under `set -e`) rejects any path outside `Band`/`BandDiff` before `lean --run` at line 123, so this is not currently exploitable.
- The ordering leaves the pin's integrity resting on that one Python check. Swap it, and swap the same order in `test_replay_fixtures.sh:34`.

CROSS-CHECK DONE