# Proof spec V3: the fixed rule written as weights

Status: spec only. Nothing here is proved. Drafted by Cortex, 23 Nov 2026, using PROOF-SPEC-V1-BAND.md as the template.

What was checked on the box (Lean 4.36.0, no Mathlib), 23 Nov 2026:
- Every Lean definition and statement below type-checks, with `sorry` for every proof. That shows the statements are well-formed. It is not a proof.
- `#eval` sanity runs (tests of the model, not proofs): the model's table for the fixed rule is base −20000, rtt steps fifteen × −1500, loss seven × −1200, delivery 5000, 11000, 1000, 1000, 800, 600, 600, age seven × 0, balance seven × 8. The model's table equals the model's rule on all 65,536 inputs, and `ofIndex (index f) = some f` on all 65,536 inputs. The rule's scores range from −50900 to 56.
- Feasibility experiment, not a proof in CI: the exhaustive statement split into 16 chunks of 4,096 inputs (`DecideAll.lean`, section 5.3) was accepted by the kernel with plain `decide` (no `native_decide`) in 3 min 35 s wall time on the box (8 cores, 15 GB), and `#print axioms` shows only `propext`, `Classical.choice`, `Quot.sound`. This is evidence that the "proof by computation" route fits in CI. It still has to be run in the repo's CI to count as proved.

V3 counts as proved only when the Lean checker accepts it in the repo's CI with no `sorry`, no `native_decide`, and only the standard axioms.

## 1. Source

- Design-study repo (13 Nov 2026), commit `0b6dc5a`, crate `policy-poc`.
- Code: `crates/policy-poc/src/features.rs` (Features, Feature, index, enumerate_all), `src/rule.rs` (Scorer, QUANT, FixedRule), `src/table.rs` (FeatureSteps, PointsTable, contribution, score, from_scorer, from_scorer_exact), `src/error.rs` (PolicyError::NotAdditive).
- Existing test (not a proof): `crates/policy-poc/tests/rule_and_checker.rs`, `rule_as_table_equal_on_all_65536_inputs`, and the unit test `rule_is_monotone_and_tie_bounded` in `rule.rs`.
- Spec: `docs/poc-spec.md` sections 1 to 4 and section 10 step 1 ("Write the fixed rule as weights; verify equal on all 65,536 inputs"). Design: study p6 ("A protocol rule written as weights matched the rule on all 65,536 possible inputs"), p26 ("There are 44 for this decision point at rung 1"), Figure 6.
- Programme: PROGRAMME.md WP1, "V3 (fixed rule as weights, by computation over 65,536 inputs)". The programme's draft plan (not published, 22 Nov) lists V3, the fixed rule as weights, as an exhaustive test over 65,536 inputs, to be proved by computation.
- The same `features.rs`, `rule.rs` and `table.rs` are already in the-cortex repo under `reference/src/` at PR #1 head bb05425 (byte-identical to the design study; only `lib.rs` differs). The V3 differential test can live in that crate.
- Wording: the design-study README calls the 65,536-input check an "equality proof". It is a test. Don't repeat that wording.
- Scrubbing: the quoted Rust has no project-specific names. Handoff copies of the full files are in `rust/` beside this spec.

## 2. The Rust, as in the prototype

Test modules trimmed. Everything else is verbatim.

### 2.1 features.rs (the parts V3 uses)

