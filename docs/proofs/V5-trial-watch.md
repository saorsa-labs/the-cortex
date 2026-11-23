# V5: Trial and watch

Status: proved in Lean 4.36.0, and the integer module proved by Verus `release/0.2026.11.02.8bf68ee`, when CI on this commit is green. Lean is `lake build` on the pin in `lean-toolchain`. Verus is `cargo verus verify --locked --fwd-verus-args-to roots -- --no-cheating` on `verified/`. `--no-cheating` applies to `trial_watch`, not to `vstd`. The Lean source scan and the Verus source scan reject proof and trust escape hatches. The environment audit reports only `propext`, `Classical.choice`, and `Quot.sound` for `TrialWatch` as well as for `Band`, `Band.*`, and `BandDiff`.

`vstd` is the Verus standard library. It is trusted the way Lean's prelude is trusted.

This file describes that development. The comparison in `zcheck/` is a test. It is not a proof.

Mathlib is not a dependency.

## Assumptions, questions Q1 to Q12

These answers are assumptions. The design study and the policy prototype do not settle them.

* Q1. "Clearly" is the strict sample-standard-error test. For a total `S`, a sum of squares `Q`, a count `n ≥ 2` and a positive integer square `zSq`, the mean is past `z` standard errors when `S` has the required sign and `S² · (n − 1) > zSq · (n · Q − S²)`. `zSq = 9` is `z = 3`. The experiment script's `3.09` and `2.33`, and its non-strict comparison, are not this test.
* Q2. Adopt and stop each have their own square. The design configuration sets both to `9`.
* Q3. Only a contested decision can be a sample. A copy trial takes every 5th. A live trial and the watch take every 10th.
* Q4. On a copy trial the choice returned is the fixed rule's.
* Q5. On a live trial the policy's choice is returned only on a sampled contested decision.
* Q6. While a policy is adopted, the watch records a paired sample and does not change the choice. The choice is the policy's.
* Q7. A look is one of 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096. Adoption needs at least 64 samples. A stop can happen at the first look.
* Q8. Worse on either measure stops the trial, or removes the policy, before a better reading on the other measure can adopt.
* Q9. Both observations are integers supplied by the caller. This development does not compute a logarithm.
* Q10. A watch period that reaches its cap without a removal starts another period. Later periods use the same thresholds: stepping and opening a trial do not change the configuration.
* Q11. Cooling blocks the whole point. The choice is the fixed rule's, and a trial cannot be opened.
* Q12. Restoration is not an automatic lift. When the cooling counter reaches 1, the next step is idle on the fixed rule.

The prototype's sliding window, its minimum bound, and its check every 1,000 decisions are not this model. The model follows the design study's looks and periods.

## What Lean proves

`proofs/TrialWatch.lean`, module `TrialWatch`. Each of these is a theorem, and CI checks that the audit reports it.

- `push_n`, `push_sum`, `push_sumSq`: one observation updates the count, the total, and the sum of squares.
- `moment_zero`: the empty accumulator has moment 0.
- `moment_push_eq`: the moment after one push, as an equation.
- `moment_push_nonneg`: if the count is positive and the moment is non-negative, one push keeps it non-negative.
- `moment_ofList_nonneg`: folding `push` from zero keeps the moment non-negative.
- `clearlyBetter_requires_two`, `clearlyBetter_pos_sum`, `clearlyWorse_neg_sum`: the Boolean tests require two observations and the corresponding sign.
- `not_both_clear`: one accumulator is not both clearly better and clearly worse.
- `zero_moment_pos_is_better`: a positive total and a zero moment, with at least two observations, is clearly better for every square.
- `verdict_sticky`: a terminal verdict stays.
- `checks_only_at_looks`: a count that is not a look does not leave pending.
- `stop_before_adopt`: worse on either measure at a look is `rejectWorse`.
- `no_adopt_before_min`: fewer than `minAdopt` samples cannot adopt.
- `adopt_needs_both`: adoption from pending needs a look, neither measure worse, both measures better, and at least `minAdopt` samples.
- `stop_needs_either`: `rejectWorse` from pending needs a look and a worse measure.
- `inconclusive_only_at_cap`: `rejectInconclusive` from pending needs a look, neither a stop nor an adoption, and a count at the cap.
- `copy_samples_every_fifth`: sample 5 divides the index, and the index is positive.
- `live_samples_every_tenth`, `watch_samples_every_tenth`: the same for 10.
- `copy_trial_user_sees_rule`, `shadow_user_sees_rule`: those modes return the rule's index.
- `cooling_blocks_point`: during cooling the choice is the rule's, a trial does not open, the configuration is unchanged, and the counter steps toward idle.
- `later_period_same_thresholds`: `step` and `openTrial` keep the configuration.
- `cooling_end_not_restore`: cooling at 1 steps to idle.

`T.ctorIdx._impl`, for `Verdict` and `Mode`, is Lean's code-generation tag read. The audit allows that one unsafe definition and the `implemented_by` edge onto it, and still checks its axioms. It depends on none.

## What Verus proves

`verified/` is the crate `trial_watch`. Rust is 1.99.1, the toolchain of Verus `release/0.2026.11.02.8bf68ee`. The zip is `verus-0.2026.11.02.8bf68ee-x86-linux.zip`, checksum `f3a0119292df8855e4435da8130bee1873b0e6a60c306accf81a08ea687bba3c`.

The spec functions `moment`, `clearly_better`, `clearly_worse`, `judge`, `sampled`, `user_is_rule`, `open_trial`, and `step_point` are the integer model. The proof functions of the same names as the Lean theorems above are checked by Verus, with two differences:

- `moment_push_nonneg` and `moment_ofList_nonneg` are proved in Lean. Verus proves `moment_push_eq`, the equation those two use, and does not repeat the list induction.
- `clearly_better_i` is the executable test. Its ensures say the Boolean equals `clearly_better` when the count is at most 10,000, the threshold square is at most 100, and the total and the sum of squares sit in the stated bounds. Those bounds keep every product inside `i128`.

The source scan rejects `assume`, `admit`, `assume_specification`, and the `verifier::external` forms. None are used.

## Test

`zcheck` calls `clearly_better_i` and a floating sample-standard-error comparison on small integer samples. The samples fit exactly in `f64`. CI runs `cargo test --locked` for that crate. That agreement is tested. It is not verified.

## Not part of this development

- A logarithm, a sliding window, or the prototype's minimum bound.
- A proof that the floating comparison agrees with the integer one for every input. Rounding can move a comparison that sits on the boundary.
- The band selector. That development is separate.
