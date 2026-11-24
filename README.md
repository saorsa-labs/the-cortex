# the-cortex

The Cortex: a small deterministic kernel plus a bounded policy plane. The band-pick model has a machine-checked Lean 4 proof. The selector the reference crate runs is the Verus-checked function in `band_core`.

## Status

A row is "proved" only when the checker named in the row accepts it in CI. A test is not a proof.

| Claim | Status |
| --- | --- |
| `bandPick` soundness, fields, policy optimality, call counts, saturating floor | Proved in Lean 4.36.0. See [docs/proofs/V1-band.md](docs/proofs/V1-band.md). |
| `(bandPickCost ..).2` is at most `3 * n` or `6 * n` score comparisons, and the step total is at most `4 * n + 1` or `8 * n + 1` | Proved in Lean as arithmetic over list lengths (`bandPick_scoreComparisons_le`, `bandPick_compareSteps_le`). `bestIndexCost` returns the index and the counters from one pass, and `bestIndexCost_fst_eq` is `(bestIndexCost ..).1 = bestIndex`. `bandPickCost_fst_eq` is `(bandPickCost ..).1 = bandPick`. The counters are not a value `pickFrom` returns. `tieSteps` is still charged when the prefer check succeeds: the tie list is built before that check. Only `keySteps` is skipped when `taken = true`. |
| `band_core::band_pick`, which `reference` calls: in-range choice, saturating band, reported fields, policy optimum and tie-break, negative margin, no panic and no overflow inside the `verus!` block | Proved by Verus `release/0.2026.11.02.8bf68ee` with `--no-cheating`. See [docs/proofs/V1-verus.md](docs/proofs/V1-verus.md). |
| `band_core::fixed_rule_score`, which `FixedRule::score` calls | Proved by the same Verus run. The result equals `spec_fixed_rule_score`. Age is not an input of that spec. |
| `band_core::points_table_score` and `saturating_prefix`, which `PointsTable::score` and `contribution` call | Proved by the same Verus run. The result equals `spec_points_table_score`, using `i64` saturating addition. |
| Reference property tests, the fixed-rule/table agreement test, and the Lean comparison | Tests (`compared 70011`). They run the shipped functions. |
| The Verus replay of those same cases through `band_core::band_pick` | Test (`compared 70011`). This is the only link between the Verus spec and Lean `bandPick`. It is not a proof. |
| `ScoreAdapter` returns `spec_score` | Not proved. The adapter in `reference/src/band.rs` is ordinary Rust. Verus does not check it. |
| A closure inside `FnScorer` | Not proved. The reference `Scorer` trait is ordinary Rust: `&self` does not forbid a captured `Cell` or a panic. `band_core::Scorer` requires the result to equal `spec_score`, a pure spec function. The adapter is not checked by Verus, so that requirement is not enforced for a closure. |

## Proofs

Band soundness for `bandPick` (V1) is the Lean development. It is a Lake project pinned to Lean 4.36.0 in `lean-toolchain`, with no Mathlib dependency. Definitions and theorems are under `proofs/`. What they state, what they assume, and how the model lines up with the reference is in [docs/proofs/V1-band.md](docs/proofs/V1-band.md). The Verus contract, the pinned release, and the trust-escape list are in [docs/proofs/V1-verus.md](docs/proofs/V1-verus.md).

A Lean property is proved here only when CI accepts it. The build job runs `lake build`. A second job, which does not build the proofs, downloads the compiled modules outside the checkout and replays them through the toolchain kernel. The toolchain library is first on that job's search path. `check_artifact.py` rejects an `.olean` outside `Spec`, `Band`, `Band.*`, and `BandDiff`. Each required theorem's type is compared with the statement pinned in `trusted/Statements.lean`, including `maxCount_spec`, `filterCount_spec`, `argminCount_spec`, `bestIndexCost_fst_eq`, `bandPickCost_fst_eq`, `bandPick_scoreComparisons_le`, and `bandPick_compareSteps_le`. Before the build, `trusted/ParseCheck.lean` parses every proof file and `trusted/Spec.lean` with Lean's parser, elaborates nothing, and rejects a syntax node that is not in `trusted/syntax-kinds.txt`. A text scanner is a second layer. The `decide` checks in `proofs/Band/Checks.lean` and the Rust-versus-Lean comparison in CI are tests, not proofs. `scoreComparisons_two` and `compareSteps_two` are `decide` checks of the counters on one input with no policy. `scoreComparisons_policy` is the check with a policy, and that counter is `(10, 0)`. The general bounds are the two `bandPick_*_le` theorems, and they are arithmetic over list lengths. `bestIndexCost_fst_eq` is `(bestIndexCost ..).1 = bestIndex`. `bandPickCost_fst_eq` is `(bandPickCost ..).1 = bandPick`. Neither equality mentions the counters. A mutation that replaces `policyCounter` with `(0, 0)` fails `scoreComparisons_policy`.

