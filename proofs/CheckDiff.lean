import Init
import Weights

open Weights

namespace CheckDiff

/-
Differential test, not a proof. Reads `dump_check` and compares `check`
with `Checker::check`, including the reference failure order.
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

def sliceVec (xs : Array Int) (start n : Nat) : Except String (Vector Int n) := do
  let a := xs.extract start (start + n)
  if h : a.size = n then
    return ⟨a, h⟩
  else
    throw s!"need {n} weights"

def readTable (c : Cursor) : Except String (PointsTable × Cursor) := do
  let (nums, c) ← readN c 44
  let some base := nums[0]? | throw "empty table"
  let rtt ← sliceVec nums 1 15
  let loss ← sliceVec nums 16 7
  let delivery ← sliceVec nums 23 7
  let age ← sliceVec nums 30 7
  let balance ← sliceVec nums 37 7
  return ({ base, steps := { rtt, loss, delivery, age, balance } }, c)

def featureOf (n : Int) : Except String Feature :=
  match n with
  | 0 => .ok .rtt
  | 1 => .ok .loss
  | 2 => .ok .delivery
  | 3 => .ok .age
  | 4 => .ok .balance
  | _ => .error s!"bad feature {n}"

def natOf (n : Int) : Except String Nat :=
  if n < 0 then .error s!"negative {n}" else .ok n.toNat

def readFailure (c : Cursor) : Except String (CheckFailure × Cursor) := do
  let (tag, c) ← c.next
  let (feat, c) ← c.next
  let (step, c) ← c.next
  let (weight, c) ← c.next
  let (limit, c) ← c.next
  let step ← natOf step
  match tag with
  | 0 => return (CheckFailure.direction (← featureOf feat) step weight, c)
  | 1 => return (CheckFailure.primaryNotQuantized (← featureOf feat) step weight, c)
  | 2 => return (CheckFailure.tieSpreadTooLarge weight, c)
  | 3 =>
    let feature ← featureOf feat
    return (CheckFailure.stepLimit feature step weight limit, c)
  | 4 => return (CheckFailure.baseLimit weight, c)
  | _ => throw s!"bad failure tag {tag}"

def run {α : Type} (e : Except String α) : IO α :=
  match e with
  | .ok a => return a
  | .error m => throw <| IO.userError m

end CheckDiff

open CheckDiff

def main : IO UInt32 := do
  let text ← (← IO.getStdin).readToEnd
  let mut c : Cursor := { toks := tokensOf text, i := 0 }
  let (n, c1) ← run c.next
  c := c1
  let n ← run (natOf n)
  for caseIndex in [:n] do
    let (table, c1) ← run (readTable c)
    let (tag, c1) ← run c1.next
    c := c1
    let lean := check table
    if tag == 0 then
      let (tie, c1) ← run c.next
      let (primary, c1) ← run c1.next
      let (tieStep, c1) ← run c1.next
      c := c1
      match lean with
      | .ok report =>
        if report.tieSpread != tie || report.maxPrimaryStep != primary ||
            report.maxTieStep != tieStep then
          throw <| IO.userError s!"report mismatch at case {caseIndex}"
      | .error _ =>
        throw <| IO.userError s!"lean rejected case {caseIndex}"
    else if tag == 1 then
      let (count, c1) ← run c.next
      c := c1
      let count ← run (natOf count)
      let mut failures : List CheckFailure := []
      for _ in [:count] do
        let (failure, c1) ← run (readFailure c)
        c := c1
        failures := failures ++ [failure]
      match lean with
      | .error got =>
        if got != failures then
          throw <| IO.userError s!"failure list mismatch at case {caseIndex}"
      | .ok _ =>
        throw <| IO.userError s!"lean accepted case {caseIndex}"
    else
      throw <| IO.userError s!"bad result tag {tag} at case {caseIndex}"
  if c.i != c.toks.size then
    throw <| IO.userError "trailing tokens"
  IO.println s!"compared {n} checks"
  return 0
