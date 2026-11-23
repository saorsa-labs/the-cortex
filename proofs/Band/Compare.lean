import Band.Traverse

namespace Band

/-!
A cost model of the comparisons in the Lean specification.

`selectionCounts` is not a counter returned by `pickFrom` or `bandPick`. It
is a separate accounting of the `bestIndex` branches those definitions share:
one `List.max?`, one tie filter, the eligible filter, and, with a policy, a
second `bestIndex`. `costOutcome` is that shared branch written out again.
`costOutcome_eq_bandPick` proves it returns `bandPick`. The counts are not an
instrumentation of either definition.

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

def foldlCount {α β : Type} (f : α → β → α) (start : α) : List β → α × Nat
  | [] => (start, 0)
  | b :: bs =>
    let (a, n) := foldlCount f (f start b) bs
    (a, n + 1)

theorem foldlCount_spec {α β : Type} (f : α → β → α) (start : α) :
    ∀ l : List β, foldlCount f start l = (l.foldl f start, l.length)
  | [] => rfl
  | b :: bs => by
    rw [foldlCount, foldlCount_spec f (f start b) bs, List.foldl_cons, List.length_cons]

/-- `List.max?` applied to `l`, together with the number of `Max.max` steps.
    On `Int` each of those steps is one `≤`. -/
def maxCount (l : List Int) : Option Int × Nat :=
  match l with
  | [] => (none, 0)
  | a :: as =>
    let (m, n) := foldlCount max a as
    (some m, n)

theorem maxCount_spec (l : List Int) : maxCount l = (l.max?, l.length - 1) := by
  cases l with
  | nil => rfl
  | cons a as =>
    rw [maxCount, foldlCount_spec]
    simp [List.max?, List.length_cons]

def filterCount {α : Type} (p : α → Bool) : List α → List α × Nat
  | [] => ([], 0)
  | a :: as =>
    let (rest, n) := filterCount p as
    match p a with
    | true => (a :: rest, n + 1)
    | false => (rest, n + 1)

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
def argminGo {F : Type} (cs : List (Candidate F)) (acc : Option Nat) (n : Nat) :
    List Nat → Option Nat × Nat
  | [] => (acc, n)
  | i :: is =>
    match acc with
    | none => argminGo cs (some i) n is
    | some j => argminGo cs (argminStep cs (some j) i) (n + 1) is

def argminCount {F : Type} (cs : List (Candidate F)) (l : List Nat) : Option Nat × Nat :=
  argminGo cs none 0 l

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

/-- Score comparisons and key comparisons inside the rule's `bestIndex`.
    The guard is `fun _ => true`, so the index filter performs no score comparison.
    There is no prefer check. -/
def ruleSelectCounts {F : Type} (cs : List (Candidate F)) (scores : List Int) : Nat × Nat :=
  let n := cs.length
  let (idx, _) := filterCount (fun _ => true) (List.range n)
  let (mopt, maxSteps) := maxCount (idx.map (fun i => scores.getD i 0))
  match mopt with
  | none => (maxSteps, 0)
  | some best =>
    let (tied, tieSteps) := filterCount (fun i => scores.getD i 0 == best) idx
    let keySteps := (argminCount cs tied).2
    (maxSteps + tieSteps, keySteps)

/-- Score comparisons and key comparisons inside the policy's `bestIndex`.
    `allowed` is the floor test, one `≤` per candidate, plus the prefer check. -/
def policySelectCounts {F : Type} (cs : List (Candidate F)) (scores rs : List Int)
    (floor : Int) (prefer : Nat) : Nat × Nat :=
  let n := cs.length
  let allowed : Nat → Bool := fun i => decide (floor ≤ rs.getD i 0)
  let (idx, allowedCalls) := filterCount allowed (List.range n)
  let (mopt, maxSteps) := maxCount (idx.map (fun i => scores.getD i 0))
  match mopt with
  | none => (allowedCalls + maxSteps, 0)
  | some best =>
    let (tied, tieSteps) := filterCount (fun i => scores.getD i 0 == best) idx
    let guard := allowed prefer && decide (prefer < n)
    let preferEq := if guard then 1 else 0
    let taken := guard && scores.getD prefer 0 == best
    let keySteps := if taken then 0 else (argminCount cs tied).2
    (allowedCalls + maxSteps + tieSteps + 1 + preferEq, keySteps)

