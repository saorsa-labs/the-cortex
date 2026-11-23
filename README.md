# the-cortex

The Cortex: a small deterministic kernel plus a bounded policy plane. The band-pick model has a machine-checked Lean 4 proof. A Verus proof of the Rust kernel is planned; there is no Verus development in this repository yet.

## Proofs

Band soundness for `bandPick` (V1) is the first proved target. The development is a Lake project pinned to Lean 4.36.0 in `lean-toolchain`, with no Mathlib dependency. Definitions and theorems are under `proofs/`. What they state, what they assume, and how the model lines up with the reference is in [docs/proofs/V1-band.md](docs/proofs/V1-band.md).

The fixed rule as a points table (V3) is the second proved target. What it states, including the 44 numbers (43 steps plus the base) and the additive equivalence, is in [docs/proofs/V3-weights.md](docs/proofs/V3-weights.md).

Checker soundness (V2), as read from the checker's own comments, is the third proved target: a passing table does not saturate, scores move the declared way, and tie features reorder only primary ties. The reading awaits sign-off. Exact pair counts from `diff` are not proved. Details are in [docs/proofs/V2-checker.md](docs/proofs/V2-checker.md).

A property is proved here only when CI accepts it: `lake build` succeeds, the source scan finds no proof or trust escape hatch, and the environment audit reports only `propext`, `Classical.choice`, and `Quot.sound` for every declaration in the modules `Band`, `Band.*`, `BandDiff`, `Weights`, and `Weights.*` (including `Weights.Checker`). The `decide` checks in `proofs/Band/Checks.lean` and the Rust-versus-Lean comparisons in CI are tests, not proofs.

```sh
lake build
python3 scripts/check_lean_sources.py
lake env lean proofs/AuditCmd.lean > axiom-audit.txt
python3 scripts/check_axioms.py axiom-audit.txt
```

The reference selector used by the differential test is the crate under `reference/`. Its own tests and the comparison against `bandPick` are described in [docs/proofs/V1-band.md](docs/proofs/V1-band.md). The comparison of the points table against `from_scorer` is described in [docs/proofs/V3-weights.md](docs/proofs/V3-weights.md). The comparison of `check` is described in [docs/proofs/V2-checker.md](docs/proofs/V2-checker.md).
