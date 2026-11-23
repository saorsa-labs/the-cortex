# the-cortex

The Cortex: a small deterministic kernel plus a bounded policy plane. The band-pick model has a machine-checked Lean 4 proof. A Verus proof of the Rust kernel is planned; there is no Verus development in this repository yet.

## Proofs

Band soundness for `bandPick` (V1) is the first proved target. The development is a Lake project pinned to Lean 4.36.0 in `lean-toolchain`, with no Mathlib dependency. Definitions and theorems are under `proofs/`. What they state, what they assume, and how the model lines up with the reference is in [docs/proofs/V1-band.md](docs/proofs/V1-band.md).

A property is proved here only when CI accepts it: `lake build` succeeds, the source scan finds no proof or trust escape hatch, and the environment audit reports only `propext`, `Classical.choice`, and `Quot.sound` for every declaration in the modules `Band`, `Band.*`, and `BandDiff`. The `decide` checks in `proofs/Band/Checks.lean` and the Rust-versus-Lean comparison in CI are tests, not proofs.

```sh
lake build
python3 scripts/check_lean_sources.py
lake env lean proofs/AuditCmd.lean > axiom-audit.txt
python3 scripts/check_axioms.py axiom-audit.txt
```

The reference selector used by the differential test is the crate under `reference/`. Its own tests and the comparison against `bandPick` are described in [docs/proofs/V1-band.md](docs/proofs/V1-band.md).
