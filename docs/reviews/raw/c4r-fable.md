# Review of PR #4 at head 55e4304: MERGE YES, no blocking issues

I read the head worktree and the diff against `origin/main` (merge base 58428a2 confirmed), and read the pull_request run's log. I did not build or run anything locally.

## 1. Fix status

**Fix 1: DONE.**
- `trusted/syntax-kinds.txt` has no `whereDecls` or `letRecDecl`; the diff is 5 added lines, down from 31.
- In `proofs/Weights*` and `proofs/WeightsDiff.lean`, the only `where` tokens are the `inductive`/`structure` headers (`Basic.lean:22,37,99,111`, `WeightsDiff.lean:34`). There is no `let rec`.
- `scripts/test_parse.py` is unchanged, so the bare-`where` fixture (`test_parse.py:155-161`) still runs.

**Fix 2: DONE, with one correction.** Section B adds 5 kinds, not 6; there is no sixth line. My justification for each:

| Kind | Used for | Verdict |
|---|---|---|
| `Command.inductive` | `inductive Feature` (`Basic.lean:22`) | Acceptable. The kernel re-checks the inductive on replay, and modifiers are still caught (see section 2). |
| `Command.ctor` | The constructors of `Feature` (`Basic.lean:23`) | Required by `inductive`; carries nothing beyond a name, binders and modifiers. |
| `Term.dotIdent` | `.rtt`, `.loss` etc. (`Basic.lean:47`) | Pure name resolution against the expected type. Could be avoided with `Feature.rtt`, but harmless. |
| `«term_%_»` | `ofIndex`, `primary f % QUANT` (`Basic.lean:64`) | Core `HMod` notation; no elaboration power. |
| `«term_/_»` | `ofIndex` (`Basic.lean:64`) | Core `HDiv` notation; same. |

**Fix 3: DONE.** The only leanchecker skip is the literal `Band` (`lean.yml:170-171`). The checked list must equal `mods.txt` minus `Band` (`lean.yml:208`).

**Fix 4: DONE as specified.** I cannot compare it with PR #7's actual code, which is not in the material. Details are in section 4.

## 2. Does anything loosen main?

Nothing loosens soundness. Four checks are narrower than on main, all benign:

