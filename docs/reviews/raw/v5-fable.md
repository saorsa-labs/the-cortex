## Verdict

**MERGE-READY: NO.** All 26 spec IDs map to real theorems in `proofs/TrialWatch.lean` over the spec's model, with no `sorry`, `native_decide` or axioms in the source, and the three earlier findings are fixed. Four things block: the PR is self-labelled "Draft. Do not merge"; `verified/` collides add/add with PR #2; W4 is materially narrower than its spec and doc wording, undisclosed; and spec §10's Lean-versus-Rust differential test is absent (disclosed). R5's `hfresh` is acceptable. I did not build, so green CI is taken as reported. The handoff `lean/TrialWatch.lean` is not in the review bundle, so classes are against spec §5.1/§5.2 text.

## Spec map table

All 26 IDs are in the map and none is mismapped. The three `Lawful` lemmas exist (`TrialWatch.lean:344-357`).

| spec ID | Lean theorem (file:line) | class | note |
|---|---|---|---|
| W1 | `pointDecide_band` :409 | EXACT | `bandPick_sound` lifted over every phase and turn; needs `cs ≠ []`, as V1 does |
| W2 | `pointDecide_rule_of_out` :438 | EQUIVALENT | Hypotheses are "not watched, not live trial", which is exactly fixedOnly, copies trial, cooling |
| T1 | `trialStep_absorbing` :452 | EXACT | |
| T2 | `trialStep_verdict_at_look` :457 | EXACT | "Nothing before 8 samples" is not a separate theorem |
| T3 | `trialStep_adopt_sound` :466 | EXACT | |
| T4 | `trialStep_stop_sound` :477 | STRONGER | Also gives `ready` |
| T5 | `runTrial_bounded` :597 | EXACT | About `runTrial`, not the point machine (S1) |
| T6 | `runTrial_count_le` :608 | EXACT | Same |
| W3 | `periodStep_removed_sound` :620 | EXACT | |
| W4 | `runPeriod_no_fire_of_compliant` :630 | WEAKER/NARROWED | Requires no fire at every prefix, not only at looks (B7-2) |
| W5 | `runPeriod_fires_by_look` :762 | EXACT | Conclusion is on `xs.take k` |
| W6 | `runPeriod_bounded` :879 | EXACT | |
| W7 | `pointStep_period_fresh` :889 | EXACT | |
| R1 | `pointStep_remove` :898 | EXACT | No minimum-duration claim (S4) |
| R2 | `pointDecide_cooling_eq_fixed` :907 | EXACT | True by definition (`simp [pointDecide]`); that is the model |
| R3 | `pointStep_cooling_holds` :914 | EXACT | |
| R4 | `pointStep_cooling_lifts` :929 | EXACT | Phase only; `removedEver` persists, as intended |
| R5 | `pointStep_reentry_live` :940 | NARROWED (disclosed) | `hfresh`; see below |
| P1 | `pointStep_watched_only_by_adopt` :968 | EQUIVALENT | `hnot` (not already watching `p`) is what "way into" means |
| P2 | `pointStep_start_only_from_fixed` :1039 | NARROWED (undisclosed) | `hnot` at :1041 is the same hypothesis as R5's `hfresh` (S2) |
| E1 | `pairedWorse_pos` :1059 | EQUIVALENT | `0 < s1` (sum), which is mean > 0 for n > 0 |
| E2 | `pairedWorse_not_better` :1064 | STRONGER | Any two thresholds |
| E3 | `paired_no_fire_of_never_worse` :1071 | EXACT | Watch only, as in the spec |
| E4 | `split_no_fire_of_separated` :1109 | EXACT | One bound per measure (`Lt`, `Lr`) |
| B1 | `sums_bound` :1205 | EXACT | Not consumed by Verus, which re-proves its own bound |
| B2 | `oneInK_count` :1249 | EXACT | The 20,480 / 40,960 corollaries are not theorems; `_hk` unused |

## R5 / hfresh

