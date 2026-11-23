import Band.Basic
import Band.Sound

namespace Band

/-- One step of a scorer. It is invoked once per candidate and threads a state. -/
abbrev Step (F σ : Type) := F → σ → Int × σ

/-- Walk the candidates from left to right, calling `step` once on each. -/
def scoreAll {F σ : Type} (step : Step F σ) : List (Candidate F) → σ → List Int × σ
  | [], s => ([], s)
  | c :: cs, s =>
    match step c.features s with
    | (v, s1) =>
      match scoreAll step cs s1 with
      | (rest, s2) => (v :: rest, s2)

/-- The band algorithm, parameterized by how each score is obtained.
    `bandPick` is this traversal with a pure step. The call counter is the
    same traversal with a step that increments a counter. -/
def pickFrom {F σ : Type} (floorOf : Int → Int → Int) (ruleStep : Step F σ)
    (policyStep : Option (Step F σ)) (cs : List (Candidate F)) (margin : Int)
    (s : σ) : PickOutcome × σ :=
  let m := max margin 0
  let (rs, s) := scoreAll ruleStep cs s
  match bestIndex cs rs (fun _ => true) none with
  | none => (⟨none, none, 0, 0, 0⟩, s)
  | some rc =>
    let best := rs.getD rc 0
    let floor := floorOf best m
    let eligible := (rs.filter (fun s => decide (floor ≤ s))).length
    match policyStep with
    | none => (⟨some rc, some rc, best, rs.getD rc 0, eligible⟩, s)
    | some p =>
      let (ps, s) := scoreAll p cs s
      let chosen :=
        (bestIndex cs ps (fun i => decide (floor ≤ rs.getD i 0)) (some rc)).getD rc
      (⟨some chosen, some rc, best, rs.getD chosen 0, eligible⟩, s)

def pureStep {F : Type} (score : F → Int) : Step F Unit :=
  fun x _ => (score x, ())

def subFloor (best m : Int) : Int := best - m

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

structure Calls where
  ruleCalls : Nat
  policyCalls : Nat
  deriving Repr, DecidableEq

def ruleStep {F : Type} (score : F → Int) : Step F Calls :=
  fun x s => (score x, { s with ruleCalls := s.ruleCalls + 1 })

def policyStep {F : Type} (score : F → Int) : Step F Calls :=
  fun x s => (score x, { s with policyCalls := s.policyCalls + 1 })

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

/-- `bandPick` instrumented by the same traversal. The first component is the
    outcome. The second counts rule calls and policy calls separately. -/
def bandPickCounted {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : PickOutcome × Calls :=
  pickFrom subFloor (ruleStep rule) (policy.map policyStep) cs margin
    { ruleCalls := 0, policyCalls := 0 }

private theorem bestIndex_empty {F : Type} (scores : List Int) (prefer : Option Nat) :
    bestIndex ([] : List (Candidate F)) scores (fun _ => true) prefer = none := by
  simp [bestIndex, List.range_zero, List.max?_nil]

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
      match policy with
      | none => 0
      | some _ => if cs = [] then 0 else cs.length := by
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
  | some rc =>
    have hne : cs ≠ [] := by
      intro h
      subst h
      simp [bestIndex_empty] at hrc
    cases policy with
    | none => simp [Nat.zero_add]
    | some p => simp [hne, scoreAll_policy, Nat.zero_add]

end Band
