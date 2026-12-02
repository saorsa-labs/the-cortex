import TrialWatch

open TrialWatch

namespace TrialWatchDiff

/-
Differential test, not a proof. Each line is a stream of paired integer
samples, two integers per sample (typical, then total). Prints the trial
verdict and the watch outcome, each with the count at which the fold stopped
updating.
-/

def parseInt (s : String) : Option Int :=
  if s.startsWith "-" then
    (s.drop 1).toNat?.bind fun n => some (-(n : Int))
  else
    s.toNat?.bind fun n => some (n : Int)

def pairs : List Int → Option (List Paired)
  | [] => some []
  | t :: o :: rest =>
    match pairs rest with
    | some ps => some (⟨t, o⟩ :: ps)
    | none => none
  | _ => none

def verdictName : Option Verdict → String
  | none => "none"
  | some .adopted => "adopted"
  | some .stopped => "stopped"
  | some .rejected => "rejected"

def outcomeName : PeriodOutcome → String
  | .running => "running"
  | .removed => "removed"
  | .periodEnd => "periodEnd"

def report (xs : List Paired) : String :=
  let trial := runTrial pairedTest xs
  let period := runPeriod pairedTest xs
  s!"trial {verdictName trial.verdict} {trial.stats.typical.n} period {outcomeName period.outcome} {period.stats.typical.n}"

def tokensOf (s : String) : List String := Id.run do
  let mut cur : String := ""
  let mut out : List String := []
  for c in s.toList do
    if c = ' ' || c = '\t' || c = '\r' then
      if cur ≠ "" then
        out := out ++ [cur]
        cur := ""
    else
      cur := cur.push c
  if cur ≠ "" then
    out := out ++ [cur]
  return out

def reportLine (line : String) : IO String := do
  let mut ints : List Int := []
  for tok in tokensOf line do
    let some n := parseInt tok | throw <| IO.userError s!"bad integer {tok}"
    ints := ints ++ [n]
  let some xs := pairs ints | throw <| IO.userError "a stream needs an even number of integers"
  return report xs

end TrialWatchDiff

def main : IO UInt32 := do
  let text ← (← IO.getStdin).readToEnd
  let mut n : Nat := 0
  for line in text.splitOn "\n" do
    if TrialWatchDiff.tokensOf line = [] then
      continue
    IO.println (← TrialWatchDiff.reportLine line)
    n := n + 1
  if n = 0 then
    throw <| IO.userError "no streams"
  return 0
