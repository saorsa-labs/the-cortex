# cortex-policy-update

Off-kernel policy updates for the Cortex policy plane: the proposal format, the admission steps, repair and mechanism A (seeded integer evolution) from [docs/specs/POLICY-UPDATE-MECHANISMS.md](../docs/specs/POLICY-UPDATE-MECHANISMS.md). This build handles points tables (STEPS44) only. The NETCAP kind is reserved and rejected.

The crate sits outside `trusted/` and the Lean proof gate. It depends on the read-only reference crate `policy-poc` in [../reference](../reference) for `band_pick`, `FixedRule`, `Features` and `PointsTable`, and its manifest names no other dependency. Through that path dependency, `Cargo.lock` still pulls the registry crates `reference` uses (serde, serde_json, thiserror and their own dependencies), at the same versions and checksums as `reference/Cargo.lock`.

## Modules

| Module | What it does |
|---|---|
| `hash` | SHA-256 (FIPS 180-4) written in the crate, `Hash32`, domain-separated hashing. |
| `prf` | Counter-mode PRF over SHA-256: `next_u64`, unbiased `below`, `signed_in`. |
| `proposal` | `Proposal` (spec §3), its versioned canonical encoding with strict decoding, and the id (kind plus canonical body, base 0). |
| `steps44` | STEPS44 body to and from `PointsTable`, dense expansion over all 65,536 inputs, and the behaviour fingerprint (hash of the dense rank vector). |
| `checker` | Port of the V2 step checker, and `check_dense`, which checks score bounds, additivity, directions and roles on the expanded table by enumeration. |
| `repair` | Off-kernel projection of any table onto the step checker's constraints. |
| `band_guard` | `AdmittedPolicy` (only admission can build one) and `decide`, which refuses a policy admitted for another decision point, runs `band_pick` and re-checks the Band bound, returning an error rather than panicking. |
| `evolve` | Mechanism A: antithetic integer perturbation on a sparse mask, repair, integer fitness on logged samples, no proposal unless the best child beats the parent on the log, one proposal per point per epoch, and byte-exact replay. |
| `admission` | Spec §4 steps 1 to 6 as nine checks, cheapest first, with a fixed checker, typed rejections and stable reason codes, a per-point dedup set written only on success, a rate limit per peer, point and epoch, and a bounded per-point queue ordered by a node-keyed hash. |

## Proved and tested

Only V1 (`bandPick_sound`) is proved, by Lean in this repository's CI, and it is about the Lean model of `band_pick`. Everything this crate claims about its own code is **tested** by unit and property tests with seeded random inputs. None of it is proved. The crate docs (`src/lib.rs`) list each tested claim. A table that passes every check can still cost a lot: the checks describe how a table orders inputs. They do not bound harm.

## Run

```sh
cargo fmt --manifest-path policy-update/Cargo.toml --check
cargo clippy --manifest-path policy-update/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path policy-update/Cargo.toml --locked
# Larger property runs, kept out of the default run:
cargo test --manifest-path policy-update/Cargo.toml --locked --release -- --ignored
```

CI (`.github/workflows/policy-update.yml`) first checks file contents and names for the restricted name, then runs the first three on Rust 1.83.0.

## Defaults

The design choices the owner confirmed for this build, and where the code applies each one, are in [DEFAULTS-USED.md](DEFAULTS-USED.md).
