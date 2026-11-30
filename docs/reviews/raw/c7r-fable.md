**MERGE: NO**

One new blocker, and it is independent of the rebase. Four of the five earlier blockers and the `PeriodEnd` dispute are closed; W4 is closed on Fable's terms only, with a residual gap for split tests.

I could not run Lean or Verus locally (neither is installed), so the Lean and Verus findings are from reading the sources and the gate code. The stream coverage figures come from a Python transcription of the paired rule run over `tests/gen_tw_streams.py`.

## Blocking

**B7-6: no V5 theorem is required or pinned by the replay gate, and the doc and PR body say otherwise.**
- `trusted/required.txt`, `trusted/Statements.lean` and `trusted/Spec.lean` are untouched by this PR; none contains a `TrialWatch` name.
- `ReplayCheck.lean:323-324` pins only `expectedStatements`, and `:495-501` requires only names from `required.txt`. Both are still the 26 Band entries.
- `sawRoot` covers only the Band olean (`:492-494`), so nothing in the replay job requires `TrialWatch.olean` to be in the artifact.
- Effect: deleting `runPeriod_bounded`, restating any of the 26 as something trivial, or changing `trialStep` or `looks` leaves the kernel-replay job green. The theorems are replayed and axiom-audited today only because they happen to be present.
- `docs/proofs/V5-trial-watch.md:63` says "The audit requires them as well as the theorems above". The PR body says the audit also requires the `Lawful` lemmas and the reachability theorems. Both statements are false at this head.
- Fix:
  - add the 26 theorems, the three `Lawful` lemmas and the reachable-R5 lemmas to `required.txt` and `Statements.lean`;
  - pin the model definitions the way Band's are pinned in `Spec.lean`;
  - require the `TrialWatch` olean;
  - add a replay fixture (`scripts/test_replay_fixtures.sh` has no TrialWatch case).
- If the pin is deferred, the doc, README and PR body must say V5 is "replayed, not pinned". This does not hinge on any of Q1–Q12.

## Q1. Earlier blockers

| Item | Status | Evidence |
|---|---|---|
| B7-1 state update | Closed | `verified-trial/src/lib.rs:404-427` and `:478-499` |
| `PeriodEnd` dispute | Closed | `lib.rs:494-495` |
| B7-2 differential test | Closed, with a coverage gap | `lean.yml:92-99` |
| B7-3 crate collision | Closed | `verified-trial/`, `zcheck/Cargo.toml` |
| B7-4 draft text | Closed | PR body; `isDraft` is false |
| B7-5 / W4 | Doc matches theorem; not fully "counted" | `TrialWatch.lean:628-636`, doc `:45` |

- **B7-1.** No `ensures` admits an empty body or a wrong update.
  - Terminal state: verdict and stats are unchanged (`:406-407`, `:480-481`).
  - Running state: all six sum fields are pinned exactly, and every verdict or outcome variant has a biconditional, so the result is fully determined.
  - `Rejected` holds only at `LAST_LOOK` (`:424-426`). The contracts match `trialStep` and `periodStep` case by case.
- **B7-2.** The test exists and runs in CI, but it never reaches `Rejected`, `PeriodEnd`, or any look past 128.
  - The 47 streams give: trial adopted 2, stopped 17, none 28; period removed 17, running 30.
  - The `[(1, -1)] * 4096` stream, presumably meant to reach the last look, stops at sample 8 because the typical measure is worse with zero variance.
  - SHOULD-FIX: add `[(1, -1), (-1, 1)] * 2048` (the sums are zero at every look, so it gives rejected and periodEnd at 4,096), plus a late adopt and a late stop.
- **W4.** The hypothesis is "count is a look and ready → quiet", and the docstring and doc row say exactly that, so the claim no longer exceeds the theorem.
  - It is not restricted to counted samples. For `splitWatchTest`, policy-arm samples arriving while the control count sits at 8 are still covered by `hc`, although `periodStep` takes no look there.
  - For the paired test it is exact. This satisfies Fable's condition; Neon's needs `T.counts xs[k-1] = true` added as a premise.
  - SHOULD-FIX, since the theorem is sound and honestly described. The author's phrase "counted, ready looks" is slightly wider than what was done.

