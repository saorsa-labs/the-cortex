**MERGE: NO**

Three blockers remain: the Verus source scan still has working bypasses, the 51-count check can be forged, and the counters are still not tied to the algorithm by any pinned theorem. The Lean gates themselves are not weakened.

I ran the scanner probes, the rustc probes and the count-script probes locally (rustc 1.100.0, not CI's 1.99.1). Lean and Verus are not installed here, so the Lean points are from reading and the Verus-side consequences are untested.

## Blocker 1: `tools/verus_scan` is a denylist with working bypasses

I copied the scanner to a scratch crate and fed `check_source` hostile inputs. Each of these returned no errors:

| Input (inside `verus!` unless noted) | Why it passes | Does rustc honour it? |
| --- | --- | --- |
| `#![r#cfg(not(verus_keep_ghost))]` (file level) and `#[r#cfg(...)]` | `check_attribute` (`lib.rs:77-99`) compares `ident.to_string()`, which is `"r#cfg"` | Yes, tested: `#[r#cfg(any())]` removes the item |
| `#[r#path = "x.txt"] mod m;` | same; `check_attr_tokens` (`lib.rs:150-176`) | Yes, tested: loads a non-`.rs` file the scan never reads |
| `r#include!("x.txt")`, `r#cfg!(..)` | `note_ident` (`lib.rs:131-148`) matches `"include"`, not `"r#include"` | Yes, tested |
| `#[::verifier::external]` | `check_attr_tokens` returns early when the first token is `:` rather than an ident (`lib.rs:155-157`) | Not tested under Verus |
| `#[r#verifier::external]` | raw ident again | Not tested under Verus |
| `#[verus::internal(external_body)]`, `#[verus_verify(external_body)]` | only the head `verifier` is checked | Not tested under Verus |
| `macro_rules! mk { ($a:ident, $b:ident, $($t:tt)*) => { #[$a::$b] $($t)* } }  mk!(verifier, external, fn f() {});` | first token in the bracket is `$`; bare `verifier`/`external` idents are never flagged | Not tested |
| `use vstd::pervasive::assume as ok;` outside `verus!`, then `ok(false)` | `Item::Use` is accepted without looking at the tree (`lib.rs:21-25`) | Depends on vstd |
| `assume_(false)`, `r#assume(false)`, `Tracked::<X>::assume_new()` | exact-match on `assume` | `--no-cheating` may catch the first two; not tested |
| `other::verus! { ... }` | `is_verus` takes the last path segment (`lib.rs:66-68`) | n/a |

- **The round-1 escape is reopened.** The first three rows are the "compile different code or pull in an unread file" class from round 1, now behind a raw identifier.
- **Regression against the old scanner.** The deleted regex `\bverifier\s*::\s*external\w*` matched `::verifier::external` and `r#verifier::external`, and `\bexternal_(?:body|...)` matched `verus::internal(external_body)`. The new scanner accepts all three.
- **The manifest is not checked at all.** Nothing scans or pins `verified/Cargo.toml` or a `.cargo/config.toml`. These would move the proved source outside the scanned tree or turn the proof off:
  - `[lib] path = "../elsewhere.rs"`
  - `build = "../x.rs"`
  - a path dependency
  - `[package.metadata.verus] verify = false`
- **The docs overclaim.** `docs/proofs/V1-verus.md` says the scan "rejects every trust escape listed below", and the header of `lib.rs` calls it an "AST allowlist". Only the top-level item kind is allowlisted.

Fix direction:
- Strip `r#` before every comparison.
- Inside `verus!`, allowlist attribute heads (`trigger`, `allow`, `doc`, `inline`) and reject everything else, in any path position.
- Reject `macro_rules` and any macro call not on a short allowlist.
- Restrict `use` to `vstd::prelude::*` with no `as`.
- Require the path to be exactly `verus`.
- Pin `verified/Cargo.toml` byte-for-byte under `trusted/`, and reject `build.rs` and `.cargo/`.
- Add a fixture for each row above.

## Blocker 2: the 51-count check accepts a forged line

`scripts/check_verus_count.py:14-24` treats any line containing `verification results::` as a result row. Line 43 accepts if 51 is the count on any row. CI pipes `2>&1` into the log, so rustc diagnostics are in it. Both of these passed the script locally:

- A warning that echoes a source comment, alongside a real line reporting fewer:
  ```
  verification results:: 2159 verified, 0 errors
  4 |   let x = 1; // verification results:: 51 verified, 0 errors
  verification results:: 3 verified, 0 errors
  ```
  The script printed `verus count 51 verified, 0 errors` and exited 0.
- `#[deprecated(note = "verification results:: 51 verified, 0 errors")]`. rustc prints the note as a warning line, the script accepts it, and the scanner accepts the attribute.

Combined with `verify = false` in the unchecked `Cargo.toml`, the log would hold vstd's 2159 line plus a forged 51 line and CI would be green with nothing proved for `band_core`. I did not run that end to end; there is no Verus here.

Fix direction:
- Match whole lines only: `^verification results:: (\d+) verified, (\d+) errors$`.
- Require exactly two such lines, with the last equal to the pin.
- Better, take the count from Verus's own per-crate output rather than a merged stderr stream.

Even when fixed, the count only shows the number of obligations did not drop. A weakened `ensures` keeps the count at 51.

## Blocker 3: the counters are still tied to `bestIndex` only by reading

To key question 1: the bound theorems do constrain `(bandPickCost ..).2`, and that definition is pinned. But the pinned statements do not say those counters follow `bestIndex`.

- **The counts are a parallel computation.** In `trusted/Spec.lean:251-275`, the outcome comes from `bestIndex` and the counts come from `ruleSelectCounts` / `policySelectCounts` (`Spec.lean:192-217`). Those two functions re-implement `bestIndex`'s control flow (`Spec.lean:36-47`) by hand, including the prefer guard, and never return or consume its result. "Same match arms" covers only the outer `match bestIndex` and `match policy`.
- **The pinned lemmas stop short.** `maxCount_spec`, `filterCount_spec` and `argminCount_spec` say each helper agrees with its list operation. No pinned statement says the helpers run on the lists `bestIndex` runs them on.
- **Counterexample spec.** Replace the body of `policySelectCounts` with `(0, 0)`. By reading, all eight pinned statements still hold:
  - `bandPickCost_fst_eq` and the three `*_spec` lemmas do not mention it.
  - Both `*_two` checks use `policy = none`.
  - Both bounds get easier.
  
  `scripts/test_cost_mutation.sh` would not notice either; it only zeroes the whole `counts` binding.

This is round 1's blocker moved down one level: the hand copy is now of `bestIndex` instead of `bandPick`.

Fix direction: define `bestIndexCost` returning the index and the counters, threading the `.1` of `filterCount` → `maxCount` → `filterCount` → `argminCount`. Pin `(bestIndexCost ..).1 = bestIndex ..`, and have `bandPickCost` take its outcome from that `.1`. Add a `decide` check with a policy and a mutation that zeroes only the policy counts.

## Trusted edits and gates (questions 4 and 5)

- **Lean gates are not weakened.** Against main `e2e4067`, the only change to `ParseCheck.lean` is `allowedImport` accepting `Band.Compare`. `syntax-kinds.txt`, `check_lean_sources.py`, `check_lakefile.py`, `check_axioms.py` and `ReplayCheck.lean` are identical to main. The workflow changes are additive.
- **`required.txt`** drops `costOutcome_eq_bandPick` together with its definition and adds the four new names. That is consistent.
- **`Spec.lean`** still carries `selectionCounts` (lines 219-234), now used only by the unpinned `bandPickCost_snd`. It is a second copy of the count logic in the trusted file and should move to `proofs/`.
- **`Statements.lean`** has cosmetic damage only:
  - Every line is double-spaced.
  - The `-- theorem check_noPolicy_tie` comment now sits above `bandPick_scoreComparisons_le`.
  - The eight cost entries have no readable source comment.
  - Two strings use `↦` where the rest use `=>`.
- **`verus-verified.txt`** is fine as a pin; its checker is the problem (blocker 2).
- **PR body** still opens with "Do not merge" and should be removed before merge.
