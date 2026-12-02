import Band.Traverse

namespace Band

/-!
A cost model of the comparisons in the Lean specification.

`bestIndexCost` returns the index and the counters from one pass.
`(bestIndexCost ..).1 = bestIndex` uses `filterCount_spec`, `maxCount_spec`,
and `argminCount_spec`. `bandPickCost` adds those counters. It does not keep
a second copy of the `bestIndex` match. The bounds are arithmetic over the
list lengths in `.2`. `tieSteps` is still charged when the prefer check
succeeds. The tie list is built before that check, and only the argmin is
skipped.

A **score comparison** is one of:

* one `≤` inside `Max.max` (`max x y = if x ≤ y then y else x`), which is how
  `List.max?` folds a list;
* one score `==` in `bestIndex`'s tie filter or in its prefer check;
* one `≤` in a floor test `decide (floor ≤ score)`, including the eligible
  filter, each evaluation of the policy guard, and the prefer check's guard.

A **key comparison** is one execution of the `if` in `argminStep` when the
accumulator is already `some`. That is one tie-break step on `(id, index)`,
not a score comparison. The margin clamp `max margin 0` is one `≤` and is not
a score comparison.

`compareSteps` is the cost model's total: the margin clamp, the score
comparisons, and the key comparisons. `scoreComparisons` is only the score
comparisons.
-/

theorem intMax_eq_ite (a b : Int) : max a b = if a ≤ b then b else a := rfl

theorem foldlCount_spec {α β : Type} (f : α → β → α) (start : α) :
    ∀ l : List β, foldlCount f start l = (l.foldl f start, l.length)
  | [] => rfl
  | b :: bs => by
    rw [foldlCount, foldlCount_spec f (f start b) bs, List.foldl_cons, List.length_cons]

/-- `List.max?` applied to `l`, together with the number of `Max.max` steps.
    On `Int` each of those steps is one `≤`. -/
theorem maxCount_spec (l : List Int) : maxCount l = (l.max?, l.length - 1) := by
  cases l with
  | nil => rfl
  | cons a as =>
    rw [maxCount, foldlCount_spec]
    simp [List.max?, List.length_cons]

theorem filterCount_spec {α : Type} (p : α → Bool) :
    ∀ l : List α, filterCount p l = (l.filter p, l.length)
  | [] => rfl
  | a :: as => by
    rw [filterCount, filterCount_spec p as]
    cases hp : p a with
    | true =>
      simp [List.filter, hp, List.length_cons]
    | false =>
      simp [List.filter, hp, List.length_cons]

theorem filter_const_true {α : Type} (l : List α) : l.filter (fun _ => true) = l := by
  induction l with
  | nil => rfl
  | cons a as ih =>
    simp [List.filter_cons_of_pos (p := fun _ => true) (a := a) (l := as) rfl, ih]

/-- The left fold `argminIdThenIndex` is, with a counter in the accumulator.
    The first index does not compare. Each later index performs one `argminStep`. -/
private theorem argminGo_fst {F : Type} (cs : List (Candidate F)) (acc : Option Nat) (n : Nat) :
    ∀ l : List Nat, (argminGo cs acc n l).1 = l.foldl (argminStep cs) acc
  | [] => by cases acc <;> rfl
  | i :: is => by
    cases acc with
    | none =>
      simp only [argminGo, List.foldl_cons, argminStep, argminGo_fst cs (some i) n is]
    | some j =>
      simp only [argminGo, List.foldl_cons, argminGo_fst cs (argminStep cs (some j) i) (n + 1) is]

private theorem argminStep_eq_some {F : Type} (cs : List (Candidate F)) (j i : Nat) :
    ∃ k, argminStep cs (some j) i = some k := by
  unfold argminStep
  let cond :=
    (cs[i]?.map (·.id)).getD 0 < (cs[j]?.map (·.id)).getD 0 ||
      ((cs[i]?.map (·.id)).getD 0 == (cs[j]?.map (·.id)).getD 0 && decide (i < j))
  cases hcond : cond with
  | true =>
    refine ⟨i, ?_⟩
    simp [cond, hcond]
  | false =>
    refine ⟨j, ?_⟩
    simp [cond, hcond]

private theorem argminGo_snd {F : Type} (cs : List (Candidate F)) (acc : Option Nat) (n : Nat) :
    ∀ l : List Nat,
      (argminGo cs acc n l).2 =
        n + match acc with
          | none => l.length - 1
          | some _ => l.length
  | [] => by cases acc <;> rfl
  | i :: is => by
    cases acc with
    | none =>
      simp only [argminGo, argminGo_snd cs (some i) n is, List.length_cons, Nat.add_sub_cancel]
    | some j =>
      obtain ⟨k, hk⟩ := argminStep_eq_some cs j i
      simp only [argminGo, hk, argminGo_snd cs (some k) (n + 1) is, List.length_cons]
      omega

