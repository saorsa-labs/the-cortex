## Summary verdicts

| PR | verdict | one-line reason |
|---|---|---|
| #1 V1 Band (Lean) | MERGE AFTER SMALL FIXES | Theorems say what the docs claim; the source scan that is part of the "proved" gate has a demonstrated bypass. |
| #2 Verus + Compare | MERGE AFTER SMALL FIXES | Verus contract is strong, but the comparison bound is about a hand-written cost model and the trust-boundary wording understates the adapter gap. |
| #4 V3 Weights | MERGE-READY (once #1's scan fix lands) | Statements match claims and are non-vacuous; no CI evidence was in my material. |
| #5 V2 Checker | MERGE AFTER SMALL FIXES | The five theorems match the spec verbatim; the differential test falls short of the spec's own done criteria and the reading needs two additions. |
| #7 V5 Trial/Watch | NOT READY | It proves a different, weaker model than the V5 spec, and that model has a watch bug and no verdict-to-mode transitions. |

I did not build anything. I ran the two scan scripts' strip functions on test strings, which is how the bypasses below were confirmed. I could not confirm CI status for any head: `prs/*.json` carries no check data, and the test-plan boxes in #4 and #5 are unchecked.

## PR #1

### Blocking
- **B1-1** `scripts/check_lean_sources.py:150-155, 184-192`. The scanner treats `'X'` as a character literal even when the `'` ends an identifier.
  - Input `def g : Nat := f'"'"` is blanked as char literal `'"'`, and the next `"` then opens a "string" that swallows real code up to the next quote.
  - I ran `strip_lean` on that line followed by `set_option debug.skipKernelTC true in theorem bad : False := sorry` and `-- "`: zero TOKEN hits. I did not compile the Lean input; the lexing of `f'` as an identifier is standard.
  - Why blocking: `sorry` and axioms are still caught by the audit, but `debug.skipKernelTC`, `import Lean`, `elab` and `run_cmd` are guarded only by this scan. The audit loads `.olean` files and never re-runs the kernel (`AuditCmd.lean:34-64`).
  - Fix: only start a char literal when the previous character is not an identifier character. Better, add a kernel replay step (lean4checker or equivalent) so the gate does not rest on a text scan.
  - No current source uses the pattern (grep for `'"` over all five trees is empty).

### Should-fix
- **S1-1** `check_lean_sources.py:23-30`. Not banned: `#eval` (build-time IO runs before the audit, `lean.yml:41-51`, and could rewrite `scripts/` or the audit log), `notation`/`instance` (can change what a statement means), and non-package imports. Suggest an import allowlist (`Band.*`, `Weights.*`, `TrialWatch`). Whether `import Lake` gives a metaprogramming route in 4.36 I did not check.
- **S1-2** `scripts/check_axioms.py:14-41`. `REQUIRED` pins names, not statements, so a weakened theorem with the same name passes. Consider pinning statement text in CI.

### Nits
- There is no single theorem giving the band inequality for `bandPickSat`; it needs `bandPickSat_eq_bandPick` (`Saturating.lean:79`) composed with `bandPick_sound`. A one-line corollary would be the statement about Rust's floor.
- `bandPick_fields` carries a redundant `hi` (`Sound.lean:530`); disclosed.
- `local instance : Std.LawfulOrderMax Int` (`Sound.lean:13`) is a Prop-valued, proved instance. Harmless.

### Answers
- **(a)** Yes.
  - `bandPick_sound` (`Sound.lean:601-606`) is the real band inequality over all `F`, rule, policy, list and margin; `cs ≠ []` is necessary.
  - `bandPick_policyOptimal` (`Policy.lean:121-136`) matches the PR body verbatim.
  - `bandPickSat_eq_bandPick` constrains only rule scores to `i64`, which every Rust score satisfies.
  - Call counts (`Traverse.lean:116-150`) are about `bandPickCounted`, a parallel traversal proved output-equal; `V1-band.md:30` says so.
