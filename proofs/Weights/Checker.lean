import Init
import Weights.RuleAsWeights

namespace Weights

/-! V2 model of `checker.rs`. Failure order matches the reference: for each
feature in `Feature.all`, for each step, direction, then quantization, then
the step limit; then the tie spread; then the base. -/

def MAX_STEP : Int := 200 * QUANT
def MAX_TIE_STEP : Int := 16
def MAX_BASE : Int := 1000000

inductive CheckFailure where
  | direction (feature : Feature) (step : Nat) (weight : Int)
  | primaryNotQuantized (feature : Feature) (step : Nat) (weight : Int)
  | tieSpreadTooLarge (spread : Int)
  | stepLimit (feature : Feature) (step : Nat) (weight : Int) (limit : Int)
  | baseLimit (base : Int)
  deriving Repr, DecidableEq

structure CheckReport where
  tieSpread : Int
  maxPrimaryStep : Int
  maxTieStep : Int
  deriving Repr, DecidableEq

/-- `spread`: max minus min of the partial sums, including the empty sum 0. -/
def spread (steps : List Int) : Int :=
  let r := steps.foldl (fun (st : Int × Int × Int) s =>
    let acc := satAdd st.1 s
    (acc, min st.2.1 acc, max st.2.2 acc)) (0, 0, 0)
  satSub r.2.2 r.2.1

/-- Per-step failures, in the order the reference pushes them. -/
def stepFailures (k : Feature) (step : Nat) (w : Int) : List CheckFailure :=
  let wrongWay := match k with
    | .rtt | .loss => decide (w > 0)
    | .delivery => decide (w < 0)
    | .age | .balance => false
  let mag := satAbs w
  let dir := if wrongWay then [CheckFailure.direction k step w] else []
  let quant :=
    if k.isPrimary && Bool.not (w % QUANT == 0) then [CheckFailure.primaryNotQuantized k step w] else []
  let limit := if k.isPrimary then MAX_STEP else MAX_TIE_STEP
  let lim := if mag > limit then [CheckFailure.stepLimit k step w limit] else []
  (dir.append quant).append lim

def tieSpread (t : PointsTable) : Int :=
  satAdd (spread (t.steps.of .age)) (spread (t.steps.of .balance))

/-- Failures in reference push order. -/
def failures (t : PointsTable) : List CheckFailure :=
  let stepFs := Feature.all.flatMap fun k =>
    ((t.steps.of k).zipIdx).flatMap fun (w, i) => stepFailures k i w
  let ts := tieSpread t
  let spreadF := if ts ≥ QUANT then [CheckFailure.tieSpreadTooLarge ts] else []
  let baseF := if satAbs t.base > MAX_BASE then [CheckFailure.baseLimit t.base] else []
  (stepFs.append spreadF).append baseF

/-- `Checker::check`, failures in reference push order. -/
def check (t : PointsTable) : Except (List CheckFailure) CheckReport :=
  let fs := failures t
  let ts := tieSpread t
  let mags (p : Bool) := Feature.all.flatMap fun k =>
    if k.isPrimary == p then (t.steps.of k).map satAbs else []
  if fs.isEmpty then
    .ok ⟨ts, (mags true).foldl max 0, (mags false).foldl max 0⟩
  else .error fs

def checkOk (t : PointsTable) : Bool :=
  match check t with
  | .ok _ => true
  | .error _ => false

/-- Unsaturated sums, to state what a passing table means. -/
def plainContribution (t : PointsTable) (k : Feature) (level : Nat) : Int :=
  ((t.steps.of k).take level).foldl (· + ·) 0

def tablePrimary (t : PointsTable) (f : Features) : Int :=
  t.base + plainContribution t .rtt (f.get .rtt) + plainContribution t .loss (f.get .loss)
    + plainContribution t .delivery (f.get .delivery)

def tableTie (t : PointsTable) (f : Features) : Int :=
  plainContribution t .age (f.get .age) + plainContribution t .balance (f.get .balance)

/-- One step satisfies the direction, role, and magnitude checks. -/
def stepOk (k : Feature) (w : Int) : Prop :=
  (match k with
    | .rtt | .loss => w ≤ 0
    | .delivery => 0 ≤ w
    | .age | .balance => True) ∧
  (k.isPrimary = true → w % QUANT = 0) ∧
  satAbs w ≤ (if k.isPrimary = true then MAX_STEP else MAX_TIE_STEP)

theorem stepFailures_nil (k : Feature) (i : Nat) (w : Int) :
    stepFailures k i w = [] ↔ stepOk k w := by
  cases k <;>
    simp [stepFailures, stepOk, Feature.isPrimary, MAX_STEP, MAX_TIE_STEP, Int.not_lt]

private theorem flatMap_nil {α β : Type} (l : List α) (f : α → List β) :
    l.flatMap f = [] ↔ ∀ a ∈ l, f a = [] := by
  induction l with
  | nil => simp
  | cons a l ih => simp [List.flatMap_cons, List.append_eq_nil_iff, ih]

