import Init

namespace Weights

/-! Shared model for the fixed rule and the points table. Mirrors `features.rs`,
`rule.rs` and `table.rs` of the design-study crate `policy-poc`
(commit 0b6dc5a). The checker is added in `Weights.Checker`. -/

def i64Min : Int := -(2 ^ 63)
def i64Max : Int := 2 ^ 63 - 1
def inI64 (z : Int) : Prop := i64Min ≤ z ∧ z ≤ i64Max

/-- Clamp to the i64 range. -/
def clampI64 (z : Int) : Int := if z < i64Min then i64Min else if i64Max < z then i64Max else z
/-- `i64::saturating_add` on `Int`. -/
def satAdd (a b : Int) : Int := clampI64 (a + b)
/-- `i64::saturating_sub` on `Int`. -/
def satSub (a b : Int) : Int := clampI64 (a - b)
/-- `i64::saturating_abs`: `|i64::MIN|` saturates to `i64::MAX`. -/
def satAbs (a : Int) : Int := clampI64 a.natAbs

inductive Feature where
  | rtt | loss | delivery | age | balance
  deriving Repr, DecidableEq

namespace Feature
def all : List Feature := [rtt, loss, delivery, age, balance]
def levels : Feature → Nat
  | rtt => 16 | loss => 8 | delivery => 8 | age => 8 | balance => 8
def isPrimary : Feature → Bool
  | rtt | loss | delivery => true
  | age | balance => false
end Feature

/-- A feature vector inside the 65,536-point space. `Fin` bounds play the role
    of `Features::new`'s range check. -/
structure Features where
  rtt : Fin 16
  loss : Fin 8
  delivery : Fin 8
  age : Fin 8
  balance : Fin 8
  deriving Repr, DecidableEq

namespace Features
def get (f : Features) : Feature → Nat
  | .rtt => f.rtt.val | .loss => f.loss.val | .delivery => f.delivery.val
  | .age => f.age.val | .balance => f.balance.val
def zero : Features := ⟨0, 0, 0, 0, 0⟩
/-- `Features::with`: `none` when `level` is out of range. -/
def with? (f : Features) (k : Feature) (level : Nat) : Option Features :=
  match k with
  | .rtt => dite (level < 16) (fun h => some { f with rtt := ⟨level, h⟩ }) (fun _ => none)
  | .loss => dite (level < 8) (fun h => some { f with loss := ⟨level, h⟩ }) (fun _ => none)
  | .delivery => dite (level < 8) (fun h => some { f with delivery := ⟨level, h⟩ }) (fun _ => none)
  | .age => dite (level < 8) (fun h => some { f with age := ⟨level, h⟩ }) (fun _ => none)
  | .balance => dite (level < 8) (fun h => some { f with balance := ⟨level, h⟩ }) (fun _ => none)
/-- `Features::index` (balance fastest). -/
def index (f : Features) : Nat :=
  (((f.rtt.val * 8 + f.loss.val) * 8 + f.delivery.val) * 8 + f.age.val) * 8 + f.balance.val
/-- `Features::from_index`. -/
def ofIndex (i : Nat) : Option Features :=
  if i < 65536 then
    some ⟨⟨i / 4096 % 16, Nat.mod_lt _ (by decide)⟩, ⟨i / 512 % 8, Nat.mod_lt _ (by decide)⟩,
          ⟨i / 64 % 8, Nat.mod_lt _ (by decide)⟩, ⟨i / 8 % 8, Nat.mod_lt _ (by decide)⟩,
          ⟨i % 8, Nat.mod_lt _ (by decide)⟩⟩
  else none
/-- `Features::enumerate_all`. -/
def all : List Features := (List.range 65536).filterMap ofIndex
end Features

/-! ## Fixed rule (`rule.rs`) -/

def QUANT : Int := 100

def rttTerm (l : Nat) : Int := -15 * QUANT * l
def lossTerm (l : Nat) : Int := -12 * QUANT * l
def deliveryTerm (l : Nat) : Int :=
  (match l with
   | 0 => -200 | 1 => -150 | 2 => -40 | 3 => -30 | 4 => -20 | 5 => -12 | 6 => -6 | _ => 0) * QUANT
def balanceTerm (l : Nat) : Int := 8 * l
def ageTerm (_l : Nat) : Int := 0

def primary (f : Features) : Int :=
  rttTerm f.rtt.val + lossTerm f.loss.val + deliveryTerm f.delivery.val
/-- `FixedRule::score`. Plain `+`, as in the Rust (no saturation there). -/
def fixedRule (f : Features) : Int :=
  primary f + ageTerm f.age.val + balanceTerm f.balance.val

/-! ## Points table (`table.rs`)

A table is one base plus `15 + 7 + 7 + 7 + 7 = 43` step weights. Rust's
`FeatureSteps::COUNT` is those 43 steps. The 44 numbers of a table are the
base together with the 43 steps. -/

def stepCount : Nat := 15 + 7 + 7 + 7 + 7
def weightCount : Nat := stepCount + 1

structure FeatureSteps where
  rtt : Vector Int 15
  loss : Vector Int 7
  delivery : Vector Int 7
  age : Vector Int 7
  balance : Vector Int 7
  deriving Repr, DecidableEq

def FeatureSteps.of (s : FeatureSteps) : Feature → List Int
  | .rtt => s.rtt.toList | .loss => s.loss.toList | .delivery => s.delivery.toList
  | .age => s.age.toList | .balance => s.balance.toList

structure PointsTable where
  base : Int
  steps : FeatureSteps
  deriving Repr, DecidableEq

/-- `PointsTable::contribution`: saturating sum of the first `level` steps. -/
def PointsTable.contribution (t : PointsTable) (k : Feature) (level : Nat) : Int :=
  ((t.steps.of k).take level).foldl satAdd 0

/-- `impl Scorer for PointsTable`. -/
def PointsTable.score (t : PointsTable) (f : Features) : Int :=
  Feature.all.foldl (fun acc k => satAdd acc (t.contribution k (f.get k))) t.base

/-- Steps of one feature read off a scorer along the axis through zero:
    `steps[k] = s(level k+1) ⊖ s(level k)`, with `s(level 0) = base`. -/
def axisSteps (s : Features → Int) (k : Feature) (n : Nat) : List Int :=
  (List.range n).map fun j =>
    let prev := match Features.zero.with? k j with
      | some f => s f | none => s Features.zero
    let here := match Features.zero.with? k (j + 1) with
      | some f => s f | none => prev
    satSub here prev

/-- `PointsTable::from_scorer`. The `with?` fallback in `axisSteps` is the
    Rust `map_or(prev, …)`. It is not taken for `j + 1 < levels`. -/
def fromScorer (s : Features → Int) : PointsTable :=
  { base := s Features.zero,
    steps :=
      { rtt := ⟨(axisSteps s .rtt 15).toArray, by simp [axisSteps]⟩,
        loss := ⟨(axisSteps s .loss 7).toArray, by simp [axisSteps]⟩,
        delivery := ⟨(axisSteps s .delivery 7).toArray, by simp [axisSteps]⟩,
        age := ⟨(axisSteps s .age 7).toArray, by simp [axisSteps]⟩,
        balance := ⟨(axisSteps s .balance 7).toArray, by simp [axisSteps]⟩ } }

end Weights
