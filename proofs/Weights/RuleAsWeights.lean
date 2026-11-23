import Weights.Index

namespace Weights

/-! V3. The fixed rule, written as a points table, scores every input the same
way. The argument is structural: the 43 step weights are the per-level
differences of the rule along the five axes, each contribution adds back the
corresponding term, and every partial sum lies in −50900..56, inside `i64`,
so the saturating additions are plain additions. -/

theorem clampI64_of_inI64 {z : Int} (h : inI64 z) : clampI64 z = z := by
  unfold clampI64
  have h1 : ¬ z < i64Min := Int.not_lt.mpr h.1
  have h2 : ¬ i64Max < z := Int.not_lt.mpr h.2
  simp [h1, h2]

theorem satAdd_eq {a b : Int} (h : inI64 (a + b)) : satAdd a b = a + b := by
  simp [satAdd, clampI64_of_inI64 h]

theorem satSub_eq {a b : Int} (h : inI64 (a - b)) : satSub a b = a - b := by
  simp [satSub, clampI64_of_inI64 h]

private theorem foldl_add_mul (c : Int) : ∀ (n : Nat) (acc : Int),
    (List.replicate n c).foldl (· + ·) acc = acc + (n : Int) * c
  | 0, acc => by simp
  | n + 1, acc => by
    rw [List.replicate_succ, List.foldl_cons, foldl_add_mul c n (acc + c)]
    calc
      acc + c + (n : Int) * c = acc + (c + (n : Int) * c) := by rw [Int.add_assoc]
      _ = acc + ((n : Int) * c + c) := by rw [Int.add_comm c ((n : Int) * c)]
      _ = acc + ((n : Int) * c + 1 * c) := by rw [Int.one_mul]
      _ = acc + ((n : Int) + 1) * c := by rw [← Int.add_mul]
      _ = acc + ((n + 1 : Nat) : Int) * c := by simp [Int.natCast_add]

private theorem foldl_sat_mul {c acc : Int} {n : Nat}
    (h : ∀ i, i ≤ n → inI64 (acc + (i : Int) * c)) :
    (List.replicate n c).foldl satAdd acc = acc + (n : Int) * c := by
  suffices (List.replicate n c).foldl satAdd acc = (List.replicate n c).foldl (· + ·) acc by
    rw [this, foldl_add_mul]
  induction n generalizing acc with
  | zero => simp
  | succ n ih =>
    rw [List.replicate_succ, List.foldl_cons, List.foldl_cons]
    have hx : inI64 (acc + c) := by
      have := h 1 (Nat.le_add_left 1 n)
      simpa using this
    rw [satAdd_eq hx]
    apply ih
    intro i hi
    have hnext := h (i + 1) (Nat.add_le_add_right hi 1)
    have he : acc + c + (i : Int) * c = acc + ((i + 1 : Nat) : Int) * c := by
      calc
        acc + c + (i : Int) * c = acc + (c + (i : Int) * c) := by rw [Int.add_assoc]
        _ = acc + ((i : Int) * c + c) := by rw [Int.add_comm c ((i : Int) * c)]
        _ = acc + ((i : Int) * c + 1 * c) := by rw [Int.one_mul]
        _ = acc + ((i : Int) + 1) * c := by rw [← Int.add_mul]
        _ = acc + ((i + 1 : Nat) : Int) * c := by simp [Int.natCast_add]
    rw [he]
    exact hnext

theorem rttTerm_eq (l : Nat) : rttTerm l = (-1500 : Int) * l := by
  unfold rttTerm QUANT
  have hc : (-15 : Int) * 100 = -1500 := by decide
  rw [hc]

theorem lossTerm_eq (l : Nat) : lossTerm l = (-1200 : Int) * l := by
  unfold lossTerm QUANT
  have hc : (-12 : Int) * 100 = -1200 := by decide
  rw [hc]

theorem deliveryTerm_zero : deliveryTerm 0 = -20000 := by decide

private theorem rttTerm_bounds (l : Nat) (hl : l ≤ 15) : -22500 ≤ rttTerm l ∧ rttTerm l ≤ 0 := by
  rw [rttTerm_eq]
  induction l with
  | zero => decide
  | succ l ih =>
    have := ih (Nat.le_of_succ_le hl)
    omega

