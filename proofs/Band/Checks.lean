import Band.Basic

namespace Band

/-
These are tests, not proofs of the quantified band property. They replay the
four policy-poc unit tests and add cases that pin tie-breaking.

`F` is the rtt level. The fixtures use loss 0, delivery 7, age 0 and balance 0.
In the reference rule, delivery level 7 contributes 0, and the other terms are
0, so the score is exactly the rtt term `-1500 * rtt`.
-/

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

/-- Reference unit test: no policy, tie on the better rtt, lower id wins. -/
theorem check_noPolicy_tie :
    bandPick rttRule none [⟨9, 3⟩, ⟨2, 1⟩, ⟨1, 1⟩] 0 = noPolicyTie := by
  decide

/-- Reference unit test: a slow-loving policy is kept inside the band. -/
theorem check_slow_lover :
    bandPick rttRule (some fun r : Nat => (r : Int)) [⟨1, 0⟩, ⟨2, 1⟩, ⟨3, 15⟩] 1500 =
      slowLover := by
  decide

/-- Reference unit test: a flat policy on `[⟨1, 1⟩, ⟨0, 0⟩]`. The rule's choice
    also has the lower id, so this alone does not force the prefer branch. -/
theorem check_flat_lower_id :
    bandPick rttRule (some fun _ : Nat => (0 : Int)) [⟨1, 1⟩, ⟨0, 0⟩] 10000 = flatPrefer := by
  decide

/-- Reference unit test: an empty candidate list. -/
theorem check_empty :
    bandPick rttRule none ([] : List (Candidate Nat)) 10 = emptyPick := by
  decide

/-- The rule's choice is index 1 (id 1). Index 0 has the lower id. A flat
    policy must keep index 1; deleting the prefer branch would pick index 0. -/
theorem check_prefer_overrides_lower_id :
    bandPick rttRule (some fun _ : Nat => (0 : Int)) [⟨0, 1⟩, ⟨1, 0⟩] 10000 =
      { chosen := some 1, ruleChoice := some 1, ruleBestScore := 0,
        chosenRuleScore := 0, eligible := 2 } := by
  decide

/-- Equal ids break toward the lower index. -/
theorem check_duplicate_id_lower_index :
    bandPick rttRule none [⟨1, 1⟩, ⟨1, 1⟩] 0 =
      { chosen := some 0, ruleChoice := some 0, ruleBestScore := -1500,
        chosenRuleScore := -1500, eligible := 2 } := by
  decide

/-- A negative margin is the zero-margin pick, including every reported field. -/
theorem check_negative_margin :
    bandPick rttRule none [⟨9, 3⟩, ⟨2, 1⟩, ⟨1, 1⟩] (-5) = noPolicyTie := by
  decide

/-- The rule's choice (index 0) is not among the policy maxima. The tie on the
    policy score goes to the lower id, which is index 2, not index 1. -/
theorem check_policy_tie_excludes_rule_choice :
    bandPick (fun _ : Nat => (0 : Int))
      (some fun r : Nat => if r = 0 then (0 : Int) else 10)
      [⟨0, 0⟩, ⟨5, 1⟩, ⟨1, 2⟩] 0 =
      { chosen := some 2, ruleChoice := some 0, ruleBestScore := 0,
        chosenRuleScore := 0, eligible := 3 } := by
  decide

end Band
