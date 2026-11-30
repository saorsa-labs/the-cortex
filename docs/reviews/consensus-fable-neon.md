# The Cortex proof stack: Fable and Neon consensus review

Date: 23 Nov 2026, 22:03 to 23:25 London. Read-only review: no pushes, PR comments or merges.
Reviewers: Claude Fable (model `claude-fable-5-2`, run with the Claude Code CLI `claude -p` on David's Mac) and Neon (`gemini-4-neon-xhigh`, run with Antigravity `agy --print --mode plan --sandbox` on David's Mac). The ACP route for Claude (`acpx claude`) didn't work, so the CLI was used. Details are in the Method section.

Heads reviewed (CI green at each head, checked with `gh pr checks`):

| PR | branch | head | base |
|---|---|---|---|
| #1 V1 Band (Lean) + audit/scan | cursor/lean-band-v1-3f0a | 8f55d30 | main |
| #2 Verus band_core + Lean comparison bounds | cursor/band-verus-compare-f411 | e9efa8c | #1 |
| #4 V3 fixed rule as weights | cursor/weights-v3-5fcc | 4496894 | #1 (already on 8f55d30) |
| #5 V2 checker soundness | cursor/checker-v2-5fcc | 3bab4b3 | #4 |
| #7 V5 Trial/Watch (full review) | cursor/trial-watch-v5-d6f6 | 0a9eda1 | #1 |

Note: CI being green doesn't clear the gate blockers below. A scanner bypass would also produce a green run. Neither reviewer found any bypass actually used at these heads. Imports are package modules only, there's no `#eval`, and `verified/src/lib.rs` has no `cfg`, `unsafe` or escape attributes. The gate blockers are about whether CI can be trusted from now on, not about any of the current proofs being wrong.

## Per-PR verdicts (agreed by both)

| PR | merge-ready | blocking items that must be fixed first |
|---|---|---|
| #1 | **NO** | G1 to G5 (Lean gate) |
| #2 | **NO** | Rebase on fixed #1 and get green CI; B2-1; B2-2 (Verus scan) |
| #4 | **NO, nothing of its own** | Rebase on fixed #1 and get green CI. Becomes YES once #1 is fixed and merged. |
| #5 | **NO** | Rebase on fixed #1/#4 and get green CI; B5-1; David's sign-off on the V2 reading (the PR asks for it itself) |
| #7 | **NO** | B7-1 to B7-5 below, and the PR #1 gate fixes once it is rebased |

Merge order once fixed: #1, then #2 and #4, then #5. #7 comes after #2, because the two share the `verified/` layout.

## Agreed blocking issues

### PR #1 (and every PR stacked on it): the Lean CI gate
The axiom audit (`proofs/AuditCmd.lean`) reads the built `.olean` files and doesn't replay the kernel. So `set_option debug.skipKernelTC`, metaprograms and build-time IO are only kept out by the text scan `scripts/check_lean_sources.py`, which is identical in all five trees.
- **G1, nested braces in interpolation holes**, `scripts/check_lean_sources.py:100-114`. `scan(..., end_on_brace=True)` stops at the first `}` because it keeps no depth count. Input like `s!"{ let _ : C := { id := 0 }; let _ := '"'; 0 }"` desynchronises the scanner and blanks out the commands that follow. Fable confirmed this by running the strip function on test input.
- **G2, identifier prime read as a char literal**, `check_lean_sources.py:150-155, 184-192`. In `def g : Nat := f'"'"`, the scanner reads `'"'` as a char literal. A following `set_option debug.skipKernelTC true in theorem bad : False := sorry` then gets 0 hits. Fable confirmed this on test input, and Neon agreed: `:150` lacks the identifier-character check that `:53` and `:163` have.
- **G3, other interpolated-string forms**, `check_lean_sources.py:162-173`. Only `s!"` and `m!"` go to the interpolation parser, so `f!"{ '"' }"` causes the same desync. Neon's M1; Fable agreed and added that other macros that take interpolated strings need the same treatment.
- **G4, imports and metaprogramming**, `check_lean_sources.py:23-30`. Only the literal `import Lean` is banned, but `import Lake` or `import Std.Tactic.BVDecide` brings `Lean` in. Also not banned: `elab_rules`, `run_meta`, `run_elab`, `builtin_initialize`, `declare_syntax_cat`. Fix with an import allowlist (`Band.*`, `Weights.*`, `TrialWatch`, the diff roots) plus those tokens. This came from Fable's N1. Neon corrected Fable's original route (`import AuditCmd` would be cyclic), but the conclusion stands.
- **G5, `#eval` is build-time IO that runs before the audit**, `check_lean_sources.py:23-30` and `.github/workflows/lean.yml:39-51`. `#eval` needs no import. It runs during `lake build`, in the same job and checkout as the audit and `check_axioms.py`, so it could rewrite either of them. Ban it. Neon's M3; Fable upgraded this to blocking.
- **G6, `lakefile.toml` is outside the gate**, `check_lean_sources.py:211` and `lakefile.toml [leanOptions]`. A lakefile edit adding a kernel-skip option or `moreLeanArgs` would pass every step. Pin the option table in CI. This is Fable's N2. Neon rated it BLOCKING in round 2. Fable's final list for #1 doesn't name it explicitly but folds it into the separate-job alternative below. Treat it as blocking.
- **Agreed alternative to G1 to G4 and G6:** run a kernel replay (lean4checker or equivalent) and the axiom audit in a separate CI job that only takes the `.olean` files and never builds PR code. G5 (`#eval` ban) is still needed either way.

