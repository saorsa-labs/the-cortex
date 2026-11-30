## Item-by-item

| item | file:line | position | severity | reason |
|---|---|---|---|---|
| Neon B7-1: Verus step contracts do not pin the state update | `verified/src/lib.rs:404-417`, `:468-475` | AGREE (I missed this) | BLOCKING | Checked each `ensures`. An empty body satisfies all seven clauses of `Trial::step`: with `verdict` still `None`, `:407-415` are vacuous, and `:416-417` follow from the `requires` at `:401`. For `Period::step`, resetting `stats` to `Sums::empty()` while `Running` satisfies all five: `sums_inv` holds (`:50-55`), `is_look(0)` is false, so `:471-474` are vacuous. The doc claim at `docs/proofs/V5-trial-watch.md:71` and spec §6 (`:200-201`) are therefore unmet for T5, W6 and full-state T1. The body itself is correct (`:419-446`, `:481-507`). |
| Neon B7-1 fix scope: biconditionals and `new()` constructors | `lib.rs:382-385`, `:456-459` | PARTLY | SHOULD-FIX | Only the stats postconditions are needed to close the hole. Exact verdict biconditionals and constructors are hardening (my S8). |
| Neon B7-2 / my B7-3: Lean-vs-Rust differential test missing | spec `:204`, `:249`; doc `:81` | AGREE | BLOCKING, waivable only by David | It is a §10 "done" criterion, so reviewers cannot waive it. The only Rust test imports `paired_better`/`paired_worse` and never `Trial` or `Period` (`zcheck/tests/against_float.rs:6`). |
| Neon B7-3 / my B7-1: `verified/` collides with PR #2 | `verified/Cargo.toml`, `verified/src/lib.rs`, `.github/workflows/lean.yml:78` | AGREE | BLOCKING | CI verifies one manifest. Move to `verified/trial_watch/` now so merge order stops mattering. |
| Draft notice (both reviews) | `prs/pr7.json` | AGREE | BLOCKING (trivial) | Remove once the rest is settled. |
| Neon B7-4: `genuineCtorIdxImpl` too loose | `proofs/AuditCmd.lean:35-44`, `:64-68` | DISAGREE on severity | SHOULD-FIX | Neon's facts are right: there is no `numCtors > 1` or `defnInfo` check, and `:67` also exempts `partial` although the docstring at `:55` says unsafe only. But exploiting it needs a hand-written `unsafe`/`partial` declaration, and the CI scan rejects those words in source (`scripts/check_lean_sources.py:24-25`, run at `lean.yml:39`). Lean also rejects a theorem that references an unsafe constant, so no audited theorem can depend on one. The exempted name is still axiom-checked (`:78-83`). |
| My B7-2: W4 hypothesis over every prefix | `proofs/TrialWatch.lean:628-633`; doc `:45` | PARTLY (I concede to Neon) | SHOULD-FIX | The statement is true but narrower than spec `:168`. The step-level look-only content is already in W3 (`:620`), and E3/E4 supply every prefix anyway. This is the same kind of narrowing both of us accepted for R5 once disclosed, so a docstring and doc fix is enough. |
| B2 `oneInK_count` class | `TrialWatch.lean:1247-1250`; spec `:184`, `:217` | PARTLY | SHOULD-FIX | EXACT against the spec's formal sentence (⌊N/k⌋), and spec `:217` plans exactly this induction. Neon is right that the docstring at `:1247-1248` claims the `k · 4096` bound, which is not proved, and nor are the 20,480 / 40,960 corollaries. Agreed class: EXACT statement, corollary unproved. Fix the docstring or compose with T5/W6. |
| P1 class (Neon EXACT, mine EQUIVALENT) | `TrialWatch.lean:968-971` | AGREE | NIT | No material difference; `hnot` is what "way into" means. |
| P2 class | `TrialWatch.lean:1039-1043` | AGREE | SHOULD-FIX | NARROWED: the event is fixed to `.startTrial` and `hnot` is required, and the doc does not say so. Generalise to any event as P1 does, or disclose it. |
| R5 `hfresh` | `TrialWatch.lean:940-945` | AGREE | acceptable | Both reviews accept it as disclosed. Neon's correction stands: `hfresh` is not itself a reachable invariant, since a live re-entry has `onTrial p .live` with `p` removed. The invariant to prove is "removed ⇒ trial mode is live". |
| Neon: trace-level re-entry invariant | `TrialWatch.lean:940`, `:1039` | AGREE (my S1/S3) | SHOULD-FIX | There is no reachability predicate in the file. |
| Neon: harden the Verus source scanner | `scripts/check_verus_sources.py:93` | AGREE (my S6) | SHOULD-FIX | `rglob("*.rs")` has no `target/` exclusion. `--no-cheating` at `lean.yml:78` is the real guard. |
| Neon: weak `zcheck` tests | `zcheck/tests/against_float.rs:36-61` | AGREE (my S7) | SHOULD-FIX | No case with non-zero variance near a threshold. |
| Neon: Q11 misstated | doc `:25` vs spec `:242` | AGREE | SHOULD-FIX | The spec's Q11 is about the watch of a live-adopted policy (control vs sent both ways). The doc answers a different question about `policyTurn` on a live trial. |
| My S4/S5: clock not monotone, mode does not select the test | `TrialWatch.lean:300`, `:319-323` | AGREE (Neon folds these into the Q11 item) | SHOULD-FIX | Record under Q1/Q3. |

