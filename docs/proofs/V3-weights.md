# V3: the fixed rule written as weights

Status: proved in Lean 4.36.0 when CI on this commit is green. The build is `lake build` on the pin in `lean-toolchain`. A separate job then replays the compiled modules through the toolchain kernel (`leanchecker`) and audits axioms with `trusted/ReplayCheck.lean`. That job does not build the proof package. It accepts only `propext`, `Classical.choice`, and `Quot.sound`. It rejects `extern` and `implemented_by`, except an inductive's compiler `ctorIdx` implemented by `ctorIdx._impl`. `leanchecker` is run on `Weights` with every other module; only the declaration-free `Band` root is omitted, and a declaration in that olean is still rejected. The source scan is a second check.

This file describes that development. The comparison in `reference/src/bin/dump_weights.rs` and `lake exe weightdiff` is a test of the model. It is not a proof.

Mathlib is not a dependency. The proofs use the Lean 4.36 core library.

The argument is structural. It does not ask the kernel to evaluate all 65,536 inputs. The 43 step weights are the rule's per-level differences along the five axes (a closed computation of at most 15 steps each). On every input the table score is the base plus those contributions, and every partial sum lies in −50900..56, inside `i64`, so Rust's saturating addition does not clamp.

## What is proved

Definitions are in `proofs/Weights/Basic.lean`. The index facts are in `proofs/Weights/Index.lean`. The rule and the table are in `proofs/Weights/RuleAsWeights.lean`. The general additive equivalence is in `proofs/Weights/Additive.lean`.

`fixedRule_as_weights` says that for every feature vector `f`,

```lean
(fromScorer fixedRule).score f = fixedRule f
```

`fixedRule_as_weights_all` is the same fact over `Features.all`, which is what the reference test walks. It follows from the pointwise theorem and `features_all_complete`. It is not a separate enumeration.

`features_all_length`, `features_all_complete`, and `features_all_nodup` say that `Features.all` has length 65,536, contains every input, and contains each input once. `index_ofIndex` and `ofIndex_index` say that `ofIndex` and `index` are inverses, so "all 65,536 indexes" is the whole space.

`fixedRule_bounds` says every fixed-rule score lies in −50900..56.

`fixedRule_monotone_tieBounded` is the shape tested in the reference `rule.rs`. Raising rtt or loss by one level never raises the score. Raising delivery by one level never lowers it. The primary part is a multiple of `QUANT` (100). The tie part, `fixedRule f - primary f`, lies in `0..100`.

`fixedRuleTable_numbers` writes the 44 numbers of `fromScorer fixedRule`: base −20000, fifteen rtt steps of −1500, seven loss steps of −1200, delivery steps 5000, 11000, 1000, 1000, 800, 600, 600, seven age steps of 0, and seven balance steps of 8.

`fromScorer_exact_of_additive` and `additive_of_fromScorer_exact` are the two directions of the doc comment on `PointsTable::from_scorer`: within `SmallScores`, the table reproduces the scorer if and only if the scorer is a base plus one curve per feature, each curve zero at level 0. `fixedRule_additive` and `fixedRule_small` put the fixed rule inside that class. `score_shape` is the identity used for both directions: under the bound, the saturating score is the plain sum of the five axis curves. `axisSteps_eq_diffs` says that recomputing the previous score agrees with the reference's running `prev`, because `with?` succeeds below `levels` and the difference fits in `i64`.

## The 44 numbers

`FeatureSteps::COUNT` in the reference `table.rs` is `15 + 7 + 7 + 7 + 7`, which is 43. That constant counts step weights only. `PointsTable` adds one `base`. The 44 numbers of a table are the base together with those 43 steps. The design study's "44" includes the base. The code comment's "43 weights" does not. `stepCount_eq` and `weightCount_eq` record 43 and 44 on the Lean side. `fixedRuleTable_numbers` is the fixed rule's 44 numbers, and the differential test compares them with `PointsTable::from_scorer(&FixedRule)`.

## The score bound used for the general equivalence

`SmallScores` says `(s f).natAbs ≤ 2^59` for every input. That bound is a choice made for this proof. It is not written in the reference. It is large enough for the fixed rule, whose scores sit in −50900..56, and small enough that saturation cannot fire:

- a step is a difference of two scores, so its magnitude is at most `2^60`;
- the partial sums of one feature's steps telescope back to a difference of two scores, so they stay within `2^60` even though rtt has 15 steps;
- the score fold adds the base and five curves, and `2^59 + 5 · 2^60 = 11 · 2^59`, which is less than `2^63`.

Outside that bound, `saturating_sub` or `saturating_add` can clamp, and the "if and only if additive" claim is not the one proved here.

## How the model maps to the reference

| Rust | Lean |
| --- | --- |
| `Features` with private in-range fields | `Features` with `Fin` fields |
| `Features::index`, `from_index`, `enumerate_all` | `Features.index`, `ofIndex`, `Features.all` |
| `FixedRule` terms and `score` (plain `+`) | `rttTerm`, `lossTerm`, `deliveryTerm`, `balanceTerm`, `ageTerm`, `fixedRule` |
| `PointsTable::contribution` (`saturating_add`) | `PointsTable.contribution` (`satAdd`) |
| `impl Scorer for PointsTable` | `PointsTable.score` |
| `PointsTable::from_scorer` | `fromScorer`, `axisSteps`, `satSub` |
| `i64::saturating_add`, `saturating_sub`, `saturating_abs` | `satAdd`, `satSub`, `satAbs` |

`from_scorer_exact` is not a separate Lean function. The mismatch count in the differential test is the reference's count, recomputed by the Lean executable from the same scores.

## Tests

These are tests. They are not part of the proved statements above.

`reference/src/bin/dump_weights.rs` prints the reference `from_scorer` output. `lake exe weightdiff` checks the Lean model against that text. CI requires the line

```text
compared 65536 inputs, 160 hostile scores, 3 scorers
```

The 65,536 inputs compare `ofIndex`, the five levels, `FixedRule::score`, and the table score. The 160 hostile scores are 4 edge tables (steps and base at `i64::MIN`, `i64::MAX`, −1, and 100) and 16 tables drawn from the full `i64` range with seed `0xBEEF`, eight inputs each. The 3 scorers are a small additive curve (seed 41), a product of rtt and loss, and a scorer that sits on `i64::MIN` and `i64::MAX`. For each scorer the executable compares the 44 derived weights and the mismatch count.

## Not part of this development

- A kernel `decide` over the 65,536 inputs. That route works, and it was not needed.
- The checker. Whether this table passes `Checker::check` is stated with the checker development.
- A Verus proof of the Rust `from_scorer`. The Lean result is about the Lean model. The differential test is what ties it to the reference.
