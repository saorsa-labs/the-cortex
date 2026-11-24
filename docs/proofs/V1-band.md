# V1: Band soundness for `bandPick`

Status: proved in Lean 4.36.0 when CI on this commit is green. The build is `lake build` on the pin `leanprover/lean4:v4.36.0`. A separate job downloads those compiled modules to a directory outside the checkout and replays them through the toolchain kernel (`leanchecker`) and `trusted/ReplayCheck.lean`. That job does not build the proof package, and it fails if an `.olean`, `.ilean`, or `.lake` is already in the checkout. The toolchain library is first on its search path. An `.olean` whose module is not `Spec`, `Band`, `Band.*` or `BandDiff` is rejected, as is an extra `.olean.server` or `.olean.private` part. Each module's name list has to be the declarations that are replayed. Every package module must import `Init`. A package constant whose name is already in the toolchain, or which is outside `Band` and `BandDiff` (other than the executable's `main`), is rejected. Each required theorem's type is compared, after elaboration of `trusted/Statements.lean` against `trusted/Spec.lean`, with the replayed type. Every package constant that type reaches, including definition bodies and matchers, must equal the toolchain's compilation of the spec. The audit accepts only `propext`, `Classical.choice`, and `Quot.sound`. It rejects a repeated constant name, `implemented_by`, `extern`, an import outside `Init` and this package, and an environment extension that registers an elaborator, macro, tactic or initializer. `Init` imports must resolve inside the toolchain. The differential comparison runs in the build job. It is a test, and it is outside this replay gate: build-time code can forge its output. `readModuleData` and `leanchecker` do not validate a malformed `.olean`. `leanchecker` runs one module per process, redirects its stdin from `/dev/null`, and gives a signal-139 exit or a 2-minute timeout three attempts; a crash, a timeout, or any other non-zero exit, fails the job. The kernel-replay job stops after 20 minutes. Exactly one module, the declaration-free root, is skipped, at least one module is checked, and the checked names are compared with the module list read back from that file, without the root. `ReplayCheck` requires that root to contain zero constants. An `.olean` path with an empty segment (`Band/.olean`), a dotted segment (`Band/A.B.olean`), a newline in the name, or a duplicate module name is rejected. Before the build, Lean's parser walks every syntax node of each proof file and of `trusted/Spec.lean` and rejects a node that is not in the frozen list `trusted/syntax-kinds.txt`. That parse uses Lean's default options. It does not apply `open`, and `open` is limited to `Band`, `BandDiff`, and `Spec`, which define no scoped syntax. A text scanner is a second layer. That parse is what keeps build-time code from producing a crafted `.olean`. An `example` is not stored in an `.olean`, so the replay does not see one. The named `decide` checks in `proofs/Band/Checks.lean` are ordinary theorems, and they are replayed.

This file describes that development. The checks in `proofs/Band/Checks.lean`, the reference crate's own tests, and the differential comparison are tests of the model. They are not proofs.

Mathlib is not a dependency. The proofs use the Lean 4.36 core library (`List.max?`, `List` membership, and `Int` order).

## What is proved

`bandPick` in `trusted/Spec.lean` is the Lean model of `band_pick`. The reference implementation exercised by the tests is the crate under `reference/`.

For any feature type, any rule `F → Int`, any policy or none, any finite list of candidates, and any margin:

- `bandPick_nil`: the empty list returns no choice and zeros.
- `bandPick_sound`: a non-empty list returns some index `i`, and for every index `j`, `rule(candidate j) - max margin 0 ≤ rule(candidate i)`.
- `bandPick_fields`: `chosenRuleScore` is the rule score of the chosen candidate, and `ruleBestScore` is the maximum rule score (it is the score of some candidate, and no candidate scores higher). The hypothesis `i < cs.length` is part of the statement.
- `bandPick_noPolicy`: with no policy, `chosen = ruleChoice`.
- `bandPick_flatPolicy`: a constant policy also leaves `chosen = ruleChoice`.
- `bandPick_ruleChoice`: `ruleChoice` is a maximum of the rule score, and among ties it is the least `(id, index)`.
- `bandPick_ruleChoice_policy_indep`: `ruleChoice` does not depend on which policy is passed.
- `bandPick_negMargin`: a margin `≤ 0` is the same pick as margin `0`.
- `ruleChoice_inBand`: after the margin is clamped, the rule's choice passes the band filter, so the `getD rc` fallback is not used.
- `bandPick_eligible`: on a non-empty list, with or without a policy, `eligible` is the number of candidates at or above the floor `ruleBestScore - max margin 0`, and `1 ≤ eligible ≤ cs.length`.

When a policy is present:

- `bandPick_policyOptimal`: the chosen candidate maximises the policy score among candidates whose rule score is at least the floor. The rule's choice is in that set. A tie on the policy score that includes the rule's choice goes to the rule's choice. Any other tie goes to the least `(id, index)`.

