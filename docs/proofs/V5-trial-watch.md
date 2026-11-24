# V5: Trial and watch

Status: proved in Lean 4.36.0, and the paired integer module proved by Verus `release/0.2026.11.02.8bf68ee`, when CI on this commit is green. Lean is `lake build` on the pin in `lean-toolchain`. Verus is `cargo verus verify --locked --fwd-verus-args-to roots -- --no-cheating --triggers-mode silent` on `verified-trial/`. `--no-cheating` applies to `trial_watch`, not to `vstd`. The Lean source scan and the Verus source scan reject proof and trust escape hatches. The environment audit reports only `propext`, `Classical.choice`, and `Quot.sound`.

`vstd` is the Verus standard library. It is trusted the way Lean's prelude is trusted.

This file describes that development. The comparisons in `zcheck/` and `tests/exact_z_vs_float.py` are tests. They are not proofs.

Mathlib is not a dependency. The model follows the design study's looks, thresholds, and cooling, and the experiment's exact integer test (population second moment, stop at 233/100, adopt at 309/100). It does not follow the prototype's window, its minimum of 2,000, or its check every 1,000.

## Assumptions, questions Q1 to Q12

These answers are assumptions. The design study leaves them open.

* Q1. Cooling length is a parameter `coolingLen` on an abstract tick, not a fixed number of decisions or samples. `coolingLen` may be 0. A tick sets the clock to the supplied time, so the clock is not proved monotone.
* Q2. Cooling blocks the whole decision point. No trial starts, and every decision uses the fixed rule.
* Q3. A copies trial and a copies-adopted watch are not given a live share in this model. The point uses the rule on a copies trial. A live trial uses the policy only on the sampler's turn.
* Q4. After cooling, the only way back for a removed policy is `startTrial` in live mode. There is no separate re-check or shadow phase, and no retry limit.
* Q5. Later watch periods use the same thresholds and the same looks. A period that ends without a removal starts the next from empty sums.
* Q6. A split look waits until the other arm has 8 samples (`minOtherArm`). That gate is part of `ready`.
* Q7. Outcomes are integers supplied by the caller. This development does not compute a logarithm. The Verus module takes each input inside `[-10^9, 10^9]`.
* Q8. `oneInK_count` is the deterministic one-in-k count. Random sampling, as in the experiment, is not given a hard bound here.
* Q9. Margin narrowing is not in this model.
* Q10. A trial that stops or is rejected returns the point to `fixedOnly` without recording a removal, so another copies trial can start.
* Q11. For a live-adopted policy, who chooses between control (the decision goes the fixed rule's way) and sending the decision both ways? This is David's question. It is open. This development does not answer it.
* Q12. When cooling ends, the point returns to `fixedOnly`, the phase it had before the trial. The removed policy is not put back. It returns only by a fresh live trial.

## Statement kept narrower than the text

R5 says a removed policy starts a trial only on live decisions. `startTrial` does not change a point that is already on a trial, so an existing copies trial of that policy would stay a copies trial. `pointStep_reentry_live` therefore assumes the point is not already on a trial of that policy (`hfresh`). With that assumption, the mode that `startTrial` installs is live. R4 is the other half of the same reading: the tick that ends cooling restores `fixedOnly`, and it does not reinstall the policy.

## Spec identifier to theorem

| Id | Theorem | What it says |
|---|---|---|
| W1 | `pointDecide_band` | Every decision, in every phase, stays inside the band. |
| W2 | `pointDecide_rule_of_out` | With no policy, on a copies trial, or while cooling, the point uses the fixed rule. |
| T1 | `trialStep_absorbing` | A verdict does not change. |
| T2 | `trialStep_verdict_at_look` | A verdict appears only at a look. |
| T3 | `trialStep_adopt_sound` | Adoption needs both measures better, neither worse, at least 64 samples, and a ready other arm. |
| T4 | `trialStep_stop_sound` | A stop needs a worse measure. |
| T5 | `runTrial_bounded` | After 4,096 counted samples the trial has a verdict. |
| T6 | `runTrial_count_le` | While the trial runs, the count stays below 4,096. |
| W3 | `periodStep_removed_sound` | Removal happens only at a look, with the other arm ready, on a worse measure. |
| W4 | `runPeriod_no_fire_of_compliant` | If every prefix whose count is a look and whose other arm is ready is not worse, the watch does not fire. Prefixes that are not looks are outside the hypothesis. The hypothesis is not limited to counted samples. `periodStep` consults the watch only on a counted sample, so for `splitWatchTest` a policy-arm sample cannot fire it, but the hypothesis still requires that prefix to be quiet while the rule-arm count sits on a look. That is stronger than the step. It is the shape of the one induction used for every test. |
| W5 | `runPeriod_fires_by_look` | If the k-th sample reaches a look that is worse, the policy is removed by that sample. |
| W6 | `runPeriod_bounded` | After 4,096 counted samples the period has removed the policy or ended. |
| W7 | `pointStep_period_fresh` | A period that ends without removal starts the next from empty sums. |
| R1 | `pointStep_remove` | Removal starts cooling and records the policy. |
| R2 | `pointDecide_cooling_eq_fixed` | During cooling the decision is the fixed rule's. |
| R3 | `pointStep_cooling_holds` | A tick before the end leaves the point in cooling. |
| R4 | `pointStep_cooling_lifts` | A tick at or past the end restores `fixedOnly`. |
| R5 | `pointStep_reentry_live` | From a phase that is not already a trial of that policy, a removed policy starts only a live trial. `pointStep_reentry_live_reachable` drops that hypothesis for reachable points, using `reachable_removed_on_trial_live`: a removed policy is never on a copies trial. |
| P1 | `pointStep_watched_only_by_adopt` | The watched phase is entered only by an adoption, at period 0 with empty sums. |
| P2 | `pointStep_start_only_from_fixed` | A `startTrial` that begins a trial of `p` does so from `fixedOnly`, assuming the point is not already on a trial of `p`. Without that assumption the step is a no-op and the claim is false. |
| E1 | `pairedWorse_pos` | The paired test is worse only when the sum is strictly positive. |
| E2 | `pairedWorse_not_better` | Worse and better exclude each other. |
| E3 | `paired_no_fire_of_never_worse` | If every paired sample is at most the rule on both measures, the paired watch does not fire. |
| E4 | `split_no_fire_of_separated` | If every policy-arm outcome is at most L and every rule-arm outcome at least L, the split watch does not fire. |
| B1 | `sums_bound` | Inputs bounded by B keep `|s1| ≤ n·B` and `s2 ≤ n·B²`. |
| B2 | `oneInK_count` | One-in-k sampling of `N` decisions counts `N/k` samples. |

## What the replay pins

`trusted/required.txt` names every theorem the replay must find. For this development those names are the 26 statements in the table, the three count laws, and the four reachable-state lemmas:

`pointDecide_band`, `pointDecide_rule_of_out`, `trialStep_absorbing`, `trialStep_verdict_at_look`, `trialStep_adopt_sound`, `trialStep_stop_sound`, `runTrial_bounded`, `runTrial_count_le`, `periodStep_removed_sound`, `runPeriod_no_fire_of_compliant`, `runPeriod_fires_by_look`, `runPeriod_bounded`, `pointStep_period_fresh`, `pointStep_remove`, `pointDecide_cooling_eq_fixed`, `pointStep_cooling_holds`, `pointStep_cooling_lifts`, `pointStep_reentry_live`, `pointStep_watched_only_by_adopt`, `pointStep_start_only_from_fixed`, `pairedWorse_pos`, `pairedWorse_not_better`, `paired_no_fire_of_never_worse`, `split_no_fire_of_separated`, `sums_bound`, `oneInK_count`, `pairedTest_lawful`, `splitTrialTest_lawful`, `splitWatchTest_lawful`, `pointStep_start_keeps_trial`, `removedOnTrialLive_step`, `reachable_removed_on_trial_live`, `pointStep_reentry_live_reachable`.

Each name is `TrialWatch.` plus the name above. `trusted/Statements.lean` holds the elaborated type of each one, as a string. The replay elaborates that string against `trusted/Spec.lean` and requires the result to be the theorem's type. `trusted/Spec.lean` holds the model those types mention: the looks and thresholds, `Sums`, the paired and split tests, `Test` and `Test.Lawful`, `trialStep`, `runTrial`, `periodStep`, `runPeriod`, `watchFires`, `Point`, `pointStep`, `pointDecide`, `Reachable`, and `removedOnTrialLive`. A package constant a pinned type reaches has to equal the replay job's compilation of that file. Deleting `TrialWatch.olean`, dropping one of these names, or changing its type fails the replay.

`pairedTest_lawful`, `splitTrialTest_lawful`, and `splitWatchTest_lawful` are the count laws the inductions use.

The only `implemented_by` entry the replay accepts is `T.ctorIdx` implemented by exactly `T.ctorIdx._impl`, where `T` is an inductive in that same module, both names are constants of the module, and `T.ctorIdx` is a safe definition. A cross-module entry, a different target, or a parent that is not an inductive is rejected. The check reads the entries stored in the artifact olean, including `Spec.olean`, rather than the copy the replay job compiled for elaboration. `T.ctorIdx._impl` is unsafe and is not replayed into the kernel, so `axiomsIn` returns nothing for it. The audit reads that body from the olean through `auxAxioms`. Each of these helpers uses no axiom. An extra axiom in the body fails the audit.

## What Verus proves

`verified-trial/` is the crate `trial_watch`, separate from the band crate so the two merge independently. Rust is 1.99.1. The zip is `verus-0.2026.11.02.8bf68ee-x86-linux.zip`, checksum `f3a0119292df8855e4435da8130bee1873b0e6a60c306accf81a08ea687bba3c`.

The module is the paired form. `spec_worse` and `spec_better` are hand mirrors of the Lean comparisons over mathematical integers. `Sums::push` keeps `sums_inv` for inputs inside `[-10^9, 10^9]` and fewer than 4,096 samples. B1 is the Lean bound of the same shape; the overflow proof is the Verus `sums_inv` argument, not a citation of the Lean theorem. `paired_worse` and `paired_better` return those spec functions. `Trial::step` pins the whole update: a terminal verdict leaves the stats unchanged, and a running trial pushes both samples and sets the verdict exactly when the look test says so, including `Rejected` only at 4,096. `Period::step` does the same for removal and for `PeriodEnd`, which happens only at 4,096 when the look is not worse.

The split form is proved in Lean and is not a separate Verus module.

The source scan rejects `assume`, `admit`, `axiom`, `assume_specification`, a raw string, and both `verifier::external` and `#[verifier(external_body)]` (and the other `verifier(external…)` forms). None are used. `scripts/check_verus_proved.py` reads the verifier's JSON and requires `verified` 44, `errors` 0, and the `trial_watch` names in `verified-trial/proved.txt`.

## Tests

`zcheck` calls `paired_worse` and `paired_better` on a few constant samples and compares them with the population z. `tests/exact_z_vs_float.py` repeats that comparison, and the split comparison, on 200,000 random draws of each. Those agreements are tested. They are not proofs.

`lake exe twdiff` and `verified-trial/driver` (`twstep`) read the same streams from `tests/gen_tw_streams.py` and print the paired `runTrial` / `runPeriod` verdict and the Rust `Trial::step` / `Period::step` verdict, each with its count. The streams include a zero stream of 200 samples, which is still running after the look at 128, and a zero stream of 4,096 samples, which the trial rejects and the period ends. CI diffs the two outputs. That agreement is tested. It is not a proof.

## Not part of this development

- A logarithm, a sliding window, or the prototype's minimum bound.
- A proof that the floating comparison agrees with the integer one for every input. Rounding can move a comparison that sits on the boundary.
- The band selector. That development is separate.