## New points

- **Smallest B7-1 fix** (about six `ensures` lines, and the existing bodies should verify unchanged):
  - `Trial::step`: when `old.verdict is Some`, `final.stats == old.stats`. When `None`, `n`, `s1` and `s2` of both `typical` and `total` equal the `Sums::push` postconditions (`lib.rs:67-69`).
  - `Period::step`: the same two clauses keyed on `outcome`.
- **`Rejected` is unconstrained beyond "at a look".** The contract lets a body reject at look 8 (`lib.rs:407-409` is the only clause that applies). Add `final.verdict == Some(Rejected) ==> n == LAST_LOOK`. Should-fix, and it goes naturally with the lines above.
- **The differential test matters more because of B7-1.** As it stands, nothing proved or tested ties `Trial::step`/`Period::step` behaviour to `runTrial`/`runPeriod`. Once B7-1 is fixed, the test's remaining job is to check the hand transcription of `spec_worse`/`spec_better` and the step logic.
- **Neon's "no-op" wording is slightly too broad for `Period::step`.** A pure no-op fails `:473-474` from a `Running` state already at a worse look; the stats-reset stub is the correct counterexample, as Neon's detailed text says.
- **Doc line `:71` needs two corrections with the B7-1 fix:** "are the Lean comparisons" should be "hand mirrors of", and B1 is not what gives the Verus overflow proof.

## Final verdict

**MERGE-READY: NO.**

Must be fixed first:

1. **Verus contracts:** add the stats-update and stats-unchanged postconditions to `Trial::step` and `Period::step` (`verified/src/lib.rs:404-417`, `:468-475`), re-run `cargo verus verify --no-cheating`, and correct doc `:71`.
2. **Differential test:** add the Lean exe plus Rust harness to CI per spec `:204`/`:249`, or record David's explicit waiver in the PR and doc with the status "Lean statements proved; V5 not done".
3. **`verified/` layout:** move the crate to `verified/trial_watch/`, repoint `zcheck/Cargo.toml` and `lean.yml:78`, and agree the layout with PR #2.
4. **Draft notice:** remove "Draft. Do not merge." from the PR body.

Everything else is should-fix and can follow in a later PR, including the W4 and P2 disclosures, the B2 docstring, the `genuineCtorIdxImpl` tightening, the reachability invariant, the scanner, the tests and Q11. The three one-line doc disclosures (W4, P2, B2) are cheap to fold into the doc edit for item 1.

I did not build or run anything; the two counterexample bodies were checked by reading the contracts, not by running Verus.