# the-cortex
The Cortex: a small deterministic kernel plus a bounded policy plane, with machine-checked proofs (Lean 4, Verus).

## Proofs

Band soundness for `bandPick` (V1) is the first proved target. The development is a Lake project pinned to Lean 4.36.0 in `lean-toolchain`, with no Mathlib dependency. Definitions, the soundness theorem, the side theorems, the scorer-call bound, and the `i64` saturation lemma are under `proofs/`. What they state, what they assume, and how the model lines up with the policy-poc reference is in [docs/proofs/V1-band.md](docs/proofs/V1-band.md).

A property is proved here only when CI accepts it: `lake build` succeeds, the Lean sources contain no `sorry`, `admit`, or `axiom` declaration, and `#print axioms` on each main theorem lists only `propext`, `Classical.choice`, and `Quot.sound`. The four `decide` checks in `proofs/Band/Checks.lean` replay the reference unit tests. Those are tests, not proofs.

```sh
lake build
python3 scripts/check_lean_sources.py
lake env lean proofs/AxiomAudit.lean | tee axiom-audit.txt
python3 scripts/check_axioms.py axiom-audit.txt
```
