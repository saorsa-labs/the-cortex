# Proof spec V1: Band soundness for band_pick

Status: spec only. Nothing here is proved. The Lean statements below were type-checked on the box with Lean 4.36.0 using `sorry` for every proof (23 Nov 2026). That shows the statements are well-formed. It is not a proof. V1 counts as proved only when the Lean checker accepts it in CI with no `sorry`.

## 1. Source

- The design-study repo (13 Nov 2026), commit `0b6dc5a`.
- Code: `crates/policy-poc/src/band.rs` (band_pick, best_index, Candidate, PickOutcome); `crates/policy-poc/src/rule.rs` (Scorer); `crates/policy-poc/src/features.rs` (Features).
- Spec: `docs/poc-spec.md` section 6. Design: study p29 ("The band").
- Existing test (not a proof): `crates/policy-poc/tests/band_property.rs`.
- Renaming: the quoted Rust below contains no project-specific identifiers, so nothing was renamed. Comments are trimmed. The crate's module docs (not quoted) name the original project; refer to the crate only as `policy-poc`.

## 2. The Rust, as in the prototype

```rust
// crates/policy-poc/src/rule.rs
pub trait Scorer {
    fn score(&self, f: Features) -> i64;   // higher is better
}

// crates/policy-poc/src/features.rs
// Five small levels: rtt 0..16, loss 0..8, delivery 0..8, age 0..8, balance 0..8.
// Construction rejects out-of-range levels, so the input space is 65,536 points.
pub struct Features { rtt: u8, loss: u8, delivery: u8, age: u8, balance: u8 }

// crates/policy-poc/src/band.rs
pub struct Candidate {
    pub id: u32,            // ties break toward the lower id
    pub features: Features,
}

pub struct PickOutcome {
    pub chosen: Option<usize>,       // index into the candidate slice
    pub rule_choice: Option<usize>,
    pub rule_best_score: i64,
    pub chosen_rule_score: i64,
    pub eligible: usize,             // number of candidates inside the band
}

pub fn band_pick(
    rule: &impl Scorer,
    policy: Option<&impl Scorer>,
    candidates: &[Candidate],
    margin: i64,
) -> PickOutcome {
    let margin = margin.max(0);
    let rule_scores: Vec<i64> = candidates.iter().map(|c| rule.score(c.features)).collect();

    let rule_choice = best_index(candidates, &rule_scores, |_| true, None);
    let Some(rc) = rule_choice else {
        return PickOutcome {
            chosen: None, rule_choice: None,
            rule_best_score: 0, chosen_rule_score: 0, eligible: 0,
        };
    };
    let rule_best = rule_scores[rc];
    let floor = rule_best.saturating_sub(margin);
    let eligible = rule_scores.iter().filter(|s| **s >= floor).count();

    let chosen = match policy {
        None => rc,
        Some(p) => {
            let policy_scores: Vec<i64> = candidates.iter().map(|c| p.score(c.features)).collect();
            // The band filter is applied by the kernel before the policy's
            // scores are consulted at all.
            best_index(candidates, &policy_scores, |i| rule_scores[i] >= floor, Some(rc))
                .unwrap_or(rc)
        }
    };

    PickOutcome {
        chosen: Some(chosen),
        rule_choice: Some(rc),
        rule_best_score: rule_best,
        chosen_rule_score: rule_scores[chosen],
        eligible,
    }
}

/// Highest score among indices passing `allowed`; ties go to `prefer` if it is
/// among the tied best, else to the lowest id (then lowest index).
fn best_index(
    candidates: &[Candidate],
    scores: &[i64],
    allowed: impl Fn(usize) -> bool,
    prefer: Option<usize>,
) -> Option<usize> {
    let best_score = (0..candidates.len())
        .filter(|&i| allowed(i))
        .map(|i| scores[i])
        .max()?;
    if let Some(p) = prefer {
        if allowed(p) && scores[p] == best_score {
            return Some(p);
        }
    }
    (0..candidates.len())
        .filter(|&i| allowed(i) && scores[i] == best_score)
        .min_by_key(|&i| (candidates[i].id, i))
}
```

## 3. The property, informally

For any rule scorer, any policy scorer (or none), any list of candidates and any margin:

1. If the list is empty, nothing is chosen and all numbers are 0.
2. Otherwise a candidate is chosen, and its rule score is at least the rule's best score minus `max(margin, 0)`.
3. Whatever the policy does. The policy is an arbitrary function. It needs no monotonicity, no limits and no checker pass.

The design study states this as the only guarantee the band gives: "On every decision, for every policy of every form, the option chosen is within the margin of the fixed rule's best, in the fixed rule's own terms." (study p29). It says nothing about true cost; the cost figures (3.9% and so on) are measurements, not part of V1.

