import Init
import Band.Basic

open Band

namespace BandDiff

/-
Differential test, not a proof. Reads the cases emitted by
`reference/src/bin/dump_cases.rs` and checks that `bandPick` agrees with
`band_pick` on every output field.
-/

structure Row where
  id : Nat
  ruleScore : Int
  policyScore : Int

def parseInt (s : String) : Option Int :=
  if s.startsWith "-" then
    (s.drop 1).toNat?.bind fun n => some (-(n : Int))
  else
    s.toNat?.bind fun n => some (n : Int)

/-- `-1` is the reference's encoding of `none`. Any other negative is a bad token. -/
def optNat (n : Int) : Option (Option Nat) :=
  if n = -1 then some none else if 0 ≤ n then some (some n.toNat) else none

def tokensOf (s : String) : Array String := Id.run do
  let mut cur : String := ""
  let mut out : Array String := #[]
  for c in s.toList do
    if c = ' ' || c = '\n' || c = '\t' || c = '\r' then
      if cur ≠ "" then
        out := out.push cur
        cur := ""
    else
      cur := cur.push c
  if cur ≠ "" then
    out := out.push cur
  return out

def readCand (toks : Array String) (i : Nat) : Option (Candidate Row) := do
  let id ← (toks[i]!).toNat?
  let rule ← parseInt (toks[i + 1]!)
  let pol ← parseInt (toks[i + 2]!)
  some ⟨id, ⟨id, rule, pol⟩⟩

def readOutcome (toks : Array String) (i : Nat) : Option PickOutcome := do
  let c ← optNat (← parseInt (toks[i]!))
  let r ← optNat (← parseInt (toks[i + 1]!))
  let best ← parseInt (toks[i + 2]!)
  let chosen ← parseInt (toks[i + 3]!)
  let elig ← (toks[i + 4]!).toNat?
  some ⟨c, r, best, chosen, elig⟩

def runCase (hasPolicy : Bool) (margin : Int) (cs : List (Candidate Row)) : PickOutcome :=
  let rule : Row → Int := fun row => row.ruleScore
  let policy := if hasPolicy then some (fun row : Row => row.policyScore) else none
  bandPick rule policy cs margin

def checkFrom (toks : Array String) (i n : Nat) : IO Nat := do
  if i ≥ toks.size then
    return n
  if i + 3 > toks.size then
    throw <| IO.userError "truncated case header"
  let some margin := parseInt toks[i]! | throw <| IO.userError "bad margin"
  let some flag := toks[i + 1]!.toNat? | throw <| IO.userError "bad policy flag"
  if flag ≠ 0 && flag ≠ 1 then
    throw <| IO.userError "bad policy flag"
  let some count := toks[i + 2]!.toNat? | throw <| IO.userError "bad count"
  let next := i + 3 + 3 * count + 5
  if next > toks.size then
    throw <| IO.userError "truncated case"
  let mut j := i + 3
  let mut cs : Array (Candidate Row) := #[]
  for _ in [:count] do
    let some c := readCand toks j | throw <| IO.userError "bad candidate"
    cs := cs.push c
    j := j + 3
  let some rust := readOutcome toks j | throw <| IO.userError "bad rust outcome"
  let lean := runCase (flag = 1) margin cs.toList
  if lean ≠ rust then
    throw <| IO.userError s!"mismatch at case {n}"
  checkFrom toks next (n + 1)
termination_by toks.size - i
decreasing_by
  simp_wf
  omega

end BandDiff

def main : IO UInt32 := do
  let text ← (← IO.getStdin).readToEnd
  let n ← BandDiff.checkFrom (BandDiff.tokensOf text) 0 0
  if n = 0 then
    throw <| IO.userError "no cases compared"
  IO.println s!"compared {n}"
  return 0
