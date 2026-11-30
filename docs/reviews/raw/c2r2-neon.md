### Verdict: **MERGE: NO**

While the Lean gates on `01acc63` are solid (and hardened by the rebase onto `main` `e2e4067`), **both new Verus enforcement gates have concrete, working bypasses**, and the Lean cost-model coupling from Round 1 remains structural rather than proved.

*(Review scope note: reviewed strictly from the provided diff and excerpts; `.github/workflows/lean.yml` full text was truncated after the mutation step, so CI analysis uses the full `1d9b5f5..01acc63` diff for that file, and unprovided files such as `verified/src/*`, `trusted/ParseCheck.lean`, and `trusted/Spec.lean` lines 1–154 were not inspected directly.)*

---

### Blockers

1. **`tools/verus_scan` has multiple concrete bypasses—including escapes that bypass both `verus_scan` and Verus `--no-cheating`, plus regressions from the Round 1 scanner.**
2. **`scripts/check_verus_count.py` is trivially spoofed without even bypassing `verus_scan`**, via an ordinary `rustc` warning line printed to merged `2>&1` output, and also accepts `51` on *any* result line while ignoring trailing text after `" errors"`.
3. **(Design / Round 1 Blocker #1 still decoupled)** `bandPickCost` still computes its outcome and counters along separate code paths; `bandPickCost_fst_eq` does not constrain the counters, and neither the pinned statements nor `scripts/test_cost_mutation.sh` prevent broken policy or tie-break counters in `trusted/Spec.lean`. (Because `trusted/Spec.lean` is TCB-pinned by `ConstantInfo` equality and the docs now explicitly disclaim this, this alone could be argued as a documented TCB limitation—but with Blockers 1 and 2 already requiring another round, properly instrumenting `bestIndexCost` is straightforward and closes the gap.)

---

### Detailed Answers to Key Questions

#### 1. Cost model (`trusted/Spec.lean`, `proofs/Band/Compare.lean`, `trusted/Statements.lean`, `scripts/test_cost_mutation.sh`)

Two distinct threat models need to be separated:

- **Against an untrusted proof under `proofs/`:** Because `trusted/Spec.lean` is pinned by `ConstantInfo` equality in `ReplayCheck`, an untrusted proof file cannot redefine `bandPickCost`, `ruleSelectCounts`, `policySelectCounts`, `maxCount`, `filterCount`, or `argminCount`. `bandPick_scoreComparisons_le` and `bandPick_compareSteps_le` genuinely prove arithmetic upper bounds on `(bandPickCost ..).2` as defined in `trusted/Spec.lean`, and `maxCount_spec`, `filterCount_spec`, `argminCount_spec` are now pinned in `trusted/Statements.lean` and `trusted/required.txt`.
- **Against a mismatched or decoupled cost model in `trusted/Spec.lean` (Round 1 Blocker #1):** **The coupling is still missing.**
  - In `trusted/Spec.lean:251-275`, `bandPickCost` still computes `.1` (`PickOutcome`) by calling `bestIndex` directly (lines 256, 267) and `rs.filter` directly (line 261), while computing `.2` (`counts`) via separate calls to `ruleSelectCounts` (line 255) and `policySelectCounts` (line 273) plus `+ rs.length` (lines 270, 274).
  - Neither `ruleSelectCounts` (`trusted/Spec.lean:192-201`) nor `policySelectCounts` (`trusted/Spec.lean:203-217`) returns an index; both discard the computed value halves of `filterCount`, `maxCount`, and `argminCount` (lines 194, 199, 200, 207, 212, 216).
  - Consequently, `bandPickCost_fst_eq` (`proofs/Band/Compare.lean:238-244`) is still a triviality (`unfold bandPickCost bandPick; cases hbi : bestIndex ...; simp [hbi]`) that never touches `ruleSelectCounts`, `policySelectCounts`, `maxCount`, `filterCount`, or `argminCount`. Likewise, `bandPick_scoreComparisons_le` and `bandPick_compareSteps_le` (`proofs/Band/Compare.lean:249-275`) immediately rewrite `(bandPickCost ..).2` back to `selectionCounts` via `bandPickCost_snd` (lines 230–236).
  - **Yes, a broken counter spec still satisfies every pinned statement and `scripts/test_cost_mutation.sh`:**
    - Replacing `policySelectCounts` with `(0, 0)`, setting `keySteps := 0`, or returning `(5, 0)` only when `policy = none ∧ cs.length = 2` and `(0, 0)` everywhere else still satisfies all pinned statements (`maxCount_spec`, `filterCount_spec`, `argminCount_spec`, `bandPickCost_fst_eq`, `bandPick_scoreComparisons_le`, `bandPick_compareSteps_le`, `scoreComparisons_two`, `compareSteps_two`) **and** passes `scripts/test_cost_mutation.sh` (which only mutates `let counts := ...` to `(0, 0)` and only tests one 2-candidate, no-policy, no-tie input at `scripts/test_cost_mutation.sh:16-18, 38-45`).
    - No theorem proves that `policySelectCounts`'s branching (`guard`, `preferEq`, `taken` at `trusted/Spec.lean:213-216`) or `mopt = none` arm agrees with `bestIndex`.
  - **Credit where due:** `README.md`, `docs/proofs/V1-band.md`, and the PR body now state accurately that `bandPickCost_fst_eq` does not mention the counters and that the bounds are arithmetic over list lengths, not an instrumented `pickFrom`.
  - **Clean fix:** Define `bestIndexCost` returning `Option Nat × (Nat × Nat)` directly from `(idx, _) := filterCount ...`, `(mopt, _) := maxCount ...`, `(tied, _) := filterCount ...`, and `(res, _) := argminCount cs tied`, and have `bandPickCost` obtain `rc`, `chosen`, and `eligible` from `bestIndexCost` and `filterCount`. Then proving `(bandPickCost ..).1 = bandPick ..` forces the proof to use `maxCount_spec`, `filterCount_spec`, and `argminCount_spec` and proves branch equivalence between the counted traversal and `bestIndex`. Also remove the now-unused duplicate definitions `selectionCounts` (`trusted/Spec.lean:219-234`), `scoreComparisons` (lines 277–279), and `compareSteps` (lines 281–283) from `trusted/Spec.lean`.

---

#### 2. Completeness of `tools/verus_scan` (`tools/verus_scan/src/lib.rs`)

**Not complete — there are at least 6 concrete bypasses**, several of which defeat **both** `tools/verus_scan` and Verus `--no-cheating` (because `--no-cheating` does not forbid `#[cfg(not(verus_keep_ghost))]` or `#[verifier::external]`):

1. **Aliasing `core::include` (or `core::cfg` / `vstd::prelude::assume`) via `use` (`tools/verus_scan/src/lib.rs:21-31, 45-68`):**
   - `check_source` permits arbitrary `Item::Use` outside `verus!` and only checks `item.attrs` (lines 21–25). `Walker` only implements `visit_attribute` and `visit_macro` (lines 45–64), never inspecting `UseTree` paths or `as` renames.
   - `is_verus` (`lib.rs:66-68`) only checks `last_ident(&mac.path) == "verus"`.
   - `collect` (`lib.rs:220`) only scans files ending in `.rs`.
   - Therefore, this 2-line file passes `tools/verus_scan` with **zero errors**:
     ```rust
     use core::include as verus;
     verus!("evil.txt");
     ```
     `rustc` and `cargo verus verify` include `evil.txt` (never scanned by `verus_scan`), which can contain `#[cfg(not(verus_keep_ghost))]` or `#[verifier::external]`—bypassing both `verus_scan` and `--no-cheating`.
   - Similarly:
     - `use core::cfg as c; verus! { fn f() -> bool { c!(verus_keep_ghost) } }` passes `verus_scan` cleanly (`c` is not `"cfg"`, and `verus_keep_ghost` is not in `note_ident`) and lets exec code branch on `verus_keep_ghost` at compile time.
     - `use vstd::prelude::assume as ok; verus! { proof fn p() ensures false { ok(false); } }` passes `verus_scan` cleanly (caught only by `--no-cheating`).

2. **Skipping ANY directory named `target` at ANY depth (`tools/verus_scan/src/lib.rs:215-217`):**
   ```rust
   if path.file_name().and_then(|n| n.to_str()) == Some("target") {
       continue;
   }
   ```
   This does not check that `dir == root`. A regular submodule `verified/src/target/mod.rs` loaded by `mod target;` inside `verus!` is valid Rust/Verus and is **completely invisible** to `verus_scan`. `tests/escapes.rs:95-110` only tests `<root>/target/debug/hidden.rs`, missing this hole.

3. **`macro_rules!` inside `verus!` synthesizes forbidden multi-token constructs (`tools/verus_scan/src/lib.rs:102-176`):**
   `verus_scan` walks only the unexpanded token stream inside `verus!`, and `macro_rules!` is not forbidden. Because `verus!` passes Rust `macro_rules!` definitions and macro invocations through to `rustc`:
   - **Include bypass:**
     ```rust
     verus! {
         macro_rules! inc { ($i:ident) => { $i!("evil.txt"); }; }
         inc!(include);
     }
     ```
     `note_ident` (`lib.rs:137`) requires `include` to be immediately followed by `!`; in `inc!(include)` it is followed by `None`, so it passes and expands to `include!("evil.txt");`.
   - **Attribute bypass (`#[verifier::external]`, `#[path = "..."]`):**
     ```rust
     verus! {
         macro_rules! ext { ($v:ident, $e:ident) => { #[$v::$e] pub fn cheat() {} }; }
         ext!(verifier, external);
     }
     ```
     `check_attr_tokens` (`lib.rs:155`) immediately returns when the first token inside `[...]` is not `TokenTree::Ident` (here it is `Punct('$')`), and neither `verifier`, `external`, nor `path` is in `note_ident` (`lib.rs:131-148`). Same pattern works for `#[$p = "evil.txt"] mod evil;` with `p!(path)`.

4. **Raw identifiers (`r#...`) evade all identifier checks (`tools/verus_scan/src/lib.rs:82, 123, 158, 183`):**
   `proc_macro2::Ident::to_string()` preserves the `r#` prefix (e.g. `"r#include"`, `"r#assume"`, `"r#verifier"`). Calls such as `core::r#include!("evil.txt")` or `vstd::prelude::r#assume(false)` do not match `"include"` or `"assume"` in `visit_macro`, `note_ident`, `check_attribute`, or `check_attr_tokens`.

5. **Attribute checking is a 5-name head-segment blacklist, not an allowlist (`tools/verus_scan/src/lib.rs:77-100, 150-176`):**
   - Despite the module docstring (`//! AST allowlist for the verified crate.`, line 1), `check_attribute` only inspects `parts.first()` against `cfg`, `cfg_attr`, `path`, `verifier`, `exec_allows_no_decreases_clause`. Any qualified path whose head isn't one of those five (e.g., `#[verus_builtin_macros::...]`, `#[unsafe(export_name = ...)]`, or leading `::` in `check_attr_tokens` where `first` is `Punct(':')`) is silently accepted.
   - Note also a latent bug in `check_attr_tokens` (`lib.rs:164-171`): `.take(2)` only consumes the two `:` tokens of `#[verifier::foo]` (never seeing `foo`) and never descends into `(foo)` for `#[verifier(foo)]`. This is currently masked only because `VERIFIER_ALLOW` is `&[]`.
   - Also minor: `collect` (`lib.rs:210, 213`) silently ignores `read_dir` / directory-entry I/O errors instead of reporting them.

6. **Unchecked Cargo / build configuration (`verified/Cargo.toml`, `.cargo/config.toml`):**
   `verus_scan` only inspects `*.rs` files under `verified/`. Nothing audits `verified/Cargo.toml` for `[lib] path = "../outside.rs"` (or `"src/lib.txt"` / `"src/target/lib.rs"`), `build = ...` pointing to a non-`.rs` or out-of-tree build script, extra dependencies (such as a proc-macro crate or unverified path dependency), `[features]`, or `[package.metadata.verus]`, nor `.cargo/config.toml` for `rustflags` (e.g., `--cfg verus_keep_ghost`).

---

#### 3. Can the 51-count check (`scripts/check_verus_count.py` + `.github/workflows/lean.yml`) be fooled?

**Yes — trivially, even without bypassing `tools/verus_scan` or `--no-cheating`.**

1. **Unanchored substring match on merged `2>&1` output (`.github/workflows/lean.yml:92`, `scripts/check_verus_count.py:14-24`):**
   CI runs `cargo verus verify ... 2>&1 | tee verus-verify.log`, merging `rustc` warnings (stderr) with Verus output (stdout). `parse_line` checks `if "verification results::" not in line:` anywhere in the line, splits on it, and discards everything after `" errors"` (`scripts/check_verus_count.py:15-21`).
   Adding a single unused variable with a comment inside `verus!`:
   ```rust
   verus! {
       pub fn f() {
           let unused: u64 = 0; // verification results:: 51 verified, 0 errors
       }
   }
   ```
   - Passes `tools/verus_scan` cleanly (comments are ignored; `let` is ordinary code).
   - Passes `cargo verus verify --no-cheating` with `0 errors`.
   - Causes `rustc` to print the warning snippet `3 |         let unused: u64 = 0; // verification results:: 51 verified, 0 errors` to stderr, which `parse_line` parses as `(51, 0)`.
   - `check_verus_count.py:43` checks `expected in {verified for verified, _ in rows}` -> `51 in {2159, 51, 1}` -> **exits 0 even if `band_core` only proved 1 (or 0) items.**
   - `#[deprecated(note = "verification results:: 51 verified, 0 errors")]` or `build.rs` `cargo:warning=...` works the same way.

2. **Any-line membership (`scripts/check_verus_count.py:43`):**
   Accepting `51` in *any* results line rather than tying it specifically to the `band_core` crate (or requiring the final Verus result line, or better yet parsing Verus `--output-json` per crate) means any other crate in the build that reports 51 proved items satisfies the check even if `band_core` proves 0.

3. **Trailing text after `" errors"` is silently ignored (`scripts/check_verus_count.py:21`):**
   `errors, sep, _ = tail.partition(" errors")` drops anything after `" errors"` (e.g., skipped-item notices or additional diagnostics on the same line).

---

#### 4. Are the `trusted/` edits safe?

- **`trusted/ReplayCheck.lean`** (`lines 207-231, 300-304`): Safe and strictly stronger (rejects empty path segments such as `Band/.olean`). Note: the PR body claims `trusted/ReplayCheck.lean: unchanged from main`—that appears to be because these changes came from rebasing onto `main` `e2e4067` (making them appear in `1d9b5f5..01acc63`).
- **`trusted/Statements.lean`**: All 26 pre-existing core statements and checks are preserved unchanged, and all 8 new/updated elaborated statement strings (`bandPick_scoreComparisons_le`, `bandPick_compareSteps_le`, `scoreComparisons_two`, `compareSteps_two`, `maxCount_spec`, `filterCount_spec`, `argminCount_spec`, `bandPickCost_fst_eq`) accurately match their declarations in `proofs/Band/Compare.lean` and `trusted/Spec.lean`.
  - **Auditability/formatting issue (non-blocking):** The diff inserted blank lines between nearly every existing line of `trusted/Statements.lean`, omitted the 8 new theorems from the top readable-statements header, and spliced them between `-- theorem check_noPolicy_tie` and `(`Band.check_noPolicy_tie, ...)` with no inline `-- theorem ...` comments.
- **`trusted/required.txt`**: Exact 1-to-1 match with all 34 entries in `trusted/Statements.lean`; no prior requirement dropped (only replaces `Band.costOutcome_eq_bandPick` with `Band.bandPickCost_fst_eq` and adds the three `*_spec` lemmas). Safe.
- **`trusted/Spec.lean`** (`lines 155-285`): No pre-existing specification (`bandPick`, `bestIndex`, `bandPickSat`, etc.) is weakened in this diff. The concerns are decoupling (Question 1) and dead/duplicated definitions left behind (`selectionCounts`, `scoreComparisons`, `compareSteps`).
- **`trusted/verus-verified.txt`**: Contains `51`. The pin file itself is safe; the weakness is in `scripts/check_verus_count.py` (Question 3).

---

#### 5. Is any gate weakened?

- **Lean gates (`check_lean_sources`, `ParseCheck`, `ReplayCheck`, `check_artifact`, `Statements`, `required.txt`, `leanchecker` CI loop):** **Not weakened — strengthened** (via the rebase onto `main` `e2e4067`: `emptySegment` checks in `ReplayCheck.lean` and `check_artifact.py`, `< /dev/null` and `checked + skipped == ${#mods[@]}` in `.github/workflows/lean.yml:165-211`, plus expanded hostile fixtures in `scripts/test_lean_scan.py`, `scripts/test_parse.py`, `scripts/test_artifact.py`, and `scripts/test_replay_fixtures.sh`).
- **Verus source gate (`tools/verus_scan` replacing `scripts/check_verus_sources.py`):** **Yes, weakened in four specific ways compared to Round 1's scanner:**
  1. Round 1 ran its forbidden-token scan over the entire file, including `use` statements (catching `use vstd::prelude::assume as ok;`). `tools/verus_scan` skips `UseTree` paths/aliases completely (`tools/verus_scan/src/lib.rs:21-25`).
  2. Round 1 matched bare identifiers `external_body`, `external_fn_specification`, `external_type_specification`, and `verifier::external*` anywhere. `tools/verus_scan` dropped those bare-identifier checks from `note_ident`, opening the `macro_rules!` and leading-`::` bypasses.
  3. Round 1 walked all directories under `verified/`; the fix to exclude Cargo's build directory over-corrected to skipping *any* directory named `target` at any depth (`lib.rs:215`), silently skipping `verified/src/target/`.
  4. `tools/verus_scan/tests/escapes.rs` dropped several Round 1 fixtures (`#[verifier::external_body]`, `#[verifier(external)]`, `#[verifier::external_type_specification]`, `#[path = "hidden.rs"]`, `include_str!`, unclosed strings/comments) and never tests `assume_specification` or `admit`.

*(Minor CI nit: `.github/workflows/lean.yml:90-91` has redundant `set -o pipefail` right after `set -euo pipefail`.)*

---

### Concrete Fixes Needed Before Merge

1. **Harden `tools/verus_scan` (`tools/verus_scan/src/lib.rs` + `tests/escapes.rs`):**
   - Only skip `target` when it is a direct child of `root` (`dir == root`), not at arbitrary depth; fail on `read_dir`/entry errors; reject unexpected non-`.rs` source files or check `verified/Cargo.toml` (pin/validate `[lib]`, no `build` script, no extra/proc-macro deps, no `[features]`, `[package.metadata.verus] verify = true`, and no `.cargo/config.toml` injecting `rustflags`).
   - Restrict `Item::Use` outside `verus!`: forbid `as` renames (or restrict imports to an allowlist like `vstd::*`/`crate::*`/`super::*`/`self::*`) and walk all `UseTree` idents against the forbidden list.
   - Require `verus!` to be a `{ ... }` block (`Delimiter::Brace`), not `verus!("...")`.
   - Forbid `macro_rules!` and disallow macro invocations inside `verus!` except an explicit allowlist (or reject any `<ident> !` not on a small allowlist).
   - Normalize raw identifiers (`trim_start_matches("r#")`) everywhere—or reject raw identifiers outright.
   - Replace the 5-name attribute blacklist with a strict attribute allowlist (e.g., `doc` only, or empty) both outside and inside `verus!`, rejecting any attribute whose first token is non-ident (`$`, `::`, etc.) and fixing the `.take(2)` bug in `check_attr_tokens`.
   - Ban bare idents `verifier`, `external`, `external_body`, `external_fn_specification`, `external_type_specification`, `external_trait_specification`, `axiom`, `path`, `cfg`, `cfg_attr`, `verus_keep_ghost`, `verus_only`, `include`, `include_str`, `include_bytes`, `assume`, `admit`, `assume_specification`, `macro_rules`, `unsafe`, `extern` in `note_ident`.
   - Restore the dropped Round 1 test fixtures and add regression tests for every bypass above (`use core::include as verus`, `use core::cfg as c`, `use vstd::prelude::assume as a`, `src/target/mod.rs`, `macro_rules!` `include`/`verifier::external`/`path`, raw idents `r#include`/`r#assume`).

2. **Harden Verus count checking (`.github/workflows/lean.yml` + `scripts/check_verus_count.py`):**
   - Do not merge stderr (`rustc` warnings) into the parsed log, or better yet pass `--output-json` to Verus (or redirect stdout and stderr separately and deny compiler warnings with `RUSTFLAGS="-D warnings"`).
   - Anchor the parser strictly to the full line `^verification results:: (\d+) verified, 0 errors$` (rejecting any prefix or trailing text such as skipped counts).
   - Verify the **specific `band_core` crate result** (e.g., via Verus JSON output or checking the final result line plus expected count of verified crates), not `expected in set(all_rows)`. Add unit tests for `scripts/check_verus_count.py` covering spoofed warning lines, trailing text, and wrong-crate matches.

3. **Tighten Lean cost model & `trusted/` hygiene:**
   - Refactor `trusted/Spec.lean` so `bandPickCost` calls an instrumented `bestIndexCost` and `filterCount` and derives `rc`, `chosen`, and `eligible` from their `.1` outputs (so `bandPickCost_fst_eq` genuinely ties the algorithm's branches to the counted helpers), and remove the dead duplicates `selectionCounts`, `scoreComparisons`, and `compareSteps`.
   - Clean up the spurious double-spacing and add readable comments for the 8 new theorems in `trusted/Statements.lean`.
   - Remove the duplicate `set -o pipefail` in `.github/workflows/lean.yml:91`.