### PR #2
- **B2-1, the comparison bound is a cost model, not a property of `pickFrom`**, `proofs/Band/Compare.lean:5-11, 236-265`, `README.md:12`, `docs/proofs/V1-band.md:43`. `selectionCounts` is a standalone function. `pickFrom` appears in `Compare.lean` only in comments, and no theorem links the counts to `pickFrom`, `bandPick` or `band_core::best_index`. So "proved on the `pickFrom` traversal" overstates what's proved. Fix: reword to "a bound on a cost model of the Lean specification", or instrument `pickFrom` to return `(outcome, count)` and prove `.1 = bandPick`.
- **B2-2, Verus source scan bypasses**, `scripts/check_verus_sources.py`:
  - block comments don't nest (`:48-55`);
  - raw strings aren't parsed (`:72-85`). Fable checked `r#"""#; assume(false); // "` and `/* /* */ " */ assume(false); // "`: both give 0 hits;
  - `cfg(verus_only)` / `cfg(verus_keep_ghost)` aren't banned (`:20-30`), and these can make `cargo build` compile different code from what Verus checks, which `--no-cheating` doesn't cover;
  - plain and parenthesised `external` forms aren't banned;
  - code outside `verus!` isn't rejected;
  - `include!` and `#[path = ...]` can pull in unscanned files (`:92-93`; Neon's M2a).

  The same script is in PR #7.

### PR #5
- **B5-1, the differential test falls short of spec §8/§10**, `reference/src/bin/dump_check.rs:104-155` against `PROOF-SPEC-V2-CHECKER.md:694, 713`. The test uses 30 tables with steps below 30,000. It has no `i64::MIN/MAX` steps, no ±1 cases around `MAX_STEP`/`MAX_TIE_STEP`/`MAX_BASE`, and no spreads of 99/100/101. Only 2 tables pass, because every random table fails on its base. This test is the only link between `Checker::check` in Rust and the Lean `check`. Also check `tag == 1` in `proofs/CheckDiff.lean:115`. `diff` counts (V2b) can be a tracked follow-up.

### PR #7 (V5, full review at 0a9eda1)
- **B7-1, the Verus step contracts don't pin the state update**, `verified/src/lib.rs:398-417, 462-475`. An empty body satisfies every `ensures` of `Trial::step`. Resetting `stats` while `Running` satisfies every `ensures` of `Period::step`. So the claim at `docs/proofs/V5-trial-watch.md:71` that Verus proves T1/T5/W6-style behaviour is not met. Fix:
  - postconditions saying stats are unchanged when the state is terminal, and that both `typical` and `total` are pushed with the new samples when running;
  - `Rejected ==> n == LAST_LOOK`;
  - a constraint on `PeriodEnd`.

  Raised by Neon. Fable agreed and said it had missed this. The existing bodies are believed correct, so only the contracts are weak.
- **B7-2, the Lean-vs-Rust differential test is missing** (spec §10, `PROOF-SPEC-V5-TRIAL-WATCH.md:204, 249`; the doc's "Tests" section admits this). Nothing runs `Trial::step`/`Period::step` against `runTrial`/`runPeriod`. `zcheck` only tests `paired_better`/`paired_worse` with degenerate cases, and `tests/exact_z_vs_float.py` is a third, separate transcription. This blocks unless David explicitly waives §10 item 3, in which case the PR and doc must say "Lean statements proved; V5 not done".
- **B7-3, `verified/` collides with PR #2.** Both PRs create `verified/Cargo.toml`, `verified/Cargo.lock`, `verified/src/lib.rs` and `verified/rust-toolchain.toml`: #2 as crate `band_core`, #7 as crate `trial_watch`. CI verifies only one manifest (`lean.yml:77-78`), and both PRs also edit `lean.yml`, `check_axioms.py`, `README.md`, `docs/proofs/V1-band.md` and `.gitignore`. Fix: use `verified/band_core/` and `verified/trial_watch/` (or a workspace), repoint `zcheck/Cargo.toml:10` and `reference/Cargo.toml`, and run one verify step per crate.
- **B7-4:** the PR body says "Draft. Do not merge." Remove it once the above are done.
- **B7-5, W4 claims more than it proves**, `proofs/TrialWatch.lean:628-633` and `docs/proofs/V5-trial-watch.md:45`. The hypothesis covers every prefix, not only counted, ready looks, and that isn't disclosed. Both rate it BLOCKING. How to fix it is disputed; see the dispute section.
- **Spec map:** all 26 spec IDs map to real theorems in `proofs/TrialWatch.lean`, with none mismapped or missing, and the three `Lawful` lemmas are proved. The three earlier findings at 92f4b38 are resolved: Band is now imported and used, the total tally is kept, and adopt/stop/reject now move the state.
- **R5 `hfresh` (`TrialWatch.lean:940-945`): both reviewers accept it for merge.**
  - It assumes the point isn't already on a trial of `p`. That's needed: without it, the single-step statement is false for an arbitrary `pt` that's already on a copies trial of a removed `p`.
  - It isn't vacuous. At `fixedOnly` it states the full guard.
  - It is disclosed in the PR body, the doc and the docstring.
  - Neither reviewer found a theorem proving it holds in reachable states. Neon pointed out that `hfresh` isn't itself an invariant, because a live re-entry has `onTrial p .live` with `p` removed. The invariant to prove later is "removed ⇒ trial mode is live".

## Disputes left open
1. **How W4 is fixed (that it's BLOCKING is agreed).** Both reviewers' final position is that W4 blocks. `runPeriod_no_fire_of_compliant` (`TrialWatch.lean:628-633`) requires "no fire" at every prefix, including non-look and not-yet-ready prefixes. The docstring (`:628-629`) and doc row (`docs/proofs/V5-trial-watch.md:45`) say "no look". For the paired test, any positive first sample fires at n = 1, so the claim is wider than the theorem.
   - Neon: fix it in Lean by restricting `hc` to counted, ready looks. Neon estimates about 5 lines in the existing `go` induction and calls this strictly better than narrowing the doc.
   - Fable: the theorem is sound but the claim isn't. Either remedy clears the blocker: weaken `hc`, *or* correct the docstring and doc row to state the all-prefix hypothesis. Fable estimates the Lean fix at 15 to 25 lines (a case split around `hfire` at `:655-669`), so "cheap, but not free".
   - Recommendation: do the Lean fix, which satisfies both reviewers. A doc-only fix satisfies Fable but not Neon.
2. **`Period::step` and `PeriodEnd` (`verified/src/lib.rs:469-475`).** No `ensures` constrains an early `PeriodEnd`.
   - Neon: fold it into the B7-1 contract fix, with biconditional outcome postconditions.
   - Fable: SHOULD-FIX. Add `final.outcome == PeriodEnd && old.outcome == Running ==> n == LAST_LOOK`.
   - It costs one line next to B7-1, so add it there.
3. **`genuineCtorIdxImpl` (`proofs/AuditCmd.lean:31-74`)** was settled as SHOULD-FIX. Neon downgraded its own blocker in round 2. It's recorded here only because it was argued.

## Agreed should-fix (not blocking)
- #1/#4/#5: `reference/src/table.rs:110` says "proved on all 65,536 inputs by the tests" (#2 already rewords it).
- #1: `check_axioms.py:14-41` pins names, not statements, so a weakened theorem with the same name passes.
- #1: the `notation`/`instance` bans.
- #2: there's no verified `impl Scorer`. Every scorer, including `FixedRule` and `PointsTable`, goes through the unverified `ScoreAdapter` (`reference/src/band.rs:15-21, 69-78`), so the docs understate the gap. Fix: a slice-based core or clearer wording.
- #2: `replay_cases` compares `band_core` with itself through a second adapter (`lean.yml:59, 83`). Relabel it; `banddiff` is the only independent oracle.
- #2: Neon's M2b: `'\u{...}'` char literals and unclosed strings at EOF in the Verus scan.
- #4: "every partial sum lies in −50900..56" (`docs/proofs/V3-weights.md:9`, `RuleAsWeights.lean:8`, PR body) holds only for the outer fold. Inner delivery sums reach +20,000; Neon gives −22,500..20,000.
- #4/#5/#7: `genuineCtorIdxImpl` is name-based. Add `numCtors > 1` and a `defnInfo` check, and don't exempt it from the `partial` check.
- #4/#5: the dead `WeightsDiff`/`CheckDiff` entries in `packageModule`.
- #5: `checkOk_passes` goes one way only. Prove the iff, since `stepFailures_nil` already is one.
- #5: add the V1 bridge `checkOk t → ∀ f, Band.inI64 (t.score f)`, feeding `bandPickSat_eq_bandPick`.
- #5: add a multi-feature dominance corollary.
- #5: `rust_rem_zero_iff` (Rust `%` vs Lean `%`), which the spec asked for (`:439`).
- #5: remove the dead `*_for_test` wrappers in `checker.rs:421-435`.
- #7: there's no `Reachable` predicate linking `Point` states to the `runTrial`/`runPeriod` folds, and no forward adopt/stop/reject lemmas.
- #7: P2 (`:1039-1043`) is narrowed by the same `hnot` as R5 and a fixed event, which isn't disclosed.
- #7: add the hypothesis-free R5 no-op lemma and the "removed ⇒ live" invariant.
- #7: the clock isn't monotone and `coolingLen = 0` is allowed. Record these under Q1.
- #7: one `(Tt, Tw)` is used for both modes, and `adoptedOn` is unused (Q3/Q4).
- #7: Q11 is answered as the wrong question (doc `:25` vs spec `:242`).
- #7: the `zcheck` tests are degenerate.
- #7: public fields and no verified constructors.
- #7: the B2 docstring claims a `k·4096` bound that isn't proved. B2 itself is EXACT against the spec.
- #7: doc `:71` should say "hand mirrors of", and B1 doesn't give the Verus overflow proof.

## Agreed nits
- `Traverse.lean:18-20`: the docstring implies `bandPick` *is* the `pickFrom` traversal.
- `bandPick_fields` has a redundant `hi`.
- `table.rs:11` has a broken rustdoc link.
- `V1-verus.md:33`: the "before unwrap" wording.
- `decide` vocabulary: #1/#2 docs call kernel `decide` checks "tests", while #4/#5 use them as proofs. Pick one term.
- `WeightsDiff.lean:21` doesn't skip `\r`.
- `check_noSaturation` wording vs the doc. Both agree the statement is enough.
- The tight bound is 1,580,099, against the stated 1,580,224.
- `CheckReport` fields aren't proved.
- #7: dead branch `lib.rs:502-503`.
- #7: `lean.yml:44` step name and `#audit_band` naming.
- #7: README omits `--triggers-mode silent`.
- Unticked test-plan boxes in the #4/#5 bodies.

## V2 reading (question d)
Both reviewers say the V2 reading is the right *minimum* and correctly disclaims bounding harm. That reading is: passing tables never overflow, every score stays within ±1,580,224, scores move monotonically in rtt, loss and delivery, tie features only reorder equal scores, and the fixed rule's own table passes. Harm is bounded by V1's band margin, not by the checker, and the docs should say that in one sentence. Before signing it off as "checker soundness", both want the following:
1. Completeness, i.e. the `checkOk` iff.
2. A link to the Rust checker: B5-1 now, a Verus contract on `Checker::check` later.
3. Composition with V1.
4. A multi-feature dominance corollary.

`Checker::diff` soundness (V2b) is a disclosed follow-up.

## Method
1. Round 1: independent reviews on the same prompt. Fable reviewed #1 to #5 plus a light pass on #7 at 92f4b38. Neon did the same.
2. When #7 moved to 0a9eda1, both models did a separate full V5 review on a second prompt.
3. Round 2: each model got the other's review and marked every item agree, disagree or partly.
4. Round 3: Fable assessed Neon's new round-2 points (M1 to M4) for #1 to #5, and gave a final answer on the one remaining V5 blocking dispute (W4). After that, every blocking item in #1 to #5 was agreed, and in #7 only how to fix W4 is still disputed.

Routes:
- **Claude Fable:** the Claude Code CLI, `claude -p --model claude-fable-5-2`, with read-only tools only (Read/Grep/Glob plus git/rg read commands; Edit/Write/Web disabled). JSON `modelUsage` confirmed `canonicalModel: claude-fable-5-2`.
- **ACP for Claude** (`acpx claude`, agent `@agentclientprotocol/claude-agent-acp@0.24.2`): the agent answers `initialize` when run directly, but `acpx` timed out at initialize once and returned "Internal error" once. So it wasn't used.
- **Neon:** `agy --print --model gemini-4-neon-xhigh --mode plan --sandbox --add-dir ~review-workspace`, with shell tools off (the headless run can't grant them). Some attempts hit an Antigravity sign-in prompt and were retried; each run eventually succeeded.

Raw reviews and prompts are saved alongside this file in `2026-11-23-consensus-fable-neon-raw/`. File prefixes: r1 is the independent round, v5 the full PR #7 review, r2 and v5x the cross-reviews, r3 the final round. Scratch copies are on the Mac in ~review-workspace/out/.

## Confirmation round 1: PR #1

Date: 23 to 24 Nov 2026, 23:35 to 00:01 London. Head reviewed: 8e0174fb3fb67d09ea53e8eb44bc39eb02beca62. CI was green at that head on both jobs, "build, audit, and differential test" and "kernel replay and axiom audit", per `gh pr checks 1`. Both models were given G1 to G6 and the diff from 8f55d30. Fable then had one cross-exchange on the points where it and Neon differed.

**Verdict, agreed by both: PR #1 is NOT merge-ready. It wasn't merged, and #2, #4 and #7 weren't retargeted.**

| item | status (agreed) | notes |
|---|---|---|
| G1 nested braces | FIXED | `scripts/check_lean_sources.py:106-131` now counts brace depth, and `test_lean_scan.py:34-39` tests it |
| G2 prime vs char literal | PARTLY | `f'"'` is fixed. Still open: `f 2'"'` and `h 'a''"'` (Fable checked both on the scanner), plus `f!'"'"` and `f?'"'"`, because `_id_char` (`:40-41`) omits `!` and `?`. `f!r"\""` also breaks `parse_raw` (`:59`) |
| G3 interpolated forms | PARTLY | Every `ident!"` is now treated as interpolated (`:204-216`). That's wrong for `foo!"{"` and `panic!"{/-"`, which aren't interpolated, and it misses `s! "{ … }"` with a space |
| G4 imports and metaprogramming | PARTLY | `IMPORT` (`:35-37`) is anchored to line start, so `import Band.Basic import Lean`, `import Init import Lean` and `prelude import Lake` all pass. `META` lacks `command_elab`, `term_elab`, `tactic`, `macro`, `init` and `run_tac` |
| G5 `#eval` ban | PARTLY | The ban exists (`:34`), but the G2 to G4 bypasses hide it, and a `command_elab` needs no `#eval` |
| G6 lakefile / toolchain | PARTLY | `check_lakefile.py` pins `lakefile.toml` exactly. Still open: no rejection of `lakefile.lean` (Lake prefers it), no pin on `lean-toolchain`, and no check against a committed `.lake/` |

**The replay job doesn't run PR code at build time: there's no `lake build`, and `finalizeImport` is called without extensions. But it still trusts inputs the PR controls:**
- `lean-toolchain` comes from the PR (elan runs with `--default-toolchain none`).
- `trusted/ReplayCheck.lean`, the scripts and the workflow are all taken from the PR checkout.
- The `.olean` artifact is the whole `.lake/build/lib/lean` directory, built by PR code.

**Agreed blocking items at 8e0174f:**
1. **Search-path shadowing and non-package oleans**, `.github/workflows/lean.yml:50-54, 86-90, 97` and `trusted/ReplayCheck.lean:14-18, 93-94, 106`. `LEAN_PATH` puts the artifact directory before the toolchain libdir, so planted files are picked up first:
   - A planted `Init/…olean`, such as `Init.Backdoor` holding an unchecked `theorem : False`, would be accepted by the import allowlist and never replayed.
   - A planted `Lean/Replay.olean` would replace the replay code itself and run PR code inside the replay job.

   Fix:
   - put the toolchain libdir first;
   - download the artifact into a clean directory and reject any file outside `Band.olean`, `Band/**` and `BandDiff.olean`;
   - fail if `git ls-files .lake` is non-empty;
   - check that every `Init.*` import resolves under the sysroot.
2. **Duplicate-name skip in the audit**, `trusted/ReplayCheck.lean:136-138`. `if seen.contains ci.name then continue` lets a decoy module, sorted first and never imported together with `Band.Sound`, hide a real theorem's axioms from both `required` and `check_axioms.py`. Fable first rated this should-fix, then upgraded it to blocking. Using it needs a scanner bypass to hide `sorry` (`warningAsError` and `TOKEN` catch a literal one), but the trusted checker shouldn't depend on the regex scanner. Fix: fail on any duplicate.
3. **Scanner bypasses (G2 to G5)**, as in the table above. Fix:
   - decide char literals the way Lean does, including after a number, a char literal, `!` or `?`;
   - treat only the known interpolating macros as interpolated, allow whitespace after them, and fail closed on others;
   - match `import` anywhere in the header and fail on any header token it doesn't recognise;
   - add the missing elaborator tokens;
   - add each bypass as a case in `test_lean_scan.py`.
4. **G6 residue.** Assert that `lean-toolchain` is exactly `leanprover/lean4:v4.36.0`, that no `lakefile.lean` exists, and that `.lake/` isn't tracked.

**Agreed should-fix:**
- Protect `trusted/`, `scripts/` and `.github/` with CODEOWNERS or branch protection, or take them from the base ref in the replay job.
- Derive the `leanchecker` module list from the artifact; it's hardcoded at `lean.yml:98`.
- The `implemented_by`/`extern` check matches extension names as literals (`ReplayCheck.lean:119-123`). Use the API, or add a negative fixture.
- Limit the `trusted/` scanner exemptions to `trusted/ReplayCheck.lean`.
- Test `META` and `IMPORT` on stripped text in `test_lean_scan.py`.

**Agreed nits:**
- The docstring at `check_lean_sources.py:10-13` still cites `AuditCmd.lean`, and `:100` mentions only `s!`/`m!`.
- `BandDiff.*` is allowed in the scan (`:247`) but rejected by `ReplayCheck.lean:15, 18`. This fails closed, so it's minor.
- The `lake build banddiff` at `lean.yml:63` is redundant.

**Removing `AuditCmd.lean`:** the axiom allowlist, the unsafe/partial/opaque/axiom rejections and the 26 REQUIRED names are all kept in `trusted/ReplayCheck.lean`, and real kernel replay plus an olean-level import check are improvements. The one regression is the duplicate skip (item 2).

Raw files: `2026-11-23-consensus-fable-neon-raw/c1-fable-pr1-confirm.md`, `c1-neon-pr1-confirm.md`, `c1x-fable-pr1-cross.md`.

## Confirmation round 2: PR #1

Date: 24 Nov 2026, 00:15 to 00:53 London. Head reviewed: ff1f66987a2b3d4886e8c3beb805fe998e5b07e3. CI was green on both jobs, per `gh pr checks 1`. Both models checked every round-1 item and looked for new bypasses. Both then cross-checked the items only the other had raised. Fable ran the scanner's own functions on test strings from a scratch script. Neither model ran Lean itself, so what Lean does with each input comes from reading the code.

**Verdict, agreed by both: PR #1 is NOT merge-ready at ff1f669. It wasn't merged, and #2, #4 and #7 weren't retargeted.**

### Round-1 items
| round-1 item | status (agreed unless noted) |
|---|---|
| Blocking 1: search-path order and non-package oleans | PARTLY. The toolchain libdir is now first (`lean.yml:97-98`), and non-package oleans and `Init.*` outside the sysroot are rejected (`check_artifact.py:14-21`, `ReplayCheck.lean:83-85, 148-155, 168-172`). The artifact still lands inside the PR checkout, though (new blocker A2). |
| Blocking 2: duplicate-name skip | FIXED (`ReplayCheck.lean:196-199`, `check_axioms.py:64-67`) |
| Blocking 3: scanner bypasses G2 to G5 | PARTLY. Every input listed in round 1 is now caught and tested (`test_lean_scan.py:89-133`). New inputs in the same classes still get through (S1 to S7). |
| Blocking 4: G6 residue | FIXED. `lean-toolchain` is pinned, `lakefile.lean` is rejected, and a tracked `.lake` fails (`check_lakefile.py:37-50`). |
| G1 nested braces | FIXED |
| Should-fix: CODEOWNERS | PARTLY. The file exists (`.github/CODEOWNERS:1-3`) but enforces nothing until branch protection is on (see below). |
| Should-fix: leanchecker module list from the artifact | FIXED, but `mapfile < <(…)` at `lean.yml:99` swallows a failure of `check_artifact.py` (R2, should-fix; it fails closed through `ReplayCheck`). |
| Should-fix: implemented_by/extern read through the API | Disputed; see below. |
| Should-fix: `trusted/` exemption only for `ReplayCheck.lean`; META/IMPORT tests; nits | FIXED |

### Agreed blocking items at ff1f669 (Fable's list of nine; Neon endorsed every Fable item)
- **A1 / R1, replay consistency**, `trusted/ReplayCheck.lean:133-134, 195-214`. `replayOne` zips `constNames` with `constants` without checking that the sizes match, that names are unique, or that `constNames[i] == constants[i].name`. The audit then walks `data.constants`, and `collectAxioms` returns nothing for a constant missing from the environment. So a crafted olean could make a forged or unreplayed theorem look axiom-free. Fix:
  - require equal sizes, unique names and matching names;
  - fail if any audited constant is absent from the replayed environment.
- **A2, artifact directory and olean parts**, `lean.yml:85-90`, `check_artifact.py:14-21`, `ReplayCheck.lean:112-128`. The artifact is downloaded into `artifacts/oleans` inside the PR checkout. Nothing cleans that directory or checks it for tracked files. A file committed there, such as `Band/X.olean.server`, would survive the download. `readPart` audits only the last part, and `.olean.private` is read only if a `.server` file exists. This makes A1 reachable without running any code during the build. Fix:
  - download outside the checkout (`${{ runner.temp }}`);
  - reject `.server`/`.private` files, or require exactly one part;
  - match exact Lake file names.
- **S1 (N1), interpolation macros that aren't tokens in proof files**, `check_lean_sources.py:32-33, 247-262`. `m!`, `throwError`, `throwErrorAt` and `v!` come from `Lean.*`, which proof files can't import, so in proof files they're plain identifiers. Dotted names like `x.s!"…"` and `x.r"…"` have the same problem. Fix: limit the list to `Init` tokens (`s!`, `f!`, `println!`) and add a dot guard.
- **S2 (N2), number literals with a base prefix swallow letters**, `:109-113`. `0x1r"\""` and `0x1s!"…"` both desync the scanner. Fix: consume only valid digits for the base.
- **S3 (N4), `notation`/`infix`/`infixl`/`infixr`/`prefix`/`postfix` aren't banned**, `:25-29`. A `local notation` can define a token containing `"` or `/-`, which desyncs the scanner.
- **S4 (N5), `--` or `/-` straight after an operator character**, `:196, 204`. For example `<--` or `{ x : Int //-x = 0 }`. Fix: don't open a comment there, or fail closed.
- **S5, a comment between an interpolation macro and its string**, `skip_ws` at `:63-66`. For example `s! /- -/ "{ let _ := '"'; 0 }"`. Fable confirmed this on the scanner.
- **S6, letter-like Unicode characters**, `_id_first`/`_id_rest` at `:45-50` (U+2100 to U+214F). `f™'"'"` and `f™r"\""` hide the next command, which Fable confirmed on the scanner. The same cause hides `import Lean` in the header (N3, upgraded to blocking together with this). Fix: use Lean's identifier ranges, and fail closed on any non-ASCII character the scanner doesn't recognise.
- **S7, adjacent tokens merge when the scanner strips `«»` and numbers**, around `:228, 244, 255`. `#eval«x»` becomes `#evalx`, which escapes the `#eval` ban and runs at build time; this is the blocking case. `axiom«x»`, `0sorry` and `«x»sorry` also escape the regexes, but the replay and axiom audit catch those (should-fix). Fix: emit a separator around stripped tokens.
- Add each input above as a case in `test_lean_scan.py`, and confirm the Lean side on the pinned toolchain.

### Dispute left open
- **Is the implemented_by/extern check dead?** (`ReplayCheck.lean:177-182`)
  - Neon: BLOCKING. The replay environment comes from `finalizeImport … false false` (`loadExts := false`), so `getImplementedBy?` and `isExtern` read empty persistent-extension state. With a scanner bypass, `@[implemented_by fakePick]` on `Band.bandPick` would make the differential test meaningless while the replay still passes.
  - Fable: SHOULD-FIX. Fable fetched the Lean v4.36.0 source into scratch and read it. `finalizeImport` calls `setImportedEntries` unconditionally (`Environment.lean:2742`), and `loadExts` gates only `finalizePersistentExtensions` (`:2773-2774`). `getParam?` and `isExtern` read imported module entries (`Attributes.lean:313-318`, `ExternAttr.lean:75, 119`), so the check should see them. Fable still wants a `data.entries` cross-check, because the lookup binary-searches and so trusts entry order.
  - Both agree on the way to settle it: a negative fixture in CI showing that `ReplayCheck.lean` rejects `@[implemented_by]` and `@[extern]`. Until that fixture exists, treat this as blocking.

### Agreed should-fix and repo-settings follow-up
- R2: capture the output and exit status of `check_artifact.py` before `leanchecker` runs (`lean.yml:99`).
- Widen `metaExtension` and `META` to cover simprocs, delaborators and app unexpanders, and add `#guard` to `EXEC`. This one is Neon's and has no cross-check.
- Add `/lean-toolchain` and `/lakefile.toml` to CODEOWNERS, and re-check `lean-toolchain` inside the replay job.
- Pin `lake-manifest.json`.
- **For David (repo settings, not a code blocker):** CODEOWNERS does nothing until `main` has branch protection or a ruleset that requires code-owner review and both CI jobs, dismisses stale approvals, and doesn't let admins bypass. Until then, the replay job still takes `.github/`, `trusted/`, `scripts/` and `lean-toolchain` from the PR checkout.
- Fable's view, which Neon conditionally accepts as David's call: a Python lexer will keep lagging Lean's, so the replay should be the primary boundary. Both the earlier scanner rewrites still disagree with Lean's lexer. Once A1 and A2 are fixed, the scanner gaps S1 to S7 could be downgraded to should-fix *if* the scanner is documented as advisory. Neon's caveat: the replay checks theorem names and axioms, not statements. Hidden build-time code could still write a valid `True := trivial` olean under a required name, or forge `banddiff`. So the downgrade relies on human review, or on adding statement checks to the replay.

Raw files: `2026-11-23-consensus-fable-neon-raw/c2-fable-pr1-confirm2.md`, `c2-neon-pr1-confirm2.md`, `c2x-fable-pr1-cross2.md`, `c2x-neon-pr1-cross2.md`. Fable's first cross-check attempt returned only a short follow-up message, so it was rerun automatically. The file kept is the complete second attempt.

## Confirmation round 3: PR #1 (head 20f0b33)

Both models: FINAL PR #1 MERGE-READY: NO. They agree on the core, so no cross-check was needed. Raw: `-raw/c3-fable-pr1-confirm3.md`, `-raw/c3-neon-pr1-confirm3.md`.

Blocking (agreed):
1. Statements are pinned but definitions are not. A crafted artifact can redefine `bandPick`, the matchers or the spec definitions, so a pinned statement can be about different code. Fix: pin the type and value of every package constant reachable from a pinned statement (or keep trusted copies of the spec definitions and check equality), and fail on any other reachable package constant. Remove the `match_1` dependencies or pin them.
2. Shadowing: reject any package constant whose name is in the toolchain environment or outside `Band`/`BandDiff`, require every package module to import `Init`, and reject `prelude`.
3. implemented_by/extern: reject any non-empty `implementedByAttr`/`externAttr` entries in `data.entries` directly (cross-module and unsorted-entry bypasses).
4. Scanner regressions: fail closed on an operator followed by `--` or `/-`, drop the EXEC lookahead, add a dot guard to `_raw_at` (`x.r"\""`), reject `λ`/`Π`/`Σ` and `prelude`/`module` headers, ban `#guard`, and add each input as a test. These drop to should-fix once items 1 and 2 hold.

Should-fix: `$trust` before `$art` on LEAN_PATH; fix `allowedRel`; widen `metaExtension` (builtinInit, simprocs, delaborators, unexpanders, export); pin lake-manifest.json; say in docs that the differential is a test outside the gate; keep a readable copy of each statement; deduplicate the REQUIRED list; fix the README replay command. Branch protection is still David's call.

## Confirmation round 4: PR #1 (head 590c90e)

Date: 24 Nov 2026, 03:30 to 04:06 London. Both CI jobs were green. Raw: `-raw/c4-fable-pr1-confirm4.md`, `-raw/c4-neon-pr1-confirm4.md`, cross-checks `-raw/c4x-fable-pr1-cross4.md`, `-raw/c4x-neon-pr1-cross4.md`. Neither model ran Lean; Fable ran the scanner's Python functions on test strings, and Neon traced by reading (shell denied).

**Verdict after cross-check, agreed by both: PR #1 is NOT merge-ready at 590c90e. It was not merged, and #2, #4 and #7 were not retargeted.**

Initial verdicts: Fable NO, Neon YES. After seeing each other's output, Neon moved to NO and agreed with Fable's blocker, and added two more.

### Round-3 items
| item | status (both) |
|---|---|
| 1. Definitions pinned | FIXED. `trusted/Spec.lean` is compiled outside the checkout; `packageCone` walks pinned types through trusted bodies; every reached package constant must be `ConstantInfo`-equal (`ReplayCheck.lean:75-98, 376-396`); swapped-definition fixture present. |
| 2. Shadowing and prelude | FIXED (`ReplayCheck.lean:304-309, 331-336, 357-360`; fixtures at `test_replay_fixtures.sh:77-93`). |
| 3. implemented_by/extern entries | FIXED in code. Both implementedByAttr and externAttr entries in `data.entries` are rejected on every module (`ReplayCheck.lean:156-158, 319-324`), so cross-module and unsorted entries are covered. Test gap: the planted-entries fixture covers only implementedByAttr (`test_replay_fixtures.sh:95-110`). |
| 4. Scanner | PARTLY. Operator before `--`/`/-`, EXEC lookahead, λ/Π/Σ, prelude/module, `#guard` are fixed and tested. The dot guard exists but is too broad, and opens a new bypass. |

### Replay and spec
- Both found no forgery path from well-formed `.olean` files. Spec.lean plus Statements.lean state V1 Band faithfully (all 26 required theorems checked against the spec; nothing weakened).
- Residual: `readModuleData` and `leanchecker` map attacker-chosen bytes without validation, so the source scan is the only barrier to crafted bytes. Both models call this a limit of the design.

### BLOCKING (agreed after cross-check)
1. **Dot guards in the scanner.** `scripts/check_lean_sources.py:315-317` (`_raw_at`) returns False after any `.`, so `1...r"\""`, `1.r"\""`, `""...r"\"` and `r#" " "#` after a dot hide a following `#eval`/`initialize`. The same guard at `:297-299` for `s!`/`f!`/`println!` hides `""...s!"{ '"' }"` (Neon). Fix: fail closed on a `.` before `r"`/`r#` and before an interpolation macro followed by `"`, with no exemption for closing brackets (`(x).r"\""` also tokenizes as a raw string). Tests: `1...r"\""`, `1.r"\""`, `""...r"\"`, `(x).r"\""`, `""...s!"{ '"' }"`, `r#" " "#`.
2. **Non-ASCII `isalnum()`** (`check_lean_sources.py:50-55, 167-174, 236-240`), e.g. `f²'"'`, `f²r"\""`, `sorry²`: Python treats these as identifier characters, Lean does not, so the next command is hidden. Fable rated this should-fix (weaker, because the build goes red), Neon blocking. Fix both together: reject all non-ASCII outside an explicit allowlist matching Lean's `isIdFirst`/`isIdRest`; add the tests.

### Should-fix (agreed real, not blocking)
- Import names with `..`/`/` components: `allowedImport` checks only the root and `underDir` is a string prefix, so `Init.«..».Lean` passes; `Band.«..».Spec` skips `underDir` (`ReplayCheck.lean:21-23, 242-243, 310-318`). Reject such name components and canonicalise with `realPath`.
- Chained `_unsafe_rec`: `genuineAux` allows it in any module and `auxAxioms` walks one hop (`ReplayCheck.lean:54-61, 138-145`). No theorem is affected. Restrict to `BandDiff` or recurse.
- Push constructors/`all`/`rules` of every inductive into `packageCone` (`ReplayCheck.lean:63-72`), so `Candidate.mk` is not protected only by the `check_*` theorems.
- Planted-entries fixture for `externAttr` (and unsorted entries).
- A readable copy of each statement beside the elaborated strings in `trusted/Statements.lean`.
- Stop loading modules after a failed header/import/attr check (`ReplayCheck.lean:304-350`).
- `@[export]` passes the scanner (the replay's exportAttr rule catches it).
- Document the crafted-`.olean` limit in `docs/proofs/V1-band.md`.
- Branch protection with required code-owner review is still David's call (CODEOWNERS covers `trusted/`, `scripts/`, `.github/`, `lean-toolchain`, `lakefile.toml`, `lake-manifest.json` but only binds once protection is on).

### Nits
- Stale paths: `docs/proofs/V1-band.md:11, 30` say `bandPick` is in `proofs/Band/Basic.lean`; `proofs/Band/Checks.lean:13` says `trusted/Band/Spec.lean`.
- Redundant duplicate dot guard; leftover `.scratch` exclusion at `check_lean_sources.py:431`.
- `check_artifact.py` and `ReplayCheck.lean` name `Band/A.B.olean` differently (fails closed); toolchain download is not hash-pinned (only elan is).
- Both note the Python tokenizer keeps lagging Lean's; the durable fix is to sandbox the build or export oleans from a trusted process.

## Confirmation round 5: PR #1 (head 1e19fa0)

Date: 24 Nov 2026, 04:21 to 04:53 London. Both CI jobs were green. Raw: `-raw/c5-fable-pr1-confirm5.md`, `-raw/c5-neon-pr1-confirm5.md`, prompt `-raw/prompts/c5-prompt.md`. Neither model ran Lean. Neon's first attempt was denied a file-read permission and was rerun; Fable's output is complete.

**Verdict, agreed by both with no cross-check needed (they agree on every blocking item): FINAL PR #1 MERGE-READY: NO. Not merged; #2, #4 and #7 not retargeted.**

### Round-4 items
Both: the dot-guard and non-ASCII blockers are closed, because Lean's own parser (`trusted/ParseCheck.lean:146`, `lean.yml:41-45`) now does the lexing, and the fixtures are at `test_parse.py:14-22`. Also fixed: import `..` components, constructors in `packageCone`, externAttr fixture. Chained `_unsafe_rec`: Fable FIXED; Neon PARTLY (`table` holds only the current module, `ReplayCheck.lean:169, 387-389`). Replay, Spec and Statements: no new findings from either.

### BLOCKING (agreed)
1. **The parse gate checks only the top-level modifiers of each command** (`ParseCheck.lean:56-64`, `args[0]` only). Signatures and bodies are never walked, so a file that imports only `Init` and uses only `def` and `theorem` can run code during `lake build`:
   - `where` or `let rec` declarations take attributes (`Term.letRecDecl`): `@[implemented_by unsafeIO]`, `@[extern]`, `@[export]` and others pass. Neon adds structure and class constructors and fields, inductive constructors, and `variable` binder defaults.
   - Term-level `unsafe` (builtin elaborator uses `setImplementedBy`).
   - `native_decide` and `decide +native` evaluate compiled code at elaboration; Neon also lists `include_str` with an `IO` term, and `run_tac` or `by_elab` over a forged `Lean.Elab.Tactic.TacticM` defined in the file.
   - Both gave a working-shape proof of concept using `unsafeIO` and `native_decide`.
   This regresses the round-4 scanner, which banned `unsafe`, `native_decide`, `implemented_by` and `extern` as text, and CI no longer runs it. `docs/proofs/V1-band.md:3` therefore overstates what the source gate does. The replay still rejects forged theorems made from well-formed oleans; the exposure is crafted `.olean` bytes and a forged `compared 70011`.
   Fix (both): walk the whole syntax tree of every command and reject any `Term.attributes` node, any `unsafe` term or atom, `native_decide`, `decide +native` and tactic config or `+native` options, `include_str`, `run_tac`, `by_elab`, and the identifiers `Lean.reduceBool`, `Lean.ofReduceBool`, `Lean.trustCompiler`, `unsafeIO`, `unsafeEIO`, `unsafeBaseIO`, `unsafeCast`. Prefer an allowlist of term and tactic kinds over a denylist. Add one fixture per case with no other reason to fail, and a positive control that must pass.

### Should-fix
- Reject term-level and tactic-level `set_option ... in` and `open ... in` (agreed), or fix the comment at `ParseCheck.lean:33`.
- `test_parse.py` should assert the rejection reason and include an accepted control file (Fable).
- `check_lean_sources.py` and `test_lean_scan.py` are no longer run. Run them as a second layer or delete them, and fix `docs/proofs/V1-band.md:3` and `README.md:9` (agreed).
- Parser environment is fixed at `Init` with no opens, so `open` of Init namespaces with scoped syntax can parse differently in the real build. No concrete bypass found; bar `open` or document the limit (agreed). `allowedImport` permits any `Init.*` (Neon).
- Guillemets are stripped before `badComponent` sees them, and `badName` ignores `.num` and `""` components (Neon, `ParseCheck.lean:77-89`, `ReplayCheck.lean:21-29`).
- Scrub `LEAN_PATH` before running ParseCheck in the replay job (`lean.yml:128, 137`) (Neon).
- Chained `_unsafe_rec` across modules (Neon).
- Readable copy of each statement in `Statements.lean:3-10` (agreed, carry-over).
- Branch protection with required code-owner review: David's call (carry-over).

### Nits
Dead `allowedOption` (`ParseCheck.lean:34, 70-71`); `findIdent` takes the first identifier; toolchain download not hash-pinned; `set -euo pipefail` in the parse step; the split `"Lean.Parser.Module." ++ "prelude"` string at `:113`; `genuineAux` indentation noise.

### Confirmed good
Coverage of every file lake can build, and fail-closed CI behaviour (both).

## Confirmation round 6: PR #1 (head b718d07)

Date: 24 Nov 2026, 05:15 to 05:45 London. All four CI checks were green. Raw: `-raw/c6-fable-pr1-confirm6.md`, `-raw/c6-neon-pr1-confirm6.md`, `-raw/c6x-fable-pr1-cross6.md`; prompts in `-raw/prompts/c6-*`. Neither model ran Lean (no toolchain on the Mac).

**Verdicts: Fable YES (nothing blocking). Neon NO (one blocking item). Fable's cross-check, run on Neon's claim: no blocker, YES. Not merged, because both did not say YES; #2, #4 and #7 not retargeted.**

### Round-5 items
Both: the round-5 blocker is closed. `nodeProblem` walks every node against `trusted/syntax-kinds.txt` (`ParseCheck.lean:86-125`) and rejects unknown kinds. Neon marks it PARTLY only because of the claim below. Both agree these are FIXED: set_option/open ... in, test_parse reasons plus positive control, scanner rerun and docs, parser environment and open limit, guillemets and badName, LEAN_PATH scrub, chained `_unsafe_rec`. Readable statement copy: PARTLY (prose in `Statements.lean:3-25`, no Lean signatures). `unsafeEIO`, `unsafeBaseIO`, `unsafeCast` are caught by name (`ParseCheck.lean:37, 40-41`) but have no fixture.

### Syntax allowlist
Both reviewed all kinds. No allowed kind runs code at elaboration or bypasses the replay: `optConfig` can only be empty, plain `decide` does not compile, `do` kinds only desugar, no quotation or macro-defining kinds, `by` tactics must each be listed. `deriving TypeName` emits `unsafe` plus `implemented_by`, which the replay rejects, so restrict deriving as should-fix.

### Disagreement and cross-check
- **Neon BLOCKING:** `Lean.reduceNat` and `Lean.ofReduceNat` are not banned (`ParseCheck.lean:34-42`, `check_lean_sources.py:20-31`); `theorem t : Lean.reduceNat f = 0 := rfl` with `f` using `dbgTrace` would run compiled code in the kernel. Also `sorryAx` is not in `bannedIdent`.
- **Fable cross-check (source of the v4.36.0 tag):** no `reduceBool`, `ofReduceBool`, `ofReduceNat`, `trustCompiler` or `reduce_native` anywhere in `src/`; `Lean.reduceNat` is not a constant (only `Lean.Meta.reduceNat?`, `WHNF.lean:1011`). The kernel `whnf` (`type_checker.cpp:726-737`) has no native path. So Neon's file fails with an unknown identifier and the build fails closed. `dbgTrace` is an ordinary definition for the kernel. `sorryAx` is caught by the scanner, `warnIfUsesSorry` plus `warningAsError`, the replay's axiom audit and `check_axioms.py`.
- Neither claim was run with Lean, so this rests on source reading. Neon's blocker rests on a toolchain behaviour that the pinned source does not contain.

### Should-fix (merged list)
- Restrict `deriving` to `Repr` and `DecidableEq`, with a `deriving TypeName` fixture (both).
- Fixtures for the other banned identifiers (`unsafeEIO`, `unsafeBaseIO`, `unsafeCast`, the `Lean.*` names, `implemented_by`, `extern`, `export`), a real `where @[...]` case, an unknown kind deep in a body, tactic-level `set_option`/`open ... in`.
- Cheap hygiene: add `sorryAx`, `Lean.reduceNat`, `Lean.ofReduceNat`, `dbgTrace`, `dbgSleep`, `dbgStackTrace` to `bannedIdent` and the scanner (Neon; Fable calls the dbg names optional). This would also remove the disagreement.
- Pin `syntax-kinds.txt` by hash in `ParseCheck.lean` or enable branch protection with code-owner review (David's call).
- State in `V1-band.md` that the parse uses default options.
- Give `Statements.lean` Lean signatures (carry-over).

### Nits
Success message still says "commands are on the allowlist" (`ParseCheck.lean:219`); anonymous-kind nodes and `Syntax.missing` skipped (`:120, :124`); unreachable `moduleTk`/`prelude` branches (`:137-140`); `args.size < 2` vs `!= 2` (`:176`); `headerProblems` takes the first identifier; toolchain download not hash-pinned.

## Confirmation round 7

Head reviewed: aea5adc15ac1d34baf691db8ad30e839c1b492c5 (against round-6 head b718d07). CI: push run 45336554353 and pull_request run 45336737099 both green. An earlier pull_request run (45335702447, on 6e29693) had failed on a leanchecker segfault; this head runs leanchecker one module at a time with a bounded signal-139 retry that fails closed.

- Fable: MERGE: YES. Blocking: none.
- Neon: MERGE: YES. Blocking: none.

Both found no route for a crash, skipped module or unchecked declaration to pass the gate (ReplayCheck replays every module independently). Shared should-fix items: run leanchecker with `< /dev/null` in the loop, add replay fixtures for the Band declaration-free and Band-missing rules, reject empty path segments such as `Band/.olean`, enable branch protection with code-owner review. Raw outputs and prompts are in 2026-11-23-consensus-fable-neon-raw/ (c7-fable.md, c7-neon.md, prompts).

Merged: PR #1 as 3325c155238507d0411c313dfed78b1097cd3196 (via the merge-async API, because the PR is part of a stack). Branch kept.

## PR #8 confirmation (24 Nov 2026, London)

PR #8 hardens the CI proof gate, a follow-up to PR #1. Head 60d1e81, base main 3325c15. Prompts and raw outputs: `2026-11-23-consensus-fable-neon-raw/c8-*`.

**CI:** push run 45338589131 and pull_request run 45338609594 both completed with success on 60d1e81, including the kernel replay and axiom audit job. Fable read the code while the replay job was still pending, so its YES was conditional on that job; both runs were green before the merge.

**Fable: MERGE: YES.** BLOCKING: none.
**Neon: MERGE: YES.** BLOCKING: none.

Should-fix (both reviewers, none blocking, to fold into a follow-up):
1. The count assertion in `.github/workflows/lean.yml` (checked + skipped == list length) is a tautology, because every iteration increments one counter or exits. Assert `skipped -eq 1` and `checked -gt 0`, or soften the docs sentence.
2. A dot inside a path segment (`Band/A.B.olean`) is read differently by the Python and Lean layers and can alias `Band/A/B.olean`; Neon adds a newline in a filename and duplicate names. ReplayCheck still replays every olean, so no false proof passes. Reject non-identifier segment characters and duplicates in both layers.
3. Fixtures `rootdecl` and `noband` in `scripts/test_replay_fixtures.sh` fail for other reasons too (Neon), and the `"Band has"` needle is loose (both). Use `"Band has 1 declarations"`.

Nits: "three retries" is three attempts; `< /dev/null` redirects stdin rather than closing it; stale final echo in `test_replay_fixtures.sh:140`; redundant suffix lookup in `allowedRel`; Fable also notes hidden files may never reach the replay job through the artifact upload (pinned version not confirmed).

Own check of the disputed point: none disputed. Both agree the count assertion cannot fire; I took that from reading the loop, where each iteration increments `checked` or `skipped` or exits.

**Result:** merged with `gh pr merge 8 --merge --match-head-commit 60d1e81...` as **e2e40670a947bb38afd343cfb9f6d0bf79608ebe**. Branch kept.

## PR #7 confirmation (24 Nov 2026, London)

Head 6e4ab57 (branch cursor/trial-watch-v5-d6f6). Both CI runs green, including kernel replay and axiom audit (runs 45339663975 and 45339669967). Merge-base is 3325c15 (PR #1), not e2e4067, and GitHub shows the PR as CONFLICTING. The conflicts are in `trusted/ReplayCheck.lean` (PR #8 rewrote `allowedRel` into `stemOf`/`emptySegment`) and `docs/proofs/V1-band.md`. **Not merged.**

- **Fable: MERGE: NO.**
- **Neon: pending.** Its Google sign-in has expired. The headless run was auto-denied a "command" permission and produced no output, so it was stopped and not retried. It needs re-auth before a second verdict.

**Fable's blocking issues (verbatim):**
1. "B7-6: the V5 theorems and model definitions are neither required nor pinned in the replay gate, and the doc (`:63`) and PR body claim that they are."
2. "The conflict with main in `trusted/ReplayCheck.lean` and `docs/proofs/V1-band.md` needs a rebase, as already known."

I checked B7-6 against the worktree. `trusted/required.txt`, `trusted/Statements.lean` and `trusted/Spec.lean` are unchanged against 3325c15, and none of them names `TrialWatch`. `docs/proofs/V5-trial-watch.md:63` says "The audit requires them as well as the theorems above". So the V5 theorems are replayed and axiom-audited only when they're in the artifact. They aren't pinned, so deleting or weakening one would leave CI green. This doesn't hinge on Q1–Q12. Fix: add the 26 theorems, the three `Lawful` lemmas and the reachable-R5 lemmas to `required.txt` and `Statements.lean`; pin the model definitions in `Spec.lean`; require the `TrialWatch` olean; and add a replay fixture. The alternative is to say "replayed, not pinned" everywhere.

**Earlier blockers, per Fable:**
- B7-1 (Verus state update): closed. Every `ensures` now determines the result (`verified-trial/src/lib.rs:404-427, 478-499`).
- PeriodEnd: closed.
- B7-2: closed, with a coverage gap. twdiff (a test, not a proof) never reaches `Rejected`, `PeriodEnd` or any look past 128. Should-fix: add the stream `[(1,-1),(-1,1)]*2048` plus a late adopt and a late stop.
- B7-3: closed.
- B7-4: closed.
- W4: the doc matches the theorem ("is a look and ready → quiet"). For `splitWatchTest` the premise isn't restricted to counted samples. That meets Fable's earlier condition; Neon's would also need `T.counts xs[k-1] = true`. Should-fix.
- Statements: all 26 present and non-vacuous. Reachable R5 is real (`Reachable` at `:1288`; `pointStep_reentry_live_reachable` at `:1383` has no freshness hypothesis). P2's narrowing is disclosed.

**Should-fix:**
- `compilerCtorIdx` in `ReplayCheck.lean` exempts any name ending in `ctorIdx` from the `implemented_by`/unsafe ban. Tighten it to `T.ctorIdx`/`T.ctorIdx._impl`.
- The Verus scan misses raw strings, `#[verifier(external_body)]` and `axiom fn`.
- Q11 is still answered as the wrong question (David's Q11).

**Nits:** the B2 docstring still claims `k·4096`; `-- fix:` is stale at `:787-790`; there's a blank line in `syntax-kinds.txt`; `TrialWatch/` is allowlisted with no submodules; Rust bumped to 1.99.1 for `reference/` too.

**When rebasing onto e2e4067:**
- take main's leanchecker loop (mapfile, `< /dev/null`, count check);
- re-add the TrialWatch stems in the `stemOf`/`emptySegment` form, and mirror them in `check_artifact.py`;
- extend PR #8's tests and fixtures to the new modules.

Raw files: `-raw/c7r-fable.md`, `-raw/c7r-prompt.md`, `-raw/c7r-prompt-neon.md`, `-raw/c7r-neon.err`.

## PR #2 confirmation (head 1d9b5f5, on main 3325c15), 24 Nov 2026

CI: both runs on 1d9b5f5 green (pull_request 45338324817, push 45338316884). GitHub showed MERGEABLE before review. main has since moved to e2e4067 (PR #8 merged), so #2 needs a fresh mergeability check, and probably a rebase, before any later merge.

**Fable (claude-fable-5-2): MERGE: NO.** Blockers:
1. The pinned `costOutcome_eq_bandPick` does not tie the counts to the algorithm. `costOutcome` is a textual copy of `bandPick`, proved by `unfold costOutcome bandPick; rfl`, and never mentions `selectionCounts`. The docs present it as the link. The only real ties (`maxCount_spec`, `filterCount_spec`, `argminCount_spec`) are not pinned. Fix: either one instrumented function returning `(PickOutcome × Nat × Nat)`, with the counts as its projections and its first component proved equal to `bandPick`, or drop the pin and say the correspondence holds by inspection.
2. The Verus source scan misses escapes the docs say it rejects (`#![cfg(not(verus_keep_ghost))]`, `#[cfg(any(verus_keep_ghost))]`, `axiom fn`, `#[verifier::exec_allows_no_decreases_clause]`), and CI never checks that Verus proved anything (exit code only, no "N verified, 0 errors" check).
Bounds: not defined from the bound, but shallow. `filterCount` = length and `maxCount`/`argminCount` = length − 1, so the 3n/6n/4n+1/8n+1 theorems are arithmetic over list lengths. Gates: none weakened. Non-blocking: `replay_cases` is close to a self-comparison. `ScoreAdapter` assumes `score == spec_score` for every scorer, including FixedRule and PointsTable at the glue. Leftover `cfg(verus_only)` check-cfg. Old selector from the design study no longer kept as a test oracle.

**Neon (gemini-4-neon-xhigh): MERGE: NO.** Blockers:
1. `costOutcome_eq_bandPick` is disconnected and tautological. `costOutcome` calls none of the `*Count`/`selectionCounts` definitions, so replacing the counters with `(0, 0)` would still pass. Fix: one `bandPickCost` returning `PickOutcome × (Nat × Nat)`, using `filterCount` for eligible, and prove the outcome equals `bandPick` from the `*_spec` lemmas. Also check whether `tieSteps` should be skipped when `taken = true`.
2. Valid-Rust bypasses in `check_verus_sources.py`: string/comment confusion in `trivial_outside` (`#![doc = "/*"] ... // */ ]` hides code outside `verus!`); `TOKEN` misses `cfg(not/all/any(verus_...))`, `cfg!`, `cfg_attr(..., path=...)`, `cfg_attr(..., verifier(external))`, and `include !`; raw C-strings `cr"..."` desync the lexer; the scanner walks `verified/target/`.
Verus core: `verified/src/lib.rs` clean, no assume, admit, external or cfg. The `band_pick` ensures pins down all five outcome fields. Glue in `reference/` is ordinary tested Rust. Gates: Lean gates not weakened. Non-blocking: nothing checks `verified/Cargo.toml` or asserts a non-zero verified-item count.

**Agreement:** both NO, on the same two blockers (decoupled cost-outcome pin; weak Verus source gate and no proved-count assertion). No disputed point.

**Own check against the source (Mac worktree, `scan_text` run directly):** `trusted/Spec.lean:254-270` `costOutcome` uses only `bestIndex` and no counter, and Compare.lean proves it with `rfl`: confirmed. The scanner returned no findings (accepted) for `#![cfg(not(verus_keep_ghost))]`, `axiom fn bad() ensures false;`, the `#![doc = "/*"]` smuggle, `include !(...)` and `#[cfg_attr(all(), verifier(external))]`. It rejected plain `#[cfg(verus_keep_ghost)]`. That only shows the scanner accepts them. Whether Verus with `--no-cheating` or rustc would actually let each one through was not tested. CI workflow line 86 runs `cargo verus verify` with no output-count check: confirmed.

**Result:** not merged. Neon's verdict above was complete before its sign-in expired. Further Neon runs are on hold until it is signed in again. Raw outputs and prompts are in `2026-11-23-consensus-fable-neon-raw/c2r/`.

## PR #2 confirmation round 2 (head 01acc63, on main e2e4067), 24 Nov 2026

CI: both runs on 01acc63 green (push 45342851527, pull_request 45342858641), including kernel replay and axiom audit and the Verus job. The Verus log shows two result lines, `verification results:: 2159 verified, 0 errors` then `verification results:: 51 verified, 0 errors`, and the count script printed `verus count 51 verified, 0 errors`. GitHub showed MERGEABLE / CLEAN, and main was still e2e4067.

**Fable (claude-fable-5-2): MERGE: NO.** Blockers:
1. `tools/verus_scan` is a denylist with working bypasses. Raw identifiers get through: `#[r#cfg(...)]`, `#[r#path = "x.txt"] mod m;`, `r#include!(..)`, `r#cfg!(..)`; rustc honours them (Fable tested this with rustc 1.100.0, not CI's 1.99.1). Other inputs the scanner accepts, not tested under Verus: `#[::verifier::external]`, `#[r#verifier::external]`, `#[verus::internal(external_body)]`, `#[verus_verify(external_body)]`, attributes built by `macro_rules!`, `use ... assume as ok`, `other::verus!`. This is a regression against the old regex for `::verifier::external`, `r#verifier::external` and `verus::internal(external_body)`. `verified/Cargo.toml` and `.cargo/` are not checked (`[lib] path`, `build`, path dependencies, `[package.metadata.verus] verify = false`). The docs overclaim ("rejects every trust escape", "AST allowlist").
2. The 51-count check accepts a forged line. `check_verus_count.py` treats any line containing the marker as a result and accepts if 51 appears on any row; CI merges stderr into the log, so a rustc diagnostic echoing a comment, or a `#[deprecated(note = "...")]` warning, can supply the 51 while the real line reports fewer.
3. The counters are still tied to `bestIndex` only by reading. `ruleSelectCounts` / `policySelectCounts` re-implement `bestIndex`'s control flow by hand and never return or consume its result. Replacing `policySelectCounts` with `(0, 0)` would still satisfy all eight pinned statements and `test_cost_mutation.sh`. Fix: a `bestIndexCost` that threads the `.1` of `filterCount` → `maxCount` → `filterCount` → `argminCount`, pinned equal to `bestIndex`, with `bandPickCost` taking its outcome from it; add a policy `decide` check and a policy-only mutation.
Gates: Lean gates not weakened (the only ParseCheck change is allowing `Band.Compare`; ReplayCheck, syntax-kinds, check_lean_sources unchanged against main). Non-blocking: `selectionCounts` is a second copy of the count logic in trusted Spec; Statements.lean is double-spaced, has a misplaced comment, and lacks readable comments for the eight cost entries; the stale "Do not merge" line in the PR body.

**Neon (gemini-4-neon-xhigh): MERGE: NO.** Blockers:
1. `tools/verus_scan` has concrete bypasses, some of which would defeat `--no-cheating` as well, plus regressions from the round 1 scanner. Examples: `use core::include as verus; verus!("evil.txt");` (arbitrary `use` renames are allowed, `is_verus` checks only the last segment, non-`.rs` files are never read); `use core::cfg as c;`; `use vstd::prelude::assume as ok;`; `target` is skipped at any depth; `macro_rules!`-built `include`/`verifier::external`/`path`; raw idents; an attribute blacklist instead of an allowlist, with a `.take(2)` bug in `check_attr_tokens`.
2. `check_verus_count.py` can be spoofed by an ordinary rustc warning line in the merged `2>&1` output. It also accepts 51 on any result line and ignores trailing text after " errors".
3. (Round 1 blocker 1 still decoupled.) `bandPickCost` computes the outcome and the counters on separate paths. `bandPickCost_fst_eq` never touches the counters. Replacing `policySelectCounts` with `(0, 0)`, setting `keySteps := 0`, or special-casing the pinned 2-candidate example would pass every pinned statement and the mutation test. Neon notes that, because Spec.lean is pinned by ConstantInfo equality and the docs now disclaim this, this point alone could be argued as a documented trusted-base limitation. Fix as Fable: an instrumented `bestIndexCost`; remove the duplicate `selectionCounts`, `scoreComparisons` and `compareSteps`.
Neon credits the README, V1-band.md and the PR body for now stating accurately what `bandPickCost_fst_eq` does and doesn't cover. Lean gates not weakened.

**Agreement:** both NO, on the same three blockers (scanner bypasses; forgeable count check; counters tied to the algorithm only by reading). No disputed point. The one nuance: Neon would accept blocker 3 as a documented limitation if it were the only issue.

**Own check against the source (Mac worktree wt/pr2-01acc63, scanner and count script run directly):**
- Count check: feeding the script `verification results:: 2159 ...`, a comment line containing `verification results:: 51 verified, 0 errors`, and a real `verification results:: 3 verified, 0 errors` gave `verus count 51 verified, 0 errors`, exit 0. Confirmed.
- Scanner: it accepted `use core::include as verus; verus!("evil.txt");`, `#[r#cfg(any())] fn f() {}` inside `verus!`, `#[verus_verify(external_body)]` and `#[verus::trusted]`. It rejected `#[ verifier :: external_body ]`, `#[cfg_attr(...)]`, `assume(false)` and `exec_allows_no_decreases_clause`. This shows only what the scanner accepts. Whether Verus with `--no-cheating` would let each case through was not run.
- Counters: `trusted/Spec.lean:251-275`: the outcome comes from `bestIndex` and the counts from `ruleSelectCounts`/`policySelectCounts`, which never consume `bestIndex`'s result. `test_cost_mutation.sh` zeroes only the whole `counts` binding and checks one no-policy example. Confirmed. Both bound theorems are accepted by Lean in CI, but only for the counter model as written.

**Result:** not merged. The PR body was not edited. Raw outputs and prompts are in `2026-11-23-consensus-fable-neon-raw/c2r2/`.

## PR #7 confirmation round 2 (head aab79dc, on main e2e4067), 24 Nov 2026

Head aab79dcbce5accf069fb35c960c0c7104bf972c3 (branch cursor/trial-watch-v5-d6f6), rebased: merge-base with main is e2e4067 (PR #8). CI: push run 45343639614 and pull_request run 45343648514 both green, including kernel replay and axiom audit. GitHub showed MERGEABLE/CLEAN before and after the review. Reviews ran 07:03 to about 07:18 London. Prompts gave `git diff 6e4ab57..aab79dc` (which also carries main's PR #8 changes, flagged as such), the full trusted/ diff against e2e4067, the PR body and the spec. Neon's prompt also told it to run no commands and only read the material (round 1 had been auto-denied a command permission); it ran without a sign-in prompt.

- **Fable: MERGE: YES.** Blocking: none.
- **Neon: MERGE: NO.** Two blockers, B7-7 and B7-8.

**Not merged:** the reviewers disagree.

**Neon's blocking issues (verbatim headings, summary of the body):**
1. "BLOCKING B7-7: `implemented_by` / `unsafe` allowance in `trusted/ReplayCheck.lean` weakens the `.olean` gate on `Spec.olean` and any module with a `ctorIdx`". Main rejected every `implementedByAttr` entry. The PR now accepts a module's entries whenever one of its own constants is a marked `ctorIdx`. (a) The marked-check uses `importModulesCore`, and `LEAN_PATH` is `$sysroot:$trust:$spec:$art`, so for `Spec` it inspects the replay job's own `Spec.olean`, not the artifact's. (b) Only `data.constants` are checked, so an entry planted against an imported constant passes in any module that also has a `ctorIdx` (the attack main's `plant` fixture guards). (c) The parent `T` isn't checked to be an inductive, the target isn't checked to be `T.ctorIdx._impl`, and `T.ctorIdx` itself may be unsafe or partial. Fix: check every `implementedByAttr` entry of the artifact module, require each to be `(T.ctorIdx, T.ctorIdx._impl)` with `T` an inductive in the module, and allow `unsafe` only on `T.ctorIdx._impl`.
2. "BLOCKING B7-8: Axiom audit is silently skipped for `unsafe` `ctorIdx._impl`, contradicting `docs/proofs/V5-trial-watch.md:73`". The replay skips unsafe constants, so `axiomsIn env` on `T.ctorIdx._impl` returns nothing; Neon says an `unsafe def ….ctorIdx._impl := sorryAx …` would be reported as using no axioms. Fix: route it through `auxAxioms`.

Neon notes these weaken the olean-replay layer, not source-level soundness: ParseCheck still stops a proof file from writing `implemented_by`, `unsafe` or `partial`.

**Fable on the same code:** rated the `compilerCtorIdx` name-shape check a NIT ("no soundness path: `implemented_by` only affects compiled code"; `replayOne` checks only non-unsafe constants) and the doc `:73` axiom claim a NIT ("likely empty… Reword it"). Fable didn't look at the per-module `ctorImpl` switch or the `Spec` shadowing.

**My check against the source (worktree, read only; Neon's crafted oleans were not built or run):**
- B7-7 (b) confirmed by reading: `ReplayCheck.lean:415-453` sets `sawImplAttr` from `data.entries`, then fails only if a constant is marked and isn't a `ctorIdx`, or if `sawImplAttr && !ctorImpl`. An entry naming a constant outside `data.constants` is never looked at once `ctorImpl` is true. Main e2e4067 rejected all `implementedByAttr` entries via `attrEntry` (`:196`). So this is a weakening against main. Main's `plant` fixture still passes only because its planted module has no constants.
- B7-7 (a): `lean.yml:164` puts `$spec` before `$art`, and `:439` loads by module name, so the claim is consistent with the code; not tested.
- B7-8: the `axs` branch (`:482-486`) uses `axiomsIn env` for anything that isn't `genuineAux`, and unsafe constants aren't replayed into `env`; consistent with Neon. So doc `:73` ("The audit still checks the helper's axioms") is not supported. Both reviewers flag that line.
- Severity: Neon's own note is right that no false theorem gets through (unsafe constants can't be used by kernel-checked ones, and the source gate is intact). But the PR loosens a trusted check that main had, and the doc claims a check that doesn't happen. I'd treat it as blocking: the fix is small and stays inside `ReplayCheck.lean` plus fixtures. Doesn't hinge on Q1–Q12.

**Agreed by both:**
- B7-6 closed. 33 names in `required.txt:27-59` match `Statements.lean:81-113`. The model moved verbatim into `Spec.lean:155-498` and sits in the pinned cone. `TrialWatch.olean` is required (`ReplayCheck.lean:378-386, 521-523`). The two new fixtures (`test_replay_fixtures.sh:134-153`) grep for the specific messages.
- Should-fix 5 (twdiff streams past 128, Rejected, PeriodEnd) closed; a test, not a proof.
- Should-fix 6 (W4) closed by documenting, not narrowing (`TrialWatch.lean:307-317`, doc W4 row).
- No pinned statement vacuous or mismatched; reachable R5 is about reachable states (`Reachable` from `Point.origin`, `Spec.lean:483-496`).
- Workflow, lakefile and check scripts aren't weakened; main's leanchecker loop was taken.

**Should-fix (non-blocking):**
- S7-1 (Neon): `check_verus_sources.py:56-63` never sees `br"…"`/`cr"…"` raw strings: after `j += 1` the `_ident_char(text[j-1])` test hits the `b`/`c` and returns None. Confirmed by reading. Fable: the regex also misses `verifier::external_trait_specification` and attributes built by `macro_rules!`. `verified-trial/src/lib.rs` uses none of these. The scan is still regex-based; PR #7 should adopt PR #2's syn-based scanner once #2 merges.
- S7-2 (Neon): the `BadImpl` fixture fails early (names outside `Band`), so it never reaches the new per-constant check. Add fixtures for a suffix-only `ofNat_ctorIdx`, a module with a real `ctorIdx` plus a planted `implemented_by`, and an `unsafe ctorIdx._impl` using `sorryAx`.
- Fable: no fixture for a single dropped V5 name.
- No Verus proved-count check for `verified-trial/` (PR #2 now asserts 51 for its crate).

**Nits:** repeated `main` now tolerated (V1-band.md still says repeats are rejected); `TrialWatch/` allowlisted with no submodules; build-job Rust bumped to 1.99.1 for `reference/` too; Statements.lean V5 entries lack the readable comments the Band ones have; README still describes Spec.lean as the band model and runs leanchecker in one process; doc R3 summary narrower than `pointStep_cooling_holds`.

**Result:** not merged. Next: fix B7-7 and B7-8 in `ReplayCheck.lean`, reword doc `:73`, add the S7-2 fixtures, then a round-3 confirmation. Raw files: `-raw/c7r2-prompt.md`, `-raw/c7r2-prompt-neon.md`, `-raw/c7r2-fable.md`, `-raw/c7r2-fable.err`, `-raw/c7r2-neon.md`.

## PR #9 confirmation (round 8 follow-up)

PR #9 (branch cursor/lean-band-round8-3f0a, head 39b9e036c9ef63b736d91852c0875f9415bd3443) carries the PR #8 should-fix items: the count/set assertion in the leanchecker loop, empty and dotted path segments rejected in both `check_artifact.py` and `ReplayCheck.lean`, newline-in-path checks, `include-hidden-files: true` on the artifact upload, and the `rootdecl`/`noband` fixtures rebuilt from the real artifact with `reject_only`. Prompts gave `git diff e2e4067..39b9e03`. Reviews ran about 06:40 to 07:05 London on 24 Nov 2026.

- **Fable (claude-fable-5-2): MERGE: YES.** No blocking issues. Fail-closed holds: `failed` only ever goes true, and the `if moduleFailed || failed` → `if moduleFailed` change adds no exposure because both `finalizeImport` calls pass `loadExts := false`.
- **Neon (gemini-4-neon-xhigh): MERGE: YES.** Blocking issues: None. Same reading on fail-closed; Python and Lean path rules now agree.

**Agreed by both:** the `skipped == 1` and `checked > 0` checks are real (they fail when `Band` is missing, repeated, or the only module). The `got`/`want` set comparison is still a tautology: both sides come from the same `mods` array, so it only guards against a future edit to the loop.

**Non-blocking should-fix items:**
- Both: make the set check independent (derive `want` from `mods.txt` with `sort -u`, or from the `.olean` set), or drop it and reword the comment and `docs/proofs/V1-band.md` so they don't present it as an independent check.
- Fable: restrict artifact path segments to `[A-Za-z_][A-Za-z0-9_]*` in both layers. Python accepts `Band/ A.olean`, tabs, `Band/«A».olean`, `Band/-v.olean`; if `leanchecker` trims or unquotes the name, the redundant layer re-checks the wrong file. ReplayCheck still replays each olean by path, so soundness holds.
- Neon: reject `«`, `»` and `\` in artifact filename segments (same mismatch as above; `allowedImport` already rejects them in imports). Fable's identifier-charset rule would cover this.
- Neon: add an explicit `else` (print and set `failed := true`) on `moduleOfOLean` in `ReplayCheck.lean`, unreachable today but fail-closed if `allowedRel` and `moduleOfOLean` ever diverge.
- Neon: use `reject_only` for the `emptyseg` and `dotted` fixtures too.
- Neon: `check_artifact.py` docstring says "One error stops the list" though `not allowed(rel)` keeps collecting.
- Fable (nits): the duplicate-module branch is now unreachable from a real filesystem (keep as a guard); `reject_only`'s second comparison (`"$exact"$'\n'`) is dead because `$(...)` strips trailing newlines.

**CI:** push run 45341573920 succeeded. On the pull_request run 45341587133, attempt 1's kernel replay job hung from 06:35 to 07:26 London (06:35 to 07:26 UTC) and was cancelled; attempt 2 succeeded. **Follow-up:** add `timeout-minutes` on the replay job plus a per-module timeout around each `leanchecker` call that fails closed (a timeout counts as a failure, not a skip).

**Result:** merged at about 07:33 London on 24 Nov 2026 with `gh pr merge 9 --merge --match-head-commit 39b9e036c9ef63b736d91852c0875f9415bd3443`. Merge commit 574b4a90791e69d5ec6b1517ee971cb699d23d97; main moved from e2e4067 to 574b4a9. Branch kept. Raw files: `-raw/c9-prompt.md`, `-raw/c9-prompt-neon.md`, `-raw/c9-fable.md`, `-raw/c9-fable.err`, `-raw/c9-neon.md`, `-raw/c9-neon.exit`.

## PR #10 confirmation (replay timeout)

PR #10 (branch cursor/leanchecker-timeout-3f0a, head 63ca9143c3b8400e75b03c51c916483fff272833, base main 574b4a9) adds `timeout-minutes: 20` to the kernel replay and axiom audit job and wraps each `leanchecker` call in `timeout -k 20s 2m`, with exit 124 retried like 139 (3 attempts) and the final exit code passed through. It also folds in the PR #9 should-fix items: `want` now re-read from `mods.txt` (`grep -vx 'Band' | sort -u`), `[A-Za-z_][A-Za-z0-9_]*` path segments in both `check_artifact.py` and `ReplayCheck.lean` with fixtures, `moduleOfOLean` returning `none` sets `failed := true`, `reject_only` for the emptyseg and dotted fixtures, the docstring fix, and the dead `reject_only` comparison removed. Duplicate-module guard kept. Diff 6 files, +105/-22. Prompts gave `git diff 574b4a9..63ca914` plus the full text of the changed files. Reviews ran about 07:44 to 07:53 London on 24 Nov 2026.

- **Fable (claude-fable-5-2): MERGE: YES.** Blocking issues: none. Exit-code table: 124 and 139 retried then `exit "$code"`; 137 (the `-k` KILL, or an external KILL), 125, 126 and 127 exit at once. `set -euo pipefail` at `lean.yml:116`, and `set -e` is restored after each attempt. The 20-minute job limit ends as failed or cancelled, never success.
- **Neon (gemini-4-neon-xhigh): MERGE: YES.** Blocking issues: none. Same reading of the exit codes. All B items found done, with line references.

**Agreed by both:** nothing in (A) can turn a hang, crash or timeout into a pass. `want` is independent of the loop and the `mods` array but not of `check_artifact.py`, because both read the same `mods.txt`, written fresh in the same step. ReplayCheck walks the artifact on its own and is the real cross-check. Duplicates, an empty list and a Band-only list all fail closed.

**Non-blocking items:**
- Both: a leanchecker that ignores TERM gets 137 after the `-k` KILL and fails on attempt 1 with no retry. That's stricter than the comment and docs say, but safe.
- Both: `ReplayCheck.lean:255-256`: the second `parts.any` parses inside the first lambda. The result is the same, but it needs parentheses.
- Both: the fixtures don't cover a leading-digit segment (`0x`), a bad character after a valid start (`a-b`), non-ASCII letters, or a bad intermediate directory segment.
- Fable: deriving `want` from `find "$art" -name '*.olean'` would give it a source separate from `got`. The fixture phase grew from about 2m54s to 5m45s, so watch it against the 20-minute limit.
- Neon: a step-level `timeout-minutes` would give conclusion `failure` instead of `cancelled`. The manifest's tab delimiter collides with the tab fixture's message, which works today. `docs/proofs/V1-band.md:3`'s "read back from that file" has no antecedent.

**CI:** PR run 45350012927 succeeded (kernel replay 07:44 to 07:51 London). Push run 45350005003 attempt 1 failed after 55 s. The `lean --run trusted/ReplayCheck.lean` process was SIGKILLed about 17 s after the parse step, after the leanchecker loop had finished, and the step exited 143. That failed closed. The cause wasn't identified and it wasn't `timeout`. The new per-call timeout covers only `leanchecker`, not this `lean --run` call, and only the 20-minute job limit bounds it. Re-ran failed jobs once: attempt 2 succeeded (07:49 to 07:56 London).

**Result:** merged at 07:57 London on 24 Nov 2026 with `gh pr merge 10 --merge --match-head-commit 63ca9143c3b8400e75b03c51c916483fff272833`. Merge commit 58428a207108ba616e515e2e80bde3c2a3a627e7. Main moved from 574b4a9 to 58428a2. Branch kept. Raw files: `-raw/c10-prompt.md`, `-raw/c10-prompt-neon.md`, `-raw/c10-fable.md`, `-raw/c10-fable.err`, `-raw/c10-neon.md`, `-raw/c10-neon.exit`, `-raw/c10-merge.log`, `-raw/c10-ci-push-failed.log`.

## PR #2 round 3 (head c357b1f, base e2e4067), 24 Nov 2026

CI on c357b1f was green on both runs (push 45347876060, PR 45347882770). The PR was MERGEABLE/CLEAN. Since the PR run, main has moved to 574b4a9 (PR #9), which touches lean.yml, V1-band.md and ReplayCheck.lean. A test merge has no conflicts, but CI hasn't run on the combined code. Prompt: the six round-2 root fixes, the current PR body, lean.yml, Spec.lean, the diff from 01acc63 to c357b1f and `git diff origin/main...c357b1f`. Raw files are in -raw/c2r3/.

Verdicts: **Fable MERGE: NO. Neon MERGE: NO.** Not merged.

Fix status (Fable / Neon):
- (a) Expanded-code allowlist: NOT DONE / NOT DONE. The expansion uses plain `cargo rustc -Zunpretty=expanded` without `verus_keep_ghost`, so ghost code, `requires`/`ensures` and verifier attributes are erased before `check_expanded` runs. Inside `verus!` there is still only an exact-identifier denylist.
- (b) Manifest hashes: DONE, but undermined because only `verified/` is checked.
- (c) Verus JSON: Fable DONE with caveats / Neon NOT DONE. `verified` is never read, so a JSON with zero obligations passes.
- (d) bestIndexCost_fst_eq: DONE / DONE.
- (e) Policy-zero mutation: DONE / DONE. The CI log shows `= (10, 0)` failing.
- (f) "Do not merge" line: DONE / DONE.

Blocking issues (merged):
1. scripts/check_verified_layout.py:33-51 checks only `verified/`. A repo-root `Cargo.toml` workspace with a `[patch]`, a root `.cargo/config.toml` (rustc-wrapper, rustflags, source replacement) or a root `rust-toolchain.toml` takes over the lockfile, deps and toolchain for `cargo verus verify` at lean.yml:92. The check still passes. Fable reproduced this locally. Both reviewers raised it.
2. tools/verus_scan/src/lib.rs:211-222 runs the expanded scan on ghost-erased code, and `Expanded` never checks proof forms. Both reviewers raised it.
3. tools/verus_scan/src/lib.rs:15,30-41,130-191 (Fable: :17,164-173) applies `check_use` only at the top level. Inside `verus!` these are accepted: `use … as`, `assume_`, `admit_`, `Tracked::assume_new`, a bodiless `proof fn … ensures false;`, `unsafe`, and `extern crate … as verus`. Neon: `use vstd::prelude::verus_verify as trigger; #[trigger(external)]` passes both scans because `trigger` takes arbitrary arguments. No CI fixture shows the pinned Verus rejecting these.
4. scripts/check_verus_json.py:35-58 never checks `verification-results.verified`. Fable reproduced a pass with `verified: 0` and empty per-function entries. Names are checked only for presence: the pin includes bodiless trait methods, spec fns and a const. There is no negative fixture and no committed sample JSON. Both reviewers raised it.
5. README.md:52-54 has stale local-reproduction commands: deleted scripts, no `--output-json`, and no check_verus_json/layout. Neon blocks on this. Fable lists it as non-blocking.

Non-blocking: the key counter (`keySteps`) is unconstrained by the pinned statements because all three decide points have key count 0. The docs state this candidly. `a != b` inside `verus!` is rejected as a macro, a false positive that fails closed. check_verus_json.py:24 has a "0 errors" substring check. V1-verus.md:3 quotes the old command. Neither reviewer found any wording that calls a test "proved". No Lean gate is weakened relative to main.

Notes: Neon reported that its input copy of the whole-PR diff was truncated after check_verus_json.py, so it could not read verified/src or Cargo.toml in full. Fable ran scanner probes on the Mac in ~review-workspace/scratch-r3c. One probe started a rustup auto-install of 1.99.1, which Fable stopped and cleaned up.

## PR #7 round 3 (head 55095ac, base main 58428a2), 24 Nov 2026

Head 55095ac2cd4555953a5467c0fa187dee9077abcb (branch cursor/trial-watch-v5-d6f6). It was rebased after an earlier attempt at 7ca76f2 conflicted with main in `trusted/ReplayCheck.lean` and `docs/proofs/V1-band.md`. Main 58428a2 (PRs #9 and #10) is an ancestor of the head. GitHub showed MERGEABLE/CLEAN, with both checks green on the head ("Lean, Verus, and tests"; "kernel replay and axiom audit"), before and after the review. Both reviewers ran 08:19 to 08:27 London. The Neon prompt said to run no commands, and no sign-in prompt appeared. Each prompt was about 73 KB, which is above the 60 KB target. Most of that is the full text of `trusted/ReplayCheck.lean`, `.github/workflows/lean.yml` and `trusted/required.txt`, which had their own section. The other sections held the checker diffs against main, the diff from aab79dc for the doc and Verus-count files, and a summary of the proof files by theorem name. Neon's answer covers every section, so it was not cut off this time.

**Rebase survival (my mechanical check, confirmed by both reviewers):** the whole `kernel-replay:` job in `lean.yml` is byte-identical to main 58428a2: 20-minute job limit, `timeout -k 20s 2m leanchecker … < /dev/null`, 3 attempts on exit 139 or 124, "no modules checked", and the module-set comparison. In `ReplayCheck.lean`, PR #9's `emptySegment`, `dottedSegment`, `identSegment`/`badIdentSegment`, their messages and the `required` loop are all present, only shifted (now `:276-296`, `:390-401`, `:613-619`).

- **Fable: MERGE: NO.** Blocking: B7-9 and incomplete S7-2.
- **Neon: MERGE: NO.** Blocking: B7-9, the `endsWith` mismatch, an unchecked `_impl` kind, and incomplete S7-2.

**Not merged.**

**Round-2 items:**
- B7-7 (a) `$spec` shadowing: fixed by both reviewers' reading. Entries now come from the artifact olean's `data.entries` (`ReplayCheck.lean:246-251`, `:529-535`).
- B7-7 (b) cross-module: fixed. `implFault?` requires both decl and target in the module's own constants (`:210-219`).
- B7-7 (c) shape: fixed for the decl side (`:214-228`). The target's own kind is unchecked (see blocker 3).
- B7-8 `_impl` axioms: done by both. `:570-579` routes accepted targets through `auxAxioms`; the `axiom-body` fixture expects `TrialWatch.Verdict.ctorIdx._impl uses sorryAx`.
- Doc `V5-trial-watch.md:73`: reworded, and accurate apart from the "only entry accepted" sentence, which holds only once blocker 1 is fixed.
- S7-2: partly done. The cross-module plant, the `sorryAx` body, wrong-target and not-inductive fixtures are present. The suffix-only `ofNat_ctorIdx` fixture (`.notCtorIdx`) is missing, and nothing reaches `.unsafeFace`.
- Verus count: done. `lean.yml:91-92` with `scripts/check_verus_proved.py` requires verified 44, errors 0, and the 23 names in `verified-trial/proved.txt`.

**Blocking issues (union):**
1. **B7-9 (both): repeated `implementedByAttr` tuple.** `implementedByEntries` (`trusted/ReplayCheck.lean:246-251`) returns the first `Lean.Compiler.implementedByAttr` array only. The entries loop (`:504-508`) skips an empty array and only sets `sawImplAttr` for a non-empty one. So a crafted olean with an empty or valid first array and a planted second array gets an unchecked `implemented_by` edge. Main rejected any non-empty `implementedByAttr` array. Fix: check every matching array, or reject repeated extension names (including empty ones), and add a crafted-olean fixture. Impact is on compiled behaviour, not on kernel-checked theorems: the same class as B7-7(b).
2. **Neon (Fable rated non-blocking): `endsWith` mismatch.** `:507` exempts any extension ending in `implementedByAttr` from rejection, while `:249` inspects only the exact name. Fix: exempt only the exact name.
3. **Neon only: `_impl` kind unchecked.** `implFault?` checks only `consts.contains target` (`:218`), and `:544` exempts accepted targets from both the unsafe and partial checks. So a crafted `_impl` could be `partial` or a non-definition. Fix: require `consts[target]?` to be a `defnInfo` that is not partial, and exempt only `unsafe`.
4. **Both: S7-2 suffix-only fixture** (`ofNat_ctorIdx`, expecting `… is implemented_by or extern`), and ideally a `ctorIdx face is unsafe or partial` fixture.

**My check against the source (read only; no crafted oleans built):**
- I read `:246-251` and `:503-508` and they match blocker 1: the loop returns on the first matching array, and nothing rejects a repeated extension name.
- `:209-231` matches blocker 3: there is no kind check on the target.
- Separately, `docs/proofs/V1-band.md:3` (status paragraph) still says the replay "rejects a repeated constant name, `implemented_by`, `extern`…" in the same paragraph that describes the ctorIdx allowance and the tolerated repeated `main`. That is a doc nit to fix with the rest.

**Non-blocking notes:**
- Main's second-layer `isExtern`/`getImplementedBy?` check through the loaded environment was removed. Extern is still caught by `attrEntry` (`:509`).
- A duplicate `main` is tolerated in any package module and is left out of the stdout audit lines (`:558-567`). No hole was found.
- `auxAxioms` treats a constant missing from `env` as having no axioms.
- The README's Verus sentence doesn't name `check_verus_proved.py`.
- `TrialWatch/` is allowlisted but has no submodules.
- The regex Verus scanner misses `br"…"` and `cr"…"` (adopt PR #2's scanner later).
- Wording: no "proved" or "verified" claim lacks a CI checker (both reviewers).

**Result:** not merged. Next: in `ReplayCheck.lean`, fix blockers 1–3; add the B7-9 and suffix-only (and unsafe-face) fixtures; correct the V1-band.md status sentence; then round 4. Raw files: `-raw/c7r3/` (c7r3-prompt.md, c7r3-prompt-neon.md, c7r3-head.md, c7r3-build.sh, c7r3-fable.md, c7r3-fable.err, c7r3-fable.exit, c7r3-neon.md, c7r3-neon.exit).

## PR #4 review (head 55e4304, base main 58428a2), 24 Nov 2026

Head 55e43042f9874eae6c47b7c686eacd5af1ee1fa2 (branch cursor/weights-v3-5fcc), rebased so main 58428a2 is the merge base. Both CI runs on the head passed: push 45354359156 and pull_request 45354369142, each with "build, audit, and differential test" and "kernel replay and axiom audit" green, finished 08:20 London. GitHub showed MERGEABLE, and the head was unchanged at the end. Fable ran 08:22 to 08:25 London and Neon 08:22 to 08:38. Neon's prompt said to run no commands, and no sign-in prompt appeared. Each prompt was about 78 KB, above the 60 KB target. The full text of `trusted/ParseCheck.lean`, `trusted/ReplayCheck.lean` and `.github/workflows/lean.yml` had its own section, followed by the scripts diff, the docs, and a summary of the proof files by theorem statement. Both reviewers also read the worktree. Neon's answer covers every question, so it was not cut off.

- **Fable: MERGE: YES.** No blockers. It rated the duplicate-theorem handling below as should-fix.
- **Neon: MERGE: NO.** Two blockers, both about duplicate theorems in `trusted/ReplayCheck.lean`.

**Not merged.** Merging needs both reviewers to say YES. PR #5 was not reviewed, because it is parked until after 29 Nov.

**Fixes asked for (both reviewers agree):**
1. Allowlist shrunk, with no `where` or `let rec`: done. 5 kinds are added: `Command.inductive`, `Command.ctor`, `Term.dotIdent`, `«term_%_»` and `«term_/_»`. `whereDecls` and `letRecDecl` are absent, and `where` appears only in `inductive`/`structure` headers. The bare-`where` fixture (`test_parse.py:155-161`) is unchanged.
2. Each new kind is justified: done. Both reviewers agree the five kinds can't be used to bring in `unsafe`, `partial`, attributes, `opaque` or a custom recursor (`ParseCheck.lean:57-59`, `:79-86`).
3. The leanchecker skip: done. The only skip is the declaration-free root `Band` (`lean.yml:169-177`), and ReplayCheck rejects any constant in that olean. Every `Weights*` module, and `WeightsDiff`, goes to leanchecker and gets its own ReplayCheck run.
4. ctorIdx allowance: done, and it matches PR #7's (`ReplayCheck.lean:82-97`, `:498-515`, `:567-576`). The wrong-target, cross-module, not-inductive and `_impl` axiom fixtures are present (`test_replay_fixtures.sh:208-319`). There are no fixtures for an unsafe or partial `T.ctorIdx`, or a partial `_impl`.

**Blocking issues (Neon; Fable rates them should-fix):**
1. **2-argument mode skips the axiom audit for a duplicate theorem** (`trusted/ReplayCheck.lean:603-608`). When a theorem name has already been seen, the code runs `continue` before the axiom audit at `:611-624`. So a second module's same-named theorem proved with `sorryAx` would pass the documented `ReplayCheck <spec> <art>` mode (README, `test_replay_fixtures.sh`). CI uses per-module runs plus `--finish`, so the CI audit isn't affected, but the mode is part of the trusted code.
2. **`--finish` accepts a duplicate theorem without comparing types** (`trusted/ReplayCheck.lean:538-552`). Theorems are kept out of the `artifact` map, so a duplicate theorem is accepted with no type check. Main rejected every duplicate constant (main `ReplayCheck.lean:482`). Pinned V1 names are still type-checked through `pending` (`:533-534`). An unpinned name, which covers all of V3, could carry two different statements. `check_axioms.py:50-54` likewise accepts duplicate reports when their axiom sets match, despite its own docstring at `:4`.
Fix suggested by Neon: keep `thmTypes : HashMap Name Expr` (the type only, not the proof), reject a duplicate theorem whose type differs in both modes, never skip the audit with `continue`, and add a fixture for each.

I read `:538-552` and `:603-608` against main and they match what Neon describes. I built no crafted oleans.

**Should-fix (agreed):**
- `README.md:9-11` and `docs/proofs/V3-weights.md:3`: limit the `Statements.lean`/`Spec.lean` pinning sentence to V1, and say that the V3 statements and names are not pinned in `trusted/Statements.lean` or `required.txt`. As things stand, CI stays green if a V3 theorem is deleted along with its import. Both reviewers say calling V3 "proved" is still fair, because the theorems are kernel-replayed and axiom-audited in CI. Pinning them needs its own agreed PR that changes the trusted files.
- `README.md:26-28`: the local commands are stale (no Weights modules, single-process ReplayCheck).
- Fixtures: a missing `Weights` root, an unsafe `T.ctorIdx`, a partial `_impl`, and a duplicate theorem with a bad axiom or a different type. Neon also wants `Band/Host.lean` in the `cross` fixture to import `Band.Ind`.
- `ParseCheck.lean:7-8`: the header comment leaves out `WeightsDiff`, `Feature` and `Features`. Also fix the stale docstring at `check_axioms.py:4`.
- `check_lean_sources.py:40`: drop the extra Unicode that only doc comments use.
- `WeightsDiff.lean:24`: also skip `\r`.
- `lean.yml:78`: the `lake build weightdiff` step is redundant.
- `V3-weights.md:21`: one small factual slip.
- `Basic.lean:7`: it refers to `Weights.Checker`, which doesn't exist yet.

**Escapes and wording (both):** no `sorry`, extra axiom, `extern`, `implemented_by`, `unsafe`, `native_decide` or `skipKernelTC` in the Weights proofs. Nothing calls a tested property "proved". The Rust comparison and `WeightsDiff` are labelled as tests.

**Result:** not merged. Next: fix the two duplicate-theorem issues in `ReplayCheck.lean` (and line `check_axioms.py` up with them), add the fixtures, fix the README and V3 doc wording, then run another round. Under the 08:34 ruling this has to be done with the Mac harness models, not Cursor cloud agents. Raw files: `-raw/c4r/` (c4r-prompt.md, c4r-prompt-neon.md, c4r-fable.md, c4r-fable.err, c4r-neon.md, c4r-neon.exit, c4r-ci-*.log/.exit, c4r-gen.py, c4r-context.md, c4r-questions.md, c4r-run.sh, c4r-runn.sh). The two `c4r-ci-fail-*.log` files (07:11) are from an earlier head.

## PR #2 round 4 (head 3d763cc, rebased on main 58428a2), 24 Nov 2026

State before review: all 4 checks were SUCCESS (runs 45354771643 and 45354781841) and the PR was MERGEABLE/CLEAN. The author's new approach uses a hermetic temp-dir build (scripts/verus_hermetic.sh) and treats Verus --no-cheating as the enforcer, with a negative-fixture suite (tools/verus_fixtures/cases/, scripts/run_verus_fixtures.sh). It adds an exact JSON check (verified == 51, exact function set, JSON fixtures) and fixes the README. The prompt was about 60 KB: the PR body, the full text of key scripts, trusted files, scanner and fixture cases, the workflow diff, and JSON fixtures as diffs against good.json. verified/src/lib.rs was summarised; it is unchanged since round 3. Because the rebase rewrote history, the round-4 delta is 24b4563..3d763cc (24b4563 is the rebased c357b1f). Fable was told to run no cargo, rustup or build commands, and reported running none. Raw files are in -raw/c2r4/.

Verdicts: **Fable MERGE: NO. Neon MERGE: NO.** Not merged.

Blockers 1-5 from round 3 (Fable / Neon):
1. Repo-root config: fixed as stated, but the hermetic claim is wrong / NOT FIXED.
2. Ghost-erased expanded scan: fixed by removal / NOT FIXED.
3. Scanner and fixtures: NOT FIXED / NOT FIXED.
4. JSON check: FIXED with limits / FIXED.
5. README: FIXED / FIXED. Both have a nit about toolchain order.

Blocking issues (merged):
1. scripts/verus_hermetic.sh:41 never changes into the temp dir, so cargo still reads the repo-root `.cargo/config.toml`. This contradicts docs/proofs/V1-verus.md:3. scripts/test_hermetic_wrapper.sh:11,32 plants its config on no search path, so the test is vacuous. Both reviewers raised it.
2. scripts/run_verus_fixtures.sh:23,37-42 treats any non-zero exit as a rejection and throws away stderr. tools/verus_fixtures/cases/tracked_assume_new.rs:5 probably fails Rust type inference (E0282), not --no-cheating. The fixtures assume_renamed.rs:2, admit_renamed.rs:2, extern_crate_verus.rs, trigger_external.rs and bodiless_ensures_false.rs fail only through `ensures false` or for reasons nobody has confirmed. Both reviewers raised it.
3. tools/verus_scan/src/lib.rs:51-76,92-108 (Fable: :52,62,72,102) still lets these through: `#[cfg_attr(all(), verifier::external)]`, `#[verifier(external)]`, `vstd::prelude::verus!` or an aliased `verus!` (the token walk is skipped), `unsafe fn`/`unsafe impl`/`unsafe trait`/`extern "C"`, `macro_rules!` bodies, and `#[cfg(verus_only)]` (Neon). Both reviewers raised it.
4. tools/verus_fixtures/cases/ has no fixture and no scanner rule for `assume_specification`, `external_fn_specification` or `external_type_specification`. The earlier doc claim was dropped rather than demonstrated. Fable raised it.
5. .github/workflows/lean.yml:95-97 unpacks Verus inside the checkout and puts that directory on PATH. A committed `verus-x86-linux/cargo` would shadow the real cargo, and the zip hash doesn't cover that directory. Both reviewers raised it.
6. scripts/verus_hermetic.sh:25,31-38 doesn't clear RUSTFLAGS, CARGO_ENCODED_RUSTFLAGS, RUSTC, RUSTC_WORKSPACE_WRAPPER, CARGO_* or VERUS_*. Its tar copy keeps symlinks. Neon blocks on this; Fable calls it hardening.
7. scripts/check_verified_layout.py:27-42,72 now allows `.rs` files in verified/ outside src/, but the scanner only scans verified/src (lean.yml:88, check_verus_sources.py:22). That leaves a `#[path]`/`include!` bypass. Neon raised it.
8. scripts/check_verus_json.py:33 uses a "0 errors" substring check, which "10 errors" also matches. Line 45 accepts `false` for `errors`. Neon raised it.
9. docs/proofs/V1-verus.md:3,47 and PR body items 1-2 say "Verus rejects …" and make claims about the search path. CI shows only a non-zero exit. Both reviewers raised it.

Non-blocking: the 29 + 16 names exactly equal the 45 func-details entries. 51 is a regression pin taken from Verus output; it isn't derived independently. The Verus contract (verified/src/lib.rs:579-612) is not pinned under trusted/, so a weaker `ensures` could keep both pins. Main's Lean gate is unchanged: ReplayCheck, check_artifact, check_axioms, check_lean_sources, check_lakefile and syntax-kinds have no diff, and the kernel-replay job is untouched. ParseCheck adds only Band.Compare. The "Still not a proof" caveats (ScoreAdapter, FnScorer, differential tests) are honest. The heading "Shipped code is the proved code" overstates.
