# V1: Verus contract for `band_pick`

Status: proved by Verus `release/0.2026.11.02.8bf68ee` when CI on this commit is green. The binary is `verus-0.2026.11.02.8bf68ee-x86-linux.zip`, checksum `f3a0119292df8855e4435da8130bee1873b0e6a60c306accf81a08ea687bba3c`. That release runs on Rust `1.99.1`. CI copies `verified/` into a fresh directory outside the repository, sets `CARGO_HOME` to a fresh directory, and sets `RUSTUP_TOOLCHAIN=1.99.1`. `cargo verus verify --locked --fwd-verus-args-to roots -- --no-cheating --triggers-mode silent --output-json` runs there. A `.cargo` or toolchain file at the repository root is not on that command's search path. The checks below are exactly what CI enforces.

`vstd` is the Verus standard library. It is trusted the way Lean's prelude is trusted. It is not a trust escape in this development.

`verified/` is the crate `band_core`. `reference` depends on it. `reference::band_pick` converts candidates and calls `band_core::band_pick`. `FixedRule`'s term functions and `score` call the proved fixed-rule functions. `PointsTable::contribution` calls `saturating_prefix`. `PointsTable::score` calls `points_table_score`. Those are the functions that run.

Rust 1.83 cannot compile this. `vstd =0.0.0-2026-11-01-0251`, the library `cargo verus new` selects for Verus `0.2026.11.02.8bf68ee`, depends on crates whose manifests need Cargo edition 2024. Rust 1.99.1 is the stable toolchain that release uses, and it is the toolchain in `reference/rust-toolchain.toml` and `verified/rust-toolchain.toml`. A normal `cargo test` compiles `band_core` with spec erasure, so the tested selector is the proved one. `cargo verus verify --fwd-verus-args-to roots` checks `band_core` only. `--no-cheating` is not applied to `vstd`; `vstd` is the trusted standard library and its own sources use verifier primitives that this crate is not allowed to use.

The loops are the proved selector. The reference file no longer contains a second `best_index`. The adapter in `reference/src/band.rs` is ordinary Rust: it copies each candidate and forwards `score`. It is not a proof. The property tests and the 70,000-case Lean comparison run that adapter, and therefore run `band_core::band_pick`. Those are tests.

## What is proved

`Scorer::spec_score` is the pure spec view of a scorer. `Scorer::score` ensures `s as int == self.spec_score(features)`. The method takes `&self`.

`spec_clamp_margin` is `m` when `m > 0` and `0` otherwise. `clamp_margin` returns it. `spec_saturating_sub` is `i64::saturating_sub` on mathematical integers: the difference, or `i64::MIN` or `i64::MAX` when the difference leaves the `i64` range. `saturating_sub` returns it, including a negative subtrahend. `band_pick` only calls it with a clamped, non-negative margin. `sat_bounds` proves that for `m ≥ 0` and `a` inside `i64`, the saturating result is at least `a - m` and at most `a`.

On `band_pick`, for any `F: Copy`, any rule and policy scorers, any candidates and any margin, the ensures are:

- The empty slice returns `None`, `None`, and zeros.
- A non-empty slice returns `Some` indexes strictly inside the slice, for both `chosen` and `rule_choice`.
- `rule_best_score` is the rule's `spec_score` of `rule_choice`, and no candidate's rule score is higher. Among candidates with that score, `rule_choice` is least in `(id, index)` (`key_le`).
- `chosen_rule_score` is the rule's `spec_score` of `chosen`.
- `chosen_rule_score` is at least `spec_saturating_sub(rule_best_score, spec_clamp_margin(margin))`.
- For every candidate, `spec_score(candidate) - spec_clamp_margin(margin) ≤ chosen_rule_score`, with both sides mathematical `int`.
- `eligible` equals `eligible_prefix` at that saturating floor, and `1 ≤ eligible ≤ len`.
- With no policy, `chosen == rule_choice`.
- With a policy, `chosen` is inside the band. It maximises `spec_score` of the policy among candidates whose rule score is at least the floor. If the rule's choice has that same policy score, `chosen` is the rule's choice. Otherwise a tie goes to the least `(id, index)`.

`band_pick_neg_margin` requires `margin ≤ 0` and returns the boolean that is true exactly when the two `PickOutcome`s, at `margin` and at `0`, agree in every field. Its ensures say that boolean is true.

Verus checks overflow and panic on every function inside the `verus!` block. Indexes used by `best_index`, `rule_choice` and `policy_choice` are proved in range before `unwrap`. `--no-cheating` rejects a run that turns those checks off.