- **(b)** Axioms: none beyond the three, and the audit rejects others. Model against `reference/src/band.rs:50-118`: tie-break, prefer, clamp and empty case agree, and Lean adds a harmless `p < length` check (`Basic.lean:38`). Rust-to-Lean is test only, as stated.
- **(c)** None found.

## PR #2

### Blocking
- **B2-1** `proofs/Band/Compare.lean:5-11, 239-264`; `README.md:12`. `selectionCounts` is a standalone function that re-walks the structure of `bandPick` and adds up list lengths.
  - `pickFrom` is not instrumented for comparisons, and no theorem relates `selectionCounts` to a run of `pickFrom` or `bandPick`.
  - Only the sub-counters are tied to their list operations (`maxCount_spec`, `filterCount_spec`, `argminCount_spec`).
  - So `bandPick_scoreComparisons_le` is arithmetic on a cost model. "Comparison steps of the real `pickFrom` traversal … not a second copy of the selector" and "Proved in Lean on the `pickFrom` traversal" overstate it.
  - It also says nothing about `band_core::best_index`'s loops (`verified/src/lib.rs:167-248`).
  - Fix: reword to "bound on a cost model of the Lean specification", or build one instrumented function returning `(outcome, count)` with `.1 = bandPick` proved.

### Should-fix
- **S2-1** `reference/src/band.rs:15-21`; `README.md:18`; `V1-verus.md:37,51`. There is no verified `impl band_core::Scorer` anywhere in `verified/src/lib.rs`.
  - Every scorer, including `FixedRule` and `PointsTable`, reaches `band_pick` through the unverified `ScoreAdapter`.
  - The docs frame the gap as "a closure inside `FnScorer`". For all scorers, `spec_score` is uninterpreted and its `ensures` unchecked.
  - Fix: have the verified core take score slices (`rule_scores: &[i64]`, `policy_scores: Option<&[i64]>`) so the contract is about the values actually returned and needs no scorer assumption. Or add verified impls for `FixedRule` and `PointsTable` and say closures are the only gap.
- **S2-2** `scripts/check_verus_sources.py:72-85`. Raw strings are not parsed. `r#"a"b"#` desyncs the stripper; my run hid `#[verifier::external]` and `assume(false)` with zero hits.
- **S2-3** `scripts/check_verus_sources.py:20-30`. The paren form `#[verifier(external_body)]` is not matched, and code outside `verus! {}` is not rejected. `--no-cheating` backs up `assume`/`admit`/`external_body` per `V1-verus.md:47`; plain `external` rests on the scan alone. Whether this Verus release still accepts the paren form I did not check.

### Nits
- `scoreComparisons_two`/`compareSteps_two` are in `REQUIRED` as if they were results; they are `decide` checks.
- The PR body says "Do not merge".

### Answers
- **(a)** The Verus `band_pick` ensures (`lib.rs:573-636`) are complete and non-vacuous: in-range indices, max and tie-break for `rule_choice`, the band inequality in both saturating and mathematical form, `eligible`, policy optimum and ties. The comparison bound is the weak one (B2-1).
- **(b)** No `assume`, `admit`, `external` or attributes other than `#[trigger]` and `#[allow]` in `lib.rs`; everything is inside `verus!`. The adapter is the unchecked seam (S2-1). Lean `bandPick` and the Verus contract are two independent specs linked only by the 70,011-case tests.
- **(c)** "Shipped code is the proved code" is true of the selector loop and arithmetic, not of the end-to-end pick (S2-1). B2-1 is "proved" about the wrong object.

## PR #4

### Blocking
None.