theorem ruleSelectCounts_le {F : Type} (cs : List (Candidate F)) (scores : List Int) :
    (ruleSelectCounts cs scores).1 ≤ (cs.length - 1) + cs.length ∧
      (ruleSelectCounts cs scores).2 ≤ cs.length - 1 := by
  unfold ruleSelectCounts
  simp only [filterCount_spec, maxCount_spec, argminCount_spec, List.length_range,
    List.length_map, filter_const_true]
  split
  · omega
  · rename_i best heq
    have ht :
        ((List.range cs.length).filter (fun i => scores.getD i 0 == best)).length ≤
          cs.length := by
      simpa [List.length_range] using
        List.length_filter_le (fun i => scores.getD i 0 == best) (List.range cs.length)
    omega

theorem policySelectCounts_le {F : Type} (cs : List (Candidate F))
    (scores rs : List Int) (floor : Int) (prefer : Nat) :
    (policySelectCounts cs scores rs floor prefer).1 ≤
        cs.length + (cs.length - 1) + cs.length + 2 ∧
      (policySelectCounts cs scores rs floor prefer).2 ≤ cs.length - 1 := by
  unfold policySelectCounts
  simp only [filterCount_spec, maxCount_spec, argminCount_spec, List.length_range,
    List.length_map]
  have hk :
      ((List.range cs.length).filter (fun i => decide (floor ≤ rs.getD i 0))).length ≤
        cs.length := by
    simpa [List.length_range] using
      List.length_filter_le (fun i => decide (floor ≤ rs.getD i 0)) (List.range cs.length)
  split
  · omega
  · rename_i best heq
    have ht :
        (((List.range cs.length).filter (fun i => decide (floor ≤ rs.getD i 0))).filter
            (fun i => scores.getD i 0 == best)).length ≤
          ((List.range cs.length).filter (fun i => decide (floor ≤ rs.getD i 0))).length :=
      List.length_filter_le _ _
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
      · have htle :
            (((List.range cs.length).filter (fun i => decide (floor ≤ rs.getD i 0))).filter
                (fun i => scores.getD i 0 == best)).length ≤ cs.length :=
          Nat.le_trans ht hk
        omega
    constructor
    · omega
    · exact hkey

/-- Cost-model counts for one specification. The first component is the score
    comparisons. The second is the key comparisons. The margin clamp is not
    included here. This is not a value computed by `pickFrom`. -/