private theorem lossTerm_bounds (l : Nat) (hl : l ≤ 7) : -8400 ≤ lossTerm l ∧ lossTerm l ≤ 0 := by
  rw [lossTerm_eq]
  induction l with
  | zero => decide
  | succ l ih =>
    have := ih (Nat.le_of_succ_le hl)
    omega

private theorem deliveryTerm_bounds (l : Nat) (hl : l ≤ 7) :
    -20000 ≤ deliveryTerm l ∧ deliveryTerm l ≤ 0 := by
  match l with
  | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 => decide
  | n + 8 => omega

private theorem balanceTerm_bounds (l : Nat) (hl : l ≤ 7) :
    0 ≤ balanceTerm l ∧ balanceTerm l ≤ 56 := by
  unfold balanceTerm
  induction l with
  | zero => decide
  | succ l ih =>
    have := ih (Nat.le_of_succ_le hl)
    omega

private theorem const_inI64 {c : Int} {n : Nat}
    (h : ∀ i, i ≤ n → -((2 : Int) ^ 62) ≤ (i : Int) * c ∧ (i : Int) * c ≤ 2 ^ 62) :
    ∀ i, i ≤ n → inI64 ((i : Int) * c) := by
  intro i hi
  have := h i hi
  unfold inI64 i64Min i64Max
  omega

private theorem mul_neg1500_inI64 (i : Nat) (hi : i ≤ 15) : inI64 ((i : Int) * (-1500)) := by
  apply const_inI64 (n := 15) (c := -1500) _ i hi
  intro j hj
  induction j with
  | zero => decide
  | succ j ih =>
    have := ih (Nat.le_of_succ_le hj)
    omega

private theorem mul_neg1200_inI64 (i : Nat) (hi : i ≤ 7) : inI64 ((i : Int) * (-1200)) := by
  apply const_inI64 (n := 7) (c := -1200) _ i hi
  intro j hj
  induction j with
  | zero => decide
  | succ j ih =>
    have := ih (Nat.le_of_succ_le hj)
    omega

private theorem mul_8_inI64 (i : Nat) (hi : i ≤ 7) : inI64 ((i : Int) * 8) := by
  apply const_inI64 (n := 7) (c := 8) _ i hi
  intro j hj
  induction j with
  | zero => decide
  | succ j ih =>
    have := ih (Nat.le_of_succ_le hj)
    omega

private theorem mul_0_inI64 (i : Nat) : inI64 ((i : Int) * 0) := by
  rw [Int.mul_zero]
  unfold inI64 i64Min i64Max
  decide

/-- The fixed rule's 43 step weights, read along each axis. -/
private theorem axis_rtt : axisSteps fixedRule .rtt 15 = List.replicate 15 (-1500) := by decide
private theorem axis_loss : axisSteps fixedRule .loss 7 = List.replicate 7 (-1200) := by decide
private theorem axis_delivery :
    axisSteps fixedRule .delivery 7 = [5000, 11000, 1000, 1000, 800, 600, 600] := by decide
private theorem axis_age : axisSteps fixedRule .age 7 = List.replicate 7 0 := by decide
private theorem axis_balance : axisSteps fixedRule .balance 7 = List.replicate 7 8 := by decide

private theorem of_rtt : (fromScorer fixedRule).steps.of .rtt = List.replicate 15 (-1500) := by
  simp only [fromScorer, FeatureSteps.of, Vector.toList, List.toList_toArray, axis_rtt]
private theorem of_loss : (fromScorer fixedRule).steps.of .loss = List.replicate 7 (-1200) := by
  simp only [fromScorer, FeatureSteps.of, Vector.toList, List.toList_toArray, axis_loss]
private theorem of_delivery :
    (fromScorer fixedRule).steps.of .delivery = [5000, 11000, 1000, 1000, 800, 600, 600] := by
  simp only [fromScorer, FeatureSteps.of, Vector.toList, List.toList_toArray, axis_delivery]
