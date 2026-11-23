import Band.Basic

namespace Band

/- Reference checks from the policy-poc unit tests.
   `F` is the rtt level. The rule is the fixed rule's rtt term
   (`-1500 * rtt`) with delivery at its top level and every other term zero. -/

private def rttRule (r : Nat) : Int := -1500 * r

example :
    (bandPick rttRule none [⟨9, 3⟩, ⟨2, 1⟩, ⟨1, 1⟩] 0).chosen = some 2 := by
  decide

example :
    (bandPick rttRule (some fun r : Nat => (r : Int)) [⟨1, 0⟩, ⟨2, 1⟩, ⟨3, 15⟩] 1500).chosen =
      some 1 := by
  decide

example :
    (bandPick rttRule (some fun _ : Nat => (0 : Int)) [⟨1, 1⟩, ⟨0, 0⟩] 10000).chosen = some 1 := by
  decide

example :
    (bandPick rttRule none ([] : List (Candidate Nat)) 10).chosen = none := by
  decide

end Band