- **Duplicate constants.** Main rejected any duplicate name across modules. Now duplicate theorems are accepted without comparison (`ReplayCheck.lean:545`, `:605`), and duplicate definitions are accepted when equal in `--finish`. Each copy is still kernel-replayed in its own module, and pinned names are type-compared for every copy. The gap is that an unpinned theorem name could have two different statements.
- **Shadow check.** It now loads `Init` only, where main loaded `Lean.Elab.Term` (`ReplayCheck.lean:420`). `inPackage` (`:39-52`) already confines constant names to the package roots, so I see no reachable collision.
- **`main.*` names.** These are exempt from duplicate tracking (`:536`, `:587`) and `user.getRoot == `main` is now in-package (`:41`). They are still replayed, axiom-audited and checked for unsafe/partial.
- **`check_axioms.py:50-54`.** A duplicate report passes when the axiom sets agree. The docstring at `:4` still says "Duplicate names fail".

On the specific questions:

- **Smuggling through `inductive`.** Not possible at the source gate.
  - `unsafe` and `partial` are rejected as atoms on every node (`ParseCheck.lean:79-86`).
  - Attributes are rejected by kind (`ParseCheck.lean:57-59`), which covers `implemented_by`, `extern` and custom eliminators.
  - `opaque`, `mutual` and `classInductive` are not on the allowlist.
  - `deriving` stays limited to `Repr` and `DecidableEq`.
  - The allowlist is global, so Band files may now use `inductive` too. Band's statements are pinned and the kernel checks the inductive, so I do not count this as a weakening.
- **Module and namespace allow-listing.** No arbitrary names get in.
  - ParseCheck imports are exact names (`ParseCheck.lean:26-32`).
  - `openNameOk` adds exact `Weights`, `WeightsDiff`, `Feature`, `Features` (`:34-36`).
  - A top-level `namespace Feature` would produce a constant rooted outside the package, which ReplayCheck rejects.
  - The ReplayCheck additions mirror the Band rules exactly (`ReplayCheck.lean:18-20`, `:32-36`, `:281-282`).
- **`Weights` special cases.** None exempts anything. The only Weights-specific logic is an added requirement, `sawWeights` (`:474`, `:661`).

Several changes are stricter than main: path faults now abort before reading the artifact (`:364-374`, `:431`), and the `implemented_by` lookup loads the module from the artifact path (`:559`).

## 3. Is every Weights module kernel-replayed?

Yes, by the workflow logic.

- `check_artifact.py:17-22` lists `Weights`, `WeightsDiff` and `Weights/*`.
- Every listed module goes to leanchecker except `Band` (`lean.yml:169-177`).
- Every listed module, including `Band`, gets its own ReplayCheck process that reaches `replayOne` (`lean.yml:218`, `ReplayCheck.lean:580`).
- `WeightsDiff` is in the package set, so it is replayed and audited too.

The CI log shows `parsed 15 files`, `checked 734 declarations; only standard axioms` and no retry lines. The per-module names are not printed, so the list itself is not determinable from the log.

**The skipped module** is `Band`, the declaration-free import root. The skip is sound: ReplayCheck rejects any constant in that olean (`:450-455`, `:466-471`) and fixtures cover both a planted declaration and a removed root (`test_replay_fixtures.sh:143-160`).

**Can a missing module pass?**
- Whole library missing: no, "Weights olean is missing" (`:661`).
- One submodule's olean missing: no, the `Weights` root imports it (`proofs/Weights.lean:2-5`) and its replay fails.
- A submodule or theorem deleted from source, with the import removed: yes, the job passes. `trusted/required.txt` has no V3 names, so nothing demands them. This is the gap in section 6.

## 4. ctorIdx allowance

It matches the description. `genuineCtorPair` (`ReplayCheck.lean:82-91`) requires:

- the declaration is `T.ctorIdx` and the target is exactly `T.ctorIdx._impl`;
- `T` is an `inductInfo` in the table, and the table holds this module's constants only (`:498-500`);
- the declaration is safe and not partial; the `_impl` is a definition and not partial.

It is applied to the raw extension entries (`:507-515`) and to the loaded environment (`:567-571`). The `_impl` is exempt from the unsafe check only through `genuineCtorImpl` (`:574`), and its axioms are audited by `auxAxioms`, which now records axioms referenced directly (`:209`).

Fixtures:

| Case | Fixture | Exercised |
|---|---|---|
| Wrong target | `test_replay_fixtures.sh:208-238` | Yes |
| Cross-module entry | `:240-272` | Yes |
| `T` not an inductive | `:274-286` | Yes |
| Axiom in `_impl` body | `:288-319` | Yes |
| Entries on an empty module | `:122-137` | Yes |
| `T.ctorIdx` unsafe/partial, or `_impl` partial | none | No |
| Loaded-environment branch (`:567-571`) | none | No, the entry scan always fires first |

The accept case is covered only by the real artifact (`Feature` in `Basic.lean:22`).

One residual: the `_impl` body is not pinned to what the compiler generates; only its axioms are audited. Exploiting that needs a hand-patched olean, and it affects compiled test executables only, not kernel proofs. This is within the agreed allowance.

## 5. Escapes

None found. A grep over `proofs/Weights*` and `proofs/WeightsDiff.lean` shows no `sorry`, `axiom`, `extern`, `implemented_by`, `unsafe`, `opaque`, `native_decide`, `set_option`, attributes, macros or `skipKernelTC`. The one hit for `partial` is prose (`RuleAsWeights.lean:9`). `WeightsDiff.lean:54` uses `termination_by`, which is already allowed on main.

All `decide` uses are kernel `decide` on small closed terms. Two things I did not do: read every proof body, and read the unchanged parts of `check_lean_sources.py`.

## 6. Statements

Calling V3 "proved" is honest for this commit: the theorems exist, are kernel-replayed and axiom-audited. `docs/proofs/V3-weights.md:3` describes the gate accurately, and `:5` and `:63-65` label the Rust comparison a test.

Two caveats, both should-fix rather than blocking:

- **README wording.** `README.md:9` calls V3 the second proved target, and `README.md:11` then says the replay checks each type against `trusted/Statements.lean`. That is true only for V1. Neither file says the V3 statements and names are unpinned.
- **No regression guard.** A later commit could weaken or delete a V3 theorem and CI would stay green. Pinning needs a change to the trusted files, so it belongs in a separate agreed PR.

I found nothing calling a tested property proved. The definitions are not vacuous: `Additive` and `SmallScores` (`Additive.lean:17-22`) are substantive and the model (`Basic.lean:9-143`) matches the docs table. `fixedRule_as_weights_all` is derived from the pointwise theorem, as the doc says.

## 7. Anything else

Nothing blocking. Smaller observations are in the should-fix list.

## Blocking issues

None.

## Should-fix (not blocking)

- `README.md:9-11` and `docs/proofs/V3-weights.md:3`: say that V3 statements are not pinned in `trusted/Statements.lean` or `required.txt`; plan a follow-up to pin them.
- `README.md:26-27`: the local commands are stale. The leanchecker line omits the Weights modules, and the single-process ReplayCheck is the mode the workflow says gets killed (`lean.yml:214-215`).
- `ReplayCheck.lean:545`, `:605`: compare at least the type of a duplicate theorem instead of accepting it unchecked.
- `scripts/test_replay_fixtures.sh`: add fixtures for a missing `Weights` root, an unsafe `T.ctorIdx`, and a partial `_impl`. Add `test_parse.py` cases for `unsafe inductive` and an attribute on a constructor.
- `ParseCheck.lean:7-8`: the header comment omits `WeightsDiff`, `Feature` and `Features`, which `:34-36` allow.
- `check_axioms.py:4`: the docstring is stale.
- `check_lean_sources.py:40`: `⊖` and `…` are allowed only for two doc comments (`Basic.lean:125`, `:135`). Reword the comments instead.
- `Basic.lean:7`: refers to `Weights.Checker`, which is not in this PR.
- `lean.yml:218-222`: a failed per-module replay does not print `axiom-audit.txt`; the per-module ReplayCheck has no per-process timeout, only the 20-minute job limit.
- `README.md:11`: "comparisons" is plural, but the next sentence says "The comparison is outside the replay gate".
- Earlier nits (the `\r` handling in `WeightsDiff.lean`, the unticked test-plan boxes): not re-checked in this pass.

MERGE: YES
