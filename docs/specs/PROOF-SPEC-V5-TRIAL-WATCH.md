# Proof spec V5: the design study's trial and watch

Status: spec only. Nothing here is proved. Drafted by Cortex, 23 Nov 2026. Replaces PROOF-SPEC-V5-TRIAL-WATCH-OUTLINE.md, which stays as the record of why the target had to be chosen.

Target: David chose the design study's watch (23 Nov 2026), so this spec follows the study's final rule and its simulation, not the Rust prototype in `policy-poc`.

What was checked on the box, 23 Nov 2026 (Lean 4.36.0, no Mathlib):
- `lean/TrialWatch.lean` (section 5) type-checks against the repo's `Band` library at branch `cursor/lean-band-v1-3f0a`, head 8f55d30, with `sorry` for every proof. The only messages are 26 "declaration uses `sorry`" warnings. That shows the statements are well-formed. It is not a proof.
- The exact integer z tests (section 4.3) were compared with the simulation's floating-point z on random integer samples. There were 800,000 comparisons, paired and split, stop and adopt, with 0 mismatches. That is a test, not a proof (`tests/exact_z_vs_float.py`).
- The Verus skeleton (`rust/trial_watch.rs`) has not been run. Verus isn't installed on the box.

V5 counts as proved only when the Lean checker accepts it in the repo's CI with no `sorry`, no `native_decide`, only the standard axioms, and a clean escape-hatch scan. The Verus part counts only when Verus accepts it with `--no-cheating`.

## 1. Sources

- The design study, final version, 13 Nov 2026: `docs/design-study-2026-11-13.pdf` in the design-study repo, commit `0b6dc5a`. Line numbers ("l.") are from `pdftotext -layout` of that PDF. Page numbers come from the PDF's own footers.
- The study's simulation of the final rule, experiment W8c: `research/prototypes/written_weights/exp_trials.py` (same commit). Its README is `research/prototypes/written_weights/README.md`. The independent review is `research/prototypes/third_check/findings.md`.
- The design-study architecture note: `docs/architecture.md`.
- The Rust prototype, `crates/policy-poc/src/trial.rs`, `src/watch.rs` and `src/band.rs`. It implements a **different** rule (section 3), so it is cited only for `contested` and as a contrast.
- The programme's draft plan of 22 Nov 2026 (not published). Steps 3 and 4 of its worked example are design only.
- Quoting: the study's footer and the simulation's header are not quoted. The handoff excerpt of `exp_trials.py` (`reference/exp_trials_excerpt.py`) is lines 29 to 141 only.

## 2. The definitions found

### 2.1 The trial

| Item | What the source says | Citation |
|---|---|---|
| Inputs | Only contested decisions, "the ones where the two would choose differently". Contested means `chosen != rule_choice`. | Study p30 l.1454–1455; `band.rs:40–42`; `exp_trials.py:188` (`m = pk != P.a`) |
| Two modes | **On copies**: on one contested decision in five, the user's message goes the fixed rule's way and a copy goes the policy's way, and the pair is compared. **Live**: where a decision can't be duplicated, the policy decides one contested decision in ten. | p30 l.1456–1461; p24 l.1141–1144; `exp_trials.py:166–170` (shares 0.20 twin, 0.10 split) |
| Copies are never sent on radio or metered links; there the trial decides one contested decision in ten, or doesn't run | | p45 l.2249–2250 |
| Looks | Sequential: "after 8, 16, 32 and so on up to 4,096 samples" | p30 l.1462; `exp_trials.py:29` |
| Measures | Two: the typical outcome (mean of the logarithm) and the total (mean of the raw outcome) | p30 l.1463; p55 l.2783–2784; `exp_trials.py:14–16` |
| Stop | "as soon as it is clearly worse on either", "at about the 1% level", that is z ≤ −2.33 on either measure | p30 l.1463–1464; p55 l.2785; `exp_trials.py:30, 57, 79` |
| Adopt | "only when it is clearly better on both, on at least 64 samples", "at about the 0.1% level", that is z ≥ 3.09 on both measures with n ≥ 64 | p30 l.1464; p55 l.2785–2786; `exp_trials.py:30–31, 58, 80` |
| Order | Stop is checked before adopt at each look | `exp_trials.py:57–58, 79–80` |
| No verdict | "rejected if neither happens" by the last look (p30); "left with no verdict otherwise" (p55). Same effect: not adopted. | p30 l.1464–1465; p55 l.2786; `exp_trials.py:17, 45` |
| Statistic, copies | Paired: d = log(policy outcome) − log(rule outcome) per pair (and the raw difference for the total); z = −mean / sqrt(var / n), population variance clamped at 1e-12 | `exp_trials.py:47–56` |
| Statistic, live | Two-sample: z = (mean_rule − mean_policy) / sqrt(var_p / n_p + var_r / n_r); looks count the policy's decisions; a look is skipped while the rule arm has fewer than 8 | `exp_trials.py:63–81` (skip at l.75) |
| One trial at a time at each decision point | | p31 l.1556 |
| Steps before the trial | Re-check, then shadow, "decides nothing yet" | p24 l.1138–1140 |

