/-!
Trial and watch, as an integer model of the design study.

The twelve questions below are open in the design study and in the policy
prototype. The answers in this file are assumptions. They are not theorems
about either source.

* Q1. "Clearly" is the strict sample-standard-error test. For an integer
  total `S`, an integer sum of squares `Q`, a count `n ≥ 2` and a positive
  integer square `zSq`, the mean is past `z` standard errors exactly when
  `S` has the right sign and `S^2 * (n - 1) > zSq * (n * Q - S^2)`.
  `zSq = 9` is `z = 3`. The experiment script's `3.09` and `2.33`, and its
  non-strict comparison, are not this test.
* Q2. Adopt and stop each have their own square. The design configuration
  sets both to `9`.
* Q3. Only a contested decision can be a sample. A copy trial takes every
  5th. A live trial and the watch take every 10th.
* Q4. On a copy trial the choice returned is the fixed rule's.
* Q5. On a live trial the policy's choice is returned only on a sampled
  contested decision.
* Q6. While a policy is adopted, the watch records a paired sample and does
  not change the choice. The choice is the policy's.
* Q7. A look is one of 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096.
  Adoption needs at least 64 samples. A stop can happen at the first look.
* Q8. Worse on either measure stops the trial, or removes the policy, before
  a better reading on the other measure can adopt.
* Q9. Both observations are integers supplied by the caller. This development
  does not compute a logarithm.
* Q10. A watch period that reaches 4096 samples without a removal starts
  another period. Later periods use the same thresholds: the configuration
  is not changed.
* Q11. Cooling blocks the whole point. The choice is the fixed rule's, and
  a trial cannot be opened.
* Q12. Restoration is not an automatic lift. When cooling ends, the point is
  idle on the fixed rule.
-/

namespace TrialWatch

/-- Running sum, sum of squares, and count. -/
structure Acc where
  n : Nat
  sum : Int
  sumSq : Int

/-- No observations. -/
def Acc.zero : Acc where
  n := 0
  sum := 0
  sumSq := 0

/-- One more observation. -/
def Acc.push (a : Acc) (x : Int) : Acc where
  n := a.n + 1
  sum := a.sum + x
  sumSq := a.sumSq + x * x

/-- `n * Q - S^2`, the numerator of the sum of squared deviations. -/
def Acc.moment (a : Acc) : Int :=
  (a.n : Int) * a.sumSq - a.sum * a.sum

/-- Fold `push` from `Acc.zero`. -/
def ofList (xs : List Int) : Acc :=
  xs.foldl Acc.push Acc.zero

theorem push_n (a : Acc) (x : Int) : (a.push x).n = a.n + 1 := rfl

theorem push_sum (a : Acc) (x : Int) : (a.push x).sum = a.sum + x := rfl

theorem push_sumSq (a : Acc) (x : Int) : (a.push x).sumSq = a.sumSq + x * x := rfl

theorem moment_zero : Acc.zero.moment = 0 := by
  decide

theorem moment_push_eq (a : Acc) (x : Int) :
    (a.push x).moment =
      a.moment + (a.sumSq + (a.n : Int) * x * x - 2 * a.sum * x) := by
  unfold Acc.moment Acc.push
  grind

private theorem mul_increment (n s q x : Int) :
    n * (q + n * x * x - 2 * s * x) =
      n * q - s * s + (s - n * x) * (s - n * x) := by
  grind

private theorem mul_self_sq (m : Int) : m * m = m ^ 2 := by
  grind

private theorem increment_nonneg (a : Acc) (x : Int) (hn : 0 < a.n) (h : 0 ≤ a.moment) :
    0 ≤ a.sumSq + (a.n : Int) * x * x - 2 * a.sum * x := by
  have hn0 : (0 : Int) < (a.n : Int) := by exact_mod_cast hn
  have hmul :
      (a.n : Int) * (a.sumSq + (a.n : Int) * x * x - 2 * a.sum * x) =
        a.moment + (a.sum - (a.n : Int) * x) * (a.sum - (a.n : Int) * x) := by
    rw [mul_increment]
    simp [Acc.moment]
  have hsq : 0 ≤ (a.sum - (a.n : Int) * x) * (a.sum - (a.n : Int) * x) := by
    rw [mul_self_sq]
    exact Int.sq_nonneg _
  have hsum : 0 ≤ (a.n : Int) * (a.sumSq + (a.n : Int) * x * x - 2 * a.sum * x) := by
    rw [hmul]
    exact Int.add_nonneg h hsq
  have hle :
      (a.n : Int) * 0 ≤ (a.n : Int) * (a.sumSq + (a.n : Int) * x * x - 2 * a.sum * x) := by
    simpa using hsum
  exact Int.le_of_mul_le_mul_left hle hn0