V1b counts calls of `pickFrom`, a parameterized traversal with the same control flow as `bandPick`. `bandPick` in `trusted/Spec.lean` is still its own definition: it maps the candidates directly and does not call `pickFrom`. `pickFrom_sub_eq` proves that the pure instantiation, with floor `best - margin`, returns the same `PickOutcome`. That is an equality of results, not a proof that the two definitions are the same term, so an extra evaluation inside `bandPick` would not disturb it. `bandPickCounted` is `pickFrom` with a step that adds one to a counter each time the step is applied. `scoreAll_rule` and `scoreAll_policy` show that those steps add one per candidate. Defining `bandPick` as the first component of `bandPickCounted` would remove the equality proof, and it is not how the development is structured: the counted traversal is built from lemmas about the explicit `bandPick`, so the definition would be circular.

- `bandPickCounted_eq`: the instrumented pick returns the same `PickOutcome` as `bandPick`.
- `bandPickCounted_ruleCalls`: the rule is called once per candidate (`n`).
- `bandPickCounted_policyCalls`: with no policy the policy is called `0` times. With a policy it is called `n` times. On the empty list `n` is `0`, so the policy is not consulted.

V1c ties the saturating floor to the pick:

- `sub_le_saturatingSub`: for `margin ≥ 0` and a best score at most `i64::MAX`, the saturating floor is at least the mathematical floor. This is the Rust-implies-`Int` direction.
- `i64_eligible_iff`: for a best score and a score that both fit in `i64`, and a non-negative margin, `score ≥ saturatingSub best margin` if and only if `score ≥ best - margin`. The converse uses `score ≥ i64::MIN`.
- `bandPickSat`: `pickFrom` with `saturatingSub` in place of `best - margin`.
- `bandPickSat_eq_bandPick`: when every rule score fits in `i64`, `bandPickSat` and `bandPick` return the same `PickOutcome`. Policy scores are not required to fit in `i64`, because the floor is computed from the rule score only.

V1d is a cost model. `bestIndexCost` in `trusted/Spec.lean` returns the index and the counters from one pass over the same lists `bestIndex` uses. `bestIndexCost_fst_eq` is `(bestIndexCost ..).1 = bestIndex`, from `filterCount_spec`, `maxCount_spec`, and `argminCount_spec`. `bandPickCost` adds those counters. It does not keep a second copy of the match. The counters are not a value `pickFrom` returns. `bandPick_scoreComparisons_le` and `bandPick_compareSteps_le` are arithmetic over those list lengths: at most `3 * n` or `6 * n` score comparisons, and at most `4 * n + 1` or `8 * n + 1` steps once the margin clamp and key comparisons are added. `tieSteps` is still charged when the prefer check succeeds. The tie list is built before that check. Only the argmin, `keySteps`, is skipped when `taken = true`.

A score comparison is one `≤` inside `Max.max` (the fold `List.max?` uses; `intMax_eq_ite` is `max x y = if x ≤ y then y else x`), one score `==` in the tie filter or the prefer check, or one `≤` in a floor test. The rule's guard is `fun _ => true`, so that filter is not a score comparison. A key comparison is one `argminStep` after the first tied index. The margin clamp `max margin 0` is one `≤` and is not a score comparison. The `p < length` test in the prefer check is a bounds check and is not counted.

- `bestIndexCost_fst_eq`: `(bestIndexCost ..).1 = bestIndex`. The counters are the other component of that same pass.
- `bandPickCost_fst_eq`: `(bandPickCost ..).1 = bandPick`. This does not mention the counters.
- `bandPick_scoreComparisons_le`: `(bandPickCost ..).2.1` is at most `3 * n` with no policy and `6 * n` with a policy. These are arithmetic bounds on list lengths.
- `bandPick_compareSteps_le`: adding the margin clamp and `(bandPickCost ..).2.2`, the total is at most `4 * n + 1` or `8 * n + 1`.
- `maxCount_spec`, `filterCount_spec`, `argminCount_spec`: the pieces of `.2` equal the list operations they count. These lemmas are pinned.
- `scoreComparisons_two` and `compareSteps_two` are kernel `decide` checks of `.2` on one two-candidate input with no policy (`(5, 0)` and 6 steps). They are not the general bound.
- `scoreComparisons_policy` is the same kind of check with a policy, and the counter is `(10, 0)`. Replacing `policyCounter` with `(0, 0)` makes that check fail. The no-policy check does not mention that counter.

The `3` and the `6` come from the same inequalities the proof closes with `omega`. With no policy the rule selection costs at most `(n - 1) + n` score comparisons and the eligible filter costs `n`. With a policy the extra selection costs at most `n + (n - 1) + n + 2`. For a non-empty list those sums are `3 * n - 1` and `6 * n`; the theorem states the uniform bounds `3 * n` and `6 * n`, which also hold for the empty list. The step bound adds at most `n - 1` key comparisons for each `bestIndex` that runs, plus the one margin clamp.