### 2.2 The watch

| Item | What the source says | Citation |
|---|---|---|
| Runs for as long as the policy runs | "Adoption does not end the comparison" | p30 l.1470–1471; p25 l.1149–1151 |
| Share | "One contested decision in ten still goes the fixed rule's way, or is sent both ways". The simulation also runs three in ten both ways. | p30 l.1470–1471; p45 l.2248–2249; `exp_trials.py:205–207` |
| Periods | "periods of up to 4,096 samples, each a fresh comparison, so a policy is always judged on recent evidence" | p30 l.1471–1472; p57 l.2922–2923 |
| Looks inside a period | The same looks as the trial (8 … 4,096), on the control samples | `exp_trials.py:109, 127` |
| Trigger | "If the policy is worse than the rule on either measure", z ≤ −2.33 on either | p30 l.1472–1473; `exp_trials.py:114, 131` |
| No minimum for removal | Unlike adoption, removal can happen at the first look (8) | `exp_trials.py:109–114` (no MIN_ADOPT) |
| Action | "the kernel removes it and keeps it out for a cooling period"; "removes it from that decision point" | p30 l.1473; p45 l.2264–2265 |
| Safe state | "Every written policy can be removed … what remains is the fixed protocol"; "the node goes back to the rule by itself" | p45 l.2258–2259; p25 l.1150–1151; `architecture.md:132` |
| Copies rule | "A policy adopted on copies is watched at least partly on live decisions" | p30 l.1474–1475 |
| Re-entry | "A policy the watch has removed can return only through a trial on live decisions" | p30 l.1475–1476 |
| Untested | These two rules were "specified … without simulating them together"; the README lists them as not simulated | p30 l.1474; README:164 |
| Margin | "It removes the policy and narrows the margin" when a node's margin turns out too wide | p45 l.2266–2267 |
| Period end in the simulation | The simulation runs one period only; with no removal, the run ends as "missed" | `exp_trials.py:105`; `findings.md:162` ("the text does not say what happens next") |

### 2.3 How a penalty is reversed

- The penalty is removal from one decision point plus a cooling period. The point uses the fixed rule meanwhile (p45 l.2264–2265, l.2258–2259).
- The study gives no rule that lifts the penalty by itself. When cooling ends, the policy can return "only through a trial on live decisions" (p30 l.1475–1476).
- The programme's draft plan (not published) sets two principles: every restriction has a recorded cause and an expiry, and is lifted automatically once it expires without new evidence; and any act that constrains an agent's sovereignty creates an obligation to restore the prior state once the cause ends. That is design only. For the policy the first conflicts with the study's live-trial rule. This spec follows the study, and reads the draft plan's restoration principle as applying to the decision point: when cooling ends, the point goes back exactly to its pre-trial state. Open question Q12.

### 2.4 Measured, not provable

These are simulation measurements. They are not theorems and must never be stated as proved:
- Removal times: "about 1,000 to 3,000 decisions … nine times in ten within 13,000" (p31 l.1491–1493).
- The mild-harm table (p31 l.1497–1504).
- Honest removals by mistake "in up to 6% of periods" (p31 l.1509).
- The adoption rates (p57 l.2912–2918).

