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
  return out

structure Cursor where
  toks : Array String
  i : Nat

def Cursor.next (c : Cursor) : Except String (Int × Cursor) :=
  if h : c.i < c.toks.size then
    match parseInt c.toks[c.i] with
    | some n => .ok (n, { c with i := c.i + 1 })
    | none => .error s!"bad integer at token {c.i}"
  else
    .error "truncated input"

/-- Tail-recursive so a run of 65,536 scores does not build a deep stack. -/
def readN (c : Cursor) (n : Nat) : Except String (Array Int × Cursor) :=
  go n c #[]
where
  go : Nat → Cursor → Array Int → Except String (Array Int × Cursor)
    | 0, c, acc => .ok (acc, c)
    | n + 1, c, acc =>
      match c.next with
      | .error e => .error e
      | .ok (v, c) => go n c (acc.push v)
  termination_by n => n

def natOf (n : Int) : Except String Nat :=
  if n < 0 then .error s!"negative count {n}" else .ok n.toNat

def sliceVec (xs : Array Int) (start n : Nat) : Except String (Vector Int n) := do
  let a := xs.extract start (start + n)
  if h : a.size = n then
    return ⟨a, h⟩
  else
    throw s!"need {n} weights at {start}"

def readTable (c : Cursor) : Except String (PointsTable × Cursor) := do
  let (nums, c) ← readN c 44
  let some base := nums[0]? | throw "empty table"
  let rtt ← sliceVec nums 1 15
  let loss ← sliceVec nums 16 7
  let delivery ← sliceVec nums 23 7
  let age ← sliceVec nums 30 7
  let balance ← sliceVec nums 37 7
  return ({ base, steps := { rtt, loss, delivery, age, balance } }, c)

def tableNums (t : PointsTable) : Array Int :=
  #[t.base] ++ (t.steps.of .rtt ++ t.steps.of .loss ++ t.steps.of .delivery ++
    t.steps.of .age ++ t.steps.of .balance).toArray

def mkFeat (r l d a b : Nat) : Option Features :=
  if hr : r < 16 then
    if hl : l < 8 then
      if hd : d < 8 then
        if ha : a < 8 then
          if hb : b < 8 then
            some ⟨⟨r, hr⟩, ⟨l, hl⟩, ⟨d, hd⟩, ⟨a, ha⟩, ⟨b, hb⟩⟩
          else none
        else none
      else none
    else none
  else none

def run {α : Type} (e : Except String α) : IO α :=
  match e with
  | .ok a => return a
  | .error m => throw <| IO.userError m

end WeightsDiff

open WeightsDiff

def main : IO UInt32 := do
  let text ← (← IO.getStdin).readToEnd
  let mut c : Cursor := { toks := tokensOf text, i := 0 }
  let (fixedNums, c1) ← run (readN c 44)
  c := c1
  if fixedNums != tableNums fixedRuleTable then
    throw <| IO.userError "fixed-rule table mismatch"
  for i in [:65536] do
    let (idx, c1) ← run c.next
    let (r, c1) ← run c1.next
    let (l, c1) ← run c1.next
    let (d, c1) ← run c1.next
    let (a, c1) ← run c1.next
    let (b, c1) ← run c1.next
    let (rule, c1) ← run c1.next
    let (table, c1) ← run c1.next
    c := c1
    if idx != i then
      throw <| IO.userError s!"index {idx} at position {i}"
    let r ← run (natOf r)
    let l ← run (natOf l)
    let d ← run (natOf d)
    let a ← run (natOf a)
    let b ← run (natOf b)
    let some feat := mkFeat r l d a b | throw <| IO.userError s!"bad levels at {i}"
    let some decoded := Features.ofIndex i | throw <| IO.userError s!"ofIndex {i}"
    if feat != decoded then
      throw <| IO.userError s!"levels at {i}"
    if fixedRule decoded != rule then
      throw <| IO.userError s!"rule score at {i}"
    if (fromScorer fixedRule).score decoded != table then
      throw <| IO.userError s!"table score at {i}"
  let (nTables, c1) ← run c.next
  c := c1
  let nTables ← run (natOf nTables)
  let mut hostile : Nat := 0
  for _ in [:nTables] do
    let (table, c1) ← run (readTable c)
    let (m, c1) ← run c1.next
    let m ← run (natOf m)
    c := c1
    for _ in [:m] do
      let (idx, c1) ← run c.next
      let (score, c1) ← run c1.next
      c := c1
      let i ← run (natOf idx)
      let some feat := Features.ofIndex i | throw <| IO.userError s!"hostile index {i}"
      if table.score feat != score then
        throw <| IO.userError s!"hostile score at {i}"
      hostile := hostile + 1
  let (nScorers, c1) ← run c.next
  c := c1
  let nScorers ← run (natOf nScorers)
  for _ in [:nScorers] do
    let (mis, c1) ← run c.next
    let (rustNums, c1) ← run (readN c1 44)
    let (arr, c1) ← run (readN c1 65536)
    c := c1
    if arr.size != 65536 then
      throw <| IO.userError "scorer length"
    let scorer : Features → Int := fun f => arr[f.index]?.getD 0
    let table := fromScorer scorer
    if tableNums table != rustNums then
      throw <| IO.userError "scorer table mismatch"
    let mut bad : Nat := 0
    for i in [:65536] do
      match Features.ofIndex i with
      | some feat =>
        if table.score feat != scorer feat then
          bad := bad + 1
      | none =>
        bad := bad + 1
    let mis ← run (natOf mis)
    if bad != mis then
      throw <| IO.userError s!"mismatch count {bad} against {mis}"
  if c.i != c.toks.size then
    throw <| IO.userError s!"trailing tokens at {c.i}"
  IO.println s!"compared 65536 inputs, {hostile} hostile scores, {nScorers} scorers"
  return 0