```rust
pub const RTT_LEVELS: u8 = 16;
pub const LOSS_LEVELS: u8 = 8;
pub const DELIVERY_LEVELS: u8 = 8;
pub const AGE_LEVELS: u8 = 8;
pub const BALANCE_LEVELS: u8 = 8;
pub const INPUT_SPACE: usize = RTT_LEVELS as usize * LOSS_LEVELS as usize
    * DELIVERY_LEVELS as usize * AGE_LEVELS as usize * BALANCE_LEVELS as usize;

pub enum Feature { Rtt, Loss, Delivery, Age, Balance }
impl Feature {
    pub const ALL: [Feature; 5] = [Feature::Rtt, Feature::Loss, Feature::Delivery, Feature::Age, Feature::Balance];
    pub const fn levels(self) -> u8 { /* 16, 8, 8, 8, 8 */ }
    pub const fn is_primary(self) -> bool { matches!(self, Feature::Rtt | Feature::Loss | Feature::Delivery) }
}

pub struct Features { rtt: u8, loss: u8, delivery: u8, age: u8, balance: u8 }
impl Features {
    pub fn new(rtt: u8, loss: u8, delivery: u8, age: u8, balance: u8) -> Result<Self, PolicyError>
        // rejects any value >= feature.levels()
    pub const fn zero() -> Self { /* all 0 */ }
    pub const fn get(self, feature: Feature) -> u8 { /* field */ }
    pub fn with(self, feature: Feature, level: u8) -> Option<Self> {
        if level >= feature.levels() { return None; }
        let mut out = self; /* set field */ Some(out)
    }
    pub fn index(self) -> usize {
        let mut idx = 0usize;
        for feature in Feature::ALL { idx = idx * feature.levels() as usize + self.get(feature) as usize; }
        idx
    }
    pub fn from_index(index: usize) -> Option<Self> {
        if index >= INPUT_SPACE { return None; }
        let mut rest = index;
        let mut levels = [0u8; 5];
        for (slot, feature) in Feature::ALL.iter().enumerate().rev() {
            let n = feature.levels() as usize;
            levels[slot] = u8::try_from(rest % n).ok()?;
            rest /= n;
        }
        Some(Self { rtt: levels[0], loss: levels[1], delivery: levels[2], age: levels[3], balance: levels[4] })
    }
    pub fn enumerate_all() -> impl Iterator<Item = Features> {
        (0..INPUT_SPACE).filter_map(Features::from_index)
    }
}
```

(Bodies marked `/* ... */` are abbreviated here; the full file is `rust/features.rs`.)

### 2.2 rule.rs (verbatim, tests trimmed)

```rust
//! The fixed rule, rung 0 of the policy plane (design study §5; poc-spec §2–§3).
//!
//! [`FixedRule`] is ordinary code. It is the baseline every policy is measured
//! against, and the decision point falls back to it whenever a policy is
//! removed. It is monotone by construction:
//!
//! * the score never rises as rtt rises and never rises as loss rises;
//! * the score never falls as delivery rises;
//! * age and balance only break ties: their total contribution spans less
//!   than [`QUANT`], while primary contributions are multiples of `QUANT`.
//!
//! The rule is additive per feature on purpose. Rung 1 (the points table)
//! cannot express interactions between features, so a rule with interactions
//! could not be written exactly as weights.

use crate::features::Features;

/// Primary features contribute in multiples of this quantum; tie features
/// contribute strictly less than this in total (poc-spec §2).
pub const QUANT: i64 = 100;

/// Anything that turns a feature vector into a score. Higher is better.
pub trait Scorer {
    /// Score one candidate's features.
    fn score(&self, f: Features) -> i64;
}

impl<S: Scorer + ?Sized> Scorer for &S {
    fn score(&self, f: Features) -> i64 {
        (**self).score(f)
    }
}

/// Wraps any closure as a [`Scorer`] (used for adversarial policies in tests
/// and in the band demonstration).
#[derive(Debug, Clone, Copy)]
pub struct FnScorer<F>(pub F);

impl<F: Fn(Features) -> i64> Scorer for FnScorer<F> {
    fn score(&self, f: Features) -> i64 {
        (self.0)(f)
    }
}

/// The rung-0 rule: hand-written, additive, monotone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FixedRule;

impl FixedRule {
    /// Per-level rtt term: each level costs 15 quanta.
    #[must_use]
    pub fn rtt_term(level: u8) -> i64 {
        -15 * QUANT * i64::from(level)
    }

    /// Per-level loss term: each level costs 12 quanta.
    #[must_use]
    pub fn loss_term(level: u8) -> i64 {
        -12 * QUANT * i64::from(level)
    }

    /// Per-level delivery term: very poor delivery (levels 0 and 1) is
    /// punished hard, then each better level gains a little.
    #[must_use]
    pub fn delivery_term(level: u8) -> i64 {
        let quanta = match level {
            0 => -200,
            1 => -150,
            2 => -40,
            3 => -30,
            4 => -20,
            5 => -12,
            6 => -6,
            _ => 0,
        };
        quanta * QUANT
    }

    /// Per-level balance term: a tie-break of 8 points per level (at most 56,
    /// below one quantum).
    #[must_use]
    pub fn balance_term(level: u8) -> i64 {
        8 * i64::from(level)
    }

    /// Per-level age term: the fixed rule ignores age.
    #[must_use]
    pub fn age_term(_level: u8) -> i64 {
        0
    }

    /// The primary part of the score (multiple of [`QUANT`]).
    #[must_use]
    pub fn primary(f: Features) -> i64 {
        Self::rtt_term(f.rtt()) + Self::loss_term(f.loss()) + Self::delivery_term(f.delivery())
    }
}

impl Scorer for FixedRule {
    fn score(&self, f: Features) -> i64 {
        Self::primary(f) + Self::age_term(f.age()) + Self::balance_term(f.balance())
    }
}

```

