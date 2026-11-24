import Init
import Weights.RuleAsWeights

namespace Weights

/-! V3c. Under a bound that keeps every saturating step inside `i64`,
`fromScorer` is exact if and only if the scorer is a sum of one curve per
feature.

`|s f| ≤ 2^59` makes each step a difference of two scores, hence at most
`2^60` in magnitude. Prefixes of one feature's steps telescope, so they stay
at most `2^60` even though a feature has up to 15 steps. The score fold adds
the base and five such curves: `2^59 + 5 · 2^60 = 11 · 2^59 < 2^63`. -/

/-- Additive per feature: a base plus one curve per feature, each curve zero
    at level 0. -/
def Additive (s : Features → Int) : Prop :=
  ∃ b : Int, ∃ g : Feature → Nat → Int, (∀ k, g k 0 = 0) ∧
    ∀ f : Features, s f = b + (Feature.all.map fun k => g k (f.get k)).foldl (· + ·) 0

/-- Bound under which no saturating operation in `fromScorer` or `score` clamps. -/
def SmallScores (s : Features → Int) : Prop := ∀ f : Features, (s f).natAbs ≤ 2 ^ 59

def onAxis (k : Feature) (level : Nat) : Features :=
  match k with
  | .rtt => dite (level < 16) (fun h => { Features.zero with rtt := ⟨level, h⟩ }) (fun _ => Features.zero)
  | .loss => dite (level < 8) (fun h => { Features.zero with loss := ⟨level, h⟩ }) (fun _ => Features.zero)
  | .delivery =>
      dite (level < 8) (fun h => { Features.zero with delivery := ⟨level, h⟩ }) (fun _ => Features.zero)
  | .age => dite (level < 8) (fun h => { Features.zero with age := ⟨level, h⟩ }) (fun _ => Features.zero)
  | .balance =>
      dite (level < 8) (fun h => { Features.zero with balance := ⟨level, h⟩ }) (fun _ => Features.zero)

theorem onAxis_zero (k : Feature) : onAxis k 0 = Features.zero := by
  cases k <;> rfl

theorem with?_onAxis (k : Feature) (level : Nat) (h : level < k.levels) :
    Features.zero.with? k level = some (onAxis k level) := by
  cases k <;> simp [Feature.levels] at h <;> simp [onAxis, Features.with?, h]

theorem onAxis_get (k : Feature) (level : Nat) (h : level < k.levels) (j : Feature) :
    (onAxis k level).get j = if j = k then level else 0 := by
  cases k <;> cases j <;> simp [Feature.levels] at h <;> simp [onAxis, Features.get, Features.zero, h]

theorem get_lt_levels (f : Features) (k : Feature) : f.get k < k.levels := by
  cases k <;> simp [Features.get, Feature.levels]

private theorem inI64_of_natAbs_le {z : Int} (h : z.natAbs ≤ 2 ^ 63 - 1) : inI64 z := by
  rcases Int.natAbs_eq z with hp | hn
  · have hz : 0 ≤ z := by rw [hp]; exact Int.natCast_nonneg _
    have hup : z ≤ (2 ^ 63 - 1 : Int) := by rw [hp]; exact Int.ofNat_le.mpr h
    unfold inI64 i64Min i64Max
    exact ⟨Int.le_trans (by decide) hz, Int.le_trans hup (by decide)⟩
  · unfold inI64 i64Min i64Max
    rw [hn]
    refine ⟨?_, ?_⟩
    · have hcast : (z.natAbs : Int) ≤ 2 ^ 63 - 1 := Int.ofNat_le.mpr h
      exact Int.le_trans (by decide) (Int.neg_le_neg hcast)
    · exact Int.le_trans (Int.neg_nonpos_of_nonneg (Int.natCast_nonneg _)) (by decide)

private theorem small_diff (s : Features → Int) (hs : SmallScores s) (a b : Features) :
    (s a - s b).natAbs ≤ 2 ^ 60 := by
  have hle : (s a - s b).natAbs ≤ (s a).natAbs + (s b).natAbs := Int.natAbs_sub_le (s a) (s b)
  have hadd : (s a).natAbs + (s b).natAbs ≤ 2 ^ 59 + 2 ^ 59 := Nat.add_le_add (hs a) (hs b)
  have h60 : 2 ^ 59 + 2 ^ 59 = 2 ^ 60 := by decide
  omega