## 3. Why not the Rust prototype

`policy-poc` implements another rule:
- the trial starts at 2,000 decisions, checks every 1,000, uses z = 3 and stops at 40,000 (`trial.rs:44–47`);
- the watch keeps a sliding window of 50 log-gains, uses one measure, has `min_bound` 0.05, and removes the policy for good (`watch.rs:39–42, 114–146`).

Proving the prototype would prove the wrong watch. The Verus part of V5 is therefore a contract for a **new** kernel module written to match the Lean model (section 6). The prototype is still useful as a test oracle for band and `contested` only.

## 4. Modelling choices

1. **Exact integers.** Outcomes come in as fixed-point integers. The logarithm for the typical measure is computed outside the model (Q7). All sums are `Int` and all counts are `Nat`.
2. **No square roots.** For c = num/den > 0, z ≤ −c ⇔ (mean > 0 and mean² ≥ c² · se²). Clearing denominators gives:
   - **paired worse:** `s1 > 0 ∧ num²·(n·s2 − s1²) ≤ den²·n·s1²`;
   - **paired better:** the same with `s1 < 0`;
   - **split worse:** with `diff = S_p·n_r − S_r·n_p`, `n_p, n_r > 0 ∧ diff > 0 ∧ num²·(n_r³·(n_p·S2_p − S_p²) + n_p³·(n_r·S2_r − S_r²)) ≤ den²·n_p·n_r·diff²`; better uses `diff < 0`.
   
   These match the simulation's float test, including the 1e-12 variance clamp when the variance is zero: then the test fires exactly on the sign of the mean. The two can differ only on exact ties at the threshold and on variances between 0 and 1e-12. Tested: 800,000 cases, 0 mismatches.
3. **Abstract test.** The trial and watch state machines are generic over a `Test` (empty, push, counts, count, ready, worse, better). There are three instances: `pairedTest`, `splitTrialTest` (looks count the policy arm) and `splitWatchTest` (looks count the control arm). Control-flow theorems hold for any lawful test, and the exact-test theorems are per instance.
4. **The sampler is outside the model.** The simulation samples at random (`exp_trials.py:42, 102`). The model takes the sampled stream as input. Bounds in contested decisions are proved only for deterministic one-in-k sampling (B2) and are otherwise stated in samples (Q8).
5. **Cooling** is a parameter `coolingLen` on an abstract clock (Q1). Cooling blocks the whole point (Q2).
6. **Mixing live and paired evidence** for policies adopted on copies is left abstract. The watch's test is a parameter, so a combined test can be plugged in once Q3 is answered.
7. **Not modelled:** margin narrowing (Q9), earning room (p31 l.1521–1529), yardsticks (p31 l.1530–1538), statistics.

## 5. Lean model and theorems

The full file is `lean/TrialWatch.lean` (handoff), 555 lines. It imports `Band.Basic` and `Band.Sound`.

### 5.1 Model (excerpt)

```lean
def looks : List Nat := [8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096]
def lastLook : Nat := 4096
def minAdopt : Nat := 64
def minOtherArm : Nat := 8          -- simulation only (Q6)
def zStop : Threshold := ⟨233, 100⟩
def zAdopt : Threshold := ⟨309, 100⟩

def lookVerdict (T : Test σ α) (s : σ) : Option Verdict :=
  if T.worse .typical s || T.worse .total s then some .stopped
  else if T.better .typical s && T.better .total s && decide (minAdopt ≤ T.count s) then
    some .adopted
  else none

def trialStep (T : Test σ α) (t : TrialState σ) (a : α) : TrialState σ :=
  match t.verdict with
  | some _ => t
  | none =>
    let s := T.push t.stats a
    let n := T.count s
    if T.counts a && looks.contains n then
      let v := if T.ready s then lookVerdict T s else none
      if n = lastLook then ⟨s, some (v.getD .rejected)⟩ else ⟨s, v⟩
    else ⟨s, none⟩

def periodStep (T : Test σ α) (w : PeriodState σ) (a : α) : PeriodState σ :=
  match w.outcome with
  | .removed => w
  | .periodEnd => w
  | .running =>
    let s := T.push w.stats a
    let n := T.count s
    if T.counts a && looks.contains n && T.ready s && watchFires T s then ⟨s, .removed⟩
    else if T.counts a && n = lastLook then ⟨s, .periodEnd⟩
    else ⟨s, .running⟩

inductive Phase (σt σw : Type)
  | fixedOnly
  | onTrial (p : PolicyId) (mode : TrialMode) (t : TrialState σt)
  | watched (p : PolicyId) (adoptedOn : TrialMode) (period : Nat) (w : PeriodState σw)
  | cooling (p : PolicyId) (untilTick : Nat)
```

