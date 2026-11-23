import Band.Basic
import Band.Sound

namespace Band

/-- One pass over the candidates. Each step calls the scorer once. -/
def mapCount {F : Type} (score : F → Int) : List (Candidate F) → List Int × Nat
  | [] => ([], 0)
  | c :: cs =>
    let rest := mapCount score cs
    (score c.features :: rest.1, rest.2 + 1)

theorem mapCount_scores {F : Type} (score : F → Int) (cs : List (Candidate F)) :
    (mapCount score cs).1 = cs.map (fun c => score c.features) := by
  induction cs with
  | nil => rfl
  | cons c cs ih => simp [mapCount, ih]

theorem mapCount_calls {F : Type} (score : F → Int) (cs : List (Candidate F)) :
    (mapCount score cs).2 = cs.length := by
  induction cs with
  | nil => rfl
  | cons c cs ih => simp [mapCount, ih]

/-- `bandPick` with a counter for scorer calls.
    The rule is evaluated once per candidate. A policy is evaluated once per
    candidate only when the list is non-empty, matching the reference: an empty
    list returns before the policy is consulted. -/
def bandPickCounted {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : PickOutcome × Nat :=
  let m := max margin 0
  let counted := mapCount rule cs
  let rs := counted.1
  let nRule := counted.2
  match bestIndex cs rs (fun _ => true) none with
  | none => (⟨none, none, 0, 0, 0⟩, nRule)
  | some rc =>
    let best := rs.getD rc 0
    let floor := best - m
    let eligible := (rs.filter (fun s => decide (floor ≤ s))).length
    match policy with
    | none => (⟨some rc, some rc, best, rs.getD rc 0, eligible⟩, nRule)
    | some p =>
      let pc := mapCount p cs
      let chosen :=
        (bestIndex cs pc.1 (fun i => decide (floor ≤ rs.getD i 0)) (some rc)).getD rc
      (⟨some chosen, some rc, best, rs.getD chosen 0, eligible⟩, nRule + pc.2)

theorem bandPickCounted_eq {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) :
    (bandPickCounted rule policy cs margin).1 = bandPick rule policy cs margin := by
  cases hrc : bestIndex cs (cs.map (fun c => rule c.features)) (fun _ => true) none with
  | none =>
    unfold bandPickCounted bandPick
    simp only [mapCount_scores, hrc]
  | some rc =>
    unfold bandPickCounted bandPick
    simp only [mapCount_scores, hrc]
    cases policy <;> rfl

/-- With no policy the rule is called once per candidate and the policy is not called. -/
theorem bandPickCounted_calls_none {F : Type} (rule : F → Int)
    (cs : List (Candidate F)) (margin : Int) :
    (bandPickCounted rule none cs margin).2 = cs.length := by
  unfold bandPickCounted
  simp only [mapCount_calls]
  split <;> rfl

/-- With a policy the rule and the policy are each called once per candidate.
    On the empty list the policy call is skipped, and both counts are zero. -/
theorem bandPickCounted_calls_some {F : Type} (rule : F → Int) (p : F → Int)
    (cs : List (Candidate F)) (margin : Int) :
    (bandPickCounted rule (some p) cs margin).2 = 2 * cs.length := by
  unfold bandPickCounted
  simp only [mapCount_scores, mapCount_calls]
  split
  · rename_i hnone
    have hall :=
      (bestIndex_eq_none_iff cs (cs.map (fun c => rule c.features)) (fun _ => true) none).mp hnone
    have hnil : cs = [] := by
      cases cs with
      | nil => rfl
      | cons _ _ =>
        have := hall 0 (by simp)
        simp at this
    simp [hnil]
  · rw [Nat.two_mul]

end Band
