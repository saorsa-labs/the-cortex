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

/-- Smallest `(id, index)` among the indices in `l`. The list is folded from the
    left. The comparison is on the indices themselves, so the order of `l`
    does not change which index wins. -/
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

end Band
