import Init

namespace Band

/-
The model the theorems are about. The replay compiles this file with the
toolchain and requires the artifact's constants to match.
-/

structure Candidate (F : Type) where
  id : Nat
  features : F

structure PickOutcome where
  chosen : Option Nat
  ruleChoice : Option Nat
  ruleBestScore : Int
  chosenRuleScore : Int
  eligible : Nat
  deriving Repr, DecidableEq

/-- Smallest `(id, index)` among the indices in `l`. -/
def argminIdThenIndex {F : Type} (cs : List (Candidate F)) (l : List Nat) : Option Nat :=
  l.foldl (fun acc i =>
    match acc with
    | none => some i
    | some j =>
      let idi := (cs[i]?.map (·.id)).getD 0
      let idj := (cs[j]?.map (·.id)).getD 0
      if idi < idj || (idi == idj && i < j) then some i else some j) none

/-- Highest score among indices passing `allowed`; ties go to `prefer` if it is
    among the tied best, else to the lowest id (then lowest index). -/
def bestIndex {F : Type} (cs : List (Candidate F)) (scores : List Int)
    (allowed : Nat → Bool) (prefer : Option Nat) : Option Nat :=
  let idx := (List.range cs.length).filter allowed
  match (idx.map (fun i => scores.getD i 0)).max? with
  | none => none
  | some best =>
    let tied := idx.filter (fun i => scores.getD i 0 == best)
    match prefer with
    | some p =>
      if allowed p && decide (p < cs.length) && scores.getD p 0 == best then some p
      else argminIdThenIndex cs tied
    | none => argminIdThenIndex cs tied

def bandPick {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : PickOutcome :=
  let m := max margin 0
  let rs := cs.map (fun c => rule c.features)
  match bestIndex cs rs (fun _ => true) none with
  | none => ⟨none, none, 0, 0, 0⟩
  | some rc =>
    let best := rs.getD rc 0
    let floor := best - m
    let eligible := (rs.filter (fun s => decide (floor ≤ s))).length
    let chosen :=
      match policy with
      | none => rc
      | some p =>
        let ps := cs.map (fun c => p c.features)
        (bestIndex cs ps (fun i => decide (floor ≤ rs.getD i 0)) (some rc)).getD rc
    ⟨some chosen, some rc, best, rs.getD chosen 0, eligible⟩

/-- One step of a scorer. It is invoked once per candidate and threads a state. -/
abbrev Step (F σ : Type) := F → σ → Int × σ

/-- Walk the candidates from left to right, calling `step` once on each. -/
def scoreAll {F σ : Type} (step : Step F σ) : List (Candidate F) → σ → List Int × σ
  | [], s => ([], s)
  | c :: cs, s =>
    match step c.features s with
    | (v, s1) =>
      match scoreAll step cs s1 with
      | (rest, s2) => (v :: rest, s2)

/-- The band algorithm, parameterized by how each score is obtained. -/
def pickFrom {F σ : Type} (floorOf : Int → Int → Int) (ruleStep : Step F σ)
    (policyStep : Option (Step F σ)) (cs : List (Candidate F)) (margin : Int)
    (s : σ) : PickOutcome × σ :=
  let m := max margin 0
  let (rs, s) := scoreAll ruleStep cs s
  match bestIndex cs rs (fun _ => true) none with
  | none => (⟨none, none, 0, 0, 0⟩, s)
  | some rc =>
    let best := rs.getD rc 0
    let floor := floorOf best m
    let eligible := (rs.filter (fun s => decide (floor ≤ s))).length
    match policyStep with
    | none => (⟨some rc, some rc, best, rs.getD rc 0, eligible⟩, s)
    | some p =>
      let (ps, s) := scoreAll p cs s
      let chosen :=
        (bestIndex cs ps (fun i => decide (floor ≤ rs.getD i 0)) (some rc)).getD rc
      (⟨some chosen, some rc, best, rs.getD chosen 0, eligible⟩, s)

def pureStep {F : Type} (score : F → Int) : Step F Unit :=
  fun x _ => (score x, ())

def subFloor (best m : Int) : Int := best - m

structure Calls where
  ruleCalls : Nat
  policyCalls : Nat
  deriving Repr, DecidableEq

def ruleStep {F : Type} (score : F → Int) : Step F Calls :=
  fun x s => (score x, { s with ruleCalls := s.ruleCalls + 1 })

def policyStep {F : Type} (score : F → Int) : Step F Calls :=
  fun x s => (score x, { s with policyCalls := s.policyCalls + 1 })

/-- `bandPick` instrumented by the same traversal. -/
def bandPickCounted {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : PickOutcome × Calls :=
  pickFrom subFloor (ruleStep rule) (policy.map policyStep) cs margin
    { ruleCalls := 0, policyCalls := 0 }

def i64Min : Int := -(2 ^ 63)

def i64Max : Int := 2 ^ 63 - 1

def inI64 (z : Int) : Prop := i64Min ≤ z ∧ z ≤ i64Max

/-- `i64::saturating_sub`, written on `Int`. -/
def saturatingSub (a m : Int) : Int :=
  let d := a - m
  if d < i64Min then i64Min else if i64Max < d then i64Max else d

/-- `bandPick` with Rust's saturating floor in place of `best - margin`. -/
def bandPickSat {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : PickOutcome :=
  (pickFrom saturatingSub (pureStep rule) (policy.map pureStep) cs margin ()).1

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

end Band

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
/-! ## Reachable points -/

/-- The point before any trial: the fixed rule, nothing removed. -/
def Point.origin {σt σw : Type} : Point σt σw := ⟨.fixedOnly, [], 0⟩

/-- States reached from `Point.origin` by `pointStep`. -/
inductive Reachable {σt σw α : Type} (Tt : Test σt α) (Tw : Test σw α) (cl : Nat) :
    Point σt σw → Prop
  | origin : Reachable Tt Tw cl Point.origin
  | step (pt : Point σt σw) (e : Event α) :
      Reachable Tt Tw cl pt → Reachable Tt Tw cl (pointStep Tt Tw cl pt e)
/-- A removed policy is never on a copies trial. A live re-entry is allowed,
    so "not already on a trial of `p`" is not itself true of every reachable
    point. -/
def removedOnTrialLive {σt σw : Type} (pt : Point σt σw) : Prop :=
  ∀ p m t, p ∈ pt.removedEver → pt.phase = .onTrial p m t → m = .live

end TrialWatch