private theorem small_diff_inI64 (s : Features → Int) (hs : SmallScores s) (a b : Features) :
    inI64 (s a - s b) :=
  inI64_of_natAbs_le (Nat.le_trans (small_diff s hs a b) (by decide))

private theorem satFold_eq (xs : List Int) (acc : Int)
    (h : ∀ i, i ≤ xs.length → inI64 ((xs.take i).foldl (· + ·) acc)) :
    xs.foldl satAdd acc = xs.foldl (· + ·) acc := by
  induction xs generalizing acc with
  | nil => simp
  | cons x xs ih =>
    have hx : inI64 (acc + x) := by
      have := h 1 (Nat.succ_le_succ (Nat.zero_le _))
      simpa [List.take_succ_cons, List.take_zero] using this
    simp only [List.foldl_cons]
    rw [satAdd_eq hx]
    apply ih
    intro i hi
    have := h (i + 1) (Nat.succ_le_succ hi)
    simpa [List.take_succ_cons, List.foldl_cons] using this

private theorem telescope (φ : Nat → Int) : ∀ n,
    ((List.range n).map fun j => φ (j + 1) - φ j).foldl (· + ·) 0 = φ n - φ 0
  | 0 => by simp
  | n + 1 => by
    rw [List.range_succ, List.map_append, List.foldl_append, telescope φ n]
    simp only [List.map_singleton, List.foldl_cons, List.foldl_nil]
    omega

/-- Recomputing the previous score agrees with Rust's running `prev`: `with?`
succeeds below `levels`, and the difference fits in `i64`. -/
theorem axisSteps_eq_diffs (s : Features → Int) (k : Feature) (n : Nat)
    (hn : n < k.levels)
    (hsub : ∀ j, j < n → inI64 (s (onAxis k (j + 1)) - s (onAxis k j))) :
    axisSteps s k n =
      (List.range n).map fun j => s (onAxis k (j + 1)) - s (onAxis k j) := by
  unfold axisSteps
  refine List.ext_getElem (by simp) ?_
  intro i hi₁ hi₂
  have hi : i < n := by simpa using hi₁
  have hprev : Features.zero.with? k i = some (onAxis k i) :=
    with?_onAxis k i (Nat.lt_trans hi hn)
  have hhere : Features.zero.with? k (i + 1) = some (onAxis k (i + 1)) :=
    with?_onAxis k (i + 1) (Nat.lt_of_le_of_lt (Nat.succ_le_of_lt hi) hn)
  simp [List.getElem_map, List.getElem_range, hprev, hhere, satSub_eq (hsub i hi)]

private theorem steps_of (s : Features → Int) (k : Feature) :
    (fromScorer s).steps.of k = axisSteps s k (k.levels - 1) := by
  cases k <;> simp [fromScorer, FeatureSteps.of, Feature.levels, Vector.toList, List.toList_toArray]

private theorem pred_lt (k : Feature) : k.levels - 1 < k.levels := by
  cases k <;> simp [Feature.levels]

private theorem le_pred_lt (k : Feature) (level : Nat) (hl : level ≤ k.levels - 1) :
    level < k.levels := by
  cases k <;> simp [Feature.levels] at hl <;> simp [Feature.levels] <;> omega

