# the-cortex

The Cortex: a small deterministic kernel plus a bounded policy plane. The band-pick model has a machine-checked Lean 4 proof. A loop form of the same selector has a machine-checked Verus proof. The reference Rust crate is tested against both. It is not itself the Verus AST.

## Status

A row is "proved" only when the checker named in the row accepts it in CI. A test is not a proof.

| Claim | Status |
| --- | --- |
| `bandPick` soundness, fields, policy optimality, call counts, saturating floor | Proved in Lean 4.36.0. See [docs/proofs/V1-band.md](docs/proofs/V1-band.md). |
| Score comparisons at most `3 * n` with no policy and `6 * n` with a policy. Comparison steps, including the margin clamp and tie-break keys, at most `4 * n + 1` and `8 * n + 1` | Proved in Lean on the `pickFrom` traversal (`bandPick_scoreComparisons_le`, `bandPick_compareSteps_le`). |
| `band_pick` in `verified/band_pick.rs`: in-range choice, saturating band, reported fields, policy optimum and tie-break, negative margin, no panic and no overflow inside the `verus!` block | Proved by Verus `release/0.2026.11.02.8bf68ee` with `--no-cheating`. See [docs/proofs/V1-verus.md](docs/proofs/V1-verus.md). |
| Reference `band_pick` matches the Lean model on 70,011 cases | Test (`compared 70011`). |
| Verus `band_pick` matches the reference on those same cases | Test (`compared 70011`). |
| Panic freedom and interior mutability of the reference scorers | Open. Both developments treat a scorer as a pure function of the features. |

## Proofs

Band soundness for `bandPick` (V1) is the Lean development. It is a Lake project pinned to Lean 4.36.0 in `lean-toolchain`, with no Mathlib dependency. Definitions and theorems are under `proofs/`. What they state, what they assume, and how the model lines up with the reference is in [docs/proofs/V1-band.md](docs/proofs/V1-band.md). The Verus contract, the pinned release, and the trust-escape list are in [docs/proofs/V1-verus.md](docs/proofs/V1-verus.md).

A Lean property is proved here only when CI accepts it: `lake build` succeeds, the source scan finds no proof or trust escape hatch, and the environment audit reports only `propext`, `Classical.choice`, and `Quot.sound` for every declaration in the modules `Band`, `Band.*`, and `BandDiff`. The `decide` checks in `proofs/Band/Checks.lean` and the Rust-versus-Lean comparison in CI are tests, not proofs. `scoreComparisons_two` and `compareSteps_two` are `decide` checks of the comparison counter on one input. The general bounds are the two `bandPick_*_le` theorems.

A Verus property is proved here only when CI accepts it: `verus --no-cheating` succeeds on `verified/band_pick.rs`, and `scripts/check_verus_sources.py` finds no trust escape. No escape is allowed in that tree. The `main` harness and the differential comparison are tests, not proofs.

```sh
lake build
python3 scripts/check_lean_sources.py
lake env lean proofs/AuditCmd.lean > axiom-audit.txt
python3 scripts/check_axioms.py axiom-audit.txt
python3 scripts/check_verus_sources.py
verus --no-cheating --triggers-mode silent verified/band_pick.rs
```

The reference selector used by the differential test is the crate under `reference/`. Its own tests and the comparison against `bandPick` are described in [docs/proofs/V1-band.md](docs/proofs/V1-band.md). The Verus comparison uses the same case text and is described in [docs/proofs/V1-verus.md](docs/proofs/V1-verus.md).
