## (a) Round-2 items

I ran the scanner's functions from a scratch script outside the repo. I did not run Lean, and my attempt to fetch the v4.36.0 source was blocked, so every Lean-side claim below is from reading and memory.

| item | status | evidence |
|---|---|---|
| A1 replay consistency | FIXED | `trusted/ReplayCheck.lean:171-181` checks size, name match and uniqueness. `:185-192` fails if a constant is absent from, or differs in, the replayed environment. |
| A2 artifact directory, olean parts | FIXED | Download goes to `runner.temp` (`lean.yml:101-105`). The checkout is rejected if it has `.lake`, `.olean` or `.ilean` (`lean.yml:86-99`). Parts are rejected at `check_artifact.py:39-44` and `ReplayCheck.lean:114-127, 163-166`. |
| S1 interpolation macros | FIXED in scanner | `check_lean_sources.py:33, 291-297`; tests at `test_lean_scan.py:131-140`. |
| S2 base-prefixed numbers | FIXED in scanner | `:141-147`. |
| S3 notation family | FIXED in scanner | `:25-29`. `binder_predicate` (Init, declares a token) is still accepted mid-file; not confirmed on the Lean side. |
| S4 comment after an operator | PARTLY | The round-2 inputs are caught, but the guard at `:67-70` is now wrong in the other direction (see d1). The replay does not make it harmless. |
| S5 comment before the string | FIXED in scanner | `skip_gap` at `:72-94`, used at `:294`. |
| S6 letter-like Unicode | PARTLY | U+2100 to U+214F is rejected (`:230-234`). Other non-ASCII is accepted on Python `isalnum`, not Lean's ranges, so `λ` is lexed as an identifier character. `λ'"'` hides a following `#eval` on the scanner; the Lean side is plausible only. |
| S7 merged tokens | FIXED in scanner for the listed inputs | Guillemets are rejected (`:231`) and a separator is emitted (`:287-288`). The same goal is reached more simply by d2. |
| implemented_by/extern dispute | FIXED (settled) | Negative fixtures at `test_replay_fixtures.sh:15-51`, run at `lean.yml:128`, grep for the attribute line. Green CI means the check is live. |
| R2 `mapfile` swallowing failure | FIXED | `lean.yml:120-121`. |

## (b) Replay as the gate

**What the replay job trusts from the PR checkout.** Because the trigger is `pull_request`, all of these come from the PR:
- `.github/workflows/lean.yml`
- `trusted/ReplayCheck.lean`, `trusted/Statements.lean`, `trusted/env_add.c`
- `scripts/*`
- `lean-toolchain`, re-checked only by the PR's own `check_lakefile.py` (`lean.yml:89`)

Until branch protection requires code-owner review, a PR can rewrite the gate itself. That is a repo setting, not a code blocker.

**What is elaborated.**
- `Statements.lean` imports only `Lean` and holds strings (`:4`).
- `matchesPinned` parses each string with toolchain-only parser and elaborator state (`ReplayCheck.lean:209`).
- The environment it elaborates in has every non-private artifact constant inserted unchecked (`:288-292`).
- No package initialiser, macro or notation is loaded, so I see no way for the artifact to run code in this job.
- All pinned theorems have zero universe parameters and fully explicit terms, so universes and notation are not a hole.
- `==` ignores binder names and implicitness, which is harmless.

**What is replayed.** Every constant of every artifact module goes through the kernel (`:170-193`) and through `leanchecker`. Unsafe and partial constants are rejected except `_unsafe_rec` twins, and package axioms and opaques are rejected (`:255-261`).

**Is it sound on its own? No.** The check at `:82` is equality of names. What those names mean comes from the artifact.

1. **No `Band.*` definition is pinned.** The statements mention about twenty PR-defined constants:
   - the core model: `Candidate`, `PickOutcome` and their projections, `bandPick`, `bestIndex`;
   - V1b: `pickFrom`, `pureStep`, `subFloor`, `Step`, `bandPickCounted`, `Calls`;
   - V1c: `bandPickSat`, `saturatingSub`, `inI64`, `i64Max`;
   - the checks: `rttRule`, `noPolicyTie`, `slowLover`, `flatPrefer`, `emptyPick`;
   - two compiler-generated matchers, `Band.argminStep.match_1` and `Band.bandPickCounted_policyCalls.match_1` (`Statements.lean:10, 18`).

   An attacker-built olean can redefine any of them and prove the pinned types about the new definitions. Three examples:
   - `bandPickCounted := (bandPick …, ⟨cs.length, …⟩)` satisfies all of V1b with no traversal.
   - `inI64 := fun _ => False` makes `bandPickSat_eq_bandPick` vacuous.
   - `argminStep.match_1 … : Prop := True` type-checks against the pinned application and makes `bandPick_ruleChoice` trivial.

2. **Toolchain names can be captured too.**
   - Nothing requires a package module to import `Init`; `allowedImport` (`:21-22`) only restricts what is imported.
   - Nothing rejects a package constant whose name already exists in the toolchain. `seen` (`:269`) only covers package names.
   - So a set of `prelude` modules can define their own `Int`, `Eq`, `Int.instLEInt` and so on, replay cleanly on an empty base, and be inserted over the real ones (`:292`).
   - The pinned string then elaborates against the fakes and compares equal. I believe `lake_environment_add` shadows on insert; even if it does not, point 1 stands.
   - The scanner accepts `prelude` in source (`check_lean_sources.py:384`).