theorem contribution_of_small (s : Features → Int) (hs : SmallScores s) (k : Feature)
    (level : Nat) (hl : level ≤ k.levels - 1) :
    (fromScorer s).contribution k level =
      s (onAxis k level) - s Features.zero := by
  have hn := pred_lt k
  have hsub : ∀ j, j < k.levels - 1 →
      inI64 (s (onAxis k (j + 1)) - s (onAxis k j)) :=
    fun _ _ => small_diff_inI64 s hs _ _
  unfold PointsTable.contribution
  rw [steps_of, axisSteps_eq_diffs s k (k.levels - 1) hn hsub]
  let φ : Nat → Int := fun i => s (onAxis k i)
  have htake :
      ((List.range (k.levels - 1)).map fun j => φ (j + 1) - φ j).take level =
        (List.range level).map fun j => φ (j + 1) - φ j := by
    rw [← List.map_take, List.take_range, Nat.min_eq_left hl]
  have hlen : (((List.range (k.levels - 1)).map fun j => φ (j + 1) - φ j).take level).length =
      level := by
    simp [List.length_take, List.length_map, List.length_range, Nat.min_eq_left hl]
  have hpre : ∀ i,
      i ≤ (((List.range (k.levels - 1)).map fun j => φ (j + 1) - φ j).take level).length →
      inI64 (List.foldl (· + ·) 0
        ((((List.range (k.levels - 1)).map fun j => φ (j + 1) - φ j).take level).take i)) := by
    intro i hi
    have hi' : i ≤ level := by omega
    rw [List.take_take, Nat.min_eq_left hi', ← List.map_take, List.take_range,
      Nat.min_eq_left (Nat.le_trans hi' hl), telescope φ]
    exact small_diff_inI64 s hs (onAxis k i) (onAxis k 0)
  rw [satFold_eq _ 0 hpre, htake, telescope φ]
  unfold φ
  rw [onAxis_zero]

private theorem curve_bound (s : Features → Int) (hs : SmallScores s)
    (k : Feature) (level : Nat) :
    (s (onAxis k level) - s Features.zero).natAbs ≤ 2 ^ 60 :=
  small_diff s hs _ _

private theorem add_step {z x : Int} {B : Nat}
    (hz : z.natAbs ≤ B) (hx : x.natAbs ≤ 2 ^ 60) (hB : B + 2 ^ 60 ≤ 2 ^ 63 - 1) :
    inI64 (z + x) ∧ (z + x).natAbs ≤ B + 2 ^ 60 := by
  have hle : (z + x).natAbs ≤ B + 2 ^ 60 :=
    Nat.le_trans (Int.natAbs_add_le z x) (Nat.add_le_add hz hx)
  exact ⟨inI64_of_natAbs_le (Nat.le_trans hle hB), hle⟩

private theorem get_le (f : Features) (k : Feature) : f.get k ≤ k.levels - 1 :=
  Nat.le_sub_one_of_lt (get_lt_levels f k)

/-- With `|s| ≤ 2^59`, the table score is the base plus one curve per feature. -/
theorem score_shape (s : Features → Int) (hs : SmallScores s) (f : Features) :
    (fromScorer s).score f =
      s Features.zero +
        (Feature.all.map fun k => s (onAxis k (f.get k)) - s Features.zero).foldl (· + ·) 0 := by
  have hR := contribution_of_small s hs .rtt (f.get .rtt) (get_le f .rtt)
  have hL := contribution_of_small s hs .loss (f.get .loss) (get_le f .loss)
  have hD := contribution_of_small s hs .delivery (f.get .delivery) (get_le f .delivery)
  have hA := contribution_of_small s hs .age (f.get .age) (get_le f .age)
  have hB := contribution_of_small s hs .balance (f.get .balance) (get_le f .balance)
  have hbase : (fromScorer s).base = s Features.zero := rfl
  simp only [PointsTable.score, Feature.all, List.foldl_cons, List.foldl_nil,
    hR, hL, hD, hA, hB, hbase]
  have b0 : (s Features.zero).natAbs ≤ 2 ^ 59 := hs Features.zero
  have cR := curve_bound s hs .rtt (f.get .rtt)
  have cL := curve_bound s hs .loss (f.get .loss)
  have cD := curve_bound s hs .delivery (f.get .delivery)
  have cA := curve_bound s hs .age (f.get .age)
  have cB := curve_bound s hs .balance (f.get .balance)
  have p1 := add_step b0 cR (by decide)
  rw [satAdd_eq p1.1]
  have p2 := add_step p1.2 cL (by decide)
  rw [satAdd_eq p2.1]
  have p3 := add_step p2.2 cD (by decide)
  rw [satAdd_eq p3.1]
  have p4 := add_step p3.2 cA (by decide)
  rw [satAdd_eq p4.1]
  have p5 := add_step p4.2 cB (by decide)
  rw [satAdd_eq p5.1]
  simp [List.foldl_cons, List.foldl_nil]
  omega

private theorem sum_onAxis (g : Feature → Nat → Int) (hg : ∀ k, g k 0 = 0)
    (k : Feature) (level : Nat) (hl : level < k.levels) :
    (Feature.all.map fun j => g j ((onAxis k level).get j)).foldl (· + ·) 0 = g k level := by
  cases k with
  | rtt => simp [Feature.all, onAxis_get .rtt level hl, hg]
  | loss => simp [Feature.all, onAxis_get .loss level hl, hg]
  | delivery => simp [Feature.all, onAxis_get .delivery level hl, hg]
  | age => simp [Feature.all, onAxis_get .age level hl, hg]
  | balance => simp [Feature.all, onAxis_get .balance level hl, hg]

private theorem additive_base {s : Features → Int} {b : Int} {g : Feature → Nat → Int}
    (hg : ∀ k, g k 0 = 0)
    (hs : ∀ f, s f = b + (Feature.all.map fun k => g k (f.get k)).foldl (· + ·) 0) :
    s Features.zero = b := by
  rw [hs Features.zero]
  simp [Feature.all, Features.get, Features.zero, hg]

private theorem additive_axis {s : Features → Int} {b : Int} {g : Feature → Nat → Int}
    (hg : ∀ k, g k 0 = 0)
    (hs : ∀ f, s f = b + (Feature.all.map fun k => g k (f.get k)).foldl (· + ·) 0)
    (k : Feature) (level : Nat) (hl : level < k.levels) :
    s (onAxis k level) = b + g k level := by
  rw [hs (onAxis k level), sum_onAxis g hg k level hl]

/-- `from_scorer` is exact for an additive scorer whose scores stay within `2^59`. -/
theorem fromScorer_exact_of_additive (s : Features → Int)
    (hs : Additive s) (hsmall : SmallScores s) :
    ∀ f : Features, (fromScorer s).score f = s f := by
  intro f
  rcases hs with ⟨b, g, hg, hrepr⟩
  have hbase := additive_base hg hrepr
  have hcurve : ∀ k, s (onAxis k (f.get k)) - s Features.zero = g k (f.get k) := by
    intro k
    rw [additive_axis hg hrepr k (f.get k) (get_lt_levels f k), hbase]
    omega
  rw [score_shape s hsmall f]
  simp only [Feature.all, List.map_cons, List.map_nil, List.foldl_cons, List.foldl_nil,
    hcurve .rtt, hcurve .loss, hcurve .delivery, hcurve .age, hcurve .balance]
  rw [hbase]
  exact (hrepr f).symm

/-- A scorer reproduced by its table, with scores within `2^59`, is additive. -/
theorem additive_of_fromScorer_exact (s : Features → Int) (hsmall : SmallScores s)
    (h : ∀ f : Features, (fromScorer s).score f = s f) : Additive s := by
  refine ⟨s Features.zero,
    fun k level => if level < k.levels then s (onAxis k level) - s Features.zero else 0,
    ?_, ?_⟩
  · intro k
    cases k <;> simp [Feature.levels, onAxis_zero, Int.sub_self]
  · intro f
    rw [← h f, score_shape s hsmall f]
    simp [Feature.all, get_lt_levels f, List.foldl_cons, List.foldl_nil]

theorem fixedRule_additive : Additive fixedRule := by
  refine ⟨deliveryTerm 0, fun k level =>
    match k with
    | .rtt => rttTerm level
    | .loss => lossTerm level
    | .delivery => deliveryTerm level - deliveryTerm 0
    | .age => 0
    | .balance => balanceTerm level, ?_, ?_⟩
  · intro k
    cases k with
    | rtt => simp [rttTerm, QUANT]
    | loss => simp [lossTerm, QUANT]
    | delivery => exact Int.sub_self (deliveryTerm 0)
    | age => rfl
    | balance => simp [balanceTerm]
  · intro f
    simp [fixedRule, primary, Feature.all, Features.get, ageTerm]
    omega

theorem fixedRule_small : SmallScores fixedRule := by
  intro f
  have hbnd := fixedRule_bounds f
  have habs : (fixedRule f).natAbs ≤ 50900 := by
    rcases Int.natAbs_eq (fixedRule f) with hp | hn
    · rw [hp] at hbnd
      exact Nat.le_trans (Int.ofNat_le.mp hbnd.2) (by decide)
    · have hneg := Int.neg_le_neg hbnd.1
      rw [hn] at hneg
      exact Int.ofNat_le.mp (by simpa [Int.neg_neg] using hneg)
  exact Nat.le_trans habs (by decide)

end Weights
