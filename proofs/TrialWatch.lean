import Band.Basic
import Band.Sound

/-!
# V5: the design study's trial and watch

Numbers are exact integers. Outcomes are the kernel's fixed-point units, and
the z tests are cleared of division and square roots.

The answers to Q1-Q12 in `docs/proofs/V5-trial-watch.md` are assumptions.
Cooling blocks the whole point (Q2). Later periods use the same thresholds
and fresh sums (Q5). When cooling ends, the point returns to `fixedOnly`,
the phase it had before the trial (R4). A removed policy is not put back;
it can return only by a live trial (R5, Q12).
-/

namespace TrialWatch
open Band

/-! ## Constants of the final rule -/

/-- Looks, in counted samples: 8, 16, 32, ..., 4,096. -/
def looks : List Nat := [8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096]

/-- The last look. A trial with no verdict here is rejected; a watch period ends here. -/
def lastLook : Nat := 4096

/-- No adoption on fewer samples. -/
def minAdopt : Nat := 64

/-- Split form only (simulation): a look is skipped while the other arm has
    fewer than 8 samples. Not in the study's text; see open question Q6. -/
def minOtherArm : Nat := 8

/-- A z threshold as the exact fraction `num / den`. -/
structure Threshold where
  num : Nat
  den : Nat
  deriving Repr, DecidableEq

/-- Stop (trial) and remove (watch): z ≤ -2.33, "about the 1% level". -/
def zStop : Threshold := ⟨233, 100⟩

/-- Adopt: z ≥ 3.09 on both measures, "about the 0.1% level". -/
def zAdopt : Threshold := ⟨309, 100⟩

/-- The two measures: the typical outcome (mean of the logarithm) and the
    total (mean of the raw outcome). -/
inductive Measure
  | typical
  | total
  deriving Repr, DecidableEq

/-! ## Running sums -/

structure Sums where
  n : Nat
  s1 : Int
  s2 : Int
  deriving Repr, DecidableEq

def Sums.empty : Sums := ⟨0, 0, 0⟩

def Sums.push (s : Sums) (x : Int) : Sums := ⟨s.n + 1, s.s1 + x, s.s2 + x * x⟩

/-! ## Paired form: trial on copies, watch "sent both ways" -/

/-- One paired sample: the policy's outcome minus the rule's outcome on each
    measure. Positive means the policy did worse. -/
structure Paired where
  typical : Int
  total : Int
  deriving Repr, DecidableEq

def Paired.get (p : Paired) : Measure → Int
  | .typical => p.typical
  | .total => p.total

structure PairedStats where
  typical : Sums
  total : Sums
  deriving Repr, DecidableEq

def PairedStats.get (s : PairedStats) : Measure → Sums
  | .typical => s.typical
  | .total => s.total

def PairedStats.empty : PairedStats := ⟨Sums.empty, Sums.empty⟩

def PairedStats.push (s : PairedStats) (p : Paired) : PairedStats :=
  ⟨s.typical.push p.typical, s.total.push p.total⟩

/-- `z ≤ -c` for the paired statistic `z = -mean / sqrt(var / n)` with the
    population variance, multiplied out: `mean > 0` and
    `den² · n · s1² ≥ num² · (n · s2 - s1²)`. -/
def pairedWorse (c : Threshold) (s : Sums) : Bool :=
  decide (0 < s.s1) &&
    decide ((c.num : Int) ^ 2 * ((s.n : Int) * s.s2 - s.s1 ^ 2)
      ≤ (c.den : Int) ^ 2 * (s.n : Int) * s.s1 ^ 2)

/-- `z ≥ c` for the same statistic: `mean < 0` and the same inequality. -/
def pairedBetter (c : Threshold) (s : Sums) : Bool :=
  decide (s.s1 < 0) &&
    decide ((c.num : Int) ^ 2 * ((s.n : Int) * s.s2 - s.s1 ^ 2)
      ≤ (c.den : Int) ^ 2 * (s.n : Int) * s.s1 ^ 2)

/-! ## Split form: the policy decides some contested decisions, the rule the rest -/

inductive Arm
  | policy
  | rule
  deriving Repr, DecidableEq

/-- One outcome from one arm, on both measures (log outcome and raw outcome). -/
structure Split where
  arm : Arm
  typical : Int
  total : Int
  deriving Repr, DecidableEq

structure SplitStats where
  polTyp : Sums
  polTot : Sums
  ruleTyp : Sums
  ruleTot : Sums
  deriving Repr, DecidableEq

def SplitStats.empty : SplitStats := ⟨Sums.empty, Sums.empty, Sums.empty, Sums.empty⟩

def SplitStats.push (s : SplitStats) (x : Split) : SplitStats :=
  match x.arm with
  | .policy => { s with polTyp := s.polTyp.push x.typical, polTot := s.polTot.push x.total }
  | .rule => { s with ruleTyp := s.ruleTyp.push x.typical, ruleTot := s.ruleTot.push x.total }

def SplitStats.arms (s : SplitStats) : Measure → Sums × Sums
  | .typical => (s.polTyp, s.ruleTyp)
  | .total => (s.polTot, s.ruleTot)

/-- `z ≤ -c` for the two-sample statistic
    `z = (mean_rule - mean_policy) / sqrt(var_policy / n_p + var_rule / n_r)`,
    multiplied through by `den² · n_p³ · n_r³`. -/
def splitWorse (c : Threshold) (p r : Sums) : Bool :=
  let np : Int := p.n
  let nr : Int := r.n
  let diff := p.s1 * nr - r.s1 * np
  decide (0 < np) && decide (0 < nr) && decide (0 < diff) &&
    decide ((c.num : Int) ^ 2 * (nr ^ 3 * (np * p.s2 - p.s1 ^ 2) + np ^ 3 * (nr * r.s2 - r.s1 ^ 2))
      ≤ (c.den : Int) ^ 2 * np * nr * diff ^ 2)

def splitBetter (c : Threshold) (p r : Sums) : Bool :=
  let np : Int := p.n
  let nr : Int := r.n
  let diff := p.s1 * nr - r.s1 * np
  decide (0 < np) && decide (0 < nr) && decide (diff < 0) &&
    decide ((c.num : Int) ^ 2 * (nr ^ 3 * (np * p.s2 - p.s1 ^ 2) + np ^ 3 * (nr * r.s2 - r.s1 ^ 2))
      ≤ (c.den : Int) ^ 2 * np * nr * diff ^ 2)

/-! ## A test: what the looks count and what a look compares -/

structure Test (σ α : Type) where
  empty : σ
  push : σ → α → σ
  /-- Does this sample advance the count the looks are taken on? -/
  counts : α → Bool
  count : σ → Nat
  /-- A look is taken only when this holds (split form: the other arm has 8). -/
  ready : σ → Bool
  worse : Measure → σ → Bool
  better : Measure → σ → Bool

/-- The count goes up by one exactly on counted samples. -/
structure Test.Lawful {σ α : Type} (T : Test σ α) : Prop where
  count_empty : T.count T.empty = 0
  count_push : ∀ s a, T.count (T.push s a) = T.count s + (if T.counts a then 1 else 0)

def pairedTest : Test PairedStats Paired where
  empty := PairedStats.empty
  push := PairedStats.push
  counts := fun _ => true
  count := fun s => s.typical.n
  ready := fun _ => true
  worse := fun m s => pairedWorse zStop (s.get m)
  better := fun m s => pairedBetter zAdopt (s.get m)

/-- Split trial: looks count the policy arm (the decisions the policy made). -/
def splitTrialTest : Test SplitStats Split where
  empty := SplitStats.empty
  push := SplitStats.push
  counts := fun x => x.arm == .policy
  count := fun s => s.polTyp.n
  ready := fun s => decide (minOtherArm ≤ s.ruleTyp.n)
  worse := fun m s => splitWorse zStop (s.arms m).1 (s.arms m).2
  better := fun m s => splitBetter zAdopt (s.arms m).1 (s.arms m).2

/-- Split watch: looks count the control arm (the decisions kept with the rule). -/
def splitWatchTest : Test SplitStats Split where
  empty := SplitStats.empty
  push := SplitStats.push
  counts := fun x => x.arm == .rule
  count := fun s => s.ruleTyp.n
  ready := fun s => decide (minOtherArm ≤ s.polTyp.n)
  worse := fun m s => splitWorse zStop (s.arms m).1 (s.arms m).2
  better := fun m s => splitBetter zAdopt (s.arms m).1 (s.arms m).2

/-! ## The trial -/

inductive Verdict
  | adopted
  | stopped
  | rejected
  deriving Repr, DecidableEq

/-- One look. Stop is checked before adopt. -/
def lookVerdict {σ α : Type} (T : Test σ α) (s : σ) : Option Verdict :=
  if T.worse .typical s || T.worse .total s then some .stopped
  else if T.better .typical s && T.better .total s && decide (minAdopt ≤ T.count s) then
    some .adopted
  else none

structure TrialState (σ : Type) where
  stats : σ
  verdict : Option Verdict

def TrialState.start {σ α : Type} (T : Test σ α) : TrialState σ := ⟨T.empty, none⟩