## Q2. Statements

- All 26 spec IDs are present and non-vacuous. The W4 premise is satisfiable, and E3 and E4 discharge it without using the look and ready hypotheses.
- Reachable R5 is real. `Reachable` (`:1288`) is the closure of `Point.origin` under every `pointStep` event, and `removedOnTrialLive` is proved inductive. `pointStep_reentry_live_reachable` (`:1383`) has no freshness hypothesis.
- P2's narrowing is now disclosed (docstring at `:1054-1059`, doc `:55`).
- None of this is pinned; see B7-6.
- NIT: the B2 docstring (`:1268`) still claims the `k·4096` bound, and `_hk` is unused.
- NIT: a stale `-- fix:` comment and an unused `hcount` at `:787-790`.
- SHOULD-FIX, carried over: Q11 in the doc still answers the live-trial question, where the spec asks about the watch of a live-adopted policy. That one is David's (Q11).

## Q3. Trusted edits

- **Syntax kinds: acceptable.** The additions are tactics and terms (`grind`, `simp_all`, `calc`, `let rec`, `try`, `inductive`, `ctor`) that the kernel still checks. `Term.attributes`, `unsafe` and `set_option` remain absent, so `let rec` and `inductive` cannot carry attributes. NIT: a stray blank line at `syntax-kinds.txt:5`; the parser skips it.
- **`implemented_by` relaxation (`ReplayCheck.lean:197-200, 389-427, 432`): SHOULD-FIX.**
  - `compilerCtorIdx` is a suffix match on the name. Any package constant ending in `ctorIdx` may carry `implemented_by` and be unsafe, in any number, while the doc says "that one unsafe definition".
  - Tighten it to `T.ctorIdx` and `T.ctorIdx._impl`, where `T` is an inductive in the same module and the target is exactly that `_impl`.
  - The risk to proofs is low: safe theorems cannot use unsafe constants, and `implemented_by` affects only the test executables.
- **Duplicate `main` (`:446-451`): fine.** Only the exact name is exempt, and its axioms are still checked.
- **Replay coverage.** `TrialWatch` and `TrialWatchDiff` are replayed and audited when they are in the artifact; their presence is not enforced (B7-6).
- NIT: `TrialWatch/` and `TrialWatch.*` are allowed although no submodules exist.

## Q4. Gates and rebase

- No existing Band gate is weakened: `required.txt`, `Statements.lean`, `Spec.lean` and `check_axioms.py` are unchanged.
- **Verus scan (`check_verus_sources.py`): SHOULD-FIX.** It is a second layer behind `--no-cheating`, but it has three holes:
  - raw strings are not handled, so `r#"\"#; assume(false); ""` hides the `assume`;
  - the `#[verifier(external_body)]` parenthesised form is not matched;
  - `axiom fn` is not matched.
- NIT: the job-wide Rust bump from 1.83.0 to 1.99.1 also changes the toolchain for `reference/`.
- NIT: `expect` in `verified-trial/driver/src/main.rs` (a test driver).
- **Rebase onto e2e4067:**
  - Take main's leanchecker loop (`mapfile`, `< /dev/null`, count check). This head still has the `while read` stdin gap, now with more modules after the first.
  - Re-add `TrialWatch`, `TrialWatchDiff` and `TrialWatch/` inside main's new `stemOf`/`emptySegment` form of `allowedRel`, so that `TrialWatch/.olean` is rejected.
  - Mirror the same in `check_artifact.py`, and extend main's new tests and fixtures to the new modules.
  - Rewrite the status paragraph in `V1-band.md` on top of main's text.

## Blocking issues

1. **B7-6:** the V5 theorems and model definitions are neither required nor pinned in the replay gate, and the doc (`:63`) and PR body claim that they are.
2. The conflict with main in `trusted/ReplayCheck.lean` and `docs/proofs/V1-band.md` needs a rebase, as already known.
