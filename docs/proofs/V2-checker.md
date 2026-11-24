# V2: checker soundness

Status: the statements below are proved in Lean 4.36.0 when CI on this commit is green. The build is `lake build` on the pin in `lean-toolchain`. A separate job replays the compiled modules with `leanchecker` and `trusted/ReplayCheck.lean`. It does not build the proof package. It accepts only `propext`, `Classical.choice`, and `Quot.sound`. It rejects `extern` and `implemented_by`, except an inductive's compiler `ctorIdx` implemented by `ctorIdx._impl`. `leanchecker` runs on `Weights`. The checker proofs are separate library roots, so that import root does not load them in the same process. Only the declaration-free `Band` root is omitted. The source scan is a second check.

This file describes that development. `reference/src/bin/dump_check.rs` and `lake exe checkdiff` are a test of the model. They are not a proof.

No source defines the words "checker soundness". The theorems here are a reading of the checker's own comments and of the study's description of the check: a passing table does not saturate, its score moves the declared way as rtt, loss, and delivery change, and tie features reorder only inputs whose primary scores are equal. `checkOk_iff`, the differential test against `Checker::check`, the band composition, and `check_dominance` are the four pieces asked for before that reading is signed off. The reading itself still awaits sign-off. These theorems are not a harm bound. A passing table can still be costly. Harm is the band margin from V1.

Mathlib is not a dependency.

## What is proved

The model is in `proofs/Weights/Checker.lean`. `check` keeps the reference failure order: for each feature in `Feature.all`, for each step, direction, then quantization, then the step limit; then the tie spread; then the base. The soundness theorems use only `checkOk`.

`check_noSaturation` says that if `checkOk t = true`, then for every input `f`

```lean
t.score f = tablePrimary t f + tableTie t f ∧ (t.score f).natAbs ≤ 1580224
```

The bound is `MAX_BASE + 29 * MAX_STEP + 14 * MAX_TIE_STEP`. No saturating addition in `score` clamps, so the score is the plain sum of the base and the five contributions.

`check_directions` says that on a passing table, raising rtt never raises the score, raising loss never raises it, and raising delivery never lowers it. The other features stay fixed.

`check_roles_tiePart` says that the tie parts of any two inputs differ by less than `QUANT` (100). `check_roles` says that if the primary part of `f` is strictly above the primary part of `g`, then the score of `f` is strictly above the score of `g`. Tie features can reorder only inputs whose primary scores are equal.

`fixedRuleTable_checkOk` says the fixed rule's table passes the checker. That is the bridge from V3.

`checkOk_iff` says `check` accepts exactly when every step has the right direction, every primary step is a multiple of 100, no step exceeds its magnitude limit, the tie spread is below 100, and the absolute value of the base is at most 1,000,000.

`check_dominance` covers all five features together. If `g` is weakly worse than `f` on the primary features (rtt and loss at least as high, delivery no higher), then the score of `g` is less than the score of `f` plus 100. If age and balance are also equal, the score of `g` is at most the score of `f`.

`rust_rem_zero_iff` says Lean's remainder and Rust's toward-zero remainder are zero for the same weights. The check only tests zero.

`checkOk_score_inI64` says every score of a passing table fits in `i64`. `checkOk_bandPickSat` feeds that into `bandPickSat_eq_bandPick`: a passing table used as the rule has the same pick under the saturating floor as under unbounded subtraction. `checkOk_policy_band` uses a passing table as the policy of the fixed rule. The pick still satisfies band soundness, and the saturating floor agrees. Harm is the band margin. The checker does not replace it.

## How the model maps to the reference

| Rust | Lean |
| --- | --- |
| `MAX_STEP`, `MAX_TIE_STEP`, `MAX_BASE` | the same names |
| `Checker::check` push order | `check`, `stepFailures`, `failures` |
| `weight % QUANT != 0` | `w % QUANT != 0` |
| `saturating_abs` | `satAbs` |
| `spread` | `spread` |

Lean `Int` remainder and Rust's toward-zero remainder are zero for the same inputs when the divisor is positive. The check only tests zero.

`spread`, `tie_pairs`, and `count_strict_inversions` stay as in the reference. Thin wrappers next to them do not change the algorithms; the differential test compares `Checker::check`, which calls `spread` itself.

## Tests

These are tests. They are not part of the proved statements above.

`dump_check` prints `Checker::check` for 81 tables. Forty of them pass, including the fixed rule, the zero table, bases at ±1,000,000 and ±999,999, primary steps at ±20,000 and ±19,900, tie steps at ±16 and ±15, age spreads of 99 and of 50 + 49, two near-limit tables, and 20 seeded tables whose steps stay inside the limits. The failing tables cover each failure kind, magnitudes one away from `MAX_STEP`, `MAX_TIE_STEP`, and `MAX_BASE`, tie spreads of 100 and 101, and `i64` minimum and maximum as a step of every feature and as the base. `lake exe checkdiff` compares the whole result, including the ordered failure list, and rejects a result tag other than pass or fail. CI requires

```text
compared 81 checks
```

The fixed rule's report in that test is tie spread 56, largest primary step 11000, largest tie step 8. This comparison is the link to `Checker::check`. It is a test, not a proof. Exact pair counts from `diff` remain open.

## Not part of this development

- Exact pair counts from `Checker::diff` (`reversed_pairs`, `newly_ordered_pairs`, `newly_tied_pairs`). That statement is still open. It is a theorem about sorting and counting, not about the static checks.
- Completeness of the direction check: a monotone table, inside the magnitude limits, has no positive rtt step. Not proved here.
- Example pairs and `changed_inputs`.
- A Verus proof of the Rust `check`. The Lean result is about the Lean model. The differential test is what ties it to the reference.
