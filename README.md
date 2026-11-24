# the-cortex

The Cortex: a small deterministic kernel plus a bounded policy plane. The band-pick model has a machine-checked Lean 4 proof. A Verus proof of the Rust kernel is planned; there is no Verus development in this repository yet.

## Proofs

Band soundness for `bandPick` (V1) is the first proved target. The development is a Lake project pinned to Lean 4.36.0 in `lean-toolchain`, with no Mathlib dependency. Definitions and theorems are under `proofs/`. What they state, what they assume, and how the model lines up with the reference is in [docs/proofs/V1-band.md](docs/proofs/V1-band.md).

A property is proved here only when CI accepts it. The build job runs `lake build`. A second job, which does not build the proofs, downloads the compiled modules outside the checkout and replays them through the toolchain kernel. The replay checks that each declaration is the one the module lists, that its type matches the statement pinned in `trusted/Statements.lean`, and that its axioms are only `propext`, `Classical.choice`, and `Quot.sound`. The source scan is defence in depth. The `decide` checks in `proofs/Band/Checks.lean` and the Rust-versus-Lean comparison in CI are tests, not proofs.

```sh
python3 scripts/check_lakefile.py
python3 scripts/test_lean_scan.py
python3 scripts/check_lean_sources.py
lake build
export LEAN_PATH="$(lean --print-libdir):$PWD/.lake/build/lib/lean"
leanchecker Band Band.Basic Band.Sound Band.Traverse Band.Policy Band.Saturating Band.Checks BandDiff
lean --run trusted/ReplayCheck.lean > axiom-audit.txt
python3 scripts/check_axioms.py axiom-audit.txt
```

The reference selector used by the differential test is the crate under `reference/`. Its own tests and the comparison against `bandPick` are described in [docs/proofs/V1-band.md](docs/proofs/V1-band.md).
