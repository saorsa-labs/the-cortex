# the-cortex

The Cortex: a small deterministic kernel plus a bounded policy plane. The band-pick model and the trial-and-watch model have machine-checked Lean 4 proofs. The trial-and-watch comparison also has a Verus proof of an integer module.

## Proofs

Band soundness for `bandPick` (V1) is in [docs/proofs/V1-band.md](docs/proofs/V1-band.md). Trial and watch (V5) is in [docs/proofs/V5-trial-watch.md](docs/proofs/V5-trial-watch.md). The development is a Lake project pinned to Lean 4.36.0 in `lean-toolchain`, with no Mathlib dependency. Definitions and theorems are under `proofs/`. The integer module is the crate `trial_watch` under `verified/`, checked by Verus `release/0.2026.11.02.8bf68ee` on Rust 1.99.1.

A property is proved here only when CI accepts it: `lake build` succeeds, the Lean source scan finds no proof or trust escape hatch, and the environment audit reports only `propext`, `Classical.choice`, and `Quot.sound` for every declaration in the modules `Band`, `Band.*`, `BandDiff`, and `TrialWatch`. The Verus half is proved when `cargo verus verify --locked --fwd-verus-args-to roots -- --no-cheating` accepts `verified/` and `scripts/check_verus_sources.py` accepts it. The `decide` checks in `proofs/Band/Checks.lean`, the Rust-versus-Lean comparison, and the floating comparison in `zcheck/` are tests, not proofs.

```sh
lake build
python3 scripts/check_lean_sources.py
lake env lean proofs/AuditCmd.lean > axiom-audit.txt
python3 scripts/check_axioms.py axiom-audit.txt
python3 scripts/check_verus_sources.py
cargo verus verify --manifest-path verified/Cargo.toml --locked --fwd-verus-args-to roots -- --no-cheating
cargo test --manifest-path zcheck/Cargo.toml --locked
```

The reference selector used by the differential test is the crate under `reference/`. Its own tests and the comparison against `bandPick` are described in [docs/proofs/V1-band.md](docs/proofs/V1-band.md).
