# V1: Band soundness for `bandPick`

Status: proved in Lean 4.36.0 when CI on this commit is green. The build is `lake build` on the pin in `lean-toolchain`. The sources declare no `sorry`, no `admit`, and no `axiom`. `#print axioms` on each theorem below reports only `propext`, `Classical.choice`, and `Quot.sound`.

This file describes that development. The four `#example` checks in `proofs/Band/Checks.lean` replay the policy-poc unit tests. Those checks are tests of the model. They are not proofs.

Mathlib is not a dependency. The proofs use the Lean 4.36 core library (`List.max?`, `List` membership, and `Int` order). That keeps CI to a toolchain download and `lake build`.

## What is proved

`bandPick` is the Lean model of `band_pick` from `policy-poc` (`crates/policy-poc/src/band.rs` in the design-study commit `0b6dc5ae3460ec086c95220cf32868011a1a642a`).

For any feature type, any rule `F → Int`, any policy or none, any finite list of candidates, and any margin:

- `bandPick_nil`: the empty list returns no choice and zeros.
- `bandPick_sound`: a non-empty list returns some index `i`, and for every index `j`,
  `rule(candidate j) - max margin 0 ≤ rule(candidate i)`.
- `bandPick_fields`: `chosenRuleScore` is the rule score of the chosen candidate, and `ruleBestScore` is the maximum rule score (it is the score of some candidate, and no candidate scores higher).
- `bandPick_noPolicy`: with no policy, `chosen = ruleChoice`.
- `bandPick_flatPolicy`: a constant policy also leaves `chosen = ruleChoice`. A policy tie that includes the rule's choice goes to the rule.
- `bandPick_ruleChoice`: `ruleChoice` is a maximum of the rule score, and among ties it is the least `(id, index)`.
- `bandPick_negMargin`: a negative margin is the same pick as margin `0`.

V1b, the scorer-call bound, is proved separately so the input-output statement stays pure:

- `bandPickCounted_eq`: the instrumented pick returns the same `PickOutcome` as `bandPick`.
- `bandPickCounted_calls_none`: no policy costs `n` scorer calls.
- `bandPickCounted_calls_some`: a policy costs `2n` scorer calls. On the empty list the reference returns before consulting the policy; both formulas agree because `n = 0`.

V1c closes the `i64` gap:

- `sub_le_saturatingSub`: for `margin ≥ 0` and a best score at most `i64::MAX`, the saturating floor is at least the mathematical floor `best - margin`. It is never strictly lower.
- `i64_eligible_iff`: for scores and a best score that fit in `i64`, `score ≥ saturatingSub best margin` if and only if `score ≥ best - margin`.

## What it assumes

- Candidates are a finite list. Duplicate ids are allowed. The index in the tie-break key makes the minimum unique.
- Features are an arbitrary type `F`. V1 does not use the 65,536-point feature space.
- The policy is an arbitrary `F → Int`, or absent. No monotonicity and no bounds are assumed.
- Scores in the main theorems are mathematical `Int`, not `i64`. See the saturation note below for why that still covers the Rust function on `i64` scores.
- `prefer` in `bestIndex` is additionally required to be in range. In the reference, `prefer` is the rule's choice, which is in range, so the picks agree.
- The `getD rc` fallback in the policy branch is proved, not assumed. After the margin is clamped, `floor ≤` the rule's best score, so the rule's choice passes the band filter. `bestIndex_isSome_of_exists` then returns `some`, and `Option.getD` of `some` does not use the fallback. `bestIndex_of_prefer` is the stronger fact used for a constant policy: the rule's choice is among the tied policy scores, so it is selected.

## How the model maps to the reference

| Rust | Lean |
| --- | --- |
| `Candidate { id: u32, features }` | `Candidate F` with `id : Nat` |
| `PickOutcome` | `PickOutcome` |
| `best_index` | `bestIndex` |
| `margin.max(0)` | `max margin 0` |
| `rule_best.saturating_sub(margin)` | `best - max margin 0` on `Int` |
| `scores[i] >= floor` | `decide (floor ≤ score)` |
| tie to `prefer`, else least `(id, index)` | the same test, then `argminIdThenIndex` |
| empty slice | `bandPick_nil` |

`id` is `Nat` rather than `UInt32`. The order used for ties is the same, and no theorem depends on an id overflowing `u32`.

Tie-break matches `min_by_key(|&i| (candidates[i].id, i))`. The index is part of the key, so the minimum is unique. `argminIdThenIndex` is that left fold: replace the current champion only when the new index has a strictly smaller key.

The four policy-poc unit tests are replayed with `F := Nat` (the rtt level) and rule `fun r => -1500 * r`, which is the fixed rule's rtt term when delivery is at its top level and every other term is zero:

| Test | Margin | Policy | `chosen` |
| --- | --- | --- | --- |
| no policy, tie on the better rtt, lower id wins | `0` | none | `some 2` |
| slow-loving policy, kept inside the band | `1500` | `fun r => r` | `some 1` |
| flat policy, tie goes to the rule | `10000` | `fun _ => 0` | `some 1` |
| empty list | `10` | none | `none` |

Each row is an `example ... := by decide` in `proofs/Band/Checks.lean`. `decide` checks the computation. It does not prove the quantified statement.

## Saturation

Rust computes `floor = rule_best.saturating_sub(margin)` after clamping `margin` to be non-negative. `i64::saturating_sub` never returns a value below `i64::MIN`. If `best - margin` is representable, the floors are equal. If it is not, the Rust floor is `i64::MIN`, which is **greater** than the mathematical difference.

Every `i64` score is `≥ i64::MIN`. When the mathematical floor is below `i64::MIN`, every `i64` score is also `≥ best - margin`. `i64_eligible_iff` is that equivalence: on `i64` scores the Rust band and the `Int` band accept the same candidates. The `Int` theorem `rule(chosen) ≥ rule(j) - max(margin, 0)` therefore holds for the Rust pick on `i64` scores, because that pick lies in the Rust band.

Saturation raises the floor to `i64::MIN` when `best - margin` would fall below it. `sub_le_saturatingSub` records the direction: the Rust floor is always at least the mathematical floor. The two floors differ as numbers, and they induce the same eligible set once every score is known to lie in `i64`.

## Not part of this development

- A bound on the number of comparisons. V1b counts scorer calls only. A comparison counter can be added in the same style; it is not stated here.
- A Verus proof of the Rust `band_pick`. The Lean function is the model. The unit-test replay and `i64_eligible_iff` relate that model to the reference behaviour. The Rust source is a separate artefact.
- Optimality of an arbitrary policy inside the band, beyond the score bound in `bestIndex_spec`, the no-policy case, and the constant-policy case. V1 does not claim the pick is the policy's favourite. It claims the pick stays within the margin of the rule's best, in the rule's own scores.