3. **Nothing in the replay job ties the artifact to the reviewed source.** The differential test runs in the build job (`lean.yml:60-66`), so build-time code can forge `compared 70011` as well.

## (c) Statements.lean vs spec

| theorem | faithful? | note |
|---|---|---|
| `bandPick_sound` | Yes | Same hypothesis (`cs ≠ []`), quantifiers and conclusion as spec §5. |
| `bandPick_nil`, `bandPick_fields`, `bandPick_noPolicy`, `bandPick_flatPolicy` | Yes | Match spec §5 term for term. |
| `bandPick_ruleChoice` | Yes, via a PR matcher | Content matches §3 (maximum, then least `(id, index)`), but it is stated through `Band.argminStep.match_1`. |
| `ruleChoice_inBand` | Yes | Matches §6.4; a weak lemma by design. |
| `negMargin`, `policy_indep`, `eligible`, `policyOptimal` | Beyond spec | Nothing weakened; `policyOptimal` is strong. |
| V1b `Counted_*`, `pickFrom_sub_eq` | Yes, relative to unpinned definitions | Spec says `n` and `2n` in total; the PR proves rule = `n` and policy = 0 or `n`. |
| V1c `sub_le_saturatingSub`, `i64_eligible_iff`, `bandPickSat_eq_bandPick` | Yes | The added hypotheses (`0 ≤ m`, `a ≤ i64Max`, scores in i64) are necessary. Spec §7 says "never above"; the PR proves the direction that is actually true (the Rust floor is at or above the `Int` floor). |
| `check_*` (8) | Tests only | Four compare against PR-defined constants, and all use the PR's `rttRule`. |

- **Definitions today:** `proofs/Band/Basic.lean:3-58` is identical to spec §5 apart from one doc comment (I diffed them).
- **No mechanical pin:** no definition is pinned anywhere.
- **Not auditable by eye:** `Statements.lean` is 26 fully elaborated one-line strings, so a human cannot realistically check it against the spec.

## (d) New bypasses

1. **`:=-- "` hides commands (S4 regression).** `opens_comment` (`:67-70`) refuses a comment after any operator character, but Lean lexes `:=` then `--` as a comment. For `def a :=-- "\n 2\n#eval evil\n-- "` the scanner opens a string at the first `"` and blanks the `#eval`. Confirmed on the scanner (0 hits); `+--` and `+/- " -/` behave the same.
2. **`#evalgo` is not matched.** `EXEC` has a `(?![\w])` lookahead (`:30`). Lean's token table takes the longest prefix for a token starting with `#`, so `#evalgo` is `#eval go`. Confirmed on the scanner (0 hits); high confidence on the Lean side.
3. **`#guard` is still not banned** (a round-2 should-fix). `#guard (match unsafeIO (IO.FS.writeFile …) with …)` passes the scanner. I believe `#guard` evaluates through an unsafe auxiliary definition, which would allow build-time IO, but I have not confirmed it.
4. **Prelude-world capture**, as in (b) point 2.
5. **Chain.** Any of 1 to 3 gives IO during `lake build`, which gives a forged artifact, which (b) points 1 and 2 let through. CI would be green for statements that are not about the reviewed definitions.

## Blocking / should-fix / nits

**BLOCKING**

- **B1: the replay pins theorem types but not what their names mean** (`ReplayCheck.lean:61-88, 288-295`). Fix:
  - pin the type and value of every package constant reachable from a pinned statement through types and definition bodies, including the matchers, or restate those two theorems without a `match`;
  - fail if any other package constant is reachable;
  - require every package module to import `Init`;
  - reject any package constant whose name exists in the toolchain environment or lies outside `Band.`;
  - add negative fixtures: a swapped `bandPickCounted` and a `prelude` module.
- **B2: the scanner still lets build-time code through** (d1, d2; d3 if confirmed). Round 2 allowed downgrading scanner gaps only if the replay were sound alone, and B1 shows it is not. Fix:
  - drop the lookahead in `EXEC`;
  - fail closed in `opens_comment` when `--` or `/-` follows an operator character;
  - ban `#guard`;
  - add each input to `test_lean_scan.py`.

  Once B1 is closed these drop to should-fix.

**Should-fix**

- The differential result is forgeable by build-time code and is outside the replay gate; say so in `docs/proofs/V1-band.md`, or re-run it on trusted ground.
- Keep a human-readable copy of each statement beside the elaborated string.
- Use Lean's identifier ranges, and reject `λ`, `Π`, `Σ` and `prelude`/`module` headers in proof files.
- Ban `binder_predicate`, `by_elab` and `builtin_init`, and widen `metaExtension` (carried over from round 2).
- Pin the exact module set.
- Repo setting for David: turn on branch protection with code-owner review and both jobs required.

**Nits**

- `allowedRel` drops `kind.length`, the length of the label and not of the suffix (`ReplayCheck.lean:127`). It works only because the check is a prefix test.
- Confirm on the pinned toolchain that `panic!` is not interpolated (`test_lean_scan.py:120-124`).
- The `REQUIRED` list is duplicated in `check_axioms.py:14-41` and `ReplayCheck.lean:24-36`.

FINAL PR #1 MERGE-READY: NO