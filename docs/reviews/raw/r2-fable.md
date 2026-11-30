## Item-by-item

I ran both scanners' strip functions on test strings from a scratch script outside the trees; nothing was built or compiled. Paths are relative to each PR's worktree.

| item | PR | file:line | position | severity | reason |
|---|---|---|---|---|---|
| Neon B1-1a: nested `{}` in `s!` holes | 1 (all) | `scripts/check_lean_sources.py:100-114` | AGREE | BLOCKING | Confirmed: `scan` returns on the first `}` (line 113) with no depth count. Neon's input followed by `set_option debug.skipKernelTC true … sorry` and `-- "` gives zero TOKEN hits; a plain `s!"{ 0 }"` control catches both. |
| Neon B1-1b: `r"\""` desync | 1 | `check_lean_sources.py:51-80` | DISAGREE | none | The scanner ends a zero-hash raw string at the first `"` (line 67-68), as Lean does. The trailing `"` opens a string in both, so there is no desync. |
| Neon B1-1c: META misses `elab_rules`, `run_meta`, `run_elab`, `builtin_initialize`, `declare_syntax_cat` | 1 | `check_lean_sources.py:28-30` | PARTLY | BLOCKING together with N1 | Confirmed: none match. They only matter with `Lean` in scope, which N1 shows is reachable. `debug.proofAsSorry` would surface as `sorryAx` in the audit and `csimp` needs a proved theorem, so those two are NITs. |
| My B1-1: `f'"'"` read as a char literal | 1 (all) | `check_lean_sources.py:150-155, 184-192` | AGREE (re-run) | BLOCKING | Zero hits again. This is a second bypass, independent of Neon's. |
| Neon: `table.rs` "proved … by the tests" | 1, 4, 5 | `reference/src/table.rs:110` | AGREE | SHOULD-FIX | Present in all three trees; #2 already rewords it (`table.rs:172`). |
| Neon: Traverse docstring | 1 | `proofs/Band/Traverse.lean:18-20` | AGREE | NIT | `pickFrom` does not appear in `Band/Basic.lean`, so `bandPick` is a separate definition. `V1-band.md:30` is accurate; only the docstring is loose. |
| My S1-1 (`#eval`, `notation`, imports) | 1 | `check_lean_sources.py:23-30` | AGREE | import part BLOCKING (N1), rest SHOULD-FIX | Run confirms `#eval`, `notation` and `import Std.Tactic.BVDecide` all pass. |
| My S1-2 (names pinned, not statements) | 1 | `scripts/check_axioms.py:14-41` | AGREE | SHOULD-FIX | Unchanged. |
| B2-1 (both): Compare is a cost model | 2 | `proofs/Band/Compare.lean:6-11, 236, 256`; `README.md:12`; `docs/proofs/V1-band.md:43` | AGREE | BLOCKING | `pickFrom` occurs in `Compare.lean` only in comments and docstrings. Rewording is enough to unblock; instrumenting is the better fix. |
| Neon B2-2a: block comments do not nest | 2 | `scripts/check_verus_sources.py:48-55` | AGREE | BLOCKING | `/* /* */ " */ assume(false); // "` gives zero hits. The docstring (line 4-5) states the non-nesting, which is wrong for Rust. |
| Neon B2-2b / my S2-2: raw strings | 2 | `check_verus_sources.py:72-85` | AGREE | BLOCKING (I upgrade) | `r#"""#; assume(false); // "` gives zero hits. |
| Neon B2-2c / my S2-3: paren attributes, `cfg`, `unsafe` | 2 | `check_verus_sources.py:20-30` | PARTLY | BLOCKING for `cfg` and plain `external`; rest SHOULD-FIX | None match. `Cargo.toml:15-20` allowlists only `verus_only`, not `verus_keep_ghost` as Neon says. A `cfg` split between what cargo builds and what Verus verifies is not covered by `--no-cheating` (`lean.yml:78`). I did not check which forms this Verus release accepts. |
| Scorer adapter unverified (both; my S2-1) | 2 | `reference/src/band.rs:17, 69-78`; `README.md:18` | AGREE | SHOULD-FIX | Wording fix or a slice-based core. |
| Neon: `replay_cases` leniency and self-comparison | 2 | `reference/src/bin/replay_cases.rs:27-34, 79-83`; `lean.yml:59, 83` | AGREE | SHOULD-FIX (step label); parsing is a NIT | `dump_cases` output already comes from `band_core::band_pick` (`band.rs:78`), so the "Differential test of the Verus band_pick" compares `band_core` with itself through a second adapter. `banddiff` is the only independent oracle. |
| Neon: "before `unwrap`" | 2 | `docs/proofs/V1-verus.md:33` | AGREE | NIT | Wording only. |
| Neon: "every partial sum in −50900..56" | 4 | `docs/proofs/V3-weights.md:9`; PR body | AGREE | SHOULD-FIX | `deliverySteps` (`RuleAsWeights.lean:174`) sums to 20,000, so the inner prefix sums exceed 56. True only of the outer fold. I did not check Neon's lower figure of −22,500. |
| `genuineCtorIdxImpl` and dead `packageModule` entries (both; my S4-1) | 4, 5 | `proofs/AuditCmd.lean:15, 55-75` | AGREE | SHOULD-FIX | The exemption is by name only; `genuineCtorIdx` (line 36-50) does check `implemented_by`, the `_impl` side does not. |
| Neon: unchecked test-plan boxes, no CI link | 4, 5 | `prs/pr4.json`, `prs/pr5.json` | AGREE | Merge precondition | I have no CI evidence for any head. |
| Neon: `\r` not skipped | 4 | `proofs/WeightsDiff.lean:21` | AGREE | NIT | `BandDiff.lean:30` skips it. |
| My B5-1 / Neon should-fix: thin `dump_check` | 5 | `reference/src/bin/dump_check.rs:106-150`; spec §8, §10 (`:694`, `:713`) | PARTLY with Neon (same facts; I rate it higher) | BLOCKING | Spec §10 says "the differential test in section 8 passes in CI". Steps are below 30,000, with no ±1 limits and no 99/100/101 spreads. `diff` counts can be a tracked follow-up, since V2b is disclosed as out of scope. |
| Neon: `CheckDiff` treats any non-zero tag as error | 5 | `proofs/CheckDiff.lean:115` | AGREE | NIT | Fold into the B5-1 fix. |
| Neon: `check_noSaturation` statement weaker than the doc | 5 | `proofs/Weights/CheckSound.lean:218-220`; `docs/proofs/V2-checker.md:21` | PARTLY | NIT | The statement equates the saturating `score` with plain `Int` sums (`Checker.lean:75-83`) and bounds it, which is the observable claim. Exposing the per-contribution equality is fine but not needed. |
| Neon: dead `*_for_test` wrappers | 5 | `reference/src/checker.rs:421-435` | AGREE | SHOULD-FIX | No callers in the tree. |
| Neon: `rust_rem_zero_iff` missing | 5 | `V2-checker.md:39`; spec `:439` | AGREE | SHOULD-FIX | No `tmod` or `rust_rem` anywhere in `proofs/`; the spec asked for the lemma. |
| My S5-1 (`checkOk` iff) | 5 | `proofs/Weights/Checker.lean:130-133` | AGREE | SHOULD-FIX | Neon did not raise it. Without it, "passes" is characterised in one direction only. |
| My S5-2 / Neon (d)2: no V1 composition | 5 | — | AGREE | SHOULD-FIX | Both reviews ask for the bridge to `bandPickSat_eq_bandPick`. |
| Neon nits: tight bound 1,580,099; `CheckReport` fields unproved | 5 | `CheckSound.lean:220`; `Checker.lean:60-67` | AGREE | NIT | The bound follows from `tieSpread < 100`. |

