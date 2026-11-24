# the-cortex

The Cortex: a small deterministic kernel plus a bounded policy plane. The band-pick model has a machine-checked Lean 4 proof. A Verus proof of the Rust kernel is planned; there is no Verus development in this repository yet.

## Proofs

Band soundness for `bandPick` (V1) is the first proved target. The development is a Lake project pinned to Lean 4.36.0 in `lean-toolchain`, with no Mathlib dependency. The model is `trusted/Spec.lean`. Theorems are under `proofs/`. What they state, what they assume, and how the model lines up with the reference is in [docs/proofs/V1-band.md](docs/proofs/V1-band.md).

The fixed rule as a points table (V3) is the second proved target. What it states, including the 44 numbers (43 steps plus the base) and the additive equivalence, is in [docs/proofs/V3-weights.md](docs/proofs/V3-weights.md).

Checker soundness (V2), as read from the checker's own comments, is the third proved target: a passing table does not saturate, scores move the declared way, and tie features reorder only primary ties. A passing table used as the policy keeps band soundness; harm is the band margin. The reading awaits sign-off. Exact pair counts from `diff` are not proved. Details are in [docs/proofs/V2-checker.md](docs/proofs/V2-checker.md).

A property is proved here only when CI accepts it. Before `lake build`, `trusted/ParseCheck.lean` parses every proof file and `trusted/Spec.lean` with Lean's parser, elaborates nothing, and rejects any syntax node that is not in `trusted/syntax-kinds.txt`. A text scanner then runs as a second layer. A second job downloads the compiled modules outside the checkout and replays them through the toolchain kernel. The replay checks that each declaration is the one the module lists, that its type matches `trusted/Statements.lean`, and that every package constant those statements reach matches the toolchain's compilation of `trusted/Spec.lean`. Axioms must be only `propext`, `Classical.choice`, and `Quot.sound`. The `decide` checks in `proofs/Band/Checks.lean` and the Rust-versus-Lean comparisons in CI are tests, not proofs. The comparison is outside the replay gate.

```sh
python3 scripts/check_lakefile.py
python3 scripts/test_parse.py
lean --run trusted/ParseCheck.lean
python3 scripts/test_lean_scan.py
python3 scripts/check_lean_sources.py
lake build
cc -shared -fPIC -I"$(lean --print-prefix)/include" -o /tmp/libenvadd.so trusted/env_add.c
mkdir -p /tmp/specsrc /tmp/spec /tmp/trust/trusted
cp trusted/Spec.lean /tmp/specsrc/Spec.lean
leanbin="$(lean --print-prefix)/bin/lean"
( cd /tmp/specsrc && "$leanbin" -DrelaxedAutoImplicit=false -o /tmp/spec/Spec.olean Spec.lean )
"$leanbin" -o /tmp/trust/trusted/Statements.olean trusted/Statements.lean
export LEAN_PATH="$(lean --print-libdir):/tmp/trust:/tmp/spec:$PWD/.lake/build/lib/lean"
leanchecker Spec Band Band.Basic Band.Sound Band.Traverse Band.Policy Band.Saturating Band.Checks BandDiff
"$leanbin" --load-dynlib=/tmp/libenvadd.so --run trusted/ReplayCheck.lean /tmp/spec "$PWD/.lake/build/lib/lean" > axiom-audit.txt
python3 scripts/check_axioms.py axiom-audit.txt
```

The reference selector used by the differential test is the crate under `reference/`. Its own tests and the comparison against `bandPick` are described in [docs/proofs/V1-band.md](docs/proofs/V1-band.md). The comparison of the points table against `from_scorer` is described in [docs/proofs/V3-weights.md](docs/proofs/V3-weights.md). The comparison of `check` is described in [docs/proofs/V2-checker.md](docs/proofs/V2-checker.md).
