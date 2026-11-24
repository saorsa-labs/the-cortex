import Init
import Weights.Checker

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

def sliceVec (xs : Array Int) (start n : Nat) : Except String (Vector Int n) := do
  let a := xs.extract start (start + n)
  dite (a.size = n)
    (fun h => pure ⟨a, h⟩)
    (fun _ => throw s!"need {n} weights")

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
  let s1 ← c.next
  let tag := s1.1
  let s2 ← s1.2.next
  let feat := s2.1
  let s3 ← s2.2.next
  let stepN := s3.1
  let s4 ← s3.2.next
  let weight := s4.1
  let s5 ← s4.2.next
  let limit := s5.1
  let c := s5.2
  let step ← natOf stepN
  let feature ← if tag == 0 || tag == 1 || tag == 3 then featureOf feat else pure .rtt
  let result : Except String (CheckFailure × Cursor) :=
    match tag with
    | 0 => Except.ok (CheckFailure.direction feature step weight, c)
    | 1 => Except.ok (CheckFailure.primaryNotQuantized feature step weight, c)
    | 2 => Except.ok (CheckFailure.tieSpreadTooLarge weight, c)
    | 3 => Except.ok (CheckFailure.stepLimit feature step weight limit, c)
    | 4 => Except.ok (CheckFailure.baseLimit weight, c)
    | _ => Except.error s!"bad failure tag {tag}"
  result

def passNote (lean : Except (List CheckFailure) CheckReport) (tie primary tieStep : Int) :
    Option String :=
  match lean with
  | .ok report =>
    if report.tieSpread ≠ tie || report.maxPrimaryStep ≠ primary || report.maxTieStep ≠ tieStep then
      some "report mismatch"
    else
      none
  | .error _ => some "lean rejected"

def failNote (lean : Except (List CheckFailure) CheckReport) (failures : List CheckFailure) :
    Option String :=
  match lean with
  | .error got => if got ≠ failures then some "failure list mismatch" else none
  | .ok _ => some "lean accepted"

def run {α : Type} (e : Except String α) : IO α :=
  match e with
  | .ok a => pure a
  | .error m => throw <| IO.userError m

end CheckDiff

open CheckDiff

def main : IO UInt32 := do
  let text ← (← IO.getStdin).readToEnd
  let mut c : Cursor := { toks := tokensOf text, i := 0 }
  let s0 ← run c.next
  let n := s0.1
  c := s0.2
  let n ← run (natOf n)
  for caseIndex in [:n] do
    let s1 ← run (readTable c)
    let table := s1.1
    let s2 ← run s1.2.next
    let tag := s2.1
    c := s2.2
    let lean := check table
    if tag == 0 then
      let s3 ← run c.next
      let tie := s3.1
      let s4 ← run s3.2.next
      let primary := s4.1
      let s5 ← run s4.2.next
      let tieStep := s5.1
      c := s5.2
      let note := passNote lean tie primary tieStep
      if note.isSome then
        throw <| IO.userError s!"{note.getD "report mismatch"} at case {caseIndex}"
    else if tag == 1 then
      let s3 ← run c.next
      let countN := s3.1
      c := s3.2
      let count ← run (natOf countN)
      let mut failures : List CheckFailure := []
      for _ in [:count] do
        let s4 ← run (readFailure c)
        let failure := s4.1
        c := s4.2
        failures := List.append failures [failure]
      let note := failNote lean failures
      if note.isSome then
        throw <| IO.userError s!"{note.getD "failure list mismatch"} at case {caseIndex}"
    else
      throw <| IO.userError s!"bad result tag {tag} at case {caseIndex}"
  if c.i ≠ c.toks.size then
    throw <| IO.userError "trailing tokens"
  IO.println s!"compared {n} checks"
  pure 0