**Correction to my round-1 B5-1:** I said there were no `i64` extremes. The base is a full-range random `i64` shifted right by 0 to 39 bits (`dump_check.rs:142`), so the base path is exercised. It also means every random table fails on base, so only the two named tables reach `Ok`.

## New points

- **N1: `Lean` is reachable without `import Lean`** (PR #1, all trees; `check_lean_sources.py:28-30`). 
  - The scan bans only the literal `import Lean`. `proofs/AuditCmd.lean:4` imports `Lean`, so `import AuditCmd` brings it in transitively.
  - Combined with the unbanned `run_meta`, `run_elab` and `elab_rules`, this gives metaprogramming with no lexer trick. That code can set the kernel-skip option by constructing its name, never writing `debug.skipKernelTC`.
  - This is reasoning from the regex, not a compiled exploit.
  - Fix: an import allowlist (`Band.*`, `Weights.*`, `TrialWatch`, the diff roots) plus Neon's extra tokens.
- **N2: `lakefile.toml` is outside the gate** (all PRs). 
  - The scan reads only `*.lean` (line 211) and no CI step checks the lakefile. `[leanOptions]` there already sets `warningAsError`, the option the scan forbids changing in source.
  - A lakefile edit adding a kernel-skip option or extra Lean arguments would pass every step. I did not test that 4.36 honours it this way.
  - Fix: pin the lakefile's option table in CI.
- **N3: one fix covers the Lean side.** A kernel replay step (lean4checker or equivalent) on the built `.olean` files would cover both B1-1 bypasses, N1 and N2. With it, the remaining scanner defects drop to SHOULD-FIX.
- **N4: no current source uses any bypass.** The import list across all five trees is package modules only, plus `Lean` in `AuditCmd`. `verified/src/lib.rs` has no `cfg`, `unsafe` or `verifier` attribute. The scan blockers are about the gate, not about the proofs at these heads.

## Final verdicts

| PR | merge-ready | blocking items that must be fixed first |
|---|---|---|
| #1 V1 Band | **NO** | (1) B1-1: fix both demonstrated bypasses, the identifier-prime char literal and nested braces in `s!` holes. (2) N1: import allowlist and the missing META tokens. A kernel replay step in CI can replace (1) and (2). |
| #2 Verus + Compare | **NO** | (1) Restack on fixed #1. (2) B2-1: reword `Compare.lean:5-11`, `README.md:12` and `V1-band.md:43` to "cost model", or instrument `pickFrom`. (3) B2-2: nesting comments, raw strings, and bans on `cfg(verus_*)` and the plain or parenthesised `external` forms in `check_verus_sources.py`. |
| #4 V3 Weights | **NO** | (1) Restack on fixed #1. (2) Green CI on the restacked head. Nothing of its own blocks; the partial-sum wording, `table.rs:110` and `AuditCmd` tightening are should-fix. |
| #5 V2 Checker | **NO** | (1) Restack on fixed #1. (2) B5-1: extend `dump_check` to the spec §8 item 1 cases (steps at `i64::MIN/MAX`, limits ±1, spreads 99/100/101, many passing tables). (3) Green CI. The V2 reading still awaits David's sign-off, which the PR itself says. |