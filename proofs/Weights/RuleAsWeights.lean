import Init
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
    have h1 : acc + c + (n : Int) * c = acc + (c + (n : Int) * c) := by rw [Int.add_assoc]
    have h2 : acc + (c + (n : Int) * c) = acc + ((n : Int) * c + c) := by
      rw [Int.add_comm c ((n : Int) * c)]
    have h3 : acc + ((n : Int) * c + c) = acc + ((n : Int) * c + 1 * c) := by
      rw [Int.one_mul]
    have h4 : acc + ((n : Int) * c + 1 * c) = acc + ((n : Int) + 1) * c := by
      rw [← Int.add_mul]
    have h5 : acc + ((n : Int) + 1) * c = acc + ((n + 1 : Nat) : Int) * c := by
      simp [Int.natCast_add]
    exact h1.trans <| h2.trans <| h3.trans <| h4.trans h5

private theorem foldl_sat_mul {c acc : Int} {n : Nat}
    (h : ∀ i, i ≤ n → inI64 (acc + (i : Int) * c)) :
    (List.replicate n c).foldl satAdd acc = acc + (n : Int) * c := by
  have hfold : (List.replicate n c).foldl satAdd acc = (List.replicate n c).foldl (· + ·) acc := by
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
        have h1 : acc + c + (i : Int) * c = acc + (c + (i : Int) * c) := by rw [Int.add_assoc]
        have h2 : acc + (c + (i : Int) * c) = acc + ((i : Int) * c + c) := by
          rw [Int.add_comm c ((i : Int) * c)]
        have h3 : acc + ((i : Int) * c + c) = acc + ((i : Int) * c + 1 * c) := by
          rw [Int.one_mul]
        have h4 : acc + ((i : Int) * c + 1 * c) = acc + ((i : Int) + 1) * c := by
          rw [← Int.add_mul]
        have h5 : acc + ((i : Int) + 1) * c = acc + ((i + 1 : Nat) : Int) * c := by
          simp [Int.natCast_add]
        exact h1.trans <| h2.trans <| h3.trans <| h4.trans h5
      rw [he]
      exact hnext
  rw [hfold, foldl_add_mul]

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
    -20000 ≤ deliveryTerm l ∧ deliveryTerm l ≤ 0 :=
  match l with
  | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 => by decide
  | n + 8 => by omega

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
    (deliverySteps.take level).foldl satAdd 0 = deliveryTerm level - deliveryTerm 0 :=
  match level with
  | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 => by decide
  | n + 8 => by omega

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
  simp [ageTerm]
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

/-! V3b. Shape of the fixed rule: monotone in the primary features, primary part
a multiple of `QUANT`, tie part in `0..QUANT`. -/

private theorem rttTerm_succ (l : Nat) : rttTerm (l + 1) = rttTerm l - 1500 := by
  rw [rttTerm_eq, rttTerm_eq, Int.natCast_add, Int.mul_add]
  simp [Int.mul_one, Int.sub_eq_add_neg]

private theorem lossTerm_succ (l : Nat) : lossTerm (l + 1) = lossTerm l - 1200 := by
  rw [lossTerm_eq, lossTerm_eq, Int.natCast_add, Int.mul_add]
  simp [Int.mul_one, Int.sub_eq_add_neg]

private theorem deliveryTerm_succ_le (l : Nat) (hl : l + 1 < 8) :
    deliveryTerm l ≤ deliveryTerm (l + 1) :=
  match l with
  | 0 | 1 | 2 | 3 | 4 | 5 | 6 => by decide
  | n + 7 => by omega

private theorem quant_mul_mod (k : Int) : (QUANT * k) % QUANT = 0 :=
  Int.mul_emod_right QUANT k

private theorem rttTerm_mod (l : Nat) : rttTerm l % QUANT = 0 := by
  have hc : (-1500 : Int) = QUANT * (-15) := by unfold QUANT; decide
  rw [rttTerm_eq, hc, Int.mul_assoc]
  exact quant_mul_mod ((-15) * l)

private theorem lossTerm_mod (l : Nat) : lossTerm l % QUANT = 0 := by
  have hc : (-1200 : Int) = QUANT * (-12) := by unfold QUANT; decide
  rw [lossTerm_eq, hc, Int.mul_assoc]
  exact quant_mul_mod ((-12) * l)

private theorem deliveryTerm_mod (l : Nat) : deliveryTerm l % QUANT = 0 := by
  unfold deliveryTerm
  exact Int.mul_emod_left _ QUANT

private theorem emod_add_zero {a b n : Int} (ha : a % n = 0) (hb : b % n = 0) :
    (a + b) % n = 0 := by
  rw [← Int.dvd_iff_emod_eq_zero] at ha hb
  rw [← Int.dvd_iff_emod_eq_zero]
  exact Int.dvd_add ha hb

/-- V3b. One step of rtt or loss never raises the score, one step of delivery
    never lowers it, the primary part is a multiple of 100, and the tie part
    lies in `0..100`. -/
theorem fixedRule_monotone_tieBounded (f : Features) :
    (∀ g, f.with? .rtt (f.rtt.val + 1) = some g → fixedRule g ≤ fixedRule f) ∧
    (∀ g, f.with? .loss (f.loss.val + 1) = some g → fixedRule g ≤ fixedRule f) ∧
    (∀ g, f.with? .delivery (f.delivery.val + 1) = some g → fixedRule f ≤ fixedRule g) ∧
    primary f % QUANT = 0 ∧
    0 ≤ fixedRule f - primary f ∧ fixedRule f - primary f < QUANT := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro g hg
    by_cases hlt : f.rtt.val + 1 < 16
    · simp only [Features.with?, hlt] at hg
      cases hg
      simp only [fixedRule, primary, rttTerm_succ]
      omega
    · simp only [Features.with?, hlt] at hg
      cases hg
  · intro g hg
    by_cases hlt : f.loss.val + 1 < 8
    · simp only [Features.with?, hlt] at hg
      cases hg
      simp only [fixedRule, primary, lossTerm_succ]
      omega
    · simp only [Features.with?, hlt] at hg
      cases hg
  · intro g hg
    by_cases hlt : f.delivery.val + 1 < 8
    · simp only [Features.with?, hlt] at hg
      cases hg
      have hstep := deliveryTerm_succ_le f.delivery.val hlt
      simp only [fixedRule, primary]
      omega
    · simp only [Features.with?, hlt] at hg
      cases hg
  · rw [show primary f = rttTerm f.rtt.val + lossTerm f.loss.val + deliveryTerm f.delivery.val from rfl]
    exact emod_add_zero (emod_add_zero (rttTerm_mod _) (lossTerm_mod _)) (deliveryTerm_mod _)
  · unfold fixedRule
    simp [ageTerm, balanceTerm]
    have := f.balance.isLt
    omega
  · unfold fixedRule QUANT
    simp [ageTerm, balanceTerm]
    have := f.balance.isLt
    omega

end Weights