### Should-fix
- **S4-1** `proofs/AuditCmd.lean` (`genuineCtorIdxImpl`). The exemption from the unsafe/partial check is name-based (`X.ctorIdx._impl` with `X` inductive). If single-constructor types get no compiler `_impl` (the PR #7 body suggests so), a hand-written `unsafe def S.ctorIdx._impl` is exempt. It affects only compiled test executables, never kernel proofs, and `unsafe` is also in the scan. Tighten or document it.

### Nits
- `packageModule` lists `WeightsDiff`/`CheckDiff`, but `AuditCmd` does not import them; dead entries.
- `Weights.i64Min/inI64` (`Basic.lean:7-9`) duplicate `Band.i64Min/inI64` (`Saturating.lean:19-23`).
- `axisSteps` recomputes `prev` where Rust keeps a running `prev` (`table.rs`, `from_scorer`); they agree only below `levels`. This is covered by `axisSteps_eq_diffs` and documented.

### Answers
- **(a)** Yes.
  - `fixedRule_as_weights` (`RuleAsWeights.lean:223`) holds for all `f : Features` with `Fin`-bounded fields and saturating ops.
  - The `decide`s are on closed 7- or 15-element computations, not the 65,536 inputs.
  - `Additive` (`Additive.lean:16`) is the right definition, and the 2^59 bound is stated in both the docs and the PR body.
  - The monotone theorem (`RuleAsWeights.lean:332-337`) is one-step, as claimed.
- **(b)** No extra axioms or escapes seen. Lean tables are over `Int`, a superset of `i64` tables. Rust-to-Lean is test only (stated).
- **(c)** None. "Proved on all 65,536 inputs by the tests" in `table.rs` is an old reference comment and should be reworded.

## PR #5

### Blocking
- **B5-1** `reference/src/bin/dump_check.rs:104-150` against `specs/PROOF-SPEC-V2-CHECKER.md` §8 and §10. The spec's "done" requires the §8 differential test.
  - Required: edge-biased tables (`MAX_STEP ± 1`, spreads of 99/100/101, base at `±MAX_BASE`, `i64::MIN/MAX` anywhere) and `diff` counts.
  - Shipped: 6 named and 24 random tables with |step| < 30,000. No `i64` extremes, so the `saturating_abs` and `spread` saturation paths are never compared.
  - Only two tables pass (fixed rule, alternating age), so the `Ok(report)` path is compared twice.
  - This is the only link between `Checker::check` and the Lean `check`. Fix: generate the §8 cases, at least a few hundred with many passing.

### Should-fix
- **S5-1** `proofs/Weights/Checker.lean:130-133`. `checkOk_passes` is one-directional. The converse is cheap (`stepFailures_nil` is already an iff) and gives `checkOk t = true ↔ (all steps stepOk ∧ tieSpread < QUANT ∧ satAbs base ≤ MAX_BASE)`. Without it a checker that rejected everything would satisfy every V2 theorem; `fixedRuleTable_checkOk` is the only non-vacuity witness.
- **S5-2** No composition with V1. Nothing states that for `checkOk t`, a pick with rule `fixedRule` and policy `t.score` meets the hypotheses of `bandPickSat_eq_bandPick`, although `fixedRule_bounds` and `check_noSaturation` supply them. Band and Weights do not share `Features` or `inI64`.

### Nits
- `fixedRuleTable_checkOk` is `by decide` (`CheckSound.lean:353-354`). That is a legitimate kernel proof of a closed fact, but PR #1's docs call `decide` theorems "tests, not proofs". Use one vocabulary.
- 1,580,224 = 1,000,000 + 29·20,000 + 14·16 checks out.

### Answers
- **(a)** Yes. `check_noSaturation`, `check_directions`, `check_roles`, `check_roles_tiePart` and `fixedRuleTable_checkOk` (`CheckSound.lean:218, 302, 638, 585, 353`) match the spec text (`PROOF-SPEC-V2-CHECKER.md:531-557`). Directions are over all `a ≤ b`, not single steps. The omitted V2b counts and `directions_complete_rtt` are disclosed.
- **(b)** Lean `%` is Euclidean and Rust's truncates; only zero is tested, which is documented. The Rust `check` is unverified and thinly tested (B5-1).
- **(c)** None; the PR says "a reading … awaits sign-off … not a harm bound".
- **(d)** The reading is a defensible minimum and correctly disclaims harm, but I would not sign it off as "checker soundness" without four additions:
  1. Completeness, i.e. the iff in S5-1, so "passes" is characterised.
  2. The link to the Rust checker: a Verus contract on `Checker::check`, or at least B5-1.
  3. The V1 composition in S5-2, stating that harm is bounded by the band margin and not by the checker.
  4. A multi-feature corollary: if `f` weakly dominates `g` on rtt, loss and delivery, then `tablePrimary g ≤ tablePrimary f`. Without it, "moves the declared way" is proved only one axis at a time.

  A bound on harm does not belong in V2. For any band-bounded policy it is V1's `margin`, and the docs should say so in one sentence. Exact `diff` counts are the missing piece for anyone relying on `preserves_existing_preferences`.

## PR #7 (lighter pass)

### Blocking
- **B7-1** `specs/PROOF-SPEC-V5-TRIAL-WATCH.md` against `proofs/TrialWatch.lean`. None of the spec's theorems exist: `trialStep_adopt_sound`, `trialStep_stop_sound`, `periodStep_removed_sound`, `pointDecide_band`, `pointStep_remove`, `runTrial_bounded` and about 30 others. The file does not import `Band`. The PR body admits the statements were rewritten without the handoff file. This is a different, weaker development.
- **B7-2** `TrialWatch.lean:397`. The watch stores `.adopted seen' typical' total`, dropping `total'`. The total tally never grows past one sample when tested, so `clearlyWorse … total'` can never fire (it needs `n ≥ 2`). Q8's "removes the policy" on the total measure is false in the model, and no theorem covers watch removal.
- **B7-3** `TrialWatch.lean:352-353, 371-382`. A trial never leaves `.trial`: `adopt` never yields `.adopted`, and `rejectWorse` never yields cooling or idle. `userIdx` ignores the verdict, so a stopped live trial keeps returning the policy's choice on sampled contested decisions. The `judge` theorems are disconnected from behaviour.

### Should-fix
- `copy_samples_every_fifth`, `live_samples_every_tenth` and `watch_samples_every_tenth` (`:305, :315, :325`) are facts about `sampled 5` and `sampled 10`, not about `designConfig` or the state machine; the last two are the same statement.
- `later_period_same_thresholds` (`:432`) and `push_*` are true by definition.
- The Verus phase model (`verified/src/lib.rs:142-156`) is a third, coarser model with no tallies. Its `cooling_blocks_point` (`:371-383`) is fixed at `contested = false, seen = 0, live_every = 10`. "The same predicates are proof functions" overstates it.
- `verified/` here is the crate `trial_watch`; in PR #2 it is `band_core`. The two collide.

### Answers
- **(a)** No (B7-1 to B7-3).
- **(b)** `#[verifier::rlimit(50)]` (`lib.rs:182`) is not an escape. The only executable function is `clearly_better_i`, with tight input bounds. No production Rust exists for this model.
- **(c)** The "27 theorems proved" count is accurate, but they do not establish Q5, Q6 or Q8 as behaviours.

## Cross-cutting issues
1. **The gate rests on text scans.** `check_lean_sources.py` is byte-identical in all five trees, so B1-1 applies everywhere; `check_verus_sources.py` likewise (S2-2, S2-3). Replace or back them with checker-side enforcement: kernel replay for Lean, and for Verus a check that every item is inside `verus!` plus an attribute allowlist.
2. **Unlinked parallel specs.** Saturating arithmetic is defined three times (`Band/Saturating.lean:26`, `Weights/Basic.lean:12-18`, `lib.rs` `spec_saturating_sub`/`spec_sat_add`). The points-table score is specified in both Lean and Verus. Only tests connect them, and the README should say so in the status table.
3. **Rust-to-proof links.** They are verified only for the `band_core` internals. `Checker::check`, `from_scorer` and all of V5 are model-only.
4. **Stack conflicts.** #2, #4 and #7 all branch from #1 and all edit `AuditCmd.lean`, `check_axioms.py`, `lean.yml` and the README. #2 and #7 both create `verified/`. #2 moves `reference` to Rust 1.99.1 while #5 adds `checker.rs` on 1.83.
5. **Vocabulary for `decide`.** Decide project-wide whether a kernel `decide` on a closed proposition is a "proof" (#5, #4) or a "test" (#1, #2).