theorem moment_push_nonneg (a : Acc) (x : Int) (hn : 0 < a.n) (h : 0 ≤ a.moment) :
    0 ≤ (a.push x).moment := by
  have hinc := increment_nonneg a x hn h
  have heq := moment_push_eq a x
  have : 0 ≤ a.moment + (a.sumSq + (a.n : Int) * x * x - 2 * a.sum * x) :=
    Int.add_nonneg h hinc
  simpa [heq] using this

private theorem moment_zero_push (x : Int) : 0 ≤ (Acc.zero.push x).moment := by
  unfold Acc.moment Acc.push Acc.zero
  grind

private theorem fold_moment_nonneg (xs : List Int) (a : Acc)
    (h : 0 ≤ a.moment) (hn : 0 < a.n ∨ a = Acc.zero) :
    0 ≤ (xs.foldl Acc.push a).moment := by
  induction xs generalizing a with
  | nil =>
    simpa using h
  | cons x xs ih =>
    rw [List.foldl_cons]
    cases hn with
    | inl hn =>
      apply ih
      · exact moment_push_nonneg a x hn h
      · left
        simp [Acc.push]
    | inr hz =>
      subst hz
      apply ih
      · exact moment_zero_push x
      · left
        simp [Acc.push, Acc.zero]

theorem moment_ofList_nonneg (xs : List Int) : 0 ≤ (ofList xs).moment := by
  have h0 : 0 ≤ Acc.zero.moment := by
    rw [moment_zero]
    exact Int.le_refl 0
  simpa [ofList] using fold_moment_nonneg xs Acc.zero h0 (Or.inr rfl)

/-- The strict sample-standard-error magnitude test, as a Boolean. -/
def pastSe (zSq : Nat) (a : Acc) : Bool :=
  decide (2 ≤ a.n ∧ a.sum * a.sum * ((a.n : Int) - 1) > (zSq : Int) * a.moment)

/-- Mean is more than `z` sample standard errors above zero. -/
def clearlyBetter (zSq : Nat) (a : Acc) : Bool :=
  pastSe zSq a && decide (0 < a.sum)

/-- Mean is more than `z` sample standard errors below zero. -/
def clearlyWorse (zSq : Nat) (a : Acc) : Bool :=
  pastSe zSq a && decide (a.sum < 0)

private theorem pastSe_iff (zSq : Nat) (a : Acc) :
    pastSe zSq a = true ↔
      2 ≤ a.n ∧ a.sum * a.sum * ((a.n : Int) - 1) > (zSq : Int) * a.moment := by
  unfold pastSe
  exact decide_eq_true_iff

theorem clearlyBetter_requires_two (zSq : Nat) (a : Acc) (h : clearlyBetter zSq a = true) :
    2 ≤ a.n := by
  simp [clearlyBetter, Bool.and_eq_true, pastSe_iff] at h
  exact h.1.1

theorem clearlyBetter_pos_sum (zSq : Nat) (a : Acc) (h : clearlyBetter zSq a = true) :
    0 < a.sum := by
  simp [clearlyBetter, Bool.and_eq_true] at h
  exact h.2

theorem clearlyWorse_neg_sum (zSq : Nat) (a : Acc) (h : clearlyWorse zSq a = true) :
    a.sum < 0 := by
  simp [clearlyWorse, Bool.and_eq_true] at h
  exact h.2

theorem not_both_clear (zSq wSq : Nat) (a : Acc) :
    clearlyBetter zSq a = true → clearlyWorse wSq a = true → False := by
  intro hb hw
  have hpos := clearlyBetter_pos_sum zSq a hb
  have hneg := clearlyWorse_neg_sum wSq a hw
  exact Int.lt_irrefl a.sum (Int.lt_trans hneg hpos)

theorem zero_moment_pos_is_better (zSq : Nat) (a : Acc)
    (hn : 2 ≤ a.n) (hs : 0 < a.sum) (hm : a.moment = 0) :
    clearlyBetter zSq a = true := by
  have hsq : 0 < a.sum * a.sum := Int.mul_pos hs hs
  have hspan : (0 : Int) < (a.n : Int) - 1 := by
    have : (2 : Int) ≤ (a.n : Int) := by exact_mod_cast hn
    omega
  have hprod : 0 < a.sum * a.sum * ((a.n : Int) - 1) := Int.mul_pos hsq hspan
  have hpast : pastSe zSq a = true := by
    rw [pastSe_iff]
    refine ⟨hn, ?_⟩
    simpa [hm] using hprod
  simp [clearlyBetter, hpast, hs]

/-- Counts at which a sequential test looks. -/
def looks : List Nat :=
  [8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096]

def isLook (n : Nat) : Bool :=
  decide (n ∈ looks)