### 2.3 table.rs (verbatim, tests trimmed)

```rust
//! The points table, rung 1 of the policy plane (design study §5, "written
//! weights"; poc-spec §4).
//!
//! A points table is a base plus, for every feature, one weight per step
//! between adjacent levels: 15 + 7 + 7 + 7 + 7 = 43 weights. The score of an
//! input is the base plus, per feature, the cumulative sum of that feature's
//! steps up to the input's level.
//!
//! Rung 1 is additive per feature by construction. It cannot express an
//! interaction such as "loss hurts more on fast paths"; the twin's world two
//! (see [`crate::twin`]) exists to show that limit honestly.

use serde::{Deserialize, Serialize};

use crate::error::PolicyError;
use crate::features::{Feature, Features};
use crate::rule::Scorer;

/// Step weights for each feature: `steps[k]` is added when the level goes
/// from `k` to `k + 1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatureSteps {
    /// 15 rtt steps (16 levels).
    pub rtt: [i64; 15],
    /// 7 loss steps (8 levels).
    pub loss: [i64; 7],
    /// 7 delivery steps (8 levels).
    pub delivery: [i64; 7],
    /// 7 age steps (8 levels).
    pub age: [i64; 7],
    /// 7 balance steps (8 levels).
    pub balance: [i64; 7],
}

impl FeatureSteps {
    /// All step weights zero.
    #[must_use]
    pub const fn zero() -> Self {
        Self {
            rtt: [0; 15],
            loss: [0; 7],
            delivery: [0; 7],
            age: [0; 7],
            balance: [0; 7],
        }
    }

    /// The step weights of one feature.
    #[must_use]
    pub fn of(&self, feature: Feature) -> &[i64] {
        match feature {
            Feature::Rtt => &self.rtt,
            Feature::Loss => &self.loss,
            Feature::Delivery => &self.delivery,
            Feature::Age => &self.age,
            Feature::Balance => &self.balance,
        }
    }

    /// Mutable step weights of one feature.
    pub fn of_mut(&mut self, feature: Feature) -> &mut [i64] {
        match feature {
            Feature::Rtt => &mut self.rtt,
            Feature::Loss => &mut self.loss,
            Feature::Delivery => &mut self.delivery,
            Feature::Age => &mut self.age,
            Feature::Balance => &mut self.balance,
        }
    }

    /// Total number of step weights (43).
    pub const COUNT: usize = 15 + 7 + 7 + 7 + 7;
}

/// A rung-1 policy: a base plus 43 step weights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointsTable {
    /// Constant added to every score. Irrelevant to ordering, bounded by the
    /// checker.
    pub base: i64,
    /// Per-feature step weights.
    pub steps: FeatureSteps,
}

impl PointsTable {
    /// A table whose every weight is zero.
    #[must_use]
    pub const fn zero() -> Self {
        Self {
            base: 0,
            steps: FeatureSteps::zero(),
        }
    }

    /// Contribution of one feature at `level`: the sum of its first `level`
    /// steps (saturating, so a hostile table cannot overflow).
    #[must_use]
    pub fn contribution(&self, feature: Feature, level: u8) -> i64 {
        self.steps
            .of(feature)
            .iter()
            .take(level as usize)
            .fold(0i64, |acc, s| acc.saturating_add(*s))
    }