theorem argminCount_spec {F : Type} (cs : List (Candidate F)) (l : List Nat) :
    argminCount cs l = (argminIdThenIndex cs l, l.length - 1) := by
  apply Prod.ext
  · simpa [argminCount, argmin_eq_foldl] using argminGo_fst cs none 0 l
  · simpa [argminCount] using argminGo_snd cs none 0 l

/-- The rule pass charges one `max` chain and one tie filter, not the
    constantly-true allowed filter. -/
theorem bestIndexCost_rule_le {F : Type} (cs : List (Candidate F)) (scores : List Int) :
    (bestIndexCost cs scores (fun _ => true) none).2.1 ≤ (cs.length - 1) + cs.length ∧
      (bestIndexCost cs scores (fun _ => true) none).2.2 ≤ cs.length - 1 := by
  unfold bestIndexCost
  simp only [filterCount_spec, maxCount_spec, argminCount_spec, List.length_range,
    List.length_map, filter_const_true]
  have hall : ∀ best : Int,
      ((List.range cs.length).filter (fun i => scores.getD i 0 == best)).length ≤ cs.length := by
    intro best
    simpa [List.length_range] using
      List.length_filter_le (fun i => scores.getD i 0 == best) (List.range cs.length)
  generalize h :
      ((List.range cs.length).map (fun i => scores.getD i 0)).max? = mopt
  cases mopt with
  | none =>
    simp only []
    omega
  | some best =>
    simp only []
    have hlen := hall best
    omega

/-- The policy pass charges the allowed filter, the max chain, the tie filter,
    the prefer guard, and one equality. -/
theorem bestIndexCost_policy_le {F : Type} (cs : List (Candidate F))
    (scores rs : List Int) (floor : Int) (prefer : Nat) :
    (bestIndexCost cs scores (fun i => decide (floor ≤ rs.getD i 0)) (some prefer)).2.1 ≤
        cs.length + (cs.length - 1) + cs.length + 2 ∧
      (bestIndexCost cs scores (fun i => decide (floor ≤ rs.getD i 0)) (some prefer)).2.2 ≤
        cs.length - 1 := by
  unfold bestIndexCost
  simp only [filterCount_spec, maxCount_spec, argminCount_spec, List.length_range,
    List.length_map]
  have hk :
      ((List.range cs.length).filter (fun i => decide (floor ≤ rs.getD i 0))).length ≤
        cs.length := by
    simpa [List.length_range] using
      List.length_filter_le (fun i => decide (floor ≤ rs.getD i 0)) (List.range cs.length)
  have hall : ∀ best : Int,
      (((List.range cs.length).filter (fun i => decide (floor ≤ rs.getD i 0))).filter
          (fun i => scores.getD i 0 == best)).length ≤
        ((List.range cs.length).filter (fun i => decide (floor ≤ rs.getD i 0))).length := by
    intro best
    exact List.length_filter_le _ _
  generalize h :
      (((List.range cs.length).filter (fun i => decide (floor ≤ rs.getD i 0))).map
        (fun i => scores.getD i 0)).max? = mopt
  cases mopt with
  | none =>
    simp only []
    omega
  | some best =>
    simp only []
    have ht := hall best
    have hprefer :
        (if (decide (floor ≤ rs.getD prefer 0) && decide (prefer < cs.length)) = true then 1
          else 0) ≤ 1 := by
      split <;> omega
    have hkey :
        (if
            (decide (floor ≤ rs.getD prefer 0) && decide (prefer < cs.length) &&
                scores.getD prefer 0 == best) = true then
          0
        else
          (((List.range cs.length).filter (fun i => decide (floor ≤ rs.getD i 0))).filter
              (fun i => scores.getD i 0 == best)).length - 1) ≤ cs.length - 1 := by
      split
      · omega
      · omega
    constructor
    · omega
    · exact hkey

theorem bestIndexCost_fst_eq {F : Type} (cs : List (Candidate F)) (scores : List Int)
    (allowed : Nat → Bool) (prefer : Option Nat) :
    (bestIndexCost cs scores allowed prefer).1 = bestIndex cs scores allowed prefer := by
  unfold bestIndexCost bestIndex
  simp only [filterCount_spec, maxCount_spec, argminCount_spec, List.length_range]
  cases hmax :
      (((List.range cs.length).filter allowed).map (fun i => scores.getD i 0)).max? with
  | none =>
    cases prefer <;> simp
  | some best =>
    cases prefer with
    | none =>
      simp
    | some _ =>
      simp

private theorem bestIndex_true_pos {F : Type} {cs : List (Candidate F)} {scores : List Int}
    {rc : Nat} (h : bestIndex cs scores (fun _ => true) none = some rc) :
    0 < cs.length := by
  cases cs with
  | nil => simp [bestIndex] at h
  | cons _ _ => simp

