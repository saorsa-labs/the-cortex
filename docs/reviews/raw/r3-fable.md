## Item-by-item

No Lean toolchain is installed here, so the Lean-behaviour claims (`f!`, `import Lake`, `#eval` IO) are from the scanner code plus my knowledge of 4.36, not from compiled exploits. Paths are relative to each PR's worktree.

| item | PR | file:line | position | severity | reason |
|---|---|---|---|---|---|
| M1: `f!"…"` bypass | 1 (all trees) | `scripts/check_lean_sources.py:162-173` | AGREE | BLOCKING | Only `s!"` and `m!"` reach `parse_interpolated` (`:164`). On `f!"{ '"' }"` the plain-string path (`:169`, `:82-91`) closes on the inner `"`, and the real closing quote opens a fake string that blanks what follows. I believe `println!` and `dbg_trace` take unprefixed interpolated strings too, so adding `f!` alone would not close the class. |
| M2a: `include!` / `#[path]` | 2 | `scripts/check_verus_sources.py:92-93` | AGREE | BLOCKING | Only `verified/**/*.rs` is read. An `include!` of a non-`.rs` file, or a `#[path]` pointing outside `verified/`, brings in unscanned code. Same class as B2-2c. `verified/src/lib.rs` uses neither today. |
| M2b: `'\u{…}'`, unclosed string at EOF, `macro_rules!` | 2 | `check_verus_sources.py:57-67, 74-85` | PARTLY | SHOULD-FIX | Both gaps exist: `:59-62` handles only `\x`, and the loop at `:74-81` ends without raising. I found no exploit for either. An unclosed plain string does not compile, and the raw-string case is already B2-2b. `macro_rules!` cannot build an `assume` token without a new dependency, and the build is `--locked`. |
| M3: `#eval` build-time IO | 1 (all trees) | `check_lean_sources.py:23-30`; `.github/workflows/lean.yml:39-51` | AGREE (I upgrade from SHOULD-FIX) | BLOCKING | `#eval` matches neither regex and needs no import for `IO.FS.writeFile`. `lake build` (`:42`) runs in the same job and checkout as the audit (`:47`) and `check_axioms.py` (`:51`). So it can rewrite either, or `.lake` build outputs, before they are used. It is a visible token with no lexer trick, the same standard that made N1 blocking. No tree uses `#eval` today. |
| M4: partial-sum wording | 4, 5 | `proofs/Weights/RuleAsWeights.lean:8`; `docs/proofs/V3-weights.md:9` | AGREE | SHOULD-FIX | The same sentence is in both files and in both trees. `fixedRule_bounds` (`:212`) bounds only the final score. I still have not checked Neon's inner range. |
| N1 correction | 1 (all trees) | `lakefile.toml:11-13`; `proofs/AuditCmd.lean:1-5`; `check_lean_sources.py:29` | AGREE with Neon; N1 stands | BLOCKING | My `import AuditCmd` route was wrong. `AuditCmd` is in no `lean_lib`, so no `.olean` exists for it, and it imports `Band` and `BandDiff`. The conclusion holds: `import Lake` and `import Std.Tactic.BVDecide` both pass the regex and bring `Lean` in. `import all Lean` also evades the regex, though I am not sure 4.36 allows it across packages. The fix is unchanged: an import allowlist plus the missing META tokens. |
| N3 caveat | 1 (all trees) | `lean.yml:41-51` | AGREE | SHOULD-FIX as a design; M3 stays BLOCKING | Replay in the same job after `lake build` is not trustworthy. A source ban on `#eval` depends on the scanner having no lexer bypass. So either fix the scanner fully, or run replay and audit in a separate job that takes only the `.olean` files and never builds PR code. |
| CI evidence | 1, 2, 4, 5 | `prs/pr4.json`, `prs/pr5.json` | PARTLY changes verdicts | — | It clears the "green CI" precondition I listed for #4 and #5; both bodies still show 3 unticked boxes, which is a NIT. It does not touch the gate blockers, because a bypass produces a green run. It also does not touch B2-1 or B5-1, which are content gaps that CI does not test. |

Stacking, from the PR metadata and git ancestry: #2 and #4 are based on #1's branch, #5 on #4's, and all three contain 8f55d30. The #1 scanner fixes will reach them by rebase, and CI must be re-run on each.

## Final verdicts

Do not merge any of the four yet. The gate blockers concern the CI gate, not the proofs: no source at these heads uses any bypass (imports are package modules only, and there is no `#eval`).

| PR | merge-ready (YES/NO) | blocking items that must be fixed first |
|---|---|---|
| #1 V1 Band | **NO** | In `check_lean_sources.py`: (1) nested braces in interpolation holes (B1-1a). (2) `f'"'` read as a char literal (my B1-1). (3) M1: every interpolated-string form, not only `s!` and `m!`. (4) N1: import allowlist plus `elab_rules`, `run_meta`, `run_elab`, `builtin_initialize`, `declare_syntax_cat`. (5) M3: ban `#eval`. Alternative to 1-4: kernel replay and the axiom audit in a separate job that does not build PR code; (5) is still needed. |
| #2 Verus + Compare | **NO** | (1) Rebase on fixed #1. (2) B2-1: reword `proofs/Band/Compare.lean:6-11`, `README.md:12` and `docs/proofs/V1-band.md:43` to "cost model", or instrument `pickFrom`. (3) In `check_verus_sources.py`: nesting block comments, raw strings, bans on `cfg(verus_*)` and plain or parenthesised `external`, and M2a bans on `include!` and `#[path`. (4) Green CI on the new head. |
| #4 V3 Weights | **NO** (nothing of its own) | (1) Rebase on fixed #1. (2) Green CI on the new head. Once #1 is fixed and merged this is YES; M4 and the earlier should-fix items can follow. |
| #5 V2 Checker | **NO** | (1) Rebase on fixed #1 through #4. (2) B5-1: extend `reference/src/bin/dump_check.rs` to the spec §8 cases (steps at `i64::MIN`/`MAX`, limits ±1, spreads 99/100/101, many passing tables). (3) Green CI on the new head. (4) David's sign-off on the V2 reading, which the PR itself asks for. |

Merge order once fixed: #1, then #2 and #4, then #5.