`pointStep` handles three events: `sample`, `tick` and `startTrial`.
- On a trial that adopts, the point moves to `watched p m 0 fresh`; a stop or reject sends it back to `fixedOnly`.
- When a watch period removes the policy, the point moves to `cooling p (clock + coolingLen)` and records `p` in `removedEver`; when a period ends, the next one starts fresh.
- A tick at or past the cooling end goes back to `fixedOnly`.
- `startTrial p mode` works only from `fixedOnly`, and needs `mode = live` if `p ∈ removedEver`.

`pointDecide` gives the band pick with the policy when the policy has the turn (watched, or a live trial); otherwise it gives `bandPick rule none`.

### 5.2 Theorems and what they mean

| Id | Lean name | Plain English |
|---|---|---|
| W1 | `pointDecide_band` | Every decision, in every phase and whatever the sampler does, is inside the band (corollary of V1 `bandPick_sound`). |
| W2 | `pointDecide_rule_of_out` | With no policy installed, on a trial on copies, or in cooling, the point makes exactly the fixed rule's choice. |
| T1 | `trialStep_absorbing` | A verdict, once given, never changes. |
| T2 | `trialStep_verdict_at_look` | A verdict appears only on a counted sample that lands on a look (8, 16, …, 4,096). So nothing happens before 8 samples. |
| T3 | `trialStep_adopt_sound` | Adoption only if, at that look, the policy is better on both measures, worse on neither, has at least 64 samples, and the other arm is ready. |
| T4 | `trialStep_stop_sound` | A stop is always on evidence that the policy is worse on some measure. |
| T5 | `runTrial_bounded` | Every trial ends: after 4,096 counted samples it has a verdict. |
| T6 | `runTrial_count_le` | While a trial runs, its count is below 4,096. |
| W3 | `periodStep_removed_sound` | The watch removes a policy only at a look, with the other arm ready, when the policy is worse on some measure (no removal on anything else). |
| W4 | `runPeriod_no_fire_of_compliant` | Never fires on compliant behaviour: if no look shows z ≤ −2.33 on either measure, the policy stays. |
| W5 | `runPeriod_fires_by_look` | Fires in bounded time: if the evidence shows at the look reached by the k-th sample, the policy is removed by that sample. |
| W6 | `runPeriod_bounded` | Every period ends (removal or period end) within 4,096 counted samples. |
| W7 | `pointStep_period_fresh` | Each period is a fresh comparison: after a period ends without removal, the next starts from empty sums. |
| R1 | `pointStep_remove` | Removal puts the point into cooling for `coolingLen` and records the policy. |
| R2 | `pointDecide_cooling_eq_fixed` | Revert restores prior behaviour: in cooling, every decision equals what the point decided before any policy was installed. |
| R3 | `pointStep_cooling_holds` | Nothing but a tick at or past the end leaves cooling. |
| R4 | `pointStep_cooling_lifts` | A tick at or past the end restores the pre-trial phase, `fixedOnly`. |
| R5 | `pointStep_reentry_live` | A removed policy can start a trial only on live decisions. |
| P1 | `pointStep_watched_only_by_adopt` | Promotion is monotone: the only way into the watched phase is a trial that adopted on this sample, and the watch then starts at period 0 with fresh sums. |
| P2 | `pointStep_start_only_from_fixed` | One trial at a time: a trial starts only from the policy-free phase. |
| E1 | `pairedWorse_pos` | The paired test fires only when the sample mean is strictly worse for the policy. |
| E2 | `pairedWorse_not_better` | Worse and better exclude each other. |
| E3 | `paired_no_fire_of_never_worse` | If the policy is never worse than the rule on any paired sample, on either measure, the paired watch never fires. |
| E4 | `split_no_fire_of_separated` | If every policy-arm outcome is at most L and every rule-arm outcome at least L (per measure), the split watch never fires. |
| B1 | `sums_bound` | With inputs bounded by B, after n samples \|s1\| ≤ n·B and s2 ≤ n·B², so fixed-width arithmetic is exact. This feeds Verus. |
| B2 | `oneInK_count` | Deterministic one-in-k sampling gives ⌊N/k⌋ samples in N contested decisions. So a trial on copies (k = 5) ends within 20,480 contested decisions, and a live trial or a watch period (k = 10) within 40,960. |

