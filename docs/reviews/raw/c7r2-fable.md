**MERGE: YES**

No blocking issues. I read the worktree at aab79dc but did not run Lean or Verus locally; that the pinned strings elaborate to the theorem types rests on the green CI runs.

## 1. B7-6: closed

- **Names:** `trusted/required.txt:27-59` has 33 `TrialWatch.` names, and they are the same set as the 33 entries in `trusted/Statements.lean:81-113`. All 33 are theorems in `proofs/TrialWatch.lean`.
- **Enforcement:** `ReplayCheck.lean:524-530` fails on a required name that is missing or has no pinned statement; `matchesPinned` fails on a type mismatch.
- **Model pinned:** `proofs/TrialWatch.lean` now has no `def`, `inductive` or `structure`; the model is in `trusted/Spec.lean:155-498`. The cone check (`ReplayCheck.lean:501-517`) follows definition bodies and constructors, so `trialStep`, `lookVerdict`, `runPeriod`, the thresholds, `Reachable` and `Point.origin` are all reached. A proof file or artifact that redefines one fails.
- **What "pinned" does not mean:** an edit to `trusted/Spec.lean` itself changes both sides of the comparison and passes. This is the same as for Band, and the docs word it correctly ("equal the replay job's compilation of that file").
- **Move was verbatim:** a line-multiset comparison of 6e4ab57's `proofs/TrialWatch.lean` against the Spec section shows only the namespace wrapper, the comment edits and the `hlast` bound proof (`by omega` replaced by an explicit term, same proposition) differ.
- **Olean required:** `ReplayCheck.lean:378-386` and `521-523`.
- **Fixtures:** `test_replay_fixtures.sh:134-153` greps for the specific messages ("TrialWatch olean is missing"; "pointDecide_band: replayed type differs from the pinned statement"), so they fail for the right reason. They run in the replay job at `lean.yml:216`.
- **Docs and PR body:** `docs/proofs/V5-trial-watch.md:63-73` and the PR body match what is pinned.

## 2. Should-fixes 3-6: closed

- **3 (ctorIdx):** `ReplayCheck.lean:200-204` matches the exact component, used at `:445` and `:458`. The `endsWith "implementedByAttr"` blanket is gone from `attrEntry`, and a module with such entries but no ctorIdx helper fails at `:451`.
- **4 (Verus scan):** `check_verus_sources.py:23-41` adds `axiom` and the `verifier(...)` forms; raw strings are findings (`:47-75`, `:162-165`). Self-test is `scripts/test_verus_scan.py`, run at `lean.yml:73`.
- **5 (twdiff):** `tests/gen_tw_streams.py:23-26` adds the 200-zero and 4,096-zero streams (running past 128; Rejected and PeriodEnd at 4,096). A test, not a proof.
- **6 (W4):** documented rather than narrowed, at `proofs/TrialWatch.lean:307-317` and the W4 row of the doc. This is acceptable: the hypothesis is stronger than needed, so the theorem is weaker but true and non-vacuous.

## 3. Statements

None is vacuous, and the 26 match the spec's section 5.2.

- **R5 reachable:** `pointStep_reentry_live_reachable` takes `Reachable Tt Tw cl pt` with no `hfresh`. `Reachable` is origin plus arbitrary `pointStep` events for any tests and cooling length (`Spec.lean:483-489`), so it is about reachable states.
- **P2 and plain R5:** both keep the freshness hypothesis, which is disclosed.
- **Q11:** no statement depends on it; it stays open with David.

## 4. trusted/ edits: safe

- **SHOULD-FIX (non-blocking, goes away with PR #2's scanner):** the regex misses `verifier::external_trait_specification`, because `verifier::external\b` does not match before `_` (`check_verus_sources.py:36`). It also misses attributes assembled by `macro_rules!`. `verified-trial/src/lib.rs` contains no `verifier`, `external`, `macro_rules`, `cfg` or `unsafe`, so it does not matter for this crate.
- **NIT:** `compilerCtorIdx` goes by name shape, not by whether the parent is an inductive. I found no soundness path: `implemented_by` only affects compiled code (twdiff, already outside the gate), and `replayOne` (`ReplayCheck.lean:279-303`) checks only the non-unsafe constants. Pre-existing and unverified: that a theorem cannot depend on an unsafe constant rests on Lean's replay, which I did not run.
- **NIT:** `docs/proofs/V5-trial-watch.md:73` says the audit "still checks the helper's axioms". For the unsafe `_impl` this is likely empty, since it is probably not in the replayed kernel environment. Reword it.
- **NIT:** a repeated `main` is now tolerated (`ReplayCheck.lean:470-481`). This is safe: pinned types are elaborated against toolchain plus Spec only, so they cannot mention `main`.
- **NIT:** `TrialWatch/` submodule paths are allowed (`ReplayCheck.lean:20`, `:237`) though none exist.
- **Syntax kinds:** I spot-checked `grind`, `calc`, `let rec`, `|>.`, `↑`, `⊢`, `all_goals`, `rename_i`, `simp_all` and `continue`; all are used in the proof files. None of the 30 added kinds is an attribute, `unsafe`, `set_option` or a macro kind. `grind` output is still kernel-replayed and axiom-audited.

## 5. Gates: none weakened

- The leanchecker loop is main's (`mapfile`, `< /dev/null`, count check).
- `check_lakefile.py` expects exactly the new targets.
- `check_axioms.py` and `env_add.c` are unchanged.
- **NIT:** the build job's default Rust goes from 1.83.0 to 1.99.1 (`lean.yml:28-35`), which also applies to the `reference/` crate's differential test.
- **NIT:** there is no fixture for a single dropped name; the `missing {n}` path at `ReplayCheck.lean:524-527` covers it but is not exercised for V5.