private theorem of_age : (fromScorer fixedRule).steps.of .age = List.replicate 7 0 := by
  simp only [fromScorer, FeatureSteps.of, Vector.toList, List.toList_toArray, axis_age]
private theorem of_balance : (fromScorer fixedRule).steps.of .balance = List.replicate 7 8 := by
  simp only [fromScorer, FeatureSteps.of, Vector.toList, List.toList_toArray, axis_balance]

private theorem contrib_const (k : Feature) (c : Int) (n level : Nat)
    (hs : (fromScorer fixedRule).steps.of k = List.replicate n c) (hl : level ≤ n)
    (hin : ∀ i, i ≤ level → inI64 ((i : Int) * c)) :
    (fromScorer fixedRule).contribution k level = (level : Int) * c := by
  unfold PointsTable.contribution
  rw [hs, List.take_replicate, Nat.min_eq_left hl]
  have hfold := foldl_sat_mul (c := c) (acc := 0) (n := level)
    (fun i hi => by simpa using hin i hi)
  simpa using hfold

private def deliverySteps : List Int := [5000, 11000, 1000, 1000, 800, 600, 600]

private theorem delivery_contrib (level : Nat) (hl : level ≤ 7) :
    (deliverySteps.take level).foldl satAdd 0 = deliveryTerm level - deliveryTerm 0 := by
  match level with
  | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 => decide
  | n + 8 => omega

private theorem contrib_rtt (level : Nat) (hl : level ≤ 15) :
    (fromScorer fixedRule).contribution .rtt level = rttTerm level := by
  rw [contrib_const .rtt (-1500) 15 level of_rtt hl
    (fun i hi => mul_neg1500_inI64 i (Nat.le_trans hi hl)), rttTerm_eq, Int.mul_comm]

private theorem contrib_loss (level : Nat) (hl : level ≤ 7) :
    (fromScorer fixedRule).contribution .loss level = lossTerm level := by
  rw [contrib_const .loss (-1200) 7 level of_loss hl
    (fun i hi => mul_neg1200_inI64 i (Nat.le_trans hi hl)), lossTerm_eq, Int.mul_comm]

private theorem contrib_delivery (level : Nat) (hl : level ≤ 7) :
    (fromScorer fixedRule).contribution .delivery level = deliveryTerm level - deliveryTerm 0 := by
  unfold PointsTable.contribution
  rw [of_delivery]
  exact delivery_contrib level hl

private theorem contrib_age (level : Nat) (hl : level ≤ 7) :
    (fromScorer fixedRule).contribution .age level = 0 := by
  rw [contrib_const .age 0 7 level of_age hl (fun i _ => mul_0_inI64 i)]
  simp

private theorem contrib_balance (level : Nat) (hl : level ≤ 7) :
    (fromScorer fixedRule).contribution .balance level = balanceTerm level := by
  rw [contrib_const .balance 8 7 level of_balance hl
    (fun i hi => mul_8_inI64 i (Nat.le_trans hi hl))]
  simp [balanceTerm, Int.mul_comm]

private theorem base_eq : (fromScorer fixedRule).base = deliveryTerm 0 := by
  simp [fromScorer, fixedRule, primary, Features.zero, rttTerm, lossTerm, ageTerm, balanceTerm, QUANT]

theorem fixedRule_bounds (f : Features) : -50900 ≤ fixedRule f ∧ fixedRule f ≤ 56 := by
  unfold fixedRule primary
  have hr := rttTerm_bounds f.rtt.val (Nat.le_sub_one_of_lt f.rtt.isLt)
  have hl := lossTerm_bounds f.loss.val (Nat.le_sub_one_of_lt f.loss.isLt)
  have hd := deliveryTerm_bounds f.delivery.val (Nat.le_sub_one_of_lt f.delivery.isLt)
  have hb := balanceTerm_bounds f.balance.val (Nat.le_sub_one_of_lt f.balance.isLt)
  simp [ageTerm] at *
  omega

/-- V3. The fixed rule written as weights scores every one of the 65,536
    inputs exactly as the rule does (i64 saturating semantics included). -/