Still needed: `Test.Lawful` lemmas for the three instances (`count_empty`, `count_push`).

"Bounded time per check" is covered three ways:
- each step touches a constant-size state (two or four `Sums`) and the 10-entry look table;
- B1 bounds the numbers;
- the Verus contract proves the Rust step is loop-free apart from the fixed table, and has no overflow.

## 6. Verus contract

The skeleton is `rust/trial_watch.rs` (handoff), not yet run. It covers the paired form; the split form follows the same pattern.

- Spec fns `spec_worse` / `spec_better` mirror `pairedWorse` / `pairedBetter` over `int`.
- `Sums::push`: `requires sums_inv, n < 4096, |x| ≤ B`; `ensures` the sums update exactly and `sums_inv` holds. With B = 10⁹: s1 ≤ 4.1·10¹² fits `i64`, s2 ≤ 4.1·10²¹ fits `i128`, and the largest product den²·n·s1² ≈ 6.9·10³⁴ fits `i128`.
- `paired_worse` / `paired_better`: `ensures r == spec_…`.
- `Trial::step`: ensures T1 to T6 as postconditions.
- `Period::step`: ensures absorption, W3, W5 and W6.
- Rules: `--no-cheating`; no `assume`, `external_body` or `admit`; the existing source scan applies.

The Lean–Rust link works as in V1: spec fns mirror the Lean definitions, plus a differential test (a test, not proof). That test runs random sample streams through `TrialWatch.runTrial` / `runPeriod` (a Lean exe) and through the Rust, and compares verdicts and the sample index of each verdict. A second differential test checks the exact tests against the simulation's float z (already run on the box; see the status lines at the top).

## 7. Proof approach

- **T1 to T6, W3 to W6:** induction on the sample list with `foldl`, generalised over the start state. The key lemma is `Lawful`: count goes up by exactly one per counted sample, so it passes through 4,096 and cannot skip a look.
  - T6 is the invariant "running ⇒ count < 4096"; T5 follows from it.
  - W5: a period end before sample k would need count 4,096 earlier, which makes count at k at least 4,097, not a look. A contradiction, so the earlier outcome is running or removed.
- **W1, W2, R2:** case split on the phase and on `turn`; each branch is `bandPick_sound` or `bandPick_noPolicy`.
- **R1, R3 to R5, P1, P2, W7:** unfold `pointStep`, then `cases` and `simp`.
- **E1, E2:** unfold; the sign conjuncts contradict.
- **E3:** the invariant `s1 ≤ 0` on both measures, then W4.
- **E4:** the invariant `S_p ≤ L·n_p` and `S_r ≥ L·n_r`, then `diff ≤ L·n_p·n_r − L·n_r·n_p = 0`. This is nonlinear `Int` arithmetic with no Mathlib: use core `Int.mul_le_mul_of_nonneg_right` and friends by hand, since `omega` cannot help.
- **B1:** induction with `Int.natAbs_add_le` and `Int.natAbs_mul`.
- **B2:** induction on N with `List.range_succ` and `Nat` mod/div lemmas.
- **Repo wiring:** add `[[lean_lib]] name = "TrialWatch"`, `srcDir = "proofs"` to `lakefile.toml` and to `defaultTargets`, and make sure the axiom audit walks the new module.

## 8. Risks

