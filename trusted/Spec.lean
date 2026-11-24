import Init

namespace Band

/-
The model the theorems are about. The replay compiles this file with the
toolchain and requires the artifact's constants to match.
-/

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

def argminStep {F : Type} (cs : List (Candidate F)) (acc : Option Nat) (i : Nat) : Option Nat :=
  match acc with
  | none => some i
  | some j =>
    let idi := (cs[i]?.map (·.id)).getD 0
    let idj := (cs[j]?.map (·.id)).getD 0
    if idi < idj || (idi == idj && i < j) then some i else some j

/-- Smallest `(id, index)` among the indices in `l`. -/
def argminIdThenIndex {F : Type} (cs : List (Candidate F)) (l : List Nat) : Option Nat :=
  l.foldl (argminStep cs) none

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

/-- The band algorithm, parameterized by how each score is obtained. -/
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

structure Calls where
  ruleCalls : Nat
  policyCalls : Nat
  deriving Repr, DecidableEq

def ruleStep {F : Type} (score : F → Int) : Step F Calls :=
  fun x s => (score x, { s with ruleCalls := s.ruleCalls + 1 })

def policyStep {F : Type} (score : F → Int) : Step F Calls :=
  fun x s => (score x, { s with policyCalls := s.policyCalls + 1 })

/-- `bandPick` instrumented by the same traversal. -/
def bandPickCounted {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : PickOutcome × Calls :=
  pickFrom subFloor (ruleStep rule) (policy.map policyStep) cs margin
    { ruleCalls := 0, policyCalls := 0 }

def i64Min : Int := -(2 ^ 63)

def i64Max : Int := 2 ^ 63 - 1

def inI64 (z : Int) : Prop := i64Min ≤ z ∧ z ≤ i64Max

/-- `i64::saturating_sub`, written on `Int`. -/
def saturatingSub (a m : Int) : Int :=
  let d := a - m
  if d < i64Min then i64Min else if i64Max < d then i64Max else d

/-- `bandPick` with Rust's saturating floor in place of `best - margin`. -/
def bandPickSat {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : PickOutcome :=
  (pickFrom saturatingSub (pureStep rule) (policy.map pureStep) cs margin ()).1

def rttRule (r : Nat) : Int := -1500 * r

def noPolicyTie : PickOutcome :=
  { chosen := some 2, ruleChoice := some 2, ruleBestScore := -1500,
    chosenRuleScore := -1500, eligible := 2 }

def slowLover : PickOutcome :=
  { chosen := some 1, ruleChoice := some 0, ruleBestScore := 0,
    chosenRuleScore := -1500, eligible := 2 }

def flatPrefer : PickOutcome :=
  { chosen := some 1, ruleChoice := some 1, ruleBestScore := 0,
    chosenRuleScore := 0, eligible := 2 }

def emptyPick : PickOutcome :=
  { chosen := none, ruleChoice := none, ruleBestScore := 0,
    chosenRuleScore := 0, eligible := 0 }

/-
A cost model of the comparisons in the specification. These definitions are
not counters returned by `pickFrom` or `bandPick`.
-/

def foldlCount {α β : Type} (f : α → β → α) (start : α) : List β → α × Nat
  | [] => (start, 0)
  | b :: bs =>
    let (a, n) := foldlCount f (f start b) bs
    (a, n + 1)

def maxCount (l : List Int) : Option Int × Nat :=
  match l with
  | [] => (none, 0)
  | a :: as =>
    let (m, n) := foldlCount max a as
    (some m, n)

def filterCount {α : Type} (p : α → Bool) : List α → List α × Nat
  | [] => ([], 0)
  | a :: as =>
    let (rest, n) := filterCount p as
    match p a with
    | true => (a :: rest, n + 1)
    | false => (rest, n + 1)

def argminGo {F : Type} (cs : List (Candidate F)) (acc : Option Nat) (n : Nat) :
    List Nat → Option Nat × Nat
  | [] => (acc, n)
  | i :: is =>
    match acc with
    | none => argminGo cs (some i) n is
    | some j => argminGo cs (argminStep cs (some j) i) (n + 1) is

def argminCount {F : Type} (cs : List (Candidate F)) (l : List Nat) : Option Nat × Nat :=
  argminGo cs none 0 l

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

def scoreComparisonBound {F : Type} (policy : Option (F → Int)) (n : Nat) : Nat :=
  match policy with
  | none => 3 * n
  | some _ => 6 * n

def compareStepBound {F : Type} (policy : Option (F → Int)) (n : Nat) : Nat :=
  match policy with
  | none => 4 * n + 1
  | some _ => 8 * n + 1

/-- Outcome and comparison counters from one run of the band rule.
The counters are the second component. They are computed in the same
`bestIndex` arms as the outcome. `tieSteps` is still charged when the
prefer check succeeds: `bestIndex` builds the tie list before that check.
Only the later argmin (`keySteps`) is skipped in that case. -/
def bandPickCost {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : PickOutcome × (Nat × Nat) :=
  let m := max margin 0
  let rs := cs.map (fun c => rule c.features)
  let ruleC := ruleSelectCounts cs rs
  match bestIndex cs rs (fun _ => true) none with
  | none => (⟨none, none, 0, 0, 0⟩, ruleC)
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
    let counts :=
      match policy with
      | none => (ruleC.1 + rs.length, ruleC.2)
      | some p =>
        let ps := cs.map (fun c => p c.features)
        let polC := policySelectCounts cs ps rs floor rc
        (ruleC.1 + rs.length + polC.1, ruleC.2 + polC.2)
    (⟨some chosen, some rc, best, rs.getD chosen 0, eligible⟩, counts)

def scoreComparisons {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : Nat :=
  (bandPickCost rule policy cs margin).2.1

def compareSteps {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : Nat :=
  1 + (bandPickCost rule policy cs margin).2.1 + (bandPickCost rule policy cs margin).2.2

end Band
