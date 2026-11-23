# V2: checker soundness

Status: the statements below are proved in Lean 4.36.0 when CI on this commit is green. The build is `lake build` on the pin in `lean-toolchain`. The source scan rejects proof and trust escape hatches. The environment audit selects constants by module (`Band`, `Band.*`, `BandDiff`, `Weights`, and `Weights.*`, including `Weights.Checker`) and reports only `propext`, `Classical.choice`, and `Quot.sound` for each of them. It rejects `implemented_by` and `extern`, except the compiler `ctorIdx` of an inductive.

This file describes that development. `reference/src/bin/dump_check.rs` and `lake exe checkdiff` are a test of the model. They are not a proof.

No source defines the words "checker soundness". The theorems here are a reading of the checker's own comments and of the study's description of the check: a passing table does not saturate, its score moves the declared way as rtt, loss, and delivery change, and tie features reorder only inputs whose primary scores are equal. That reading awaits sign-off. These theorems are not a harm bound. A passing table can still be costly.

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

`dump_check` prints `Checker::check` for 30 tables: the fixed rule, the direction example, a step that is not a multiple of 100, an age row of seven 16s, an alternating age row, a limit failure, and 24 seeded tables. `lake exe checkdiff` compares the whole result, including the ordered failure list. CI requires

```text
compared 30 checks
```

The fixed rule's report in that test is tie spread 56, largest primary step 11000, largest tie step 8.

## Not part of this development

- Exact pair counts from `Checker::diff` (`reversed_pairs`, `newly_ordered_pairs`, `newly_tied_pairs`). That statement is still open. It is a theorem about sorting and counting, not about the static checks.
- Completeness of the direction check: a monotone table, inside the magnitude limits, has no positive rtt step. Not proved here.
- Example pairs and `changed_inputs`.
- A Verus proof of the Rust `check`. The Lean result is about the Lean model. The differential test is what ties it to the reference.