## What it assumes

- A scorer passed into `band_core::band_pick` returns `spec_score` of the features and the call returns. `fixed_rule_score` ensures its result equals `spec_fixed_rule_score`, which does not mention age. `points_table_score` ensures its result equals `spec_points_table_score` of the base, the five step slices, and the five levels. A closure inside `FnScorer` is not one of those functions. The adapter calls it as ordinary Rust, and Verus does not check that call.
- `F: Copy`. Features are copied into the scorer. The proof does not inspect them.
- `prefer` passed to `best_index` is in range. `band_pick` passes the rule's choice, which the rule selection puts in range, or `None`.
- Duplicate ids are allowed. The index in `key_le` makes the minimum unique. `rule_index_unique` is that fact.
- `vstd` and the pinned Verus binary.

## Trust escapes

Allowed in `verified/`: none.

`--no-cheating` is passed to the root crate. The negative fixtures in `tools/verus_fixtures/cases` are each copied into their own temp directory and verified with that command. Verus rejects `assume(false)`, `admit()`, those names after `use ... as`, `Tracked::assume_new`, a bodiless `proof fn` with `ensures false`, `#[verifier::external_body]`, `use vstd::prelude::verus_verify as trigger` with `#[trigger(external)]`, and `extern crate vstd as verus`. It accepts `#[verifier::external]` and an `unsafe` block outside `verus!`. `tools/verus_scan` checks only those two. There is no expanded-source scan.

`scripts/check_verified_layout.py` rejects `Cargo.toml`, `Cargo.lock`, `.cargo`, and `rust-toolchain` files whose path is not in `trusted/layout-allow.txt`. That list is the exact paths for `reference/`, `verified/`, `tools/verus_scan/`, and `tools/verus_fixtures/`. A repo-root `.cargo/config.toml` is not on it. The sha256 of `verified/Cargo.toml` and `verified/Cargo.lock` is `trusted/verified-cargo.sha256`. `verified/rust-toolchain.toml` must be the channel `1.99.1`.

`scripts/verus_hermetic.sh` writes Verus stdout to its own file. `scripts/check_verus_json.py` requires `verification-results.success == true`, `errors == 0`, and `verified` equal to `trusted/verus-verified-count.txt`. The exec and proof functions with bodies must equal `trusted/verus-functions.txt`. Spec functions, `QUANT`, and the bodiless `Scorer` methods are `trusted/verus-nonproof.txt` and are not that set. `scripts/fixtures/verus_json/` holds a good sample and three failing samples: `verified: 0`, a missing name, and `errors: 1`.

`fixed_rule_score` takes the five levels by value. Its ensures mention rtt, loss, delivery, and balance only. `points_table_score` reads `i64` values through shared slices. An `i64` has no interior mutability, and the shared borrow lasts for the call, so the steps cannot be written through another alias during the call. The postconditions are functions of those values. Verus checks the arithmetic for overflow.

The reference trait `Scorer` is different. Its method is `fn score(&self, f: Features) -> i64`. In Rust, `&self` still allows a captured `Cell`, `RefCell`, or `Mutex`. `band_core::Scorer` adds `ensures s as int == self.spec_score(features)`. `spec_score` is a spec function, so a verified implementation's result is fixed by the scorer's spec view and the features. The adapter in `reference/src/band.rs` implements `band_core::Scorer` outside the `verus!` block. Cargo erases `spec_score` when it compiles that impl, and `cargo verus verify` does not check the reference crate. A `FnScorer` closure is therefore not proved panic-free, and it is not proved free of interior mutability. That is the remaining trust boundary. It is not a proved property.

## Tests

These are tests. They are not part of the proved ensures.

`reference` unit tests and `tests/band_property.rs` call `band_pick` and `FixedRule::score`. `dump_cases` does too, and `lake exe banddiff` checks those outcomes against `bandPick`. `replay_cases` feeds the same text to `band_core::band_pick`. Both comparisons are tests. CI requires `compared 70011`. That differential test is the only link between the Verus specification and Lean `bandPick`. It is not a proof that the two definitions are the same. The `ScoreAdapter` in `reference/src/band.rs` is ordinary Rust: Verus does not check that its `score` equals `spec_score`. That glue is trusted, and it is tested, not proved.

## Not a proved property

- Closures stored in `FnScorer`, as stated above. `from_scorer` and `from_scorer_exact` are also ordinary Rust: they call whatever scorer they are given and can panic only where that scorer panics. `from_scorer_exact`'s full-space comparison is a test.