def trialStep {σ α : Type} (T : Test σ α) (t : TrialState σ) (a : α) : TrialState σ :=
  match t.verdict with
  | some _ => t
  | none =>
    let s := T.push t.stats a
    let n := T.count s
    if T.counts a && looks.contains n then
      let v := if T.ready s then lookVerdict T s else none
      if n = lastLook then ⟨s, some (v.getD .rejected)⟩ else ⟨s, v⟩
    else ⟨s, none⟩

def runTrial {σ α : Type} (T : Test σ α) (xs : List α) : TrialState σ :=
  xs.foldl (trialStep T) (TrialState.start T)

/-! ## One watch period -/

inductive PeriodOutcome
  | running
  | removed
  | periodEnd
  deriving Repr, DecidableEq

structure PeriodState (σ : Type) where
  stats : σ
  outcome : PeriodOutcome

def PeriodState.fresh {σ α : Type} (T : Test σ α) : PeriodState σ := ⟨T.empty, .running⟩

def watchFires {σ α : Type} (T : Test σ α) (s : σ) : Bool :=
  T.worse .typical s || T.worse .total s

def periodStep {σ α : Type} (T : Test σ α) (w : PeriodState σ) (a : α) : PeriodState σ :=
  match w.outcome with
  | .removed => w
  | .periodEnd => w
  | .running =>
    let s := T.push w.stats a
    let n := T.count s
    if T.counts a && looks.contains n && T.ready s && watchFires T s then ⟨s, .removed⟩
    else if T.counts a && n = lastLook then ⟨s, .periodEnd⟩
    else ⟨s, .running⟩

def runPeriod {σ α : Type} (T : Test σ α) (xs : List α) : PeriodState σ :=
  xs.foldl (periodStep T) (PeriodState.fresh T)

/-! ## The decision point -/

abbrev PolicyId := Nat

/-- copies: one contested decision in five is duplicated (paired);
    live: the policy decides one contested decision in ten (split). -/
inductive TrialMode
  | copies
  | live
  deriving Repr, DecidableEq

inductive Phase (σt σw : Type)
  | fixedOnly
  | onTrial (p : PolicyId) (mode : TrialMode) (t : TrialState σt)
  | watched (p : PolicyId) (adoptedOn : TrialMode) (period : Nat) (w : PeriodState σw)
  | cooling (p : PolicyId) (untilTick : Nat)

structure Point (σt σw : Type) where
  phase : Phase σt σw
  /-- Policies the watch has removed at this point. -/
  removedEver : List PolicyId
  clock : Nat

inductive Event (α : Type)
  | sample (a : α)
  | tick (now : Nat)
  | startTrial (p : PolicyId) (mode : TrialMode)