private theorem band_nopolicy_le {F : Type} (rule : F → Int)
    (cs : List (Candidate F)) (margin : Int) :
    (bandPickCost rule none cs margin).2.1 ≤ 3 * cs.length ∧
      (bandPickCost rule none cs margin).2.2 ≤ cs.length - 1 := by
  unfold bandPickCost
  have hrule := bestIndexCost_rule_le cs (cs.map (fun c => rule c.features))
  have hidx := bestIndexCost_fst_eq cs (cs.map (fun c => rule c.features)) (fun _ => true) none
  cases hbi : bestIndex cs (cs.map (fun c => rule c.features)) (fun _ => true) none with
  | none =>
    simp only [hbi, hidx]
    exact ⟨by omega, hrule.2⟩
  | some rc =>
    simp only [hbi, hidx, List.length_map]
    exact ⟨by omega, hrule.2⟩

private theorem band_policy_le {F : Type} (rule : F → Int) (pol : F → Int)
    (cs : List (Candidate F)) (margin : Int) :
    (bandPickCost rule (some pol) cs margin).2.1 ≤ 6 * cs.length ∧
      (bandPickCost rule (some pol) cs margin).2.2 ≤ (cs.length - 1) + (cs.length - 1) := by
  unfold bandPickCost
  have hrule := bestIndexCost_rule_le cs (cs.map (fun c => rule c.features))
  have hidx := bestIndexCost_fst_eq cs (cs.map (fun c => rule c.features)) (fun _ => true) none
  cases hbi : bestIndex cs (cs.map (fun c => rule c.features)) (fun _ => true) none with
  | none =>
    simp only [hbi, hidx]
    exact ⟨by omega, by omega⟩
  | some rc =>
    have hpos := bestIndex_true_pos hbi
    simp only [hbi, hidx, List.length_map]
    have hpol := bestIndexCost_policy_le cs (cs.map (fun c => pol c.features))
      (cs.map (fun c => rule c.features))
      ((cs.map (fun c => rule c.features)).getD rc 0 - max margin 0) rc
    exact ⟨by omega, by omega⟩

theorem bandPickCost_fst_eq {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) :
    (bandPickCost rule policy cs margin).1 = bandPick rule policy cs margin := by
  unfold bandPickCost bandPick
  simp only [bestIndexCost_fst_eq]
  cases bestIndex cs (cs.map (fun c => rule c.features)) (fun _ => true) none with
  | none => simp
  | some _ =>
    cases policy with
    | none => simp
    | some _ => simp

/-- The cost model counts at most `3 * n` score comparisons with no policy,
    and at most `6 * n` with a policy. `n` is the length of the candidate list.
    This is not a bound on steps executed by `pickFrom`. -/
theorem bandPick_scoreComparisons_le {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) :
    (bandPickCost rule policy cs margin).2.1 ≤ scoreComparisonBound policy cs.length := by
  simp only [scoreComparisonBound]
  cases policy with
  | none =>
    simpa using (band_nopolicy_le rule cs margin).1
  | some pol =>
    simpa using (band_policy_le rule pol cs margin).1

/-- The cost model, including the margin clamp and the tie-break key
    comparisons, is at most `4 * n + 1` with no policy and at most `8 * n + 1`
    with a policy. -/
theorem bandPick_compareSteps_le {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) :
    1 + (bandPickCost rule policy cs margin).2.1 + (bandPickCost rule policy cs margin).2.2 ≤
      compareStepBound policy cs.length := by
  cases policy with
  | none =>
    have h := band_nopolicy_le rule cs margin
    simp only [compareStepBound]
    omega
  | some pol =>
    have h := band_policy_le rule pol cs margin
    simp only [compareStepBound]
    omega

/-- One kernel-checked count of the cost model. Two candidates, distinct rule
    scores, no policy: one `max` step, two tie equalities, two floor tests, no
    key comparison. The margin clamp is the extra step in `compareSteps_two`. -/
theorem scoreComparisons_two :
    (bandPickCost (fun x : Int => x) none [⟨0, 1⟩, ⟨1, 0⟩] 0).2 = (5, 0) := by
  decide

theorem compareSteps_two :
    1 + (bandPickCost (fun x : Int => x) none [⟨0, 1⟩, ⟨1, 0⟩] 0).2.1 +
        (bandPickCost (fun x : Int => x) none [⟨0, 1⟩, ⟨1, 0⟩] 0).2.2 = 6 := by
  decide

/-- Two candidates and a policy whose counter is not `(0, 0)`. Zeroing that
    counter makes this equality false. The no-policy check above does not. -/
theorem scoreComparisons_policy :
    (bandPickCost (fun x : Int => x) (some fun x : Int => -x) [⟨0, 1⟩, ⟨1, 0⟩] 0).2 =
      (10, 0) := by
  decide

end Band