1. **The statistics are not proved.** The theorems say the watch fires when its z test does, and never otherwise. They do not say the test catches harm, and they don't bound false removals. The study measured honest removals in up to 6% of periods (p31 l.1509), and says harm under about 0.05% is invisible (p31 l.1506–1508). Never describe V5 as "the watch catches bad policies".
2. **Open design points** (Q1 to Q4, Q9) could change the state machine: cooling scope, live share for copies-adopted policies, the re-entry path, margin narrowing. The study itself says two rules were not simulated together (p30 l.1474).
3. **Trusted front end.** The fixed-point conversion and the logarithm are outside the proof (Q7).
4. **Sampler.** Random sampling, as in the simulation, gives no hard bound in decisions. Only deterministic sampling makes B2 apply (Q8).
5. **Overflow on the split trial.** The rule arm of a live trial is not bounded by 4,096 (about 9 per policy sample at one in ten). The i128 bound then needs a cap on that arm or wider integers.
6. **Float vs exact.** The models disagree only at exact ties and on variances below 1e-12. That is harmless for safety, but it means the simulation's figures are of a slightly different test.
7. **Effort.** E4 and B1 are nonlinear without Mathlib, so expect manual lemma work.

## 9. Open questions (for David)

- **Q1.** How long is the cooling period, and in what unit (decisions, samples or wall time)? The study says only "a cooling period" (p30 l.1473; p45 l.2264–2265).
- **Q2.** Does cooling block only the removed policy, or any trial at that decision point? The model blocks the point.
- **Q3.** For a policy adopted on copies, what share of the watch must be live, and how are live (split) and both-ways (paired) samples combined into one comparison? (p30 l.1474–1475)
- **Q4.** Does a removed policy go straight to a live trial after cooling, or through re-check and shadow first? Is there a limit on retries? (p31 l.1555–1557)
- **Q5.** Do later watch periods use the same thresholds and looks as the first? The study says "each a fresh comparison" (p30 l.1471–1472), but the simulation ran one period (`exp_trials.py:105`; `findings.md:162`). The model assumes yes, with fresh sums.
- **Q6.** Is the simulation's "8 samples on the other arm before a look" part of the rule? It is not in the study's text (`exp_trials.py:75, 130`).
- **Q7.** What is the kernel's number format for outcomes: the fixed-point scale, the input bound B, and who computes the logarithm?
- **Q8.** Is sampling random, as in the simulation (`exp_trials.py:42, 102`), or deterministic one-in-k? Should a trial have a cap in contested decisions, as the simulation's K = 4096/share × 1.25 + 64 does (`exp_trials.py:39, 99`)?
- **Q9.** "Removes the policy and narrows the margin" (p45 l.2266–2267): by how much, and is that in V5?
- **Q10.** Can a rejected (not removed) policy be re-tried at once on copies? The model allows it after a stop or reject.
- **Q11.** For a live-adopted policy, who chooses between control ("goes the fixed rule's way") and "sent both ways" (p30 l.1470–1471)? Copies are never sent on radio or metered links (p45 l.2249–2250).
- **Q12.** Confirm the reading that when cooling ends the decision point is restored, but the policy returns only by a live trial (the study, p30 l.1475–1476). The draft plan's principle that a restriction is lifted automatically on expiry would otherwise conflict.

## 10. Done means

- `proofs/TrialWatch.lean` with every theorem in 5.2 and the `Lawful` lemmas proved, accepted in CI. No `sorry` and no `native_decide`, standard axioms only, and the escape-hatch scan clean.
- The Verus `trial_watch.rs` accepted with `--no-cheating`.
- The Lean-versus-Rust differential test passes in CI (a test, not proof).
- Q1 to Q12 answered or recorded as model parameters.

## Handoff files

`/workspace/cortex-handoff/specs/v5/` (packed as `/workspace/cortex-handoff/specs-v5.tar.gz`):
- `PROOF-SPEC-V5-TRIAL-WATCH.md`: this spec.
- `lean/TrialWatch.lean`: the model and theorem statements, type-checked with `sorry`.
- `rust/trial_watch.rs`: the Verus contract skeleton, not run.
- `reference/exp_trials_excerpt.py`: simulation lines 29 to 141, verbatim.
- `tests/exact_z_vs_float.py`: the exact-versus-float test.