A Verus property is proved here only when CI accepts it. CI copies `verified/` to a fresh directory, sets `CARGO_HOME` to a fresh directory and `RUSTUP_TOOLCHAIN=1.99.1`, and runs `cargo verus verify --locked --fwd-verus-args-to roots -- --no-cheating --triggers-mode silent --output-json`. `scripts/check_verus_json.py` requires `success == true`, `errors == 0`, `verified` equal to `trusted/verus-verified-count.txt`, and the exec and proof functions with bodies equal to `trusted/verus-functions.txt`. `tools/verus_scan` rejects only `#[verifier::external]` and `unsafe`, which that command accepts. The layout check is `scripts/check_verified_layout.py`. The reference property tests and both differential comparisons are tests, not proofs. The differential comparison is the only link between the Verus spec and Lean `bandPick`. `ScoreAdapter` is ordinary Rust and is tested, not proved. Rust 1.83 cannot build this crate: `vstd` 0.0.0-2026-11-01-0251 pulls dependencies that need Cargo edition 2024. The reference crate and `band_core` use Rust 1.99.1, the stable toolchain of the pinned Verus release. Ordinary `cargo test` erases the ghost code and runs the same functions Verus checks.

```sh
python3 scripts/check_lakefile.py
env -u LEAN_PATH python3 scripts/test_parse.py
env -u LEAN_PATH lean --run trusted/ParseCheck.lean
python3 scripts/test_lean_scan.py
python3 scripts/check_lean_sources.py
python3 scripts/test_artifact.py
lake build
cc -shared -fPIC -I"$(lean --print-prefix)/include" -o /tmp/libenvadd.so trusted/env_add.c
mkdir -p /tmp/trust/trusted /tmp/spec /tmp/specsrc
cp trusted/Spec.lean /tmp/specsrc/Spec.lean
leanbin="$(lean --print-prefix)/bin/lean"
( cd /tmp/specsrc && "$leanbin" -DrelaxedAutoImplicit=false -o /tmp/spec/Spec.olean Spec.lean )
lean -o /tmp/trust/trusted/Statements.olean trusted/Statements.lean
export LEAN_PATH="$(lean --print-libdir):/tmp/trust:/tmp/spec:$PWD/.lake/build/lib/lean"
python3 scripts/check_artifact.py .lake/build/lib/lean | while IFS= read -r mod; do
  if [ "$mod" = Band ]; then
    continue
  fi
  leanchecker "$mod"
done
lean --load-dynlib=/tmp/libenvadd.so --run trusted/ReplayCheck.lean /tmp/spec .lake/build/lib/lean > axiom-audit.txt
python3 scripts/check_axioms.py axiom-audit.txt
python3 scripts/check_verified_layout.py
python3 scripts/test_layout_allow.py
python3 scripts/test_verus_json.py
cargo test --manifest-path tools/verus_scan/Cargo.toml --locked
cargo run --quiet --manifest-path tools/verus_scan/Cargo.toml --locked -- verified/src
export RUSTUP_TOOLCHAIN=1.99.1
export VERUS_CARGO_HOME=$(mktemp -d)
export VERUS_TARGET_DIR=$(mktemp -d)
json=$(mktemp)
bash scripts/verus_hermetic.sh verified "$json"
python3 scripts/check_verus_json.py "$json"
bash scripts/run_verus_fixtures.sh
bash scripts/test_hermetic_wrapper.sh
bash scripts/test_cost_mutation.sh
```

The reference selector used by the differential test is the crate under `reference/`. Its own tests and the comparison against `bandPick` are described in [docs/proofs/V1-band.md](docs/proofs/V1-band.md). The Verus comparison uses the same case text and is described in [docs/proofs/V1-verus.md](docs/proofs/V1-verus.md).