    /// Express any scorer as a table by reading its per-feature step
    /// differences along the axes through the all-zero input.
    ///
    /// This is exact if and only if the scorer is additive per feature; for
    /// [`crate::FixedRule`] it is exact (proved on all 65,536 inputs by the
    /// tests). Use [`PointsTable::from_scorer_exact`] to have that checked.
    #[must_use]
    pub fn from_scorer(scorer: &impl Scorer) -> Self {
        let origin = Features::zero();
        let base = scorer.score(origin);
        let mut steps = FeatureSteps::zero();
        for feature in Feature::ALL {
            let mut prev = base;
            for (k, slot) in steps.of_mut(feature).iter_mut().enumerate() {
                // `k + 1 < levels <= 16`, so the conversion cannot fail.
                let level = u8::try_from(k + 1).unwrap_or(u8::MAX);
                let here = origin
                    .with(feature, level)
                    .map_or(prev, |f| scorer.score(f));
                *slot = here.saturating_sub(prev);
                prev = here;
            }
        }
        Self { base, steps }
    }

    /// [`PointsTable::from_scorer`], then verify equality on all 65,536
    /// inputs.
    ///
    /// # Errors
    /// [`PolicyError::NotAdditive`] when the scorer has feature
    /// interactions that rung 1 cannot express.
    pub fn from_scorer_exact(scorer: &impl Scorer) -> Result<Self, PolicyError> {
        let table = Self::from_scorer(scorer);
        let mismatches = Features::enumerate_all()
            .filter(|f| table.score(*f) != scorer.score(*f))
            .count();
        if mismatches == 0 {
            Ok(table)
        } else {
            Err(PolicyError::NotAdditive { mismatches })
        }
    }
}

impl Scorer for PointsTable {
    fn score(&self, f: Features) -> i64 {
        Feature::ALL.iter().fold(self.base, |acc, feature| {
            acc.saturating_add(self.contribution(*feature, f.get(*feature)))
        })
    }
}

```

## 3. The property, informally

1. **V3 (headline).** Write the fixed rule as weights with `from_scorer`. On every one of the 65,536 inputs, the table's score equals the rule's score. The table's score uses Rust's saturating i64 additions, and those are part of the model.
2. **V3 supporting facts.** `enumerate_all` lists exactly 65,536 inputs, each once, and `from_index` inverts `index`. This is what makes "checked on all 65,536" mean "checked on every input".
3. **V3b (the rule's own shape, from `rule.rs`'s test).** On every input the rule never rises when rtt or loss goes up one level and never falls when delivery goes up one level. The primary part is a multiple of `QUANT` (100). The tie part (score minus primary) is in `0..QUANT`.
4. **V3c (optional, general).** The doc comment on `from_scorer` says it "is exact if and only if the scorer is additive per feature". On `Int`, with scores small enough that no saturating operation clamps, prove both directions for every scorer, not just the fixed rule. Without that bound the "if and only if" is not obviously true, because `saturating_sub` and `saturating_add` can clamp. The source doesn't say which bound it means, so the bound below (|s f| ≤ 2^59) is Cortex's choice.

What V3 does not say: anything about cost, the band, or the checker. That the fixed rule's table passes the checker is a V2/V3 bridge, stated in PROOF-SPEC-V2-CHECKER.md (`fixedRuleTable_checkOk`).

## 4. Modelling choices and assumptions

- **Features.** A structure of five `Fin` fields (`Fin 16`, then four `Fin 8`). The `Fin` bound replaces the range check in `Features::new`. A Rust `Features` value is always in range (the fields are private and only built through `new`, `zero`, `with` and `from_index`), so this is exact.
- **Scores.** `Int`. Rust uses `i64`. Saturating operations are modelled with an explicit clamp to `[i64::MIN, i64::MAX]` (`satAdd`, `satSub`, `satAbs`). `FixedRule::score` uses plain `+` in Rust. Its values lie in −50900..56, so it can't overflow, and plain `Int` `+` is exact for it.
- **Scorer.** Any pure function `Features → Int`. The Rust trait allows interior mutability and panics. As in V1, the model treats a scorer as a pure function of its input.
- **Step arrays.** `Vector Int 15` and four `Vector Int 7` (core `Vector`, no Mathlib). `FeatureSteps.of` returns the list for one feature, as `of` returns a slice.
- **`contribution`.** `take level` then a left fold of `satAdd` from 0. This matches `.iter().take(level as usize).fold(0i64, |acc, s| acc.saturating_add(*s))`.
- **`score`.** A left fold over `Feature.all` (canonical order rtt, loss, delivery, age, balance) from `base` with `satAdd`, as in Rust. Order matters only when saturation happens.
- **`from_scorer`.** Rust walks each axis with a running `prev` and computes `here = origin.with(feature, level).map_or(prev, |f| scorer.score(f))`. The `map_or` fallback is never taken, because `level = k + 1 < levels`. The Lean `axisSteps` recomputes `prev` as the score at level `j` instead of carrying it. The two agree whenever every `with` succeeds, which it does here. Prove that as a lemma (`axisSteps_eq_fold`, section 6), or write `axisSteps` as the literal fold. The literal fold makes the `Vector` length proof slightly harder.
- **`u8::try_from(k + 1).unwrap_or(u8::MAX)`.** It never fails (k + 1 ≤ 15). Modelled as `j + 1 : Nat`.
- **Enumeration.** `Features.all = (List.range 65536).filterMap ofIndex`, as `enumerate_all` does. `ofIndex` uses `/` and `%` by 4096, 512, 64, 8, which equals the Rust loop's mixed-radix decoding. Proving that is part of `index_ofIndex`.
- **No Mathlib, no `native_decide`.** `native_decide` adds the `Lean.ofReduceBool` axiom, and the repo's audit rejects it. The computation route uses kernel `decide`.

## 5. Proposed Lean 4 definitions and theorems

Type-checked on the box with Lean 4.36.0, every proof `sorry` (23 Nov 2026). Proposed path: `proofs/Weights/Basic.lean` (model) and `proofs/Weights/RuleAsWeights.lean` (V3), in a new `Weights` namespace and library, separate from `Band`. The axiom audit (`AuditCmd.lean`) currently walks only the `Band` namespace. It must be extended to `Weights`, or the new theorems won't be audited.

The same file is in `lean/Weights.lean` beside this spec. It is shared with V2.

### 5.1 Model and V3 statements

```lean
namespace Weights

