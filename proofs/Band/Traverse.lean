import Init
import Band.Basic
import Band.Sound

namespace Band

theorem scoreAll_pure {F : Type} (score : F → Int) :
    ∀ (cs : List (Candidate F)) (s : Unit),
      scoreAll (pureStep score) cs s =
        (cs.map (fun c => score c.features), s)
  | [], s => rfl
  | c :: cs, s => by
    rw [scoreAll]
    simp only [pureStep]
    rw [scoreAll_pure score cs]
    rfl

theorem pickFrom_sub_eq {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) :
    (pickFrom subFloor (pureStep rule) (policy.map pureStep) cs margin ()).1 =
      bandPick rule policy cs margin := by
  simp only [pickFrom, scoreAll_pure, subFloor]
  cases hrc : bestIndex cs (cs.map (fun c => rule c.features)) (fun _ => true) none with
  | none =>
    cases policy <;> simp [bandPick, hrc]
  | some rc =>
    cases policy with
    | none => simp [bandPick, hrc]
    | some p => simp [bandPick, hrc, scoreAll_pure]

theorem scoreAll_rule {F : Type} (score : F → Int) :
    ∀ (cs : List (Candidate F)) (s : Calls),
      scoreAll (ruleStep score) cs s =
        (cs.map (fun c => score c.features), { s with ruleCalls := s.ruleCalls + cs.length })
  | [], s => by
    simp [scoreAll, Nat.add_zero]
  | c :: cs, s => by
    rw [scoreAll]
    simp only [ruleStep]
    rw [scoreAll_rule score cs]
    apply Prod.ext
    · rfl
    · change Calls.mk (s.ruleCalls + 1 + cs.length) s.policyCalls =
        Calls.mk (s.ruleCalls + (cs.length + 1)) s.policyCalls
      simp [Calls.mk.injEq]
      omega

theorem scoreAll_policy {F : Type} (score : F → Int) :
    ∀ (cs : List (Candidate F)) (s : Calls),
      scoreAll (policyStep score) cs s =
        (cs.map (fun c => score c.features), { s with policyCalls := s.policyCalls + cs.length })
  | [], s => by
    simp [scoreAll, Nat.add_zero]
  | c :: cs, s => by
    rw [scoreAll]
    simp only [policyStep]
    rw [scoreAll_policy score cs]
    apply Prod.ext
    · rfl
    · change Calls.mk s.ruleCalls (s.policyCalls + 1 + cs.length) =
        Calls.mk s.ruleCalls (s.policyCalls + (cs.length + 1))
      simp [Calls.mk.injEq]
      omega

theorem bandPickCounted_eq {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) :
    (bandPickCounted rule policy cs margin).1 = bandPick rule policy cs margin := by
  simp only [bandPickCounted, pickFrom, scoreAll_rule, subFloor]
  cases hrc : bestIndex cs (cs.map (fun c => rule c.features)) (fun _ => true) none with
  | none =>
    cases policy <;> simp [bandPick, hrc]
  | some rc =>
    cases policy with
    | none => simp [bandPick, hrc]
    | some p => simp [bandPick, hrc, scoreAll_policy]

theorem bandPickCounted_ruleCalls {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) :
    (bandPickCounted rule policy cs margin).2.ruleCalls = cs.length := by
  simp only [bandPickCounted, pickFrom, scoreAll_rule]
  cases hrc : bestIndex cs (cs.map (fun c => rule c.features)) (fun _ => true) none with
  | none =>
    cases policy <;> simp [Nat.zero_add]
  | some rc =>
    cases policy with
    | none => simp [Nat.zero_add]
    | some p => simp [scoreAll_policy, Nat.zero_add]

theorem bandPickCounted_policyCalls {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) :
    (bandPickCounted rule policy cs margin).2.policyCalls =
      policy.casesOn 0 (fun _ => cs.length) := by
  simp only [bandPickCounted, pickFrom, scoreAll_rule]
  cases hrc : bestIndex cs (cs.map (fun c => rule c.features)) (fun _ => true) none with
  | none =>
    have hnil : cs = [] := by
      cases hcs : cs with
      | nil => rfl
      | cons _ _ =>
        have hall :=
          (bestIndex_eq_none_iff cs (cs.map (fun c => rule c.features)) (fun _ => true) none).mp hrc
        have := hall 0 (by simp [hcs])
        simp at this
    cases policy <;> simp [hnil]
  | some _ =>
    cases policy with
    | none => simp [Nat.zero_add]
    | some p => simp [scoreAll_policy, Nat.zero_add]

end Band
