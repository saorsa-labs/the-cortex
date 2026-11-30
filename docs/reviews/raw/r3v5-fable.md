## (2) Neon's fix in the code

Mostly right, but understated. I did not compile anything (read only).

- **Confirmed:** `go` carries `hstats` (proofs/TrialWatch.lean:642) and rebuilds the pushed state at :651-652, so the prefix state is available at each step.
- **Not a 5-line edit:** `hfire` (:655-657) is derived unconditionally from `hc` and feeds both `hstep` simps (:664, :669). Under a guarded `hc` it only exists inside the guard, so the proof needs a case split on `counts ∧ count ∈ looks ∧ ready`, with both `hstep`s rerouted through `hnot` (:658-660).
- **Extra friction:** the `xs[k-1]` bound proof has to survive the `append_assoc` re-threading at :674-675. Stating the guard over `take k = ys ++ [a]` would be easier.
- **Callers:** :1074 and :1113 supply the stronger hypothesis, so they adapt trivially.

My estimate is 15–25 lines: cheap, but not free.

## Position on W4

Neon's point (1) holds. The docstring at :628-629 says "if no look in the period shows z ≤ −2.33", but `hc` (:631-632) quantifies over every prefix, including non-look and not-ready ones. V5-trial-watch.md:45 ("no prefix look") repeats the overstatement. I did not re-read spec :168 this round.

The theorem is sound; the claim about it is not. For a proofs PR that is a merge blocker, but either remedy clears it:

- weaken `hc` as Neon proposes, or
- correct the docstring at :628 and the table row at :45 to state the all-prefix hypothesis.

Doc-only disclosure is acceptable.

## `Period::step` and `PeriodEnd`

Confirmed in part. No ensures clause at verified/src/lib.rs:469-475 names `PeriodEnd`.

- **Implied:** at `n == LAST_LOOK`, :475 rules out `Running` and :471-472 restricts `Removed`, so a non-worse last look must give `PeriodEnd` (assuming `is_look(LAST_LOOK)`).
- **Unconstrained:** the converse. The contract allows `PeriodEnd` at any earlier sample that is not a worse look, which would end the watch early. The body (:499-503) does not do this, but the spec does not forbid it.

This is SHOULD-FIX: add `final.outcome == PeriodEnd && old.outcome == Running ==> n == LAST_LOOK`.

FINAL W4: BLOCKING, cleared by either the `hc` restriction or an accurate doc/docstring disclosure.
FINAL PR #7 MERGE-READY: NO