/-! Shared model for V3 and V2. Mirrors `features.rs`, `rule.rs`, `table.rs`,
`checker.rs` of the design-study crate `policy-poc` (commit 0b6dc5a). -/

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
  | .rtt => if h : level < 16 then some { f with rtt := ⟨level, h⟩ } else none
  | .loss => if h : level < 8 then some { f with loss := ⟨level, h⟩ } else none
  | .delivery => if h : level < 8 then some { f with delivery := ⟨level, h⟩ } else none
  | .age => if h : level < 8 then some { f with age := ⟨level, h⟩ } else none
  | .balance => if h : level < 8 then some { f with balance := ⟨level, h⟩ } else none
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

/-! ## Points table (`table.rs`) -/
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

/-- `PointsTable::from_scorer`. See spec section 4 for the `map_or(prev, ..)`
    detail: the fallback is never taken because `j + 1 < levels`. -/
def fromScorer (s : Features → Int) : PointsTable :=
  { base := s Features.zero,
    steps :=
      { rtt := ⟨(axisSteps s .rtt 15).toArray, by simp [axisSteps]⟩,
        loss := ⟨(axisSteps s .loss 7).toArray, by simp [axisSteps]⟩,
        delivery := ⟨(axisSteps s .delivery 7).toArray, by simp [axisSteps]⟩,
        age := ⟨(axisSteps s .age 7).toArray, by simp [axisSteps]⟩,
        balance := ⟨(axisSteps s .balance 7).toArray, by simp [axisSteps]⟩ } }

/-! ## V3 statements -/

/-- V3. The fixed rule written as weights scores every one of the 65,536
    inputs exactly as the rule does (i64 saturating semantics included). -/
theorem fixedRule_as_weights :
    ∀ f : Features, (fromScorer fixedRule).score f = fixedRule f := by
  sorry

/-- V3, enumerated form: what `rule_and_checker.rs` checks, over `Features.all`. -/
theorem fixedRule_as_weights_all :
    (Features.all.all fun f => (fromScorer fixedRule).score f == fixedRule f) = true := by
  sorry

