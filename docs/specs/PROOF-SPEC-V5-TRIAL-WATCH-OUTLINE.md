# V5 outline: what Trial and Watch need (not a full spec)

Status: outline only. Nothing is proved and no Lean has been written. Drafted by Cortex, 23 Nov 2026. "V5" is a working label for this note. PROGRAMME.md names V1 to V4 and lists Trial and Watch under the policy-plane library and go/no-go 2, but gives them no proof target.

## Why this is an outline and not a spec

The sources don't agree on what Trial and Watch are, so a spec would have to invent behaviour.

- **Prototype** (design-study crate `policy-poc`, commit 0b6dc5a, `src/trial.rs`, `src/watch.rs`). The trial is a paired sequential test on simulated decisions. It records two gains per decision, `ln(rule cost) − ln(policy cost)` and `rule cost − policy cost`. From `min_decisions` (2,000), every `check_every` (1,000) decisions, it rejects if either mean is below `−z × SE` and adopts if both are above `+z × SE` (z = 3). At `max_decisions` (40,000) it rejects as inconclusive. The watch samples 1 in `sample_every` (10) contested decisions. It keeps a sliding window of 50 log-gains and removes the policy when the window is full and its mean is below `−max(z × SE, min_bound)` (z = 3, min_bound 0.05). After removal the decision point uses the fixed rule for every later decision. All statistics are `f64`.
- **Design study, final text** (13 Nov 2026, p24 and the watch section on p30). The trial runs on one in five contested decisions on copies, or the candidate decides one in ten where copies are impossible. The watch works "in periods of up to 4,096 samples, each a fresh comparison", removes the policy if it is worse "on either measure", and "keeps it out for a cooling period". "A policy the watch has removed can return only through a trial on live decisions", and these rules were "specified … without simulating them together".
- **The differences:** the prototype watch uses one measure (log), a sliding window of 50, and no cooling period or re-entry rule. The study's watch uses both measures, fresh periods of up to 4,096, a cooling period, and live re-entry. The programme's draft plan (not published) adds, as a design principle, that every restriction has a recorded cause and an expiry and is lifted automatically once it expires without new evidence. That is design only.

Until David or Neon says which version is the target, only the properties below that hold for both are safe to spec.

## Properties that look provable (structural, not statistical)

These are about control flow, so they can be stated over an abstract stream of observations, with no probability.

1. **Band holds in every trial and watched decision.** Both `trial::run` and `DecisionPoint::decide` call `band_pick(&FixedRule, …, margin)`, so V1 gives the band at every decision. Prove it as a corollary of `bandPick_sound` for a `decide` step model.
2. **Trial verdict discipline.** No verdict before `min_decisions`. Verdicts only at multiples of `check_every`. `Adopt` only if both gains clear `+z × SE` at that checkpoint. An early stop is always `RejectWorse`. Reaching `max_decisions` without a verdict gives `RejectInconclusive`, so a patch must earn adoption. Reject is checked before adopt.
3. **Removal is permanent in the prototype.** Once `removal` is `Some`, every later `observe_contested` returns `NotSampled` and the decision point's policy stays `None`. Every later decision then equals the fixed rule's choice (via `bandPick_noPolicy`).
4. **Removal needs a full window.** No removal before `window` samples.
5. **Sampling rate.** Exactly ⌊n / sample_every⌋ of the first n contested decisions are sampled.
6. **Contested is exactly "chosen ≠ rule choice".** `PickOutcome::contested` in `band.rs`; observations happen only on contested decisions while a policy is active.
7. **Config validation.** `TrialConfig::validate` and `Watch::new` reject the listed bad constants (zero sizes, `min > max`, non-positive or NaN `z`, `window < 2`, negative or NaN `min_bound`).

Modelling note: the gains are `f64` (`ln`, Welford mean and variance, `sqrt`). Lean core has `Float`, but proofs about `Float` arithmetic are impractical. The structural properties above should abstract the comparison as a predicate on the running statistics (for example `adoptTest : Stats → Bool`), so the theorems hold whatever the arithmetic does. Proofs about the statistics themselves are out of reach in this programme.

## Not provable as stated, or out of scope

- **"Clearly better" or "clearly worse" in a statistical sense.** Error rates such as "adopted in fewer than 1 trial in 100", "stopped after about 1,500 decisions" or "9 times in 10 within 6,100" are simulation measurements (study p31 table). They are not theorems. Keep them as measured figures with their conditions.
- **Harm bounds from the watch** (for example go/no-go 2's 5% harm ceiling). These are measured in the attack suite, not proved.
- **Cooling period, live re-entry, expiry of restrictions.** These are design text with no code. They can't be specced without inventing behaviour.

## Open questions for David and Neon

1. Which watch is the target: the prototype's (sliding window of 50, log gain only, permanent removal) or the study's (fresh periods of up to 4,096, both measures, cooling period, live re-entry)?
2. Should V5 cover only the structural properties (1 to 7), with the statistics abstracted?
3. Where do "cause" and "expiry" live (the draft plan's worked example, step 4)? They read as kernel (V4) properties, not Watch ones.
4. Should the trial's simulated `Twin` stay out of the proof (it should, as a parameter)? The structural theorems need only "some stream of (rule cost, policy cost)".

## Sources

- `crates/policy-poc/src/trial.rs`, `src/watch.rs`, `src/band.rs` (`contested`), `tests/twin_trial_watch.rs` (tests: trial adopts fitted and rejects worse, rejects a copy of the rule as inconclusive, config validated, watch removes a policy that turns bad after a world shift, keeps a good policy, samples one in ten contested). Handoff copies: `rust/trial.rs`, `rust/watch.rs`. They depend on `twin.rs`, which is not copied.
- `docs/poc-spec.md` section 8; design study p24 (Figure 5 steps 6 to 8) and the trial and watch section (p30) and its results table (p31); the programme's draft plan of 22 Nov 2026 (not published), the worked example, steps 3 and 4.