/-- Thresholds shared by every later period. -/
structure Config where
  zAdoptSq : Nat
  zStopSq : Nat
  minAdopt : Nat
  maxSamples : Nat
  copyEvery : Nat
  liveEvery : Nat
  watchEvery : Nat
  coolingLen : Nat

/-- Squares of 3, looks through 4096, and the design study's sample rates. -/
def designConfig : Config where
  zAdoptSq := 9
  zStopSq := 9
  minAdopt := 64
  maxSamples := 4096
  copyEvery := 5
  liveEvery := 10
  watchEvery := 10
  coolingLen := 4096

inductive Verdict where
  | pending
  | adopt
  | rejectWorse
  | rejectInconclusive

def Verdict.isPending : Verdict → Bool
  | .pending => true
  | _ => false

/-- One look at two tallies. A terminal verdict stays. -/
def judgePending (cfg : Config) (t tot : Acc) : Verdict :=
  if clearlyWorse cfg.zStopSq t || clearlyWorse cfg.zStopSq tot then
    .rejectWorse
  else if decide (t.n ≥ cfg.minAdopt) && clearlyBetter cfg.zAdoptSq t && clearlyBetter cfg.zAdoptSq tot then
    .adopt
  else if decide (t.n ≥ cfg.maxSamples) then
    .rejectInconclusive
  else
    .pending

def judge (cfg : Config) (t tot : Acc) (v : Verdict) : Verdict :=
  match v with
  | .pending =>
      if isLook t.n then judgePending cfg t tot else .pending
  | .adopt => .adopt
  | .rejectWorse => .rejectWorse
  | .rejectInconclusive => .rejectInconclusive

theorem verdict_sticky (cfg : Config) (t tot : Acc) (v : Verdict) (h : v ≠ .pending) :
    judge cfg t tot v = v := by
  cases v <;> simp_all [judge]

theorem checks_only_at_looks (cfg : Config) (t tot : Acc) (h : isLook t.n = false) :
    judge cfg t tot .pending = .pending := by
  simp [judge, h]

theorem stop_before_adopt (cfg : Config) (t tot : Acc)
    (hlook : isLook t.n = true)
    (hw : (clearlyWorse cfg.zStopSq t || clearlyWorse cfg.zStopSq tot) = true) :
    judge cfg t tot .pending = .rejectWorse := by
  simp [judge, judgePending, hlook, hw]

theorem no_adopt_before_min (cfg : Config) (t tot : Acc) (h : t.n < cfg.minAdopt) :
    judge cfg t tot .pending ≠ .adopt := by
  unfold judge judgePending at *
  grind

theorem adopt_needs_both (cfg : Config) (t tot : Acc)
    (h : judge cfg t tot .pending = .adopt) :
    isLook t.n = true ∧
      (clearlyWorse cfg.zStopSq t || clearlyWorse cfg.zStopSq tot) = false ∧
      t.n ≥ cfg.minAdopt ∧ clearlyBetter cfg.zAdoptSq t = true ∧ clearlyBetter cfg.zAdoptSq tot = true := by
  unfold judge judgePending at *
  grind

theorem stop_needs_either (cfg : Config) (t tot : Acc)
    (h : judge cfg t tot .pending = .rejectWorse) :
    isLook t.n = true ∧ (clearlyWorse cfg.zStopSq t || clearlyWorse cfg.zStopSq tot) = true := by
  unfold judge judgePending at *
  grind

theorem inconclusive_only_at_cap (cfg : Config) (t tot : Acc)
    (h : judge cfg t tot .pending = .rejectInconclusive) :
    isLook t.n = true ∧
      (clearlyWorse cfg.zStopSq t || clearlyWorse cfg.zStopSq tot) = false ∧
      (decide (t.n ≥ cfg.minAdopt) && clearlyBetter cfg.zAdoptSq t && clearlyBetter cfg.zAdoptSq tot) = false ∧
      t.n ≥ cfg.maxSamples := by
  unfold judge judgePending at *
  grind

/-- `k` is a positive multiple of `every`. -/
def sampled (every k : Nat) : Bool :=
  decide (every ≠ 0 ∧ k ≠ 0 ∧ k % every = 0)

theorem copy_samples_every_fifth (k : Nat) :
    sampled 5 k = true ↔ 5 ∣ k ∧ k ≠ 0 := by
  unfold sampled
  simp only [decide_eq_true_iff, Nat.dvd_iff_mod_eq_zero]
  constructor
  · intro h
    exact ⟨h.2.2, h.2.1⟩
  · intro h
    exact ⟨by decide, h.2, h.1⟩

theorem live_samples_every_tenth (k : Nat) :
    sampled 10 k = true ↔ 10 ∣ k ∧ k ≠ 0 := by
  unfold sampled
  simp only [decide_eq_true_iff, Nat.dvd_iff_mod_eq_zero]
  constructor
  · intro h
    exact ⟨h.2.2, h.2.1⟩
  · intro h
    exact ⟨by decide, h.2, h.1⟩