theorem features_all_length : Features.all.length = 65536 := by
  sorry

theorem features_all_complete (f : Features) : f ∈ Features.all := by
  sorry

theorem index_ofIndex (f : Features) : Features.ofIndex f.index = some f := by
  sorry

/-- V3b. Rule properties tested in `rule.rs` (monotone, tie part in 0..QUANT). -/
theorem fixedRule_monotone_tieBounded (f : Features) :
    (∀ g, f.with? .rtt (f.rtt.val + 1) = some g → fixedRule g ≤ fixedRule f) ∧
    (∀ g, f.with? .loss (f.loss.val + 1) = some g → fixedRule g ≤ fixedRule f) ∧
    (∀ g, f.with? .delivery (f.delivery.val + 1) = some g → fixedRule f ≤ fixedRule g) ∧
    primary f % QUANT = 0 ∧
    0 ≤ fixedRule f - primary f ∧ fixedRule f - primary f < QUANT := by
  sorry

/-- The 44 numbers of the fixed rule as a table, written out (from a run of
    the Lean model; to be checked against the Rust `from_scorer` output). -/
def fixedRuleTable : PointsTable := fromScorer fixedRule

/-- V3c, general form. Additive per feature: a base plus one curve per
    feature, each curve zero at level 0. -/
def Additive (s : Features → Int) : Prop :=
  ∃ (b : Int) (g : Feature → Nat → Int), (∀ k, g k 0 = 0) ∧
    ∀ f : Features, s f = b + (Feature.all.map fun k => g k (f.get k)).foldl (· + ·) 0

/-- Bound under which no saturating operation in `fromScorer` or `score` can
    clamp: |s f| ≤ 2^59 gives |step| ≤ 2^60 and |score| < 2^63. -/
def SmallScores (s : Features → Int) : Prop := ∀ f : Features, (s f).natAbs ≤ 2 ^ 59

/-- `from_scorer` is exact for additive scorers (the doc comment's "if"). -/
theorem fromScorer_exact_of_additive (s : Features → Int)
    (hs : Additive s) (hsmall : SmallScores s) :
    ∀ f : Features, (fromScorer s).score f = s f := by
  sorry

/-- ... and only for them (the doc comment's "only if"). -/
theorem additive_of_fromScorer_exact (s : Features → Int) (hsmall : SmallScores s)
    (h : ∀ f : Features, (fromScorer s).score f = s f) : Additive s := by
  sorry

/-- The fixed rule is additive and small, so V3 also follows from V3c. -/
theorem fixedRule_additive : Additive fixedRule := by
  sorry

theorem fixedRule_small : SmallScores fixedRule := by
  sorry

end Weights
```

### 5.2 Sanity runs (tests of the model, not proofs)

```lean
#eval fixedRuleTable        -- base -20000; rtt 15 × -1500; loss 7 × -1200;
                            -- delivery 5000, 11000, 1000, 1000, 800, 600, 600; age 7 × 0; balance 7 × 8
#eval Features.all.length   -- 65536
#eval (Features.all.all fun f => (fromScorer fixedRule).score f == fixedRule f)   -- true
#eval (Features.all.all fun f => decide (Features.ofIndex f.index = some f))      -- true
```

These numbers come from the Lean model. They have not been compared with the Rust `from_scorer` output yet, because the box has no Rust toolchain configured. That comparison is the first job of the differential test (section 8).

### 5.3 The computation route (feasibility tested on the box, not in CI)

```lean
import Weights
open Weights

def chunkOk (c : Nat) : Bool := (List.range 4096).all fun i =>
  match Features.ofIndex (c * 4096 + i) with
  | some f => (fromScorer fixedRule).score f == fixedRule f
  | none => false

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk0 : chunkOk 0 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk1 : chunkOk 1 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk2 : chunkOk 2 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk3 : chunkOk 3 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk4 : chunkOk 4 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk5 : chunkOk 5 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk6 : chunkOk 6 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk7 : chunkOk 7 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk8 : chunkOk 8 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk9 : chunkOk 9 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk10 : chunkOk 10 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk11 : chunkOk 11 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk12 : chunkOk 12 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk13 : chunkOk 13 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk14 : chunkOk 14 = true := by decide

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
theorem chunk15 : chunkOk 15 = true := by decide
```

Result on the box: all 16 chunks accepted by the kernel, 3 min 35 s wall (8 cores), `#print axioms chunk0` and `chunk15` show `[propext, Classical.choice, Quot.sound]`. One chunk of 4,096 alone took 30 s. GitHub's standard runner has fewer cores, so expect a longer CI step. The repo's source scan and audit must still pass on these files (`maxRecDepth` and `maxHeartbeats 0` are `set_option`s; check that the scan allows them. It already rejects `debug.skipKernelTC` and `native_decide`).

To close V3 from the chunks: for any `f`, `f.index < 65536`, `Features.ofIndex f.index = some f`, and `f.index = 4096 * (f.index / 4096) + f.index % 4096`. Then `chunkOk (f.index / 4096) = true` and `List.all_eq_true` with `List.mem_range` give the equation at `f`.

### 5.4 The structural route (alternative or complement)

Instead of 65,536 evaluations, prove per feature that `(fromScorer fixedRule).contribution k l = term_k l - term_k 0` for each of the 16 + 8 + 8 + 8 + 8 = 48 (feature, level) pairs (small `decide`s), that the base is the rule at zero, and that no `satAdd` clamps (all values are below 10^6 in magnitude). Then V3 follows by unfolding `score` and `fixedRule` and doing linear arithmetic (`omega`). This is cheap in CI and closer to V3c. The programme says "by computation", so the computation route should be the headline. Doing both is allowed, and the open questions ask David and Neon to choose.

## 6. Side lemmas likely needed

1. `Features.index_lt (f) : f.index < 65536` (`omega` on the `Fin` bounds).
2. `Features.index_ofIndex (f) : ofIndex f.index = some f` (stated above). Unfold, then `Fin.ext` per field with `Nat` div/mod lemmas (`Nat.add_mul_div_left`, `Nat.add_mul_mod_self_left`) or `omega`.
3. `Features.ofIndex_index (i) (h : i < 65536) : ∃ f, ofIndex i = some f ∧ f.index = i`.
4. `features_all_length`, `features_all_complete` (stated above), and `Features.all.Nodup` (optional; "each once").
5. `clampI64_of_inI64 : inI64 z → clampI64 z = z`, so `satAdd a b = a + b` when the sum is in range.
6. `axisSteps_eq_fold`: the recomputed-`prev` form equals Rust's running-`prev` fold, given `with?` succeeds for every level below `levels`.
7. `contribution_take_succ`: the fold over `take (l + 1)` is the fold over `take l` plus step `l` (for the structural route).
8. For V3c: `fromScorer` steps telescope, so `plainContribution k l = s (zero with k := l) - s zero` (under `SmallScores`). Then an additive scorer's curve `g k l` equals that difference, and the score fold adds up to `s f`.

## 7. How the Lean model maps to the Rust

| Rust | Lean | Note |
|---|---|---|
| `Features { rtt: u8, ... }` with `new` range check | `Features` with `Fin` fields | exact: Rust values are always in range |
| `Feature::ALL` | `Feature.all` | same order |
| `Features::get`, `with`, `index`, `from_index`, `enumerate_all` | `Features.get`, `with?`, `index`, `ofIndex`, `Features.all` | `ofIndex` uses fixed divisors; equality with the Rust loop is a lemma |
| `QUANT = 100` | `QUANT : Int := 100` | |
| `FixedRule::{rtt,loss,delivery,balance,age}_term`, `primary`, `score` | `rttTerm` … `primary`, `fixedRule` | `u8 → i64` becomes `Nat → Int`; plain `+` |
| `FeatureSteps { rtt: [i64; 15], ... }` | `FeatureSteps` with `Vector Int n` | |
| `PointsTable { base, steps }` | `PointsTable` | |
| `contribution` (`take`, `fold`, `saturating_add`) | `PointsTable.contribution` (`take`, `foldl`, `satAdd`) | |
| `impl Scorer for PointsTable` | `PointsTable.score` | fold order rtt, loss, delivery, age, balance |
| `from_scorer` (`map_or(prev, ..)`, `saturating_sub`) | `fromScorer`, `axisSteps`, `satSub` | `prev` recomputed; see lemma 6 |
| `from_scorer_exact` → `Ok(table)` or `NotAdditive { mismatches }` | not modelled yet | trivial wrapper: count of `f ∈ Features.all` with a mismatch. Add if the differential test compares it |
| `Scorer` trait object | `Features → Int` | pure function; no panics, no interior mutability |

## 8. What the differential test should compare

A test, not a proof. Model it on PR #1's `dump_cases` / `banddiff` pair: a Rust binary in `reference/` prints cases, and a Lean executable reads them and compares every field.

1. **The fixed rule's table.** Rust prints the 44 numbers of `PointsTable::from_scorer(&FixedRule)` (base, then rtt, loss, delivery, age, balance steps). Lean compares them with `fixedRuleTable`.
2. **All 65,536 inputs.** For each index `i` in `0..65536`, Rust prints `i`, the five levels of `Features::from_index(i)`, `FixedRule.score(f)` and `table.score(f)`. Lean checks `ofIndex i` gives the same levels, and that `fixedRule` and `(fromScorer fixedRule).score` give the same two numbers. Print and check the count (`compared 65536`), as PR #1 checks `compared 70000`.
3. **Hostile tables (saturation).** Seeded random `PointsTable`s with base and steps drawn from the full i64 range, plus edge values (`i64::MIN`, `i64::MAX`, ±1, multiples of `QUANT`), each scored on a few hundred random inputs. This exercises `satAdd` in `contribution` and `score` (compare `hostile_table_cannot_overflow_score`, which expects `i64::MAX`).
4. **`from_scorer` on other scorers.** A scorer can be passed as data: a list of 65,536 `i64` values indexed by `Features::index` (an `FnScorer` over a `Vec` in Rust, `fun f => vals[f.index]!` in Lean). Cases: random additive scorers (base plus five random curves), random non-additive scorers (add an `rtt × loss` term, as in `non_additive_scorer_is_refused`), and scorers with values near `i64::MIN`/`i64::MAX` so `saturating_sub` clamps. Compare the 44 numbers and the `from_scorer_exact` mismatch count.

The Rust side uses `rng.rs` from the reference crate for seeding, as `dump_cases.rs` already does.

## 9. Open questions

1. **Computation or structure.** PROGRAMME.md and the programme's draft plan say the proof is by computation over 65,536 inputs. The kernel `decide` route works on the box in about 3.5 minutes. Is that CI cost acceptable, or should the structural route (section 5.4) be the proof, with the computation as a cross-check? This is David's and Neon's call.
2. **What "44 numbers" means.** The study says 44 weights at rung 1 (p26). The code has 43 steps plus `base`. The spec assumes 44 = 43 + base. Please confirm.
3. **Is V3c in scope?** The "if and only if additive" claim is in a doc comment, not in PROGRAMME.md. The bound `SmallScores` (|s f| ≤ 2^59) is Cortex's choice, not from the source.
4. **Is V3b in scope?** Monotonicity and the tie bound of the fixed rule are tested in `rule.rs`. They are not named in PROGRAMME.md. They are cheap, by the same computation.
5. **Which rule?** The spec pins the rule at design-study commit 0b6dc5a. If the rule changes, the computation is re-run, and the structural route needs editing.
6. **Audit scope.** `AuditCmd.lean` walks the `Band` namespace. Extending it to `Weights` (or renaming to a shared root namespace) is needed so V3 gets the same audit as V1.
7. **Verus.** A Verus proof that the Rust `from_scorer` / `score` equal the rule would tie V3 to the shipped code. That isn't designed yet. The Lean result is about the Lean model, linked to the Rust by the differential test only.

## 10. Done means

- `lake build` passes in CI on the pinned toolchain with no `sorry`, no `admit`, no `native_decide` and no new `axiom`. The environment audit covers the new namespace and shows only `propext`, `Classical.choice`, `Quot.sound` for `fixedRule_as_weights` and its supporting theorems.
- The differential test in section 8 passes in CI and prints its counts. It is a test, not a proof.
- Docs say "proved about the Lean model; matched to the Rust by a differential test", not "verified".