## What it assumes

- Candidates are a finite list. Duplicate ids are allowed. The index in the tie-break key makes the minimum unique.
- Features are an arbitrary type `F`. V1 does not use the 65,536-point feature space.
- The policy is an arbitrary `F → Int`, or absent. No monotonicity and no bounds are assumed.
- Scores in `bandPick_sound` are mathematical `Int`. `bandPickSat_eq_bandPick` is the theorem that transfers that statement to the saturating floor when every rule score fits in `i64`.
- `bestIndex` checks that `prefer` is in range before it accepts it. The reference `best_index`, and the lemma `bestIndex_of_prefer`, require `prefer` to be in range rather than checking it. In `bandPick`, `prefer` is the rule's choice, which is in range.
- The model does not represent a scorer that panics, and it does not represent interior mutability. Given pure, non-panicking scorers, the reference `band_pick` is a pure function of the scores it is given.

## How the model maps to the reference

| Rust | Lean |
| --- | --- |
| `Candidate { id: u32, features }` | `Candidate F` with `id : Nat` |
| `PickOutcome` | `PickOutcome` |
| `best_index` | `bestIndex` |
| `margin.max(0)` | `max margin 0` |
| `rule_best.saturating_sub(margin)` | `best - max margin 0` in `bandPick`; `saturatingSub` in `bandPickSat` |
| `scores[i] >= floor` | `decide (floor ≤ score)` |
| tie to `prefer`, else least `(id, index)` | the same test, then `argminIdThenIndex` |
| empty slice | `none` in `bestIndex`, which `bandPick` turns into `⟨none, none, 0, 0, 0⟩` |

`id` is `Nat` rather than `UInt32`. The order used for ties is the same, and no theorem depends on an id overflowing `u32`.

Tie-break matches `min_by_key(|&i| (candidates[i].id, i))`. The index is part of the key, so the minimum is unique. `argminIdThenIndex` folds from the left and replaces the current champion only when the new index has a strictly smaller key.

## Tests

These are tests. They are not part of the proved statements above.

`proofs/Band/Checks.lean` replays four reference unit tests and checks every `PickOutcome` field. Delivery level 7 contributes 0 in the reference rule, and the fixtures use loss 0, age 0 and balance 0, so `rttRule` (`-1500 * rtt`) is the whole score, not an omitted constant. Each check is a named theorem proved by kernel `decide`.

| Test | Margin | Policy | `chosen` |
| --- | --- | --- | --- |
| no policy, tie on the better rtt, lower id wins | `0` | none | `some 2` |
| slow-loving policy, kept inside the band | `1500` | `fun r => r` | `some 1` |
| flat policy on `[⟨1, 1⟩, ⟨0, 0⟩]` | `10000` | `fun _ => 0` | `some 1` |
| empty list | `10` | none | `none` |

The flat-policy row does not by itself force the prefer branch: the rule's choice also has the lower id. `check_prefer_overrides_lower_id` uses `[⟨0, 1⟩, ⟨1, 0⟩]` with a flat policy, where the lower id is index 0 and the rule's choice is index 1. `check_policy_tie_excludes_rule_choice` is the other tie: the rule's choice is not among the policy maxima, and the tie goes to the lower id. `check_duplicate_id_lower_index` and `check_negative_margin` cover the remaining edges.

`reference/` is the reference `band_pick` and the modules it needs, trimmed into one crate. Its `Cargo.toml` records `license = "MIT OR Apache-2.0"`. CI runs `cargo test --locked`, which includes `tests/band_property.rs`.

The differential test is separate from that property test. `reference/src/bin/dump_cases.rs` runs the same random draws through the reference `band_pick` and prints every input score and every output field, then appends 11 fixed cases: empty lists, and rule scores at `i64::MIN` and `i64::MAX`. `lake exe banddiff` reads that text and checks `bandPick` on the same scores. A mismatch in any field fails the test. `-1` is the only encoding of a missing index. CI builds `banddiff` and then requires the line `compared 70011`. The 70,000 random cases are:

- 20,000 random points tables, seed `0xBA5E`
- 20,000 closure rounds, seed `0xC105E`, each emitted twice: once with the hash policy and once with the worst-of-rule policy
- 5,000 rounds, seed `42`: no policy at margin `1000`, and a flat policy of `7` at margin `i64::MAX`

The harness compares the selector on scores the reference already computed. It does not reimplement the points table in Lean.

## Not part of this development

- Closures inside `FnScorer`. The selector, the fixed rule, and the points-table score are the proved functions. A closure is ordinary Rust. See [V1-verus.md](V1-verus.md).