theorem fixedRule_as_weights (f : Features) :
    (fromScorer fixedRule).score f = fixedRule f := by
  have hr := rttTerm_bounds f.rtt.val (Nat.le_sub_one_of_lt f.rtt.isLt)
  have hl := lossTerm_bounds f.loss.val (Nat.le_sub_one_of_lt f.loss.isLt)
  have hd := deliveryTerm_bounds f.delivery.val (Nat.le_sub_one_of_lt f.delivery.isLt)
  have hb := balanceTerm_bounds f.balance.val (Nat.le_sub_one_of_lt f.balance.isLt)
  have hR := contrib_rtt f.rtt.val (Nat.le_sub_one_of_lt f.rtt.isLt)
  have hL := contrib_loss f.loss.val (Nat.le_sub_one_of_lt f.loss.isLt)
  have hD := contrib_delivery f.delivery.val (Nat.le_sub_one_of_lt f.delivery.isLt)
  have hA := contrib_age f.age.val (Nat.le_sub_one_of_lt f.age.isLt)
  have hB := contrib_balance f.balance.val (Nat.le_sub_one_of_lt f.balance.isLt)
  simp only [PointsTable.score, Feature.all, Features.get, List.foldl_cons, List.foldl_nil,
    hR, hL, hD, hA, hB, base_eq]
  have s1 : inI64 (deliveryTerm 0 + rttTerm f.rtt.val) := by
    rw [deliveryTerm_zero]
    unfold inI64 i64Min i64Max
    omega
  rw [satAdd_eq s1]
  have s2 : inI64 (deliveryTerm 0 + rttTerm f.rtt.val + lossTerm f.loss.val) := by
    rw [deliveryTerm_zero]
    unfold inI64 i64Min i64Max
    omega
  rw [satAdd_eq s2]
  have s3 : inI64 (deliveryTerm 0 + rttTerm f.rtt.val + lossTerm f.loss.val +
      (deliveryTerm f.delivery.val - deliveryTerm 0)) := by
    unfold inI64 i64Min i64Max
    omega
  rw [satAdd_eq s3]
  have s4 : inI64 (deliveryTerm 0 + rttTerm f.rtt.val + lossTerm f.loss.val +
      (deliveryTerm f.delivery.val - deliveryTerm 0) + 0) := by
    unfold inI64 i64Min i64Max
    omega
  rw [satAdd_eq s4]
  have s5 : inI64 (deliveryTerm 0 + rttTerm f.rtt.val + lossTerm f.loss.val +
      (deliveryTerm f.delivery.val - deliveryTerm 0) + 0 + balanceTerm f.balance.val) := by
    unfold inI64 i64Min i64Max
    omega
  rw [satAdd_eq s5]
  unfold fixedRule primary
  simp [ageTerm]
  omega

/-- V3, enumerated form: what the reference test checks, over `Features.all`. -/
theorem fixedRule_as_weights_all :
    (Features.all.all fun f => (fromScorer fixedRule).score f == fixedRule f) = true := by
  rw [List.all_eq_true]
  intro f _
  rw [fixedRule_as_weights]
  exact BEq.rfl

/-- The 44 numbers of the fixed rule as a table: the base, then 43 steps. -/
def fixedRuleTable : PointsTable := fromScorer fixedRule

theorem fixedRuleTable_numbers :
    fixedRuleTable.base = -20000 ∧
    fixedRuleTable.steps.of .rtt = List.replicate 15 (-1500) ∧
    fixedRuleTable.steps.of .loss = List.replicate 7 (-1200) ∧
    fixedRuleTable.steps.of .delivery = [5000, 11000, 1000, 1000, 800, 600, 600] ∧
    fixedRuleTable.steps.of .age = List.replicate 7 0 ∧
    fixedRuleTable.steps.of .balance = List.replicate 7 8 := by
  unfold fixedRuleTable
  refine ⟨?_, of_rtt, of_loss, of_delivery, of_age, of_balance⟩
  rw [base_eq, deliveryTerm_zero]

theorem weightCount_eq : weightCount = 44 := by decide
theorem stepCount_eq : stepCount = 43 := by decide

end Weights