def selectionCounts {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : Nat × Nat :=
  let m := max margin 0
  let rs := cs.map (fun c => rule c.features)
  let ruleC := ruleSelectCounts cs rs
  match bestIndex cs rs (fun _ => true) none with
  | none => ruleC
  | some rc =>
    let best := rs.getD rc 0
    let floor := best - m
    match policy with
    | none => (ruleC.1 + rs.length, ruleC.2)
    | some p =>
      let ps := cs.map (fun c => p c.features)
      let polC := policySelectCounts cs ps rs floor rc
      (ruleC.1 + rs.length + polC.1, ruleC.2 + polC.2)

/-- Score-comparison component of the cost model. -/
def scoreComparisons {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : Nat :=
  (selectionCounts rule policy cs margin).1

/-- Margin clamp, score comparisons, and key comparisons in the cost model. -/
def compareSteps {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : Nat :=
  1 + scoreComparisons rule policy cs margin + (selectionCounts rule policy cs margin).2

private theorem selection_nopolicy_le {F : Type} (rule : F → Int)
    (cs : List (Candidate F)) (margin : Int) :
    (selectionCounts rule none cs margin).1 ≤ 3 * cs.length ∧
      (selectionCounts rule none cs margin).2 ≤ cs.length - 1 := by
  unfold selectionCounts
  have hrule := ruleSelectCounts_le cs (cs.map (fun c => rule c.features))
  cases hbi : bestIndex cs (cs.map (fun c => rule c.features)) (fun _ => true) none with
  | none =>
    simp only [hbi]
    exact ⟨by omega, hrule.2⟩
  | some rc =>
    simp only [hbi, List.length_map]
    exact ⟨by omega, hrule.2⟩

private theorem bestIndex_true_pos {F : Type} {cs : List (Candidate F)} {scores : List Int}
    {rc : Nat} (h : bestIndex cs scores (fun _ => true) none = some rc) :
    0 < cs.length := by
  cases cs with
  | nil => simp [bestIndex] at h
  | cons _ _ => simp

private theorem selection_policy_le {F : Type} (rule : F → Int) (pol : F → Int)
    (cs : List (Candidate F)) (margin : Int) :
    (selectionCounts rule (some pol) cs margin).1 ≤ 6 * cs.length ∧
      (selectionCounts rule (some pol) cs margin).2 ≤ (cs.length - 1) + (cs.length - 1) := by
  unfold selectionCounts
  have hrule := ruleSelectCounts_le cs (cs.map (fun c => rule c.features))
  cases hbi : bestIndex cs (cs.map (fun c => rule c.features)) (fun _ => true) none with
  | none =>
    simp only [hbi]
    exact ⟨by omega, by omega⟩
  | some rc =>
    have hpos := bestIndex_true_pos hbi
    simp only [hbi, List.length_map]
    have hpol := policySelectCounts_le cs (cs.map (fun c => pol c.features))
      (cs.map (fun c => rule c.features))
      ((cs.map (fun c => rule c.features)).getD rc 0 - max margin 0) rc
    exact ⟨by omega, by omega⟩

/-- The cost model counts at most `3 * n` score comparisons with no policy,
    and at most `6 * n` with a policy. `n` is the length of the candidate list.
    This is not a bound on steps executed by `pickFrom`. -/
theorem bandPick_scoreComparisons_le {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) :
    scoreComparisons rule policy cs margin ≤
      match policy with
      | none => 3 * cs.length
      | some _ => 6 * cs.length := by
  simp only [scoreComparisons]
  cases policy with
  | none =>
    simpa using (selection_nopolicy_le rule cs margin).1
  | some pol =>
    simpa using (selection_policy_le rule pol cs margin).1

/-- The cost model, including the margin clamp and the tie-break key
    comparisons, is at most `4 * n + 1` with no policy and at most `8 * n + 1`
    with a policy. -/
theorem bandPick_compareSteps_le {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) :
    compareSteps rule policy cs margin ≤
      match policy with
      | none => 4 * cs.length + 1
      | some _ => 8 * cs.length + 1 := by
  cases policy with
  | none =>
    have h := selection_nopolicy_le rule cs margin
    simp only [compareSteps, scoreComparisons]
    omega
  | some pol =>
    have h := selection_policy_le rule pol cs margin
    simp only [compareSteps, scoreComparisons]
    omega

/-- The cost model's outcome is `bandPick`. The two definitions case-split on
    the same `bestIndex` calls. -/
def costOutcome {F : Type} (rule : F → Int) (policy : Option (F → Int))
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

theorem costOutcome_eq_bandPick {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) :
    costOutcome rule policy cs margin = bandPick rule policy cs margin := by
  unfold costOutcome bandPick
  rfl

/-- One kernel-checked count of the cost model. Two candidates, distinct rule
    scores, no policy: one `max` step, two tie equalities, two floor tests, no
    key comparison, and the margin clamp. -/
theorem scoreComparisons_two :
    scoreComparisons (fun x : Int => x) none [⟨0, 1⟩, ⟨1, 0⟩] 0 = 5 := by
  decide

theorem compareSteps_two :
    compareSteps (fun x : Int => x) none [⟨0, 1⟩, ⟨1, 0⟩] 0 = 6 := by
  decide

end Band
