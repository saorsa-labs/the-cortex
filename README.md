# the-cortex

The Cortex: a small deterministic kernel plus a bounded policy plane. The band-pick model and the trial-and-watch model have machine-checked Lean 4 proofs. The trial-and-watch comparison also has a Verus proof of an integer module.

## Proofs

Band soundness for `bandPick` (V1) is the first proved target. Trial and watch (V5) is in [docs/proofs/V5-trial-watch.md](docs/proofs/V5-trial-watch.md). The development is a Lake project pinned to Lean 4.36.0 in `lean-toolchain`, with no Mathlib dependency. The band model is `trusted/Spec.lean`. Theorems are under `proofs/`. What the band states, what it assumes, and how the model lines up with the reference is in [docs/proofs/V1-band.md](docs/proofs/V1-band.md). The integer trial module is the crate `trial_watch` under `verified-trial/`, checked by Verus `release/0.2026.11.02.8bf68ee` on Rust 1.99.1.

A property is proved here only when CI accepts it. Before `lake build`, `trusted/ParseCheck.lean` parses every proof file and `trusted/Spec.lean` with Lean's parser, elaborates nothing, and rejects any syntax node that is not in `trusted/syntax-kinds.txt`. A text scanner then runs as a second layer. A second job downloads the compiled modules outside the checkout and replays them through the toolchain kernel. The replay checks that each declaration is the one the module lists, that its type matches `trusted/Statements.lean`, and that every package constant those statements reach matches the toolchain's compilation of `trusted/Spec.lean`. Axioms must be only `propext`, `Classical.choice`, and `Quot.sound`. The `decide` checks in `proofs/Band/Checks.lean`, the Rust-versus-Lean comparison, and the floating comparison in `zcheck/` are tests, not proofs. The comparisons are outside the replay gate. The Verus half is proved when `cargo verus verify --locked --fwd-verus-args-to roots -- --no-cheating --triggers-mode silent` accepts `verified-trial/` and `scripts/check_verus_sources.py` accepts it.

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
leanchecker Spec Band Band.Basic Band.Sound Band.Traverse Band.Policy Band.Saturating Band.Checks BandDiff TrialWatch TrialWatchDiff
"$leanbin" --load-dynlib=/tmp/libenvadd.so --run trusted/ReplayCheck.lean /tmp/spec "$PWD/.lake/build/lib/lean" > axiom-audit.txt
python3 scripts/check_axioms.py axiom-audit.txt
python3 scripts/check_verus_sources.py
cargo verus verify --manifest-path verified-trial/Cargo.toml --locked --fwd-verus-args-to roots -- --no-cheating --triggers-mode silent
cargo test --manifest-path zcheck/Cargo.toml --locked
```

The reference selector used by the differential test is the crate under `reference/`. Its own tests and the comparison against `bandPick` are described in [docs/proofs/V1-band.md](docs/proofs/V1-band.md).