private theorem append_nil3 {α : Type} (a b c : List α) :
    (a.append b).append c = [] ↔ a = [] ∧ b = [] ∧ c = [] := by
  simp [List.append_eq_nil_iff]

/-- Lean's remainder and Rust's toward-zero remainder are zero together.
    The check only tests zero, and `QUANT` is positive. -/
theorem rust_rem_zero_iff (w : Int) : w % QUANT = 0 ↔ w.tmod QUANT = 0 := by
  rw [← Int.dvd_iff_emod_eq_zero, Int.dvd_iff_tmod_eq_zero]

private theorem zipIdx_all_ok (l : List Int) (k : Feature) (n : Nat)
    (h : (l.zipIdx n).flatMap (fun p => stepFailures k p.2 p.1) = []) :
    ∀ w ∈ l, stepOk k w := by
  induction l generalizing n with
  | nil => intro w hw; simp at hw
  | cons a l ih =>
    have hcons : (a :: l).zipIdx n = (a, n) :: l.zipIdx (n + 1) := by simp [List.zipIdx]
    rw [hcons, List.flatMap_cons, List.append_eq_nil_iff] at h
    intro w hw
    simp at hw
    cases hw with
    | inl hwa =>
      rw [hwa]
      exact (stepFailures_nil k n a).mp h.1
    | inr hw => exact ih (n + 1) h.2 w hw

private theorem checkOk_failures (t : PointsTable) (h : checkOk t = true) : failures t = [] := by
  by_cases hempty : (failures t).isEmpty
  · simpa [List.isEmpty_iff] using hempty
  · simp [checkOk, check, hempty] at h

theorem checkOk_passes (t : PointsTable) (h : checkOk t = true) :
    (∀ k, ∀ w ∈ t.steps.of k, stepOk k w) ∧
    tieSpread t < QUANT ∧
    satAbs t.base ≤ MAX_BASE := by
  have hfs := checkOk_failures t h
  unfold failures at hfs
  rw [append_nil3] at hfs
  refine ⟨?_, ?_, ?_⟩
  · intro k w hw
    have hall := (flatMap_nil Feature.all (fun j =>
      ((t.steps.of j).zipIdx).flatMap (fun p => stepFailures j p.2 p.1))).mp hfs.1
    have hflat := hall k (by cases k <;> simp [Feature.all])
    exact zipIdx_all_ok (t.steps.of k) k 0 hflat w hw
  · by_cases hge : tieSpread t ≥ QUANT
    · simp [hge] at hfs
    · simpa [Int.not_le] using hge
  · by_cases hgt : satAbs t.base > MAX_BASE
    · simp [hgt] at hfs
    · exact Int.not_lt.mp hgt

private theorem zipIdx_nil_of_ok (l : List Int) (k : Feature) (n : Nat)
    (h : ∀ w ∈ l, stepOk k w) :
    (l.zipIdx n).flatMap (fun p => stepFailures k p.2 p.1) = [] := by
  induction l generalizing n with
  | nil => simp
  | cons a l ih =>
    have hcons : (a :: l).zipIdx n = (a, n) :: l.zipIdx (n + 1) := by simp [List.zipIdx]
    rw [hcons, List.flatMap_cons, List.append_eq_nil_iff]
    exact ⟨(stepFailures_nil k n a).mpr (h a List.mem_cons_self),
      ih (n + 1) (fun w hw => h w (List.mem_cons_of_mem a hw))⟩

theorem checkOk_of_passes (t : PointsTable)
    (hsteps : ∀ k, ∀ w ∈ t.steps.of k, stepOk k w)
    (htie : tieSpread t < QUANT) (hbase : satAbs t.base ≤ MAX_BASE) :
    checkOk t = true := by
  have hflat : Feature.all.flatMap (fun k =>
      ((t.steps.of k).zipIdx).flatMap (fun p => stepFailures k p.2 p.1)) = [] := by
    rw [flatMap_nil]
    intro k _
    exact zipIdx_nil_of_ok (t.steps.of k) k 0 (hsteps k)
  have hsp : ¬ tieSpread t ≥ QUANT := Int.not_le.mpr htie
  have hba : ¬ satAbs t.base > MAX_BASE := Int.not_lt.mpr hbase
  have hfail : failures t = [] := by
    unfold failures
    simp [hflat, hsp, hba]
  unfold checkOk check
  simp [hfail]

/-- `check` accepts exactly when every step has the right direction, a primary
    step is a multiple of `QUANT`, no step exceeds its magnitude limit, the
    tie spread is below `QUANT`, and the base is within `MAX_BASE`. -/
theorem checkOk_iff (t : PointsTable) :
    checkOk t = true ↔
      (∀ k, ∀ w ∈ t.steps.of k, stepOk k w) ∧
      tieSpread t < QUANT ∧
      satAbs t.base ≤ MAX_BASE := by
  constructor
  · exact checkOk_passes t
  · intro h
    exact checkOk_of_passes t h.1 h.2.1 h.2.2

end Weights