/-- `coolingLen` is a parameter: the study gives no length (open question Q1). -/
def pointStep {σt σw α : Type} (Tt : Test σt α) (Tw : Test σw α) (coolingLen : Nat)
    (pt : Point σt σw) : Event α → Point σt σw
  | .sample a =>
    match pt.phase with
    | .onTrial p m t =>
      let t' := trialStep Tt t a
      match t'.verdict with
      | some .adopted => { pt with phase := .watched p m 0 (PeriodState.fresh Tw) }
      | some _ => { pt with phase := .fixedOnly }
      | none => { pt with phase := .onTrial p m t' }
    | .watched p m k w =>
      let w' := periodStep Tw w a
      match w'.outcome with
      | .removed =>
        { pt with phase := .cooling p (pt.clock + coolingLen),
                  removedEver := p :: pt.removedEver }
      | .periodEnd => { pt with phase := .watched p m (k + 1) (PeriodState.fresh Tw) }
      | .running => { pt with phase := .watched p m k w' }
    | _ => pt
  | .tick now =>
    match pt.phase with
    | .cooling _ u => if u ≤ now then { pt with phase := .fixedOnly, clock := now }
                      else { pt with clock := now }
    | _ => { pt with clock := now }
  | .startTrial p mode =>
    match pt.phase with
    | .fixedOnly =>
      if pt.removedEver.contains p && mode != .live then pt
      else { pt with phase := .onTrial p mode (TrialState.start Tt) }
    | _ => pt

/-- What the point does on one decision. `policyTurn` is the sampler's choice:
    in a live trial, whether the policy decides this contested decision; in
    the watch, false on a decision kept with the fixed rule. -/
def pointDecide {F σt σw : Type} (rule : F → Int) (pol : PolicyId → F → Int)
    (ph : Phase σt σw) (policyTurn : Bool) (cs : List (Candidate F)) (margin : Int) :
    PickOutcome :=
  match ph with
  | .watched p _ _ _ =>
    if policyTurn then bandPick rule (some (pol p)) cs margin else bandPick rule none cs margin
  | .onTrial p .live _ =>
    if policyTurn then bandPick rule (some (pol p)) cs margin else bandPick rule none cs margin
  | _ => bandPick rule none cs margin

theorem pairedTest_lawful : pairedTest.Lawful where
  count_empty := rfl
  count_push s a := by
    simp [pairedTest, PairedStats.push, Sums.push]

theorem splitTrialTest_lawful : splitTrialTest.Lawful where
  count_empty := rfl
  count_push s a := by
    cases ha : a.arm <;> simp [splitTrialTest, SplitStats.push, Sums.push, ha]

theorem splitWatchTest_lawful : splitWatchTest.Lawful where
  count_empty := rfl
  count_push s a := by
    cases ha : a.arm <;> simp [splitWatchTest, SplitStats.push, Sums.push, ha]

theorem lastLook_mem_looks : lastLook ∈ looks := by
  decide

theorem looks_le {n : Nat} (h : n ∈ looks) : n ≤ lastLook := by
  simp only [looks, List.mem_cons, List.not_mem_nil, or_false] at h
  rcases h with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl
  all_goals decide

theorem count_foldl {σ α : Type} (T : Test σ α) (hT : T.Lawful) (xs : List α) (s : σ) :
    T.count (xs.foldl T.push s) = T.count s + (xs.filter T.counts).length := by
  induction xs generalizing s with
  | nil => simp
  | cons a xs ih =>
    rw [List.foldl_cons, ih, hT.count_push]
    by_cases hc : T.counts a = true
    · simp [hc]; try omega
    · simp [hc]; try omega

theorem trial_foldl_some {σ α : Type} (T : Test σ α) (xs : List α) (t : TrialState σ)
    (h : t.verdict.isSome) : xs.foldl (trialStep T) t = t := by
  induction xs generalizing t with
  | nil => rfl
  | cons a xs ih =>
    rw [List.foldl_cons]
    cases hv : t.verdict with
    | none =>
      simp [Option.isSome, hv] at h
    | some v =>
      rw [show trialStep T t a = t by simp [trialStep, hv]]
      exact ih t (by rw [hv]; rfl)

theorem period_foldl_done {σ α : Type} (T : Test σ α) (xs : List α) (w : PeriodState σ)
    (h : w.outcome ≠ .running) : xs.foldl (periodStep T) w = w := by
  induction xs generalizing w with
  | nil => rfl
  | cons a xs ih =>
    rw [List.foldl_cons]
    cases ho : w.outcome with
    | running =>
      exact absurd ho h
    | removed =>
      rw [show periodStep T w a = w by simp [periodStep, ho]]
      exact ih w (by rw [ho]; decide)
    | periodEnd =>
      rw [show periodStep T w a = w by simp [periodStep, ho]]
      exact ih w (by rw [ho]; decide)

/-! ## Theorems: the band at every decision -/

/-- W1. Whatever the phase and the sampler, every decision is inside the band. -/
theorem pointDecide_band {F σt σw : Type} (rule : F → Int) (pol : PolicyId → F → Int)
    (ph : Phase σt σw) (turn : Bool) (cs : List (Candidate F)) (margin : Int) (hne : cs ≠ []) :
    ∃ i, ∃ hi : i < cs.length,
      (pointDecide rule pol ph turn cs margin).chosen = some i ∧
        ∀ j (hj : j < cs.length), rule cs[j].features - max margin 0 ≤ rule cs[i].features := by
  cases ph with
  | fixedOnly =>
    simpa [pointDecide] using bandPick_sound rule none cs margin hne
  | cooling p u =>
    simpa [pointDecide] using bandPick_sound rule none cs margin hne
  | onTrial p m t =>
    cases m with
    | copies =>
      simpa [pointDecide] using bandPick_sound rule none cs margin hne
    | live =>
      cases turn with
      | false =>
        simpa [pointDecide] using bandPick_sound rule none cs margin hne
      | true =>
        simpa [pointDecide] using bandPick_sound rule (some (pol p)) cs margin hne
  | watched p m k w =>
    cases turn with
    | false =>
      simpa [pointDecide] using bandPick_sound rule none cs margin hne
    | true =>
      simpa [pointDecide] using bandPick_sound rule (some (pol p)) cs margin hne

/-- W2. Off the policy (no policy, a trial on copies, cooling), the point
    makes the fixed rule's choice. -/
theorem pointDecide_rule_of_out {F σt σw : Type} (rule : F → Int) (pol : PolicyId → F → Int)
    (ph : Phase σt σw) (turn : Bool) (cs : List (Candidate F)) (margin : Int)
    (hout : ∀ p m k w, ph ≠ .watched p m k w) (hlive : ∀ p t, ph ≠ .onTrial p .live t) :
    (pointDecide rule pol ph turn cs margin).chosen
      = (pointDecide rule pol ph turn cs margin).ruleChoice := by
  unfold pointDecide
  split
  · exact absurd rfl (hout _ _ _ _)
  · exact absurd rfl (hlive _ _)
  · simpa using bandPick_noPolicy rule cs margin

/-! ## Theorems: the trial -/

/-- T1. A verdict, once given, never changes. -/
theorem trialStep_absorbing {σ α : Type} (T : Test σ α) (t : TrialState σ) (a : α)
    (v : Verdict) (h : t.verdict = some v) : trialStep T t a = t := by
  simp [trialStep, h]

/-- T2. A verdict appears only on a counted sample that lands on a look. -/
theorem trialStep_verdict_at_look {σ α : Type} (T : Test σ α) (t : TrialState σ) (a : α)
    (h0 : t.verdict = none) (h1 : (trialStep T t a).verdict ≠ none) :
    T.counts a = true ∧ T.count (T.push t.stats a) ∈ looks := by
  unfold trialStep at h1
  simp [h0, List.contains_eq_mem] at h1
  grind

/-- T3. Adoption only when the look says better on both measures, worse on
    neither, on at least 64 samples, with the other arm ready. -/
theorem trialStep_adopt_sound {σ α : Type} (T : Test σ α) (t : TrialState σ) (a : α)
    (h0 : t.verdict = none) (h1 : (trialStep T t a).verdict = some .adopted) :
    let s := T.push t.stats a
    T.ready s = true ∧ minAdopt ≤ T.count s ∧
      T.better .typical s = true ∧ T.better .total s = true ∧
      T.worse .typical s = false ∧ T.worse .total s = false := by
  unfold trialStep lookVerdict at h1
  simp [h0, List.contains_eq_mem] at h1
  grind

/-- T4. A stop is always on evidence that the policy is worse on some measure. -/
theorem trialStep_stop_sound {σ α : Type} (T : Test σ α) (t : TrialState σ) (a : α)
    (h0 : t.verdict = none) (h1 : (trialStep T t a).verdict = some .stopped) :
    let s := T.push t.stats a
    T.ready s = true ∧ (T.worse .typical s = true ∨ T.worse .total s = true) := by
  unfold trialStep lookVerdict at h1
  simp [h0, List.contains_eq_mem] at h1
  grind

theorem trial_running {σ α : Type} (T : Test σ α) (hT : T.Lawful)
    (xs : List α) (s : σ) (hc : T.count s < lastLook) :
    let r := xs.foldl (trialStep T) (⟨s, none⟩ : TrialState σ)
    (r.verdict = none →
        T.count r.stats = T.count s + (xs.filter T.counts).length ∧
        T.count r.stats < lastLook) ∧
      (lastLook ≤ T.count s + (xs.filter T.counts).length → r.verdict ≠ none) := by
  induction xs generalizing s with
  | nil =>
    refine ⟨fun _ => ⟨by simp, hc⟩, fun hle => ?_⟩
    simp at hle
    omega
  | cons a xs ih =>
    rw [List.foldl_cons]
    have hcount := hT.count_push s a
    by_cases hcA : T.counts a = true
    · have hn : T.count (T.push s a) = T.count s + 1 := by simpa [hcA] using hcount
      have hle : T.count (T.push s a) ≤ lastLook := by
        rw [hn]
        exact Nat.succ_le_of_lt hc
      by_cases hmem : looks.contains (T.count (T.push s a)) = true
      · by_cases hlast : T.count (T.push s a) = lastLook
        · have hmemL : lastLook ∈ looks := lastLook_mem_looks
          have hsome : (trialStep T ⟨s, none⟩ a).verdict.isSome := by
            simp [trialStep, hcA, hlast, hmemL]
          rw [trial_foldl_some T xs _ hsome]
          refine ⟨?_, ?_⟩
          · intro hnone
            simp [trialStep, hcA, hlast, hmemL] at hnone
          · intro _
            simp [trialStep, hcA, hlast, hmemL]
        · have hlt : T.count (T.push s a) < lastLook := Nat.lt_of_le_of_ne hle hlast
          have hmemP : T.count (T.push s a) ∈ looks := by
            rw [List.contains_eq_mem] at hmem
            simpa [decide_eq_true_iff] using hmem
          have hstep : trialStep T ⟨s, none⟩ a =
              ⟨T.push s a, if T.ready (T.push s a) then lookVerdict T (T.push s a) else none⟩ := by
            simp [trialStep, hcA, hmemP, hlast]
          by_cases hv : (trialStep T ⟨s, none⟩ a).verdict = none
          · have hstats : (trialStep T ⟨s, none⟩ a).stats = T.push s a := by
              simp [hstep]
            have hnone : (trialStep T ⟨s, none⟩ a) = ⟨T.push s a, none⟩ := by
              by_cases hr : T.ready (T.push s a) = true
              · rw [hstep] at hv
                simp [hr] at hv
                rw [hstep]
                simp [hr, hv]
              · rw [hstep]
                simp [hr]
            rw [hnone]
            have ih' := ih (T.push s a) hlt
            refine ⟨?_, ?_⟩
            · intro hnone
              have h1 := ih'.1 hnone
              simp [hn, hcA] at h1 ⊢
              omega
            · intro hle
              apply ih'.2
              simp [hcA] at hle
              omega
          · have hsome : (trialStep T ⟨s, none⟩ a).verdict.isSome := by
              cases hvd : (trialStep T ⟨s, none⟩ a).verdict with
              | none => exact absurd hvd hv
              | some _ => simp
            rw [trial_foldl_some T xs _ hsome]
            refine ⟨?_, ?_⟩
            · intro hnone
              rw [hnone] at hsome
              simp at hsome
            · intro _
              exact hv
      · have hlt : T.count (T.push s a) < lastLook := by
          have hne : T.count (T.push s a) ≠ lastLook := by
            intro heq
            have hmem' : lastLook ∈ looks := lastLook_mem_looks
            have : looks.contains (T.count (T.push s a)) = true := by
              simpa [heq, List.contains_eq_mem] using hmem'
            exact hmem this
          exact Nat.lt_of_le_of_ne hle hne
        have hnot : T.count (T.push s a) ∉ looks := by
          rw [List.contains_eq_mem] at hmem
          simpa [decide_eq_true_iff] using hmem
        have hnone : trialStep T ⟨s, none⟩ a = ⟨T.push s a, none⟩ := by
          simp [trialStep, hcA, hnot]
        rw [hnone]
        have ih' := ih (T.push s a) hlt
        refine ⟨?_, ?_⟩
        · intro hnone
          have h1 := ih'.1 hnone
          simp [hn, hcA] at h1 ⊢
          omega
        · intro hle
          apply ih'.2
          simp [hcA] at hle
          omega
    · have hnone : trialStep T ⟨s, none⟩ a = ⟨T.push s a, none⟩ := by
        simp [trialStep, hcA]
      have hlt : T.count (T.push s a) < lastLook := by
        simpa [hcount, hcA] using hc
      rw [hnone]
      have ih' := ih (T.push s a) hlt
      refine ⟨?_, ?_⟩
      · intro hnone
        have h1 := ih'.1 hnone
        simp [hcount, hcA] at h1 ⊢
        omega
      · intro hle
        apply ih'.2
        simp [hcA] at hle
        omega

/-- T5. Bounded: once 4,096 counted samples have been seen, there is a verdict. -/
theorem runTrial_bounded {σ α : Type} (T : Test σ α) (hT : T.Lawful) (xs : List α)
    (h : lastLook ≤ (xs.filter T.counts).length) :
    (runTrial T xs).verdict ≠ none := by
  have h0 : T.count (TrialState.start T).stats < lastLook := by
    simp [TrialState.start, hT.count_empty, lastLook]
  have h' : lastLook ≤ T.count (TrialState.start T).stats + (xs.filter T.counts).length := by
    simpa [TrialState.start, hT.count_empty] using h
  have hrun := trial_running T hT xs (TrialState.start T).stats h0
  simpa [runTrial, TrialState.start] using hrun.2 h'

/-- T6. While a trial runs, its count never passes the last look. -/
theorem runTrial_count_le {σ α : Type} (T : Test σ α) (hT : T.Lawful) (xs : List α)
    (h : (runTrial T xs).verdict = none) :
    T.count (runTrial T xs).stats < lastLook := by
  have h0 : T.count (TrialState.start T).stats < lastLook := by
    simp [TrialState.start, hT.count_empty, lastLook]
  have hrun := trial_running T hT xs (TrialState.start T).stats h0
  simpa [runTrial, TrialState.start] using (hrun.1 h).2

/-! ## Theorems: the watch -/

/-- W3. A removal is always on evidence: at that sample, a look was taken,
    the other arm was ready, and the policy was worse on some measure. -/
theorem periodStep_removed_sound {σ α : Type} (T : Test σ α) (w : PeriodState σ) (a : α)
    (h0 : w.outcome = .running) (h1 : (periodStep T w a).outcome = .removed) :
    let s := T.push w.stats a
    T.counts a = true ∧ T.count s ∈ looks ∧ T.ready s = true ∧ watchFires T s = true := by
  unfold periodStep at h1
  simp [h0, List.contains_eq_mem] at h1
  grind

/-- W4. Never fires on a real look. The hypothesis is only about prefixes whose
    count is a look and whose other arm is ready. A prefix that has not reached
    a look is not required to be quiet. -/
theorem runPeriod_no_fire_of_compliant {σ α : Type} (T : Test σ α) (xs : List α)
    (hc : ∀ k ≤ xs.length,
      T.count ((xs.take k).foldl T.push T.empty) ∈ looks →
        T.ready ((xs.take k).foldl T.push T.empty) = true →
          watchFires T ((xs.take k).foldl T.push T.empty) = false) :
    (runPeriod T xs).outcome ≠ .removed := by
  have take_succ (ys : List α) (a : α) (zs : List α) :
      (ys ++ a :: zs).take (ys.length + 1) = ys ++ [a] := by
    induction ys with
    | nil => simp
    | cons y ys ih =>
      rw [List.cons_append, List.length_cons, List.take_succ_cons]
      exact congrArg (fun t => y :: t) ih
  let rec go (ys xs : List α) (w : PeriodState σ)
      (hstats : w.stats = ys.foldl T.push T.empty) (hr : w.outcome = .running)
      (hc : ∀ k ≤ (ys ++ xs).length,
        T.count ((((ys ++ xs).take k).foldl T.push T.empty)) ∈ looks →
          T.ready ((((ys ++ xs).take k).foldl T.push T.empty)) = true →
            watchFires T ((((ys ++ xs).take k).foldl T.push T.empty)) = false) :
      (xs.foldl (periodStep T) w).outcome ≠ .removed := by
    induction xs generalizing ys w with
    | nil =>
      simp [hr]
    | cons a xs ih =>
      rw [List.foldl_cons]
      have hpush : T.push w.stats a = (ys ++ [a]).foldl T.push T.empty := by
        simp [List.foldl_append, hstats]
      have hlen : ys.length + 1 ≤ (ys ++ a :: xs).length := by
        simp [List.length_append]
      have hquiet : T.count (T.push w.stats a) ∈ looks →
          T.ready (T.push w.stats a) = true → watchFires T (T.push w.stats a) = false := by
        have hpre := hc (ys.length + 1) hlen
        simpa [take_succ, hpush] using hpre
      have hnot : ¬ (T.counts a && looks.contains (T.count (T.push w.stats a)) &&
          T.ready (T.push w.stats a) && watchFires T (T.push w.stats a)) = true := by
        intro hfire
        simp [Bool.and_eq_true, List.contains_eq_mem] at hfire
        have hno := hquiet hfire.1.1.2 hfire.1.2
        simp [hno] at hfire
      by_cases hend : T.counts a = true ∧ T.count (T.push w.stats a) = lastLook
      · have hstep : periodStep T w a = ⟨T.push w.stats a, .periodEnd⟩ := by
          rcases hend with ⟨hcA, hlast⟩
          have hmem : T.count (T.push w.stats a) ∈ looks := by
            simpa [hlast] using lastLook_mem_looks
          by_cases hready : T.ready (T.push w.stats a) = true
          · have hno := hquiet hmem hready
            simp [periodStep, hr, hcA, hlast, hready, hno]
          · simp [periodStep, hr, hcA, hlast, hready]
        rw [hstep]
        rw [period_foldl_done T xs ⟨T.push w.stats a, .periodEnd⟩ (by simp)]
        simp
      · have hstep : periodStep T w a = ⟨T.push w.stats a, .running⟩ := by
          simp [periodStep, hr, hend]
          intro _
          exact hquiet
        rw [hstep]
        apply ih (ys ++ [a])
        · simp [List.foldl_append, hstats]
        · rfl
        · intro k hk
          simpa [List.append_assoc] using hc k (by simpa [List.append_assoc, List.length_append] using hk)
  simpa [runPeriod, PeriodState.fresh] using
    go [] xs ⟨T.empty, .running⟩ (by simp) rfl (by simpa using hc)

theorem periodStep_removed_of_fire {σ α : Type} (T : Test σ α) (w : PeriodState σ) (a : α)
    (hr : w.outcome = .running) (hc : T.counts a = true)
    (hl : T.count (T.push w.stats a) ∈ looks)
    (hrd : T.ready (T.push w.stats a) = true)
    (hf : watchFires T (T.push w.stats a) = true) :
    (periodStep T w a).outcome = .removed := by
  simp [periodStep, hr, hc, hl, hrd, hf, List.contains_eq_mem]

theorem period_small {σ α : Type} (T : Test σ α) (hT : T.Lawful) (xs : List α) :
    ∀ m, m ≤ xs.length → ((xs.take m).filter T.counts).length < lastLook →
      let r := runPeriod T (xs.take m)
      r.outcome = .running ∧ r.stats = (xs.take m).foldl T.push T.empty ∨ r.outcome = .removed := by
  intro m
  induction m with
  | zero =>
    intro _ _
    simp [runPeriod, PeriodState.fresh]
  | succ m ih =>
    intro hm hsmall
    have hm' : m < xs.length := by omega
    have hmono : ((xs.take m).filter T.counts).length ≤
        ((xs.take (m + 1)).filter T.counts).length := by
      have htake := List.take_succ_eq_append_getElem (l := xs) (i := m) hm'
      rw [htake, List.filter_append]
      simp [List.filter_cons, List.length_append]
    have hsmall' : ((xs.take m).filter T.counts).length < lastLook := by omega
    have ih' := ih (by omega) hsmall'
    have htake := List.take_succ_eq_append_getElem (l := xs) (i := m) hm'
    rw [htake, runPeriod, List.foldl_append]
    simp only [List.foldl_cons, List.foldl_nil]
    rcases ih' with hrun | hrem
    · simp [runPeriod] at hrun
      by_cases hfire : (T.counts (xs[m]) && looks.contains (T.count (T.push (runPeriod T (xs.take m)).stats (xs[m])))
          && T.ready (T.push (runPeriod T (xs.take m)).stats (xs[m]))
          && watchFires T (T.push (runPeriod T (xs.take m)).stats (xs[m]))) = true
      · simp [Bool.and_eq_true, List.contains_eq_mem, runPeriod] at hfire
        refine Or.inr ?_
        exact periodStep_removed_of_fire T
          (List.foldl (periodStep T) (PeriodState.fresh T) (xs.take m)) (xs[m])
          hrun.1 hfire.1.1.1 hfire.1.1.2 hfire.1.2 hfire.2
      · have hlt : T.count (T.push (runPeriod T (xs.take m)).stats (xs[m])) < lastLook := by
          have hcount := hT.count_push (runPeriod T (xs.take m)).stats (xs[m])
          have heq : T.count (runPeriod T (xs.take m)).stats =
              ((xs.take m).filter T.counts).length := by
            simp [runPeriod, hrun.2]
            simpa [hT.count_empty] using count_foldl T hT (xs.take m) T.empty
          by_cases hc : T.counts (xs[m]) = true
          · have hn : T.count (T.push (runPeriod T (xs.take m)).stats (xs[m])) =
                ((xs.take m).filter T.counts).length + 1 := by
              simpa [heq, hc] using hcount
            have htot : ((xs.take (m + 1)).filter T.counts).length =
                ((xs.take m).filter T.counts).length + 1 := by
              rw [htake, List.filter_append]
              simp [hc, List.length_append]
            omega
          · simpa [heq, hc, hcount] using hsmall'
        have hstep : periodStep T (List.foldl (periodStep T) (PeriodState.fresh T) (xs.take m)) (xs[m]) =
            ⟨T.push (List.foldl (periodStep T) (PeriodState.fresh T) (xs.take m)).stats (xs[m]), .running⟩ := by
          have hfire' := hfire
          simp [runPeriod, hrun.2, Bool.and_eq_true, List.contains_eq_mem] at hfire'
          have hlt' : T.count (T.push (List.foldl T.push T.empty (xs.take m)) xs[m]) < lastLook := by
            simpa [runPeriod, hrun.2] using hlt
          by_cases hcA : T.counts xs[m] = true
          · by_cases hmem : T.count (T.push (List.foldl T.push T.empty (xs.take m)) xs[m]) ∈ looks
            · by_cases hrd : T.ready (T.push (List.foldl T.push T.empty (xs.take m)) xs[m]) = true
              · have hno := hfire' hcA hmem hrd
                simp [periodStep, hrun.1, hrun.2, hcA, hmem, hrd, hno]
                exact Nat.ne_of_lt hlt'
              · simp [periodStep, hrun.1, hrun.2, hcA, hmem, hrd]
                exact Nat.ne_of_lt hlt'
            · simp [periodStep, hrun.1, hrun.2, hcA, hmem]
              exact Nat.ne_of_lt hlt'
          · simp [periodStep, hrun.1, hrun.2, hcA]
        refine Or.inl ⟨?_, ?_⟩
        · simp [hstep]
        · rw [hstep, hrun.2, List.foldl_append, List.foldl_cons, List.foldl_nil]
    · simp [runPeriod] at hrem
      refine Or.inr ?_
      simp [periodStep, hrem]


/-- W5. Fires in bounded time: if the evidence is visible at a look reached
    by the `k`-th sample of the period, the policy is removed by that sample. -/
theorem runPeriod_fires_by_look {σ α : Type} (T : Test σ α) (hT : T.Lawful) (xs : List α)
    (k : Nat) (hk : 0 < k) (hkl : k ≤ xs.length)
    (hlast : T.counts (xs[k - 1]'(by omega)) = true)
    (hlook : T.count ((xs.take k).foldl T.push T.empty) ∈ looks)
    (hready : T.ready ((xs.take k).foldl T.push T.empty) = true)
    (hfire : watchFires T ((xs.take k).foldl T.push T.empty) = true) :
    (runPeriod T (xs.take k)).outcome = .removed := by
  have htake : xs.take k = xs.take (k - 1) ++ [xs[k - 1]'(by omega)] := by
    simp [Nat.sub_add_cancel hk]
  have hcount : T.count ((xs.take k).foldl T.push T.empty) =
      ((xs.take k).filter T.counts).length := by
    simpa using count_foldl T hT (xs.take k) T.empty |>.trans (by simp [hT.count_empty])
  -- fix: count_foldl already equals count empty + length, count empty = 0
  have hle : ((xs.take k).filter T.counts).length ≤ lastLook := by
    have hmem : T.count ((xs.take k).foldl T.push T.empty) ∈ looks := hlook
    have heq : T.count ((xs.take k).foldl T.push T.empty) =
        ((xs.take k).filter T.counts).length := by
      simpa [hT.count_empty] using count_foldl T hT (xs.take k) T.empty
    simpa [heq] using looks_le hmem
  have hsplit : ((xs.take k).filter T.counts).length =
      ((xs.take (k - 1)).filter T.counts).length + 1 := by
    rw [htake, List.filter_append]
    simp [hlast]
  have hsmall : ((xs.take (k - 1)).filter T.counts).length < lastLook := by
    omega
  have hpre := period_small T hT xs (k - 1) (by omega) hsmall
  simp [runPeriod] at hpre
  unfold runPeriod
  rw [htake, List.foldl_append, List.foldl_cons, List.foldl_nil]
  rcases hpre with hrun | hrem
  · have heq : T.push (List.foldl T.push T.empty (xs.take (k - 1))) (xs[k - 1]'(by omega)) =
        List.foldl T.push T.empty (xs.take k) := by
      rw [htake, List.foldl_append]
      simp [List.foldl_cons, List.foldl_nil]
    simp [periodStep, hrun.1, hrun.2, hlast, heq, hready, hfire, hlook, List.contains_eq_mem]
  · simp [periodStep, hrem]

theorem period_bounded_aux {σ α : Type} (T : Test σ α) (hT : T.Lawful)
    (xs : List α) (s : σ) (hc : T.count s < lastLook) :
    let r := xs.foldl (periodStep T) (⟨s, .running⟩ : PeriodState σ)
    (r.outcome = .running →
        T.count r.stats = T.count s + (xs.filter T.counts).length ∧
        T.count r.stats < lastLook) ∧
      (lastLook ≤ T.count s + (xs.filter T.counts).length → r.outcome ≠ .running) := by
  induction xs generalizing s with
  | nil =>
    refine ⟨fun _ => ⟨by simp, hc⟩, fun hle => ?_⟩
    simp at hle
    omega
  | cons a xs ih =>
    rw [List.foldl_cons]
    have hcount := hT.count_push s a
    by_cases hcA : T.counts a = true
    · have hn : T.count (T.push s a) = T.count s + 1 := by simpa [hcA] using hcount
      have hle : T.count (T.push s a) ≤ lastLook := by
        rw [hn]
        exact Nat.succ_le_of_lt hc
      by_cases hdone : (looks.contains (T.count (T.push s a)) && T.ready (T.push s a) &&
          watchFires T (T.push s a)) = true ∨ T.count (T.push s a) = lastLook
      · have hnot : (periodStep T ⟨s, .running⟩ a).outcome ≠ .running := by
          rcases hdone with hfire | hlast
          · simp [Bool.and_eq_true, List.contains_eq_mem] at hfire
            simp [periodStep, hcA, hfire]
          · simp [periodStep, hcA, hlast, lastLook_mem_looks]
            split <;> simp
        have hsome : (periodStep T ⟨s, .running⟩ a).outcome ≠ .running := hnot
        rw [period_foldl_done T xs _ (by simpa using hsome)]
        refine ⟨?_, ?_⟩
        · intro hr
          exact absurd hr hsome
        · intro _
          exact hsome
      · have hlt : T.count (T.push s a) < lastLook := by
          have hne : T.count (T.push s a) ≠ lastLook := by
            intro heq
            exact hdone (Or.inr heq)
          exact Nat.lt_of_le_of_ne hle hne
        have hnotfire :
            ¬((T.count (T.push s a) ∈ looks ∧ T.ready (T.push s a) = true) ∧
              watchFires T (T.push s a) = true) := by
          intro h
          apply hdone
          left
          simpa [Bool.and_eq_true, List.contains_eq_mem, decide_eq_true_iff] using h
        have hnotlast : ¬T.count (T.push s a) = lastLook := fun h => hdone (Or.inr h)
        have hstep : periodStep T ⟨s, .running⟩ a = ⟨T.push s a, .running⟩ := by
          simp [periodStep, hcA, hnotfire, hnotlast]
        rw [hstep]
        have ih' := ih (T.push s a) hlt
        refine ⟨?_, ?_⟩
        · intro hr
          have hrun := ih'.1 hr
          simp only [List.filter_cons, hcA, ite_true, List.length_cons, hn] at hrun ⊢
          omega
        · intro hle
          apply ih'.2
          simp only [List.filter_cons, hcA, ite_true, List.length_cons, hn] at hle ⊢
          omega
    · have hstep : periodStep T ⟨s, .running⟩ a = ⟨T.push s a, .running⟩ := by
        simp [periodStep, hcA]
      have hlt : T.count (T.push s a) < lastLook := by
        simpa [hcount, hcA] using hc
      have hn0 : T.count (T.push s a) = T.count s := by simpa [hcA] using hcount
      rw [hstep]
      have ih' := ih (T.push s a) hlt
      refine ⟨?_, ?_⟩
      · intro hr
        have hrun := ih'.1 hr
        simp [hcA, hn0] at hrun ⊢
        omega
      · intro hle
        apply ih'.2
        simp [hcA, hn0] at hle ⊢
        omega

/-- W6. A period ends: after 4,096 counted samples it has removed the policy
    or reached its end. -/
theorem runPeriod_bounded {σ α : Type} (T : Test σ α) (hT : T.Lawful) (xs : List α)
    (h : lastLook ≤ (xs.filter T.counts).length) :
    (runPeriod T xs).outcome ≠ .running := by
  have hrun := period_bounded_aux T hT xs T.empty (by simp [hT.count_empty, lastLook])
  have h' : lastLook ≤ T.count T.empty + (xs.filter T.counts).length := by
    simpa [hT.count_empty] using h
  simpa [runPeriod, PeriodState.fresh, hT.count_empty] using hrun.2 h'

/-- W7. Each period is a fresh comparison: when a period ends without a
    removal, the next one starts from empty sums. -/
theorem pointStep_period_fresh {σt σw α : Type} (Tt : Test σt α) (Tw : Test σw α) (cl : Nat)
    (pt : Point σt σw) (p : PolicyId) (m : TrialMode) (k : Nat) (w : PeriodState σw) (a : α)
    (hph : pt.phase = .watched p m k w) (hend : (periodStep Tw w a).outcome = .periodEnd) :
    (pointStep Tt Tw cl pt (.sample a)).phase = .watched p m (k + 1) (PeriodState.fresh Tw) := by
  simp [pointStep, hph, hend, PeriodState.fresh]

/-! ## Theorems: removal, cooling and return -/

/-- R1. Removal puts the point into cooling and records the policy. -/
theorem pointStep_remove {σt σw α : Type} (Tt : Test σt α) (Tw : Test σw α) (cl : Nat)
    (pt : Point σt σw) (p : PolicyId) (m : TrialMode) (k : Nat) (w : PeriodState σw) (a : α)
    (hph : pt.phase = .watched p m k w) (hrm : (periodStep Tw w a).outcome = .removed) :
    let pt' := pointStep Tt Tw cl pt (.sample a)
    pt'.phase = .cooling p (pt.clock + cl) ∧ pt'.removedEver = p :: pt.removedEver := by
  simp [pointStep, hph, hrm]

/-- R2. Revert restores the prior behaviour: in cooling, every decision is
    exactly what the point decided before any policy was installed. -/
theorem pointDecide_cooling_eq_fixed {F σt σw : Type} (rule : F → Int) (pol : PolicyId → F → Int)
    (p : PolicyId) (u : Nat) (turn : Bool) (cs : List (Candidate F)) (margin : Int) :
    pointDecide rule pol (Phase.cooling p u : Phase σt σw) turn cs margin
      = pointDecide rule pol (Phase.fixedOnly : Phase σt σw) turn cs margin := by
  simp [pointDecide]

/-- R3. Cooling holds: before its end, only a tick at or past the end leaves it. -/
theorem pointStep_cooling_holds {σt σw α : Type} (Tt : Test σt α) (Tw : Test σw α) (cl : Nat)
    (pt : Point σt σw) (p : PolicyId) (u : Nat) (e : Event α)
    (hph : pt.phase = .cooling p u) (he : ∀ now, e = .tick now → now < u) :
    (pointStep Tt Tw cl pt e).phase = .cooling p u := by
  cases e with
  | sample a =>
    simp [pointStep, hph]
  | tick now =>
    have hlt : now < u := he now rfl
    simp [pointStep, hph, Nat.not_le_of_gt hlt]
  | startTrial q mode =>
    simp [pointStep, hph]

/-- R4. Cooling is lifted: a tick at or past its end restores the phase the
    point had before the trial began. -/
theorem pointStep_cooling_lifts {σt σw α : Type} (Tt : Test σt α) (Tw : Test σw α) (cl : Nat)
    (pt : Point σt σw) (p : PolicyId) (u now : Nat)
    (hph : pt.phase = .cooling p u) (hu : u ≤ now) :
    (pointStep Tt Tw cl pt (.tick now)).phase = .fixedOnly := by
  simp [pointStep, hph, hu]

/-- R5. A removed policy returns only through a trial on live decisions.

`startTrial` leaves an existing trial unchanged, so a point that is already
on a copies trial of `p` would keep that mode. The extra hypothesis says
this call is what starts the trial. -/
theorem pointStep_reentry_live {σt σw α : Type} (Tt : Test σt α) (Tw : Test σw α) (cl : Nat)
    (pt : Point σt σw) (p : PolicyId) (mode : TrialMode) (t : TrialState σt)
    (hrm : p ∈ pt.removedEver)
    (hfresh : ∀ m t', pt.phase ≠ .onTrial p m t')
    (hst : (pointStep Tt Tw cl pt (.startTrial p mode)).phase = .onTrial p mode t) :
    mode = .live := by
  cases hphase : pt.phase with
  | fixedOnly =>
    simp [pointStep, hphase] at hst
    split at hst
    · simp [hphase] at hst
    · rename_i hopen
      have hlive : ¬mode ≠ .live := by
        intro hne
        exact hopen ⟨hrm, hne⟩
      cases mode <;> simp_all
  | onTrial q m t0 =>
    simp [pointStep, hphase] at hst
    rcases hst with ⟨rfl, rfl, rfl⟩
    exact absurd hphase (hfresh m t0)
  | watched q m k w =>
    simp [pointStep, hphase] at hst
  | cooling q u =>
    simp [pointStep, hphase] at hst

/-! ## Theorems: promotion is monotone -/

/-- P1. The only way into the watched phase is a trial that just adopted. -/
theorem pointStep_watched_only_by_adopt {σt σw α : Type} (Tt : Test σt α) (Tw : Test σw α)
    (cl : Nat) (pt : Point σt σw) (e : Event α) (p : PolicyId) (m : TrialMode) (k : Nat)
    (w : PeriodState σw)
    (hnot : ∀ m' k' w', pt.phase ≠ .watched p m' k' w')
    (hnow : (pointStep Tt Tw cl pt e).phase = .watched p m k w) :
    ∃ t a, pt.phase = .onTrial p m t ∧ e = .sample a ∧
      (trialStep Tt t a).verdict = some .adopted ∧ k = 0 ∧ w = PeriodState.fresh Tw := by
  cases e with
  | tick now =>
    cases hphase : pt.phase with
    | watched q mode per w0 =>
      simp [pointStep, hphase] at hnow
      rcases hnow with ⟨rfl, rfl, rfl, rfl⟩
      exact absurd hphase (hnot mode per w0)
    | cooling q u =>
      simp [pointStep, hphase] at hnow
      split at hnow <;> simp at hnow
    | _ =>
      simp [pointStep, hphase] at hnow
  | startTrial q mode =>
    cases hphase : pt.phase with
    | fixedOnly =>
      simp [pointStep, hphase] at hnow
      split at hnow <;> simp [hphase] at hnow
    | watched q0 mode0 per w0 =>
      simp [pointStep, hphase] at hnow
      rcases hnow with ⟨rfl, rfl, rfl, rfl⟩
      exact absurd hphase (hnot mode0 per w0)
    | _ =>
      simp [pointStep, hphase] at hnow
  | sample a =>
    simp [pointStep] at hnow
    cases hphase : pt.phase with
    | fixedOnly =>
      simp [hphase] at hnow
    | cooling q u =>
      simp [hphase] at hnow
    | onTrial q mode t =>
      simp [hphase] at hnow
      cases hvd : (trialStep Tt t a).verdict with
      | none =>
        simp [hvd] at hnow
      | some v =>
        cases v with
        | stopped =>
          simp [hvd] at hnow
        | rejected =>
          simp [hvd] at hnow
        | adopted =>
          simp [hvd] at hnow
          rcases hnow with ⟨hq, hm, hk, hw⟩
          subst hq
          subst hm
          subst hk
          subst hw
          exact ⟨t, a, rfl, rfl, hvd, rfl, rfl⟩
    | watched q mode per w0 =>
      simp [hphase] at hnow
      cases ho : (periodStep Tw w0 a).outcome with
      | removed =>
        simp [ho] at hnow
      | running =>
        simp [ho] at hnow
        rcases hnow with ⟨rfl, rfl, rfl, rfl⟩
        exact absurd hphase (hnot mode per w0)
      | periodEnd =>
        simp [ho] at hnow
        rcases hnow with ⟨rfl, rfl, rfl, rfl⟩
        exact absurd hphase (hnot mode per w0)

/-- P2. One trial at a time: a trial starts only from the policy-free phase.

`hnot` is the same freshness assumption as R5, and the event is `startTrial`.
Without `hnot` the statement is false: `startTrial` leaves a point that is
already on a trial of `p` unchanged, so the resulting phase can be that trial
without the previous phase having been `fixedOnly`. -/
theorem pointStep_start_only_from_fixed {σt σw α : Type} (Tt : Test σt α) (Tw : Test σw α)
    (cl : Nat) (pt : Point σt σw) (p : PolicyId) (mode : TrialMode) (t : TrialState σt)
    (hnot : ∀ m t', pt.phase ≠ .onTrial p m t')
    (hnow : (pointStep Tt Tw cl pt (.startTrial p mode)).phase = .onTrial p mode t) :
    pt.phase = .fixedOnly := by
  cases hphase : pt.phase with
  | fixedOnly =>
    rfl
  | onTrial q m t0 =>
    simp [pointStep, hphase] at hnow
    rcases hnow with ⟨rfl, rfl, rfl⟩
    exact absurd hphase (hnot m t0)
  | watched q m k w =>
    simp [pointStep, hphase] at hnow
  | cooling q u =>
    simp [pointStep, hphase] at hnow

/-! ## Theorems: the exact tests -/

/-- E1. The paired watch fires only when the sample mean is strictly worse. -/
theorem pairedWorse_pos (c : Threshold) (s : Sums) (h : pairedWorse c s = true) : 0 < s.s1 := by
  simp [pairedWorse, Bool.and_eq_true] at h
  exact h.1

/-- E2. Worse and better exclude each other. -/
theorem pairedWorse_not_better (c c' : Threshold) (s : Sums)
    (h : pairedWorse c s = true) : pairedBetter c' s = false := by
  simp [pairedWorse, pairedBetter, Bool.and_eq_true] at h ⊢
  omega

/-- E3. Compliant within tolerance, paired: if the policy is never worse than
    the rule on a sample, on either measure, the paired watch never fires. -/
theorem paired_no_fire_of_never_worse (xs : List Paired)
    (h : ∀ x ∈ xs, x.typical ≤ 0 ∧ x.total ≤ 0) :
    (runPeriod pairedTest xs).outcome ≠ .removed := by
  apply runPeriod_no_fire_of_compliant
  intro k hk _hmem _hready
  have hpre : ∀ x ∈ xs.take k, x.typical ≤ 0 ∧ x.total ≤ 0 := by
    intro x hx
    exact h x (List.mem_of_mem_take hx)
  have hsum : ∀ (ys : List Paired) (s : PairedStats),
      s.typical.s1 ≤ 0 → s.total.s1 ≤ 0 →
      (∀ x ∈ ys, x.typical ≤ 0 ∧ x.total ≤ 0) →
      let r := ys.foldl PairedStats.push s
      r.typical.s1 ≤ 0 ∧ r.total.s1 ≤ 0 := by
    intro ys
    induction ys with
    | nil =>
      intro s ht ho _
      exact ⟨ht, ho⟩
    | cons y ys ih =>
      intro s ht ho hy
      rw [List.foldl_cons]
      apply ih
      · have hy0 := (hy y List.mem_cons_self).1
        simpa [PairedStats.push, Sums.push] using Int.add_le_add ht hy0
      · have hy0 := (hy y List.mem_cons_self).2
        simpa [PairedStats.push, Sums.push] using Int.add_le_add ho hy0
      · intro z hz
        exact hy z (List.mem_cons_of_mem y hz)
  have hempty : PairedStats.empty.typical.s1 ≤ 0 ∧ PairedStats.empty.total.s1 ≤ 0 := by
    simp [PairedStats.empty, Sums.empty]
  have ⟨ht, ho⟩ := hsum (xs.take k) PairedStats.empty hempty.1 hempty.2 hpre
  have hnotT : ¬0 < ((xs.take k).foldl PairedStats.push PairedStats.empty).typical.s1 := by omega
  have hnotO : ¬0 < ((xs.take k).foldl PairedStats.push PairedStats.empty).total.s1 := by omega
  simp [watchFires, pairedTest, PairedStats.get, pairedWorse, hnotT, hnotO]

/-- E4. Compliant within tolerance, split: if every policy-arm outcome is at
    most `L` and every rule-arm outcome at least `L` (per measure), the split
    watch never fires. -/
theorem split_no_fire_of_separated (xs : List Split) (Lt Lr : Int)
    (h : ∀ x ∈ xs, (x.arm = .policy → x.typical ≤ Lt ∧ x.total ≤ Lr) ∧
                    (x.arm = .rule → Lt ≤ x.typical ∧ Lr ≤ x.total)) :
    (runPeriod splitWatchTest xs).outcome ≠ .removed := by
  apply runPeriod_no_fire_of_compliant
  intro k hk _hmem _hready
  have hpre : ∀ x ∈ xs.take k,
      (x.arm = .policy → x.typical ≤ Lt ∧ x.total ≤ Lr) ∧
      (x.arm = .rule → Lt ≤ x.typical ∧ Lr ≤ x.total) := by
    intro x hx
    exact h x (List.mem_of_mem_take hx)
  have hsep : let s := (xs.take k).foldl SplitStats.push SplitStats.empty
      s.polTyp.s1 ≤ Lt * s.polTyp.n ∧ s.polTot.s1 ≤ Lr * s.polTot.n ∧
      Lt * s.ruleTyp.n ≤ s.ruleTyp.s1 ∧ Lr * s.ruleTot.n ≤ s.ruleTot.s1 := by
    let rec go (ys : List Split) (s : SplitStats)
        (hs : s.polTyp.s1 ≤ Lt * s.polTyp.n ∧ s.polTot.s1 ≤ Lr * s.polTot.n ∧
          Lt * s.ruleTyp.n ≤ s.ruleTyp.s1 ∧ Lr * s.ruleTot.n ≤ s.ruleTot.s1)
        (hy : ∀ x ∈ ys, (x.arm = .policy → x.typical ≤ Lt ∧ x.total ≤ Lr) ∧
          (x.arm = .rule → Lt ≤ x.typical ∧ Lr ≤ x.total)) :
        let r := ys.foldl SplitStats.push s
        r.polTyp.s1 ≤ Lt * r.polTyp.n ∧ r.polTot.s1 ≤ Lr * r.polTot.n ∧
          Lt * r.ruleTyp.n ≤ r.ruleTyp.s1 ∧ Lr * r.ruleTot.n ≤ r.ruleTot.s1 := by
      induction ys generalizing s with
      | nil =>
        simpa using hs
      | cons y ys ih =>
        rw [List.foldl_cons]
        have hy0 := hy y List.mem_cons_self
        have hytail : ∀ x ∈ ys,
            (x.arm = .policy → x.typical ≤ Lt ∧ x.total ≤ Lr) ∧
            (x.arm = .rule → Lt ≤ x.typical ∧ Lr ≤ x.total) := by
          intro x hx
          exact hy x (List.mem_cons_of_mem y hx)
        cases ha : y.arm with
        | policy =>
          have hpush : SplitStats.push s y =
              { s with polTyp := s.polTyp.push y.typical, polTot := s.polTot.push y.total } := by
            simp [SplitStats.push, ha]
          rw [hpush]
          apply ih
          · simp [Sums.push]
            have hty : y.typical ≤ Lt := hy0.1 ha |>.1
            have hto : y.total ≤ Lr := hy0.1 ha |>.2
            refine ⟨?_, ?_, hs.2.2.1, hs.2.2.2⟩
            · have := Int.add_le_add hs.1 hty
              simpa [Int.mul_add, Int.mul_one] using this
            · have := Int.add_le_add hs.2.1 hto
              simpa [Int.mul_add, Int.mul_one] using this
          · exact hytail
        | rule =>
          have hpush : SplitStats.push s y =
              { s with ruleTyp := s.ruleTyp.push y.typical, ruleTot := s.ruleTot.push y.total } := by
            simp [SplitStats.push, ha]
          rw [hpush]
          apply ih
          · simp [Sums.push]
            have hty : Lt ≤ y.typical := (hy0.2 ha).1
            have hto : Lr ≤ y.total := (hy0.2 ha).2
            refine ⟨hs.1, hs.2.1, ?_, ?_⟩
            · have := Int.add_le_add hs.2.2.1 hty
              simpa [Int.mul_add, Int.mul_one] using this
            · have := Int.add_le_add hs.2.2.2 hto
              simpa [Int.mul_add, Int.mul_one] using this
          · exact hytail
    have hempty : SplitStats.empty.polTyp.s1 ≤ Lt * SplitStats.empty.polTyp.n ∧
        SplitStats.empty.polTot.s1 ≤ Lr * SplitStats.empty.polTot.n ∧
        Lt * SplitStats.empty.ruleTyp.n ≤ SplitStats.empty.ruleTyp.s1 ∧
        Lr * SplitStats.empty.ruleTot.n ≤ SplitStats.empty.ruleTot.s1 := by
      simp [SplitStats.empty, Sums.empty]
    exact go (xs.take k) SplitStats.empty hempty hpre
  rcases hsep with ⟨hpT, hpO, hrT, hrO⟩
  let st := (xs.take k).foldl SplitStats.push SplitStats.empty
  have hleT : st.polTyp.s1 * ↑st.ruleTyp.n ≤ st.ruleTyp.s1 * ↑st.polTyp.n := by
    have h1 := Int.mul_le_mul_of_nonneg_right hpT (Int.natCast_nonneg st.ruleTyp.n)
    have h2 := Int.mul_le_mul_of_nonneg_right hrT (Int.natCast_nonneg st.polTyp.n)
    have hcomm : Lt * ↑st.polTyp.n * ↑st.ruleTyp.n = Lt * ↑st.ruleTyp.n * ↑st.polTyp.n := by grind
    exact Int.le_trans (hcomm ▸ h1) h2
  have hleO : st.polTot.s1 * ↑st.ruleTot.n ≤ st.ruleTot.s1 * ↑st.polTot.n := by
    have h1 := Int.mul_le_mul_of_nonneg_right hpO (Int.natCast_nonneg st.ruleTot.n)
    have h2 := Int.mul_le_mul_of_nonneg_right hrO (Int.natCast_nonneg st.polTot.n)
    have hcomm : Lr * ↑st.polTot.n * ↑st.ruleTot.n = Lr * ↑st.ruleTot.n * ↑st.polTot.n := by grind
    exact Int.le_trans (hcomm ▸ h1) h2
  have hnotT : ¬0 < st.polTyp.s1 * ↑st.ruleTyp.n - st.ruleTyp.s1 * ↑st.polTyp.n := by omega
  have hnotO : ¬0 < st.polTot.s1 * ↑st.ruleTot.n - st.ruleTot.s1 * ↑st.polTot.n := by omega
  have worse_false (p r : Sums)
      (h : ¬0 < p.s1 * (r.n : Int) - r.s1 * (p.n : Int)) : splitWorse zStop p r = false := by
    simp [splitWorse, decide_eq_false_iff_not]
    intro _ _ hdiff
    exact False.elim (h (by omega))
  simp [watchFires, splitWatchTest, SplitStats.arms, st,
    worse_false st.polTyp st.ruleTyp hnotT, worse_false st.polTot st.ruleTot hnotO]

/-! ## Theorems: bounded checks -/

/-- B1. With inputs bounded by `B`, the sums stay in range, so fixed-width
    arithmetic in the Rust is exact (the bound feeds the Verus overflow proof). -/
theorem sums_bound (xs : List Int) (B : Nat) (h : ∀ x ∈ xs, x.natAbs ≤ B) :
    let s := xs.foldl Sums.push Sums.empty
    s.n = xs.length ∧ s.s1.natAbs ≤ xs.length * B ∧ s.s2.natAbs ≤ xs.length * (B * B) := by
  have aux (ys : List Int) (s0 : Sums)
      (hb : ∀ x ∈ ys, x.natAbs ≤ B)
      (hs1 : s0.s1.natAbs ≤ s0.n * B) (hs2 : s0.s2.natAbs ≤ s0.n * (B * B)) :
      let r := ys.foldl Sums.push s0
      r.n = s0.n + ys.length ∧ r.s1.natAbs ≤ r.n * B ∧ r.s2.natAbs ≤ r.n * (B * B) := by
    induction ys generalizing s0 with
    | nil =>
      simp
      exact ⟨hs1, hs2⟩
    | cons y ys ih =>
      rw [List.foldl_cons]
      have hy : y.natAbs ≤ B := hb y List.mem_cons_self
      have hs1' : (s0.s1 + y).natAbs ≤ (s0.n + 1) * B := by
        calc
          (s0.s1 + y).natAbs ≤ s0.s1.natAbs + y.natAbs := Int.natAbs_add_le _ _
          _ ≤ s0.n * B + B := Nat.add_le_add hs1 hy
          _ = (s0.n + 1) * B := by rw [Nat.add_mul, Nat.one_mul]
      have hs2' : (s0.s2 + y * y).natAbs ≤ (s0.n + 1) * (B * B) := by
        have hy2 : (y * y).natAbs = y.natAbs * y.natAbs := Int.natAbs_mul y y
        have hyB : y.natAbs * y.natAbs ≤ B * B := Nat.mul_le_mul hy hy
        calc
          (s0.s2 + y * y).natAbs ≤ s0.s2.natAbs + (y * y).natAbs := Int.natAbs_add_le _ _
          _ ≤ s0.n * (B * B) + B * B := by
            simpa [hy2] using Nat.add_le_add hs2 hyB
          _ = (s0.n + 1) * (B * B) := by rw [Nat.add_mul, Nat.one_mul]
      have ih' := ih (s0.push y) (by
        intro z hz
        exact hb z (List.mem_cons_of_mem y hz)) (by simpa [Sums.push] using hs1')
        (by simpa [Sums.push] using hs2')
      simpa [Sums.push, Nat.add_assoc, Nat.add_left_comm, Nat.add_comm] using ih'
  have haux := aux xs Sums.empty h (by simp [Sums.empty]) (by simp [Sums.empty])
  simp [Sums.empty] at haux
  have hn := haux.1
  have hs1 := haux.2.1
  have hs2 := haux.2.2
  simp [hn] at hs1 hs2
  simp [Sums.empty]
  exact ⟨hn, hs1, hs2⟩

/-- B2. Deterministic one-in-`k` sampling reaches 4,096 counted samples within
    `k · 4096` contested decisions. -/
theorem oneInK_count (k N : Nat) (_hk : 0 < k) :
    ((List.range N).filter (fun i => (i + 1) % k == 0)).length = N / k := by
  induction N with
  | zero =>
    simp
  | succ N ih =>
    rw [List.range_succ, List.filter_append, List.length_append]
    simp only [List.filter_cons, List.filter_nil]
    by_cases hmod : (N + 1) % k = 0
    · simp [ih, Nat.succ_div, Nat.dvd_iff_mod_eq_zero, hmod]
    · simp [ih, Nat.succ_div, Nat.dvd_iff_mod_eq_zero, hmod]

/-! ## Reachable points -/

/-- The point before any trial: the fixed rule, nothing removed. -/
def Point.origin {σt σw : Type} : Point σt σw := ⟨.fixedOnly, [], 0⟩

/-- States reached from `Point.origin` by `pointStep`. -/
inductive Reachable {σt σw α : Type} (Tt : Test σt α) (Tw : Test σw α) (cl : Nat) :
    Point σt σw → Prop
  | origin : Reachable Tt Tw cl Point.origin
  | step (pt : Point σt σw) (e : Event α) :
      Reachable Tt Tw cl pt → Reachable Tt Tw cl (pointStep Tt Tw cl pt e)

/-- `startTrial` does not change a point that is already on a trial. -/
theorem pointStep_start_keeps_trial {σt σw α : Type} (Tt : Test σt α) (Tw : Test σw α)
    (cl : Nat) (pt : Point σt σw) (q p : PolicyId) (m0 mode : TrialMode)
    (t0 : TrialState σt) (h : pt.phase = .onTrial q m0 t0) :
    pointStep Tt Tw cl pt (.startTrial p mode) = pt := by
  simp [pointStep, h]

/-- A removed policy is never on a copies trial. A live re-entry is allowed,
    so "not already on a trial of `p`" is not itself true of every reachable
    point. -/
def removedOnTrialLive {σt σw : Type} (pt : Point σt σw) : Prop :=
  ∀ p m t, p ∈ pt.removedEver → pt.phase = .onTrial p m t → m = .live

theorem removedOnTrialLive_step {σt σw α : Type} (Tt : Test σt α) (Tw : Test σw α)
    (cl : Nat) (pt : Point σt σw) (e : Event α) (h : removedOnTrialLive pt) :
    removedOnTrialLive (pointStep Tt Tw cl pt e) := by
  intro p m t hmem hph
  cases e with
  | sample a =>
    cases hphase : pt.phase with
    | fixedOnly =>
      simp [pointStep, hphase] at hph
    | cooling q u =>
      simp [pointStep, hphase] at hph
    | onTrial q m0 t0 =>
      simp [pointStep, hphase] at hph
      cases hvd : (trialStep Tt t0 a).verdict with
      | none =>
        simp [hvd] at hph
        rcases hph with ⟨rfl, rfl, rfl⟩
        have hmem0 : q ∈ pt.removedEver := by
          simpa [pointStep, hphase, hvd] using hmem
        exact h q m0 t0 hmem0 hphase
      | some v =>
        cases v <;> simp [hvd] at hph
    | watched q m0 k w =>
      simp [pointStep, hphase] at hph
      cases ho : (periodStep Tw w a).outcome <;> simp [ho] at hph
  | tick now =>
    cases hphase : pt.phase with
    | cooling q u =>
      simp [pointStep, hphase] at hph
      split at hph <;> simp at hph
    | onTrial q m0 t0 =>
      simp [pointStep, hphase] at hph
      rcases hph with ⟨rfl, rfl, rfl⟩
      have hmem0 : q ∈ pt.removedEver := by
        simpa [pointStep, hphase] using hmem
      exact h q m0 t0 hmem0 hphase
    | _ =>
      simp [pointStep, hphase] at hph
  | startTrial q mode =>
    cases hphase : pt.phase with
    | fixedOnly =>
      simp [pointStep, hphase] at hph
      split at hph
      · simp [hphase] at hph
      · rename_i hopen
        simp at hph
        rcases hph with ⟨rfl, rfl, rfl⟩
        have hmem0 : q ∈ pt.removedEver := by
          simpa [pointStep, hphase, hopen] using hmem
        have hlive : ¬mode ≠ .live := by
          intro hne
          exact hopen ⟨hmem0, hne⟩
        cases mode <;> simp_all
    | onTrial q0 m0 t0 =>
      simp [pointStep, hphase] at hph
      rcases hph with ⟨rfl, rfl, rfl⟩
      have hmem0 : q0 ∈ pt.removedEver := by
        simpa [pointStep, hphase] using hmem
      exact h q0 m0 t0 hmem0 hphase
    | watched q0 m0 k w =>
      simp [pointStep, hphase] at hph
    | cooling q0 u =>
      simp [pointStep, hphase] at hph

theorem reachable_removed_on_trial_live {σt σw α : Type} (Tt : Test σt α) (Tw : Test σw α)
    (cl : Nat) (pt : Point σt σw) (hR : Reachable Tt Tw cl pt) : removedOnTrialLive pt := by
  induction hR with
  | origin =>
    intro p m t hmem
    simp [Point.origin] at hmem
  | step pt e _ ih =>
    exact removedOnTrialLive_step Tt Tw cl pt e ih

/-- R5 on reachable points, with no freshness hypothesis. A reachable point
    that is already on a trial of a removed policy is on a live trial, and
    `startTrial` leaves that trial in place. -/
theorem pointStep_reentry_live_reachable {σt σw α : Type} (Tt : Test σt α) (Tw : Test σw α)
    (cl : Nat) (pt : Point σt σw) (p : PolicyId) (mode : TrialMode) (t : TrialState σt)
    (hR : Reachable Tt Tw cl pt) (hrm : p ∈ pt.removedEver)
    (hst : (pointStep Tt Tw cl pt (.startTrial p mode)).phase = .onTrial p mode t) :
    mode = .live := by
  have hlive := reachable_removed_on_trial_live Tt Tw cl pt hR
  cases hphase : pt.phase with
  | onTrial q m0 t0 =>
    have hkeep := pointStep_start_keeps_trial Tt Tw cl pt q p m0 mode t0 hphase
    rw [hkeep] at hst
    rw [hphase] at hst
    cases hst
    exact hlive p mode t hrm hphase
  | _ =>
    exact pointStep_reentry_live Tt Tw cl pt p mode t hrm
      (by intro m' t' hbad; simp [hphase] at hbad) hst

end TrialWatch