theorem watch_samples_every_tenth (k : Nat) :
    sampled 10 k = true ↔ 10 ∣ k ∧ k ≠ 0 := by
  simpa using live_samples_every_tenth k

/-- Where the point is. Cooling and idle both return the fixed rule. -/
inductive Mode where
  | idle
  | shadow
  | trial (copies : Bool) (seen : Nat) (typical : Acc) (total : Acc) (verdict : Verdict)
  | adopted (seen : Nat) (typical : Acc) (total : Acc)
  | cooling (left : Nat)

structure Point where
  mode : Mode
  cfg : Config

/-- One decision presented to the point. -/
structure Choice where
  contested : Bool
  ruleIdx : Nat
  policyIdx : Nat
  typical : Int
  total : Int

/-- The choice the point returns. -/
def userIdx (p : Point) (c : Choice) : Nat :=
  match p.mode with
  | .trial false seen _ _ _ =>
      if c.contested && sampled p.cfg.liveEvery (seen + 1) then c.policyIdx else c.ruleIdx
  | .adopted _ _ _ => c.policyIdx
  | _ => c.ruleIdx

/-- Open a trial from idle. Any other mode, including cooling, refuses. -/
def openTrial (p : Point) (copies : Bool) : Point :=
  match p.mode with
  | .idle => { p with mode := .trial copies 0 Acc.zero Acc.zero .pending }
  | _ => p

/-- The next mode. Thresholds stay on the point, so a later period reads the same ones. -/
def nextMode (p : Point) (c : Choice) : Mode :=
  let cfg := p.cfg
  match p.mode with
  | .cooling left =>
      if left ≤ 1 then .idle else .cooling (left - 1)
  | .idle => .idle
  | .shadow => .shadow
  | .trial copies seen typical total verdict =>
      if !c.contested then
        .trial copies seen typical total verdict
      else
        let seen' := seen + 1
        let every := if copies then cfg.copyEvery else cfg.liveEvery
        if sampled every seen' && verdict.isPending then
          let typical' := typical.push c.typical
          let total' := total.push c.total
          .trial copies seen' typical' total' (judge cfg typical' total' verdict)
        else
          .trial copies seen' typical total verdict
  | .adopted seen typical total =>
      if !c.contested then
        .adopted seen typical total
      else
        let seen' := seen + 1
        if sampled cfg.watchEvery seen' then
          let typical' := typical.push c.typical
          let total' := total.push c.total
          if isLook typical'.n &&
              (clearlyWorse cfg.zStopSq typical' || clearlyWorse cfg.zStopSq total') then
            .cooling cfg.coolingLen
          else if isLook typical'.n && decide (typical'.n ≥ cfg.maxSamples) then
            .adopted 0 Acc.zero Acc.zero
          else
            .adopted seen' typical' total
        else
          .adopted seen' typical total

/-- One decision. The configuration is not an input of the next period. -/
def step (p : Point) (c : Choice) : Point where
  cfg := p.cfg
  mode := nextMode p c

theorem copy_trial_user_sees_rule (p : Point) (c : Choice)
    (seen : Nat) (typical total : Acc) (verdict : Verdict)
    (h : p.mode = .trial true seen typical total verdict) :
    userIdx p c = c.ruleIdx := by
  simp [userIdx, h]

theorem shadow_user_sees_rule (p : Point) (c : Choice) (h : p.mode = .shadow) :
    userIdx p c = c.ruleIdx := by
  simp [userIdx, h]

theorem cooling_blocks_point (p : Point) (c : Choice) (n : Nat) (copies : Bool)
    (h : p.mode = .cooling (n + 1)) :
    userIdx p c = c.ruleIdx ∧
      openTrial p copies = p ∧
      (step p c).cfg = p.cfg ∧
      (n = 0 ∧ (step p c).mode = .idle ∨ n ≠ 0 ∧ (step p c).mode = .cooling n) := by
  refine ⟨by simp [userIdx, h], by simp [openTrial, h], rfl, ?_⟩
  cases n with
  | zero =>
    left
    simp [step, nextMode, h]
  | succ n =>
    right
    refine ⟨by omega, ?_⟩
    simp [step, nextMode, h]

theorem later_period_same_thresholds (p : Point) (c : Choice) (copies : Bool) :
    (step p c).cfg = p.cfg ∧ (openTrial p copies).cfg = p.cfg := by
  refine ⟨rfl, ?_⟩
  cases h : p.mode <;> simp [openTrial, h]

theorem cooling_end_not_restore (p : Point) (c : Choice) (h : p.mode = .cooling 1) :
    (step p c).mode = .idle := by
  simp [step, nextMode, h]

end TrialWatch