Supporting facts worth proving at the same time:
- `chosen_rule_score` equals the rule score of the chosen candidate; `rule_best_score` is the maximum rule score.
- With no policy, `chosen = rule_choice`.
- With a constant policy, `chosen = rule_choice` (a policy tie that includes the rule's choice goes to the rule).
- `rule_choice` has the maximum rule score, and among ties the lowest `(id, index)`.

## 4. Modelling choices and assumptions

- Finite inputs: candidates are a finite `List`. Duplicate ids are allowed (the test uses ids 0..4 to force them). Indices are `Nat` positions in the list.
- Feature type: abstract `F`. The theorem needs nothing about features, so do not model the 65,536-point space for V1.
- Scores: model as `Int` (unbounded). Rust uses `i64`. Two places differ:
  - `saturating_sub`: in Rust, `floor = max(rule_best - margin, i64::MIN)`. If the subtraction does not saturate, the `Int` floor and the Rust floor are equal. If it saturates, the Rust floor is `i64::MIN`, every `i64` score passes, and the Rust assertion `chosen >= best.saturating_sub(margin)` holds trivially. The `Int` statement `rule(chosen) >= rule(j) - max(margin, 0)` for all j is implied by the Rust behaviour in both cases, because the Rust band is never narrower than the `Int` band and the policy's pick is always inside the Rust band. Record this argument as a comment, or prove it separately (section 7, optional V1c).
  - `margin.max(0)`: the same as `max margin 0` on `Int`.
- Weights: the policy is any function `F → Int`. Integer or real weights do not matter for V1, because the theorem quantifies over all functions.
- Tie-breaking: as in `best_index`. Rust's `min_by_key` on keys `(id, i)` has unique keys (the index is in the key), so "first minimum or last minimum" does not matter.
- `prefer` guard: the Lean model adds `p < cs.length` to the prefer test. In Rust `p` is always the rule's choice, which is in range, so behaviour is the same.
- `unwrap_or(rc)`: never used, since the rule's choice is always inside the band (margin ≥ 0). Prove this as a lemma, not an assumption.

## 5. Proposed Lean 4 definitions and theorems

Type-checked with Lean 4.36.0, every proof `sorry`. Put it in `proofs/Band/Basic.lean` (path proposed).

```lean
namespace Band

structure Candidate (F : Type) where
  id : Nat
  features : F

structure PickOutcome where
  chosen : Option Nat
  ruleChoice : Option Nat
  ruleBestScore : Int
  chosenRuleScore : Int
  eligible : Nat
  deriving Repr, DecidableEq

/-- Smallest `(id, index)` among indices `l`, visited in increasing order. -/
def argminIdThenIndex {F : Type} (cs : List (Candidate F)) (l : List Nat) : Option Nat :=
  l.foldl (fun acc i =>
    match acc with
    | none => some i
    | some j =>
      let idi := (cs[i]?.map (·.id)).getD 0
      let idj := (cs[j]?.map (·.id)).getD 0
      if idi < idj || (idi == idj && i < j) then some i else some j) none

/-- Highest score among indices passing `allowed`; ties go to `prefer` if it is
    among the tied best, else to the lowest id (then lowest index). -/
def bestIndex {F : Type} (cs : List (Candidate F)) (scores : List Int)
    (allowed : Nat → Bool) (prefer : Option Nat) : Option Nat :=
  let idx := (List.range cs.length).filter allowed
  match (idx.map (fun i => scores.getD i 0)).max? with
  | none => none
  | some best =>
    let tied := idx.filter (fun i => scores.getD i 0 == best)
    match prefer with
    | some p =>
      if allowed p && decide (p < cs.length) && scores.getD p 0 == best then some p
      else argminIdThenIndex cs tied
    | none => argminIdThenIndex cs tied

def bandPick {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : PickOutcome :=
  let m := max margin 0
  let rs := cs.map (fun c => rule c.features)
  match bestIndex cs rs (fun _ => true) none with
  | none => ⟨none, none, 0, 0, 0⟩
  | some rc =>
    let best := rs.getD rc 0
    let floor := best - m
    let eligible := (rs.filter (fun s => decide (floor ≤ s))).length
    let chosen :=
      match policy with
      | none => rc
      | some p =>
        let ps := cs.map (fun c => p c.features)
        (bestIndex cs ps (fun i => decide (floor ≤ rs.getD i 0)) (some rc)).getD rc
    ⟨some chosen, some rc, best, rs.getD chosen 0, eligible⟩

/-- V1, Band soundness. -/
theorem bandPick_sound {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) (hne : cs ≠ []) :
    ∃ i, ∃ hi : i < cs.length,
      (bandPick rule policy cs margin).chosen = some i ∧
      ∀ j (hj : j < cs.length),
        rule (cs[j]'hj).features - max margin 0 ≤ rule (cs[i]'hi).features := by
  sorry

theorem bandPick_nil {F : Type} (rule : F → Int) (policy : Option (F → Int)) (margin : Int) :
    bandPick rule policy ([] : List (Candidate F)) margin = ⟨none, none, 0, 0, 0⟩ := by
  sorry

theorem bandPick_fields {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) (i : Nat) (hi : i < cs.length)
    (h : (bandPick rule policy cs margin).chosen = some i) :
    (bandPick rule policy cs margin).chosenRuleScore = rule (cs[i]'hi).features ∧
    (∀ j (hj : j < cs.length),
      rule (cs[j]'hj).features ≤ (bandPick rule policy cs margin).ruleBestScore) ∧
    (∃ k, ∃ hk : k < cs.length,
      (bandPick rule policy cs margin).ruleBestScore = rule (cs[k]'hk).features) := by
  sorry

theorem bandPick_noPolicy {F : Type} (rule : F → Int) (cs : List (Candidate F)) (margin : Int) :
    (bandPick rule none cs margin).chosen = (bandPick rule none cs margin).ruleChoice := by
  sorry

theorem bandPick_flatPolicy {F : Type} (rule : F → Int) (c : Int)
    (cs : List (Candidate F)) (margin : Int) :
    (bandPick rule (some (fun _ => c)) cs margin).chosen =
      (bandPick rule (some (fun _ => c)) cs margin).ruleChoice := by
  sorry

end Band
```

Sanity runs, not proofs: the four unit tests in `band.rs` reproduce under `#eval` with `F := Nat` (the rtt level) and rule `fun r => -1500 * r` (the fixed rule's rtt term, `rule.rs`, with delivery at level 7 and other terms 0). Results: `some 2`, `some 1`, `some 1`, `none`, as the Rust tests expect.

## 6. Side lemmas likely needed

1. `argminIdThenIndex_mem`: on a non-empty list the result is `some i` with `i ∈ l`. On `[]` it is `none`.
2. `bestIndex_spec`: if `bestIndex cs s allowed prefer = some i` then `i < cs.length`, `allowed i`, and `s.getD j 0 ≤ s.getD i 0` for every allowed `j < cs.length`.
3. `bestIndex_isSome`: `bestIndex` returns `some` exactly when some `i < cs.length` has `allowed i`.
4. `ruleChoice_inBand`: with `m ≥ 0`, `floor ≤ rs.getD rc 0`, so the band filter admits `rc` and the `getD rc` fallback is never taken.
5. `getD_map`: `(cs.map f).getD i 0 = f (cs[i]).features` for `i < cs.length`.
6. List lemmas about `List.max?` (membership and upper bound). Names differ between Lean core versions, so pin the toolchain in `lean-toolchain` and look them up there. Mathlib is optional and probably not needed.
7. For `bandPick_flatPolicy`: with a constant policy every allowed index ties, and `rc` is allowed, so the prefer branch fires.

Proof sketch for V1: by (4), `rc` is in the band. By (2), with the band as `allowed`, the chosen index is in the band, so `rule(chosen) ≥ best - m`. By (2) with `allowed = true`, `best ≥ rule(j)` for every j. So `rule(j) - m ≤ best - m ≤ rule(chosen)`.

## 7. Bounded-time check

The design asks that every check run "completely, on its own hardware, in bounded time", and that an evaluator use "a fixed number of steps, no dependence on input values" (`docs/architecture.md`, "Ladder of forms", admission tests 3 and 4). For band_pick that means: at most n rule evaluations, at most n policy evaluations, and O(n) comparisons for n candidates, whatever the weights.

Make this a separate theorem, not part of V1:
- V1 is a pure input-output property. Mixing in a cost model would make it harder to state and prove.
- Proposed V1b: an instrumented `bandPickCounted` that returns the outcome plus a count of scorer calls, with theorems (a) its outcome equals `bandPick`'s, and (b) the count is `n` with no policy and `2n` with one. A step bound on comparisons can follow the same pattern.
- Optional V1c: an `Int64` (or `BitVec 64`) model of `saturating_sub` with a proof that the Rust floor is never above the `Int` floor, closing the gap in section 4.
- Later: a Verus proof directly on the Rust `band_pick`, to tie the Lean model to the shipped code.

## 8. Done means

- `lake build` passes in CI on a pinned toolchain with no `sorry`, no `admit` and no new `axiom`. `#print axioms Band.bandPick_sound` shows only the standard ones (`propext`, `Classical.choice`, `Quot.sound`).
- The model matches the Rust in a differential test: the `band_property.rs` cases, replayed against both.