- **What it assumes** (`TrialWatch.lean:943`): `∀ m t', pt.phase ≠ .onTrial p m t'`, i.e. the point is not already on a trial of `p`.
- **Why it is needed:** the unnarrowed statement is false for arbitrary `pt`. With `phase = onTrial p copies t` and `p ∈ removedEver`, `startTrial p copies` is a no-op (:329), so `hst` holds with `mode = copies`.
- **Is it discharged by the machine?** No such theorem exists. The file has no reachability predicate or invariant. The bad state is in fact unreachable from `(fixedOnly, [])`, because `removedEver` grows only in the watched-to-cooling step (:314-315) and a copies trial of a removed `p` is refused (:327). That invariant, `onTrial p copies _ → p ∉ removedEver`, is true but unproved.
- **Vacuous or corner?** Neither. Under `hfresh` the other phases make `hst` false, and the `fixedOnly` case is the only phase where `startTrial` does anything. So R5 is exactly "from `fixedOnly`, a removed policy cannot start a copies trial", which is the full content of the guard.
- **Disclosed?** Yes: PR body ("Statement kept narrower than the text"), `docs/proofs/V5-trial-watch.md` (same heading), and the docstring at :935-939.
- **Acceptable for merge:** yes, as a step lemma. Two unconditional strengthenings should follow (S3).

## Earlier findings: resolved?

1. **Spec theorems missing, no Band import: resolved.** `import Band.Basic` / `Band.Sound` (:1-2); W1 and W2 use `bandPick_sound` and `bandPick_noPolicy` (:416, :447); all 26 names are required by `scripts/check_axioms.py:41-69`.
2. **Total tally dropped: resolved.** `PairedStats.push` updates both sums (:90-91), `SplitStats.push` updates both per arm (:130-133), and `watchFires` is `typical || total` (:254-255). `periodStep_removed_of_fire` (:679) proves removal on either. Verus pushes both (`verified/src/lib.rs:488-489`) and `look_worse` reads both (:387-390).
3. **Trial never left trial state, verdict ignored: resolved in the definition.** Adopt goes to `watched p m 0 fresh` and stop/reject to `fixedOnly` (:306-309); `pointDecide` uses the policy only when watched or on a live trial (:338-342). Reject goes to `fixedOnly`, not cooling, per spec §5.1 and Q10. Only the converse (P1) is a theorem; the forward step is unproved (S1).

## Blocking

- **B7-1, `verified/Cargo.toml`, `verified/Cargo.lock`, `verified/src/lib.rs`, `.github/workflows/lean.yml:77`.** PR #2 (e9efa8c) creates the same three paths as crate `band_core`; this PR creates them as `trial_watch`. The add/add conflict on `lib.rs` is not mechanically resolvable, and CI's single `cargo verus verify --manifest-path verified/Cargo.toml` can verify only one crate. Fix: agree a layout (`verified/band_core/`, `verified/trial_watch/`, or a workspace), rebase the later PR, and run one verify step per crate. Also repoint `zcheck/Cargo.toml` (`path = "../verified"`).
- **B7-2, `proofs/TrialWatch.lean:631-632`.** W4 requires `watchFires … = false` for every prefix `k ≤ xs.length`, including non-look prefixes and unready states. For the paired test any positive first sample fires at n = 1 (variance term is 0, `pairedWorse` :96-99), so W4 says nothing about such streams even if every look is clean. The doc row ("If no prefix look is worse") and spec ("if no look shows…") claim more. Fix: restrict the hypothesis to prefixes where the last sample is counted, the count is in `looks`, and `ready` holds (W3 with `period_small` gives it); or disclose it as a second narrowed statement.
- **B7-3, spec §10 item 3.** The Lean-versus-Rust differential test is absent (doc "Tests", PR "Left undone"). The Verus spec functions match Lean only by inspection (`lib.rs:36-42` vs `TrialWatch.lean:96-105`; I read them and they agree). Fix: add the `runTrial`/`runPeriod` executable and comparison, or get David's explicit waiver and say "V5 Lean statements proved; V5 not done".
- **B7-4.** The PR body says "Draft. Do not merge." Remove it once the above are settled.

## Should-fix

