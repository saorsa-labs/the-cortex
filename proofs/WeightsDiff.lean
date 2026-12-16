import Init
import Weights

open Weights

namespace WeightsDiff

/-
Differential test, not a proof. Reads the cases emitted by
`reference/src/bin/dump_weights.rs` and checks the Lean points-table model
against the reference.
-/

def parseInt (s : String) : Option Int :=
  if s.startsWith "-" then
    (s.drop 1).toNat?.bind fun n => some (-(n : Int))
  else
    s.toNat?.bind fun n => some (n : Int)

def tokensOf (s : String) : Array String := Id.run do
  let mut cur : String := ""
  let mut out : Array String := #[]
  for c in s.toList do
    if c = ' ' || c = '\n' || c = '\t' then
      if cur ≠ "" then
        out := out.push cur
        cur := ""
    else
      cur := cur.push c
  if cur ≠ "" then
    out := out.push cur
  pure out

structure Cursor where
  toks : Array String
  i : Nat

def Cursor.next (c : Cursor) : Except String (Int × Cursor) :=
  dite (c.i < c.toks.size)
    (fun h =>
      match parseInt (c.toks[c.i]'h) with
      | some n => .ok (n, { c with i := c.i + 1 })
      | none => .error s!"bad integer at token {c.i}")
    (fun _ => .error "truncated input")

/-- Tail-recursive so a run of 65,536 scores does not build a deep stack. -/
def readGo (n : Nat) (c : Cursor) (acc : Array Int) : Except String (Array Int × Cursor) :=
  match n with
  | 0 => .ok (acc, c)
  | n + 1 =>
    match c.next with
    | .error e => .error e
    | .ok (v, c') => readGo n c' (acc.push v)
termination_by n

def readN (c : Cursor) (n : Nat) : Except String (Array Int × Cursor) :=
  readGo n c #[]

def natOf (n : Int) : Except String Nat :=
  if n < 0 then .error s!"negative count {n}" else .ok n.toNat

def sliceVec (xs : Array Int) (start n : Nat) : Except String (Vector Int n) := do
  let a := xs.extract start (start + n)
  dite (a.size = n)
    (fun h => pure ⟨a, h⟩)
    (fun _ => throw s!"need {n} weights at {start}")

def readTable (c : Cursor) : Except String (PointsTable × Cursor) := do
  let step ← readN c 44
  let nums := step.1
  let c := step.2
  let some base := nums[0]? | throw "empty table"
  let rtt ← sliceVec nums 1 15
  let loss ← sliceVec nums 16 7
  let delivery ← sliceVec nums 23 7
  let age ← sliceVec nums 30 7
  let balance ← sliceVec nums 37 7
  let steps : FeatureSteps := ⟨rtt, loss, delivery, age, balance⟩
  let table : PointsTable := ⟨base, steps⟩
  pure (table, c)

def tableNums (t : PointsTable) : Array Int :=
  Array.append #[t.base]
    (List.append (t.steps.of .rtt)
      (List.append (t.steps.of .loss)
        (List.append (t.steps.of .delivery)
          (List.append (t.steps.of .age) (t.steps.of .balance))))).toArray

def mkFeat (r l d a b : Nat) : Option Features :=
  dite (r < 16) (fun hr =>
    dite (l < 8) (fun hl =>
      dite (d < 8) (fun hd =>
        dite (a < 8) (fun ha =>
          dite (b < 8)
            (fun hb => some ⟨⟨r, hr⟩, ⟨l, hl⟩, ⟨d, hd⟩, ⟨a, ha⟩, ⟨b, hb⟩⟩)
            (fun _ => none))
          (fun _ => none))
        (fun _ => none))
      (fun _ => none))
    (fun _ => none)

def run {α : Type} (e : Except String α) : IO α :=
  match e with
  | .ok a => pure a
  | .error m => throw <| IO.userError m

end WeightsDiff

open WeightsDiff

def main : IO UInt32 := do
  let text ← (← IO.getStdin).readToEnd
  let mut c : Cursor := { toks := tokensOf text, i := 0 }
  let step ← run (readN c 44)
  let fixedNums := step.1
  c := step.2
  if fixedNums ≠ tableNums fixedRuleTable then
    throw <| IO.userError "fixed-rule table mismatch"
  for i in [:65536] do
    let step ← run c.next
    let idx := step.1
    let step ← run step.2.next
    let r := step.1
    let step ← run step.2.next
    let l := step.1
    let step ← run step.2.next
    let d := step.1
    let step ← run step.2.next
    let a := step.1
    let step ← run step.2.next
    let b := step.1
    let step ← run step.2.next
    let rule := step.1
    let step ← run step.2.next
    let table := step.1
    c := step.2
    if idx ≠ i then
      throw <| IO.userError s!"index {idx} at position {i}"
    let r ← run (natOf r)
    let l ← run (natOf l)
    let d ← run (natOf d)
    let a ← run (natOf a)
    let b ← run (natOf b)
    let some feat := mkFeat r l d a b | throw <| IO.userError s!"bad levels at {i}"
    let some decoded := Features.ofIndex i | throw <| IO.userError s!"ofIndex {i}"
    if feat ≠ decoded then
      throw <| IO.userError s!"levels at {i}"
    if fixedRule decoded ≠ rule then
      throw <| IO.userError s!"rule score at {i}"
    if (fromScorer fixedRule).score decoded ≠ table then
      throw <| IO.userError s!"table score at {i}"
  let step ← run c.next
  let nTables := step.1
  c := step.2
  let nTables ← run (natOf nTables)
  let mut hostile : Nat := 0
  for _ in [:nTables] do
    let step ← run (readTable c)
    let table := step.1
    let step ← run step.2.next
    let m := step.1
    c := step.2
    let m ← run (natOf m)
    for _ in [:m] do
      let step ← run c.next
      let idx := step.1
      let step ← run step.2.next
      let score := step.1
      c := step.2
      let i ← run (natOf idx)
      let some feat := Features.ofIndex i | throw <| IO.userError s!"hostile index {i}"
      if table.score feat ≠ score then
        throw <| IO.userError s!"hostile score at {i}"
      hostile := hostile + 1
  let step ← run c.next
  let nScorers := step.1
  c := step.2
  let nScorers ← run (natOf nScorers)
  for _ in [:nScorers] do
    let step ← run c.next
    let mis := step.1
    let step ← run (readN step.2 44)
    let rustNums := step.1
    let step ← run (readN step.2 65536)
    let arr := step.1
    c := step.2
    if arr.size ≠ 65536 then
      throw <| IO.userError "scorer length"
    let scorer : Features → Int := fun f => arr[f.index]?.getD 0
    let table := fromScorer scorer
    if tableNums table ≠ rustNums then
      throw <| IO.userError "scorer table mismatch"
    let mut bad : Nat := 0
    for i in [:65536] do
      let add : Nat :=
        match Features.ofIndex i with
        | some feat => if table.score feat ≠ scorer feat then 1 else 0
        | none => 1
      bad := bad + add
    let mis ← run (natOf mis)
    if bad ≠ mis then
      throw <| IO.userError s!"mismatch count {bad} against {mis}"
  if c.i ≠ c.toks.size then
    throw <| IO.userError s!"trailing tokens at {c.i}"
  IO.println s!"compared 65536 inputs, {hostile} hostile scores, {nScorers} scorers"
  pure 0