- **S1, helper-level theorems.** T5, T6, W4–W6, E3 and E4 are about `runTrial`/`runPeriod`. Nothing proves that the state inside `onTrial`/`watched` of a reachable `Point` is that fold. Add a `Reachable` predicate and the linking lemma, plus forward lemmas: adopt ⇒ `watched`, stop/reject ⇒ `fixedOnly`.
- **S2, `TrialWatch.lean:1041`.** P2's `hnot` is the same narrowing as `hfresh` and is equally forced, but the doc lists only R5. Disclose it.
- **S3, R5 strengthening.** Add the hypothesis-free `p ∈ removedEver → mode ≠ .live → pointStep … (.startTrial p mode) = pt` (true in every phase), and the reachable invariant above.
- **S4, `TrialWatch.lean:319-323, 314`.** `tick now` sets `clock := now` with no monotonicity, and cooling ends at `pt.clock + coolingLen` using the last tick, which may be stale. `coolingLen = 0` is allowed. No theorem says cooling lasts any minimum. Record this under Q1 or add a monotone-clock assumption and a duration lemma.
- **S5, `TrialWatch.lean:300`.** `pointStep` takes one `Tt` and one `Tw` regardless of `mode`, and `adoptedOn` is carried but unused. So "live" is a label affecting only `pointDecide` and the R5 guard; nothing ties copies to `pairedTest` or live to `splitTrialTest`. This departs from the study's paired/split split, and Q3/Q4 only partly cover it.
- **S6, `scripts/check_verus_sources.py:20-30`.** The scan misses the `#[verifier(external_body)]` / `#[verifier(external)]` parenthesised forms, `axiom fn`, `unsafe`, and items outside `verus!{}`. Raw strings desynchronise the stripper (`r#"""#; assume(false); ""` hides the `assume`). The current `lib.rs` is clean: wholly inside `verus!` (:10-511), with no escapes. `--no-cheating` is the real guard; whether it covers every form above I could not confirm.
- **S7, tests.** `zcheck/tests/against_float.rs` has five cases, all zero-variance or zero-mean, so the inequality is never exercised near the threshold. `tests/exact_z_vs_float.py:11-26` tests a Python re-implementation, not the Lean or Rust code. The doc says it "repeats that comparison"; say plainly it is a third transcription.
- **S8, `verified/src/lib.rs:60-64, 398-403`.** All fields are `pub` and there are no verified constructors for `Trial`/`Period`. Unverified callers (zcheck already) can break `sums_inv` or the `±10^9` bound, and release builds then wrap silently. Add checked constructors or a clamping entry point; spec risk 5 (split-arm overflow) remains open.
- **S9, `proofs/AuditCmd.lean:35`.** `genuineCtorIdxImpl` accepts any `X.ctorIdx._impl` where `X` is a safe inductive. It does not check that `X` has more than one constructor or that the declaration is compiler-generated. Risk is low because `scripts/check_lean_sources.py:24` bans `unsafe` and `implemented_by` in source and the exempted declaration is still axiom-checked. Tighten with `numCtors > 1`.

## Nits

- Doc: "`spec_worse` and `spec_better` are the Lean comparisons" should read "hand-written mirrors of". "The bound B1 gives the overflow proof" is wrong, since Verus proves its own bound.
- Doc assumptions: all of Q1–Q12 are stated as assumptions in `docs/proofs/V5-trial-watch.md`, the PR body, and the file header (:10-14). Good.
- CI passes `--triggers-mode silent`; the README command omits it.
- `lib.rs:502-503` is a dead branch (4096 is a look).
- `check_axioms.py` pins names, not statements, so a later weakening of a theorem passes.
- No concrete witness that a total-only removal fires.
- No axioms, `native_decide`, `extern` or `implemented_by` in `TrialWatch.lean`. Only two kernel `decide`s (:360, :365) on closed facts.
- **Other PR #2 overlaps:** textual conflicts in `lean.yml` (both rename the job and append steps after line 63), `.gitignore`, `README.md` and `docs/proofs/V1-band.md` (same Status paragraph). `check_axioms.py` is changed by both in different places in `REQUIRED`. `scripts/check_verus_sources.py` and `verified/rust-toolchain.toml` are byte-identical in both. At e9efa8c PR #2 does not touch `AuditCmd.lean` or `lakefile.toml`, contrary to the brief.