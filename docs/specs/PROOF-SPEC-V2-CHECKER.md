# Proof spec V2: checker soundness

Status: spec only. Nothing here is proved. Drafted by Cortex, 23 Nov 2026, using PROOF-SPEC-V1-BAND.md as the template. It builds on the shared model in PROOF-SPEC-V3-RULE-AS-WEIGHTS.md (`Weights.lean`).

What was checked on the box (Lean 4.36.0, no Mathlib), 23 Nov 2026:
- Every Lean definition and statement below type-checks, with `sorry` for every proof. That shows the statements are well-formed. It is not a proof.
- `#eval` sanity runs (tests of the model, not proofs) reproduce the outcomes the Rust tests in `rule_and_checker.rs` expect: the fixed rule's table passes with tie spread 56, largest primary step 11000, largest tie step 8; the direction test fails with exactly (rtt, 0), (loss, 3), (delivery, 6); a −150 rtt step fails as not a multiple of `QUANT`; age steps seven × 16 fail with tie spread 168 and no step-limit failure; age steps 16, −16, 16, … pass; the limit test fails on (rtt, 1), (balance, 0) and the base; `spread [5, -10, 3] = 10` and `spread [1;7] = 7`.
- The Lean model of `Checker::diff`'s three pair counts matched the brute-force pair counts on 30 seeded random lists of 40 pairs, and the merge-sort inversion counter matched brute force on 30 more. These are tests, not proofs.

V2 counts as proved only when the Lean checker accepts it in the repo's CI with no `sorry`, no `native_decide`, and only the standard axioms.

## 1. Source

- Design-study repo (13 Nov 2026), commit `0b6dc5a`, crate `policy-poc`.
- Code: `crates/policy-poc/src/checker.rs` (Checker::check, Checker::diff, spread, tie_pairs, count_strict_inversions, example finders, limits), plus `table.rs`, `features.rs`, `rule.rs` as in V3. `src/patch.rs` `evaluate_patch` runs the checker before the trial.
- Existing tests (not proofs): `crates/policy-poc/tests/rule_and_checker.rs` and the unit tests in `checker.rs`.
- Spec: `docs/poc-spec.md` section 5 ("The checker"), section 9 (a receiving node "re-runs every check itself"). Design: study p24 (Figure 5, step 2 "Check. Every score must move the declared way and every limit must hold. With a points table this is read off the numbers"), p26 table ("Checks: Directions (a score may never rise as round-trip time rises), roles (age and balance may only break ties) and the other limits that belong to the form").
- Programme: PROGRAMME.md WP1 and go/no-go 2 ("V2 accepted in CI"). The programme's draft plan (not published, 22 Nov) lists V2 checker soundness as tested only, to be proved with Verus or Lean at milestone M5.
- **What "checker soundness" means is not defined in any source.** The checker's module doc says what the checks are meant to guarantee: "Together these make the order lexicographic: tie features can only reorder inputs whose primary scores are equal", and the directions are "a score may never rise as round-trip time rises". Section 3 turns those sentences into theorems. That reading is Cortex's, and open question 1 asks David and Neon to confirm it.
- `checker.rs` is not yet in the-cortex repo's `reference/` crate (PR #1 has `band.rs`, `features.rs`, `rule.rs`, `table.rs`, `rng.rs`, `error.rs`). A handoff copy is in `rust/checker.rs` beside this spec. The quoted Rust has no project-specific names.

## 2. The Rust, as in the prototype

`checker.rs`, verbatim, test module trimmed. `table.rs`, `features.rs` and `rule.rs` are quoted in the V3 spec.

```rust
//! The checker (design study §5, "checks read off the weights"; poc-spec §5).
//!
//! The checker reads everything off the weights and trusts nothing a patch
//! says about itself. Its static checks are:
//!
//! * **Directions** — rtt steps ≤ 0, loss steps ≤ 0, delivery steps ≥ 0.
//! * **Roles** — primary steps are multiples of [`QUANT`]; the tie features'
//!   combined spread (max minus min partial sum of age, plus the same for
//!   balance) is below `QUANT`. Together these make the order lexicographic:
//!   tie features can only reorder inputs whose primary scores are equal.
//! * **Limits** — every |step| ≤ [`MAX_STEP`] (primary) or ≤ [`MAX_TIE_STEP`]
//!   (tie), and |base| ≤ [`MAX_BASE`].
//!
//! [`Checker::diff`] computes the exact decision difference between two
//! scorers over all 65,536 inputs: the per-input score delta and exact counts
//! of reversed, newly ordered and newly tied input pairs (an O(n log n)
//! discordant-pair count over all 2,147,450,880 unordered pairs), plus a
//! capped list of example pairs.

use crate::features::{Feature, Features};
use crate::rule::{Scorer, QUANT};
use crate::table::PointsTable;

/// Largest allowed |step| for a primary feature (200 quanta).
pub const MAX_STEP: i64 = 200 * QUANT;
/// Largest allowed |step| for a tie feature.
pub const MAX_TIE_STEP: i64 = 16;
/// Largest allowed |base|.
pub const MAX_BASE: i64 = 1_000_000;
/// Maximum number of example pairs reported per category by [`Checker::diff`].
pub const MAX_EXAMPLE_PAIRS: usize = 8;

/// One reason a table fails the static checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckFailure {
    /// A step points the wrong way (e.g. a positive rtt step).
    Direction {
        /// Feature whose step is wrong.
        feature: Feature,
        /// Step index (level `step` to `step + 1`).
        step: usize,
        /// The offending weight.
        weight: i64,
    },
    /// A primary step is not a multiple of [`QUANT`].
    PrimaryNotQuantized {
        /// Feature whose step is wrong.
        feature: Feature,
        /// Step index.
        step: usize,
        /// The offending weight.
        weight: i64,
    },
    /// Tie features could reorder inputs whose primary scores differ.
    TieSpreadTooLarge {
        /// Combined spread of the tie features' partial sums.
        spread: i64,
    },
    /// A step exceeds its magnitude limit.
    StepLimit {
        /// Feature whose step is too large.
        feature: Feature,
        /// Step index.
        step: usize,
        /// The offending weight.
        weight: i64,
        /// The limit it broke.
        limit: i64,
    },
    /// The base exceeds [`MAX_BASE`].
    BaseLimit {
        /// The offending base.
        base: i64,
    },
}

impl std::fmt::Display for CheckFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CheckFailure::Direction {
                feature,
                step,
                weight,
            } => write!(
                f,
                "direction: {feature} step {step} = {weight} points the wrong way"
            ),
            CheckFailure::PrimaryNotQuantized {
                feature,
                step,
                weight,
            } => write!(
                f,
                "roles: {feature} step {step} = {weight} is not a multiple of {QUANT}"
            ),
            CheckFailure::TieSpreadTooLarge { spread } => write!(
                f,
                "roles: tie features span {spread} >= {QUANT}, could override primary order"
            ),
            CheckFailure::StepLimit {
                feature,
                step,
                weight,
                limit,
            } => write!(
                f,
                "limit: {feature} step {step} = {weight} exceeds |{limit}|"
            ),
            CheckFailure::BaseLimit { base } => {
                write!(f, "limit: base {base} exceeds |{MAX_BASE}|")
            }
        }
    }
}

/// What a passing table looks like, read off its weights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckReport {
    /// Combined spread of the tie features (< [`QUANT`]).
    pub tie_spread: i64,
    /// Largest |primary step|.
    pub max_primary_step: i64,
    /// Largest |tie step|.
    pub max_tie_step: i64,
}

/// An ordered pair of inputs `(a, b)`.
pub type InputPair = (Features, Features);

/// Exact decision difference between a candidate scorer and an incumbent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffReport {
    /// `candidate(x) - incumbent(x)` for every input, in index order.
    pub deltas: Vec<i64>,
    /// Number of inputs whose score changed.
    pub changed_inputs: usize,
    /// Unordered pairs the incumbent strictly orders one way and the
    /// candidate strictly orders the other way.
    pub reversed_pairs: u64,
    /// Pairs the incumbent ties and the candidate strictly orders.
    pub newly_ordered_pairs: u64,
    /// Pairs the incumbent strictly orders and the candidate ties.
    pub newly_tied_pairs: u64,
    /// Example reversed pairs `(a, b)`: incumbent prefers `a`, candidate `b`.
    pub reversed_examples: Vec<InputPair>,
    /// Example newly ordered pairs `(a, b)`: candidate now prefers `a`.
    pub newly_ordered_examples: Vec<InputPair>,
}

impl DiffReport {
    /// True when no pair the incumbent strictly ordered changes order or
    /// becomes tied.
    #[must_use]
    pub fn preserves_existing_preferences(&self) -> bool {
        self.reversed_pairs == 0 && self.newly_tied_pairs == 0
    }
}

/// The static checker and exact differ.
#[derive(Debug, Clone, Copy, Default)]
pub struct Checker;

impl Checker {
    /// Run every static check on `table`.
    ///
    /// # Errors
    /// Every failure found (not just the first).
    pub fn check(table: &PointsTable) -> Result<CheckReport, Vec<CheckFailure>> {
        let mut failures = Vec::new();
        let mut max_primary_step = 0i64;
        let mut max_tie_step = 0i64;

        for feature in Feature::ALL {
            for (step, &weight) in table.steps.of(feature).iter().enumerate() {
                let wrong_way = match feature {
                    Feature::Rtt | Feature::Loss => weight > 0,
                    Feature::Delivery => weight < 0,
                    Feature::Age | Feature::Balance => false,
                };
                if wrong_way {
                    failures.push(CheckFailure::Direction {
                        feature,
                        step,
                        weight,
                    });
                }
                let magnitude = weight.saturating_abs();
                let limit = if feature.is_primary() {
                    max_primary_step = max_primary_step.max(magnitude);
                    if weight % QUANT != 0 {
                        failures.push(CheckFailure::PrimaryNotQuantized {
                            feature,
                            step,
                            weight,
                        });
                    }
                    MAX_STEP
                } else {
                    max_tie_step = max_tie_step.max(magnitude);
                    MAX_TIE_STEP
                };
                if magnitude > limit {
                    failures.push(CheckFailure::StepLimit {
                        feature,
                        step,
                        weight,
                        limit,
                    });
                }
            }
        }

        let tie_spread = spread(table.steps.of(Feature::Age))
            .saturating_add(spread(table.steps.of(Feature::Balance)));
        if tie_spread >= QUANT {
            failures.push(CheckFailure::TieSpreadTooLarge { spread: tie_spread });
        }
        if table.base.saturating_abs() > MAX_BASE {
            failures.push(CheckFailure::BaseLimit { base: table.base });
        }

        if failures.is_empty() {
            Ok(CheckReport {
                tie_spread,
                max_primary_step,
                max_tie_step,
            })
        } else {
            Err(failures)
        }
    }

    /// Exact decision difference of `candidate` against `incumbent` over all
    /// 65,536 inputs.
    #[must_use]
    pub fn diff(candidate: &impl Scorer, incumbent: &impl Scorer) -> DiffReport {
        let inputs: Vec<Features> = Features::enumerate_all().collect();
        let inc: Vec<i64> = inputs.iter().map(|f| incumbent.score(*f)).collect();
        let cand: Vec<i64> = inputs.iter().map(|f| candidate.score(*f)).collect();
        let deltas: Vec<i64> = cand
            .iter()
            .zip(&inc)
            .map(|(c, i)| c.saturating_sub(*i))
            .collect();
        let changed_inputs = deltas.iter().filter(|d| **d != 0).count();

        // Sort input indices by (incumbent, candidate) ascending.
        let mut order: Vec<usize> = (0..inputs.len()).collect();
        order.sort_by_key(|&i| (inc[i], cand[i]));

        let inc_ties = tie_pairs(order.iter().map(|&i| inc[i]));
        let both_ties = tie_pairs(order.iter().map(|&i| (inc[i], cand[i])));
        let mut by_cand = cand.clone();
        by_cand.sort_unstable();
        let cand_ties = tie_pairs(by_cand.iter().copied());

        // Strict inversions of the candidate sequence = reversed pairs.
        let mut seq: Vec<i64> = order.iter().map(|&i| cand[i]).collect();
        let reversed_pairs = count_strict_inversions(&mut seq);

        let newly_ordered_pairs = inc_ties.saturating_sub(both_ties);
        let newly_tied_pairs = cand_ties.saturating_sub(both_ties);

        let newly_ordered_examples = newly_ordered_examples(&order, &inc, &cand, &inputs);
        let reversed_examples = reversed_examples(&order, &inc, &cand, &inputs);

        DiffReport {
            deltas,
            changed_inputs,
            reversed_pairs,
            newly_ordered_pairs,
            newly_tied_pairs,
            reversed_examples,
            newly_ordered_examples,
        }
    }
}

/// Max minus min of the partial sums (including the empty sum 0).
fn spread(steps: &[i64]) -> i64 {
    let mut acc = 0i64;
    let mut lo = 0i64;
    let mut hi = 0i64;
    for s in steps {
        acc = acc.saturating_add(*s);
        lo = lo.min(acc);
        hi = hi.max(acc);
    }
    hi.saturating_sub(lo)
}

/// Number of equal pairs in a sorted sequence.
fn tie_pairs<T: PartialEq>(sorted: impl Iterator<Item = T>) -> u64 {
    let mut total = 0u64;
    let mut run = 0u64;
    let mut prev: Option<T> = None;
    for v in sorted {
        if prev.as_ref() == Some(&v) {
            run += 1;
        } else {
            total += run * run.saturating_sub(1) / 2;
            run = 1;
        }
        prev = Some(v);
    }
    total + run * run.saturating_sub(1) / 2
}

/// Count pairs `i < j` with `seq[i] > seq[j]` (merge sort, O(n log n)).
fn count_strict_inversions(seq: &mut [i64]) -> u64 {
    let n = seq.len();
    if n < 2 {
        return 0;
    }
    let mid = n / 2;
    let mut count = {
        let (left, right) = seq.split_at_mut(mid);
        count_strict_inversions(left) + count_strict_inversions(right)
    };
    let mut merged = Vec::with_capacity(n);
    let (mut i, mut j) = (0, mid);
    while i < mid && j < n {
        if seq[i] <= seq[j] {
            merged.push(seq[i]);
            i += 1;
        } else {
            // seq[i..mid] are all > seq[j].
            count += (mid - i) as u64;
            merged.push(seq[j]);
            j += 1;
        }
    }
    merged.extend_from_slice(&seq[i..mid]);
    merged.extend_from_slice(&seq[j..n]);
    seq.copy_from_slice(&merged);
    count
}

/// Up to [`MAX_EXAMPLE_PAIRS`] newly ordered pairs: one per incumbent tie
/// group that the candidate splits, higher candidate score first.
fn newly_ordered_examples(
    order: &[usize],
    inc: &[i64],
    cand: &[i64],
    inputs: &[Features],
) -> Vec<InputPair> {
    order
        .chunk_by(|&a, &b| inc[a] == inc[b])
        .filter_map(|group| {
            let first = *group.first()?;
            let other = *group.iter().find(|&&j| cand[j] != cand[first])?;
            Some(if cand[other] > cand[first] {
                (inputs[other], inputs[first])
            } else {
                (inputs[first], inputs[other])
            })
        })
        .take(MAX_EXAMPLE_PAIRS)
        .collect()
}

/// Up to [`MAX_EXAMPLE_PAIRS`] reversed pairs, found by tracking the largest
/// candidate score among strictly lower incumbent groups.
fn reversed_examples(
    order: &[usize],
    inc: &[i64],
    cand: &[i64],
    inputs: &[Features],
) -> Vec<InputPair> {
    let mut out = Vec::new();
    let mut best_lower: Option<usize> = None; // over strictly lower inc groups
    for group in order.chunk_by(|&a, &b| inc[a] == inc[b]) {
        for &j in group {
            if let Some(b) = best_lower {
                if cand[b] > cand[j] {
                    // Incumbent prefers j (higher), candidate prefers b.
                    out.push((inputs[j], inputs[b]));
                    if out.len() == MAX_EXAMPLE_PAIRS {
                        return out;
                    }
                }
            }
        }
        for &j in group {
            if best_lower.is_none_or(|b| cand[j] > cand[b]) {
                best_lower = Some(j);
            }
        }
    }
    out
}

```

## 3. The property, informally

Write `ok t` for "`Checker::check(&t)` returns `Ok`". For a points table `t`, split its score into a primary part (base plus the rtt, loss and delivery contributions) and a tie part (the age and balance contributions).

1. **V2-L, limits.** If `ok t`, no saturating operation in `score` ever clamps, so the score is the plain sum `primary + tie`, and |score| ≤ 1,000,000 + 29 × 20,000 + 14 × 16 = 1,580,224 on every input.
2. **V2-D, directions.** If `ok t`, then on every input, raising the rtt level (any amount, others fixed) never raises the score, the same for loss, and raising delivery never lowers it. "A score may never rise as round-trip time rises."
3. **V2-R, roles.** If `ok t`, then for all inputs f and g, if the primary part of f is strictly above that of g, the score of f is strictly above that of g. So tie features can only reorder inputs whose primary parts are equal, which makes the order lexicographic. A supporting fact: the tie parts of any two inputs differ by less than `QUANT`.
4. **Bridge to V3.** The fixed rule's table passes the checker (`rule_table_passes_checker`).
5. **V2b, the exact difference (optional, harder).** `Checker::diff`'s three counts are exact. `reversed_pairs` is the number of unordered input pairs the incumbent strictly orders one way and the candidate strictly orders the other way. `newly_ordered_pairs` is the number of pairs the incumbent ties and the candidate orders. `newly_tied_pairs` is the number of pairs the incumbent orders and the candidate ties. "Exact" is the module doc's word ("exact counts … over all 2,147,450,880 unordered pairs"). There are too many pairs to enumerate in the kernel, so V2b is a general theorem about the algorithm on any list of score pairs, not a computation.
6. **V2c (optional).** Every reported example pair really is of its kind (`reversed_examples`, `newly_ordered_examples`), and `changed_inputs` counts the non-zero deltas. The source says nothing about which examples are chosen beyond the doc comments, so only soundness of each example is proposed, not which ones are reported.
7. **Completeness (optional).** Within the limits, the direction check rejects nothing that is monotone: a table whose score never rises with rtt has every rtt step ≤ 0. The roles check is sufficient but not necessary (the spread test is conservative), so completeness for roles is not proposed.

Why V2 matters for the programme: the band (V1) holds for any policy, checked or not. The checks are the second line: they make a passing table behave like a lexicographic, direction-respecting score before it ever reaches a trial. A checked table can still cost a lot. The study found a patch costing 62% inside the earlier limits (study p6), so V2 is not a harm bound and must not be described as one.

## 4. Modelling choices and assumptions

- **Shared model.** Features, tables, `satAdd`, `satSub`, `satAbs` come from `Weights.lean` (V3 spec).
- **Failure order.** Rust pushes failures in a fixed order: per feature in `Feature::ALL` order, per step in index order, direction then not-quantized then step-limit; then tie spread; then base. The Lean `check` keeps that order and returns `Except (List CheckFailure) CheckReport`, so the differential test can compare whole results. The soundness theorems use only `checkOk`.
- **`weight % QUANT != 0`.** Rust `%` truncates toward zero. Lean `Int` `%` is the Euclidean `emod`. They can differ in sign but are zero for exactly the same inputs, and the check only tests for zero. Record this as a lemma (`rust_rem_zero_iff`), or model with `Int.tmod`.
- **`saturating_abs`.** `i64::MIN.saturating_abs() = i64::MAX`. Modelled as `clampI64 (natAbs w)`.
- **`spread`.** A left fold carrying `(acc, lo, hi)` from `(0, 0, 0)` with `satAdd`, then `satSub hi lo`, as in Rust. The empty partial sum 0 is included, as the Rust doc says.
- **Report fields.** `max_primary_step` and `max_tie_step` are the largest `saturating_abs` over primary or tie steps, starting at 0. The Lean model computes them as a fold of `max` from 0.
- **Diff, abstractly.** V2b is stated on a list of `(incumbent score, candidate score)` pairs, one per input, which is what the Rust builds from `enumerate_all`. Rust sorts indices with `sort_by_key(|&i| (inc[i], cand[i]))`. The counts don't depend on stability or on how equal keys are ordered, so the model uses core `List.mergeSort` with a lexicographic `≤`. `count_strict_inversions` is modelled as a merge sort that counts, written the same way as the Rust. The Rust's `u64` counts can't overflow (at most about 2.1 × 10^9 pairs), so the model uses `Nat`.
- **`deltas`.** `candidate.saturating_sub(incumbent)` per input in index order. That is easy to model; it isn't in the Lean block yet (open question 5).
- **Examples.** `newly_ordered_examples` and `reversed_examples` use `chunk_by` over the sorted order and stop at `MAX_EXAMPLE_PAIRS = 8`. They are not modelled yet. V2c only needs "each example is a genuine pair of its kind".

## 5. Proposed Lean 4 definitions and theorems

Type-checked on the box with Lean 4.36.0, every proof `sorry` except the termination proof of `countInv`, which is real (23 Nov 2026). Proposed path: `proofs/Weights/Checker.lean`, importing the V3 model. The same file is in `lean/Checker.lean` beside this spec.

```lean
import Weights

namespace Weights

/-! ## V2 model of `checker.rs` -/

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

/-- Per-step failures, in the order the Rust pushes them. -/
def stepFailures (k : Feature) (step : Nat) (w : Int) : List CheckFailure :=
  let wrongWay := match k with
    | .rtt | .loss => decide (w > 0)
    | .delivery => decide (w < 0)
    | .age | .balance => false
  let mag := satAbs w
  let dir := if wrongWay then [CheckFailure.direction k step w] else []
  let quant := if k.isPrimary && w % QUANT != 0 then [CheckFailure.primaryNotQuantized k step w] else []
  let limit := if k.isPrimary then MAX_STEP else MAX_TIE_STEP
  let lim := if mag > limit then [CheckFailure.stepLimit k step w limit] else []
  dir ++ quant ++ lim

def tieSpread (t : PointsTable) : Int :=
  satAdd (spread (t.steps.of .age)) (spread (t.steps.of .balance))

/-- `Checker::check`, failures in Rust push order. -/
def check (t : PointsTable) : Except (List CheckFailure) CheckReport :=
  let stepFs := Feature.all.flatMap fun k =>
    ((t.steps.of k).zipIdx).flatMap fun (w, i) => stepFailures k i w
  let ts := tieSpread t
  let spreadF := if ts ≥ QUANT then [CheckFailure.tieSpreadTooLarge ts] else []
  let baseF := if satAbs t.base > MAX_BASE then [CheckFailure.baseLimit t.base] else []
  let fs := stepFs ++ spreadF ++ baseF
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

/-- V2-L (limits): on a passing table no saturating operation clamps, and the
    score is bounded. Bound = MAX_BASE + 29 * MAX_STEP + 14 * MAX_TIE_STEP. -/
theorem check_noSaturation (t : PointsTable) (h : checkOk t = true) (f : Features) :
    t.score f = tablePrimary t f + tableTie t f ∧
    (t.score f).natAbs ≤ 1580224 := by
  sorry

/-- V2-D (directions): a passing table never scores higher as rtt or loss
    rises, and never lower as delivery rises (other features fixed). -/
theorem check_directions (t : PointsTable) (h : checkOk t = true) (f : Features) :
    (∀ (a b : Fin 16), a ≤ b → t.score { f with rtt := b } ≤ t.score { f with rtt := a }) ∧
    (∀ (a b : Fin 8), a ≤ b → t.score { f with loss := b } ≤ t.score { f with loss := a }) ∧
    (∀ (a b : Fin 8), a ≤ b → t.score { f with delivery := a } ≤ t.score { f with delivery := b }) := by
  sorry

/-- V2-R (roles): the order of a passing table is lexicographic. Tie features
    can only reorder inputs whose primary scores are equal. -/
theorem check_roles (t : PointsTable) (h : checkOk t = true) (f g : Features) :
    tablePrimary t g < tablePrimary t f → t.score g < t.score f := by
  sorry

theorem check_roles_tiePart (t : PointsTable) (h : checkOk t = true) (f g : Features) :
    tableTie t f - tableTie t g < QUANT := by
  sorry

/-- Bridge V2/V3: the fixed rule's table passes the checker
    (`rule_table_passes_checker` in `rule_and_checker.rs`). -/
theorem fixedRuleTable_checkOk : checkOk fixedRuleTable = true := by
  sorry

/-- Optional V2-D completeness: within the limits, a table that is monotone
    in rtt has every rtt step ≤ 0 (so the direction check rejects nothing
    that is monotone). Similar for loss and delivery. -/
theorem directions_complete_rtt (t : PointsTable)
    (hlim : ∀ w ∈ t.steps.of .rtt, w.natAbs ≤ 20000) (hbase : t.base.natAbs ≤ 1000000)
    (hsmall : ∀ k, k ≠ Feature.rtt → ∀ w ∈ t.steps.of k, w.natAbs ≤ 20000)
    (hmono : ∀ (f : Features) (a b : Fin 16), a ≤ b →
      t.score { f with rtt := b } ≤ t.score { f with rtt := a }) :
    ∀ w ∈ t.steps.of .rtt, w ≤ 0 := by
  sorry

/-! ## V2b model of `Checker::diff` (exact pair counts), on abstract lists -/

/-- Brute-force definitions over unordered pairs `i < j` of a list of
    `(incumbent, candidate)` scores. -/
def pairs {α : Type} (xs : List α) : List (α × α) :=
  (List.range xs.length).flatMap fun i =>
    ((List.range xs.length).filter (fun j => i < j)).filterMap fun j =>
      match xs[i]?, xs[j]? with
      | some a, some b => some (a, b)
      | _, _ => none

def reversedBrute (xs : List (Int × Int)) : Nat :=
  ((pairs xs).filter fun (a, b) =>
    (a.1 < b.1 && b.2 < a.2) || (b.1 < a.1 && a.2 < b.2)).length
def newlyOrderedBrute (xs : List (Int × Int)) : Nat :=
  ((pairs xs).filter fun (a, b) => a.1 == b.1 && a.2 != b.2).length
def newlyTiedBrute (xs : List (Int × Int)) : Nat :=
  ((pairs xs).filter fun (a, b) => a.1 != b.1 && a.2 == b.2).length

/-- `tie_pairs` on an already-sorted sequence. -/
def tiePairs {α : Type} [BEq α] (sorted : List α) : Nat :=
  let r := sorted.foldl (fun (st : Nat × Nat × Option α) v =>
    if st.2.2 == some v then (st.1, st.2.1 + 1, some v)
    else (st.1 + st.2.1 * (st.2.1 - 1) / 2, 1, some v)) (0, 0, none)
  r.1 + r.2.1 * (r.2.1 - 1) / 2

/-- `count_strict_inversions` (merge sort; returns count and sorted list). -/
def countInv : List Int → Nat × List Int
  | [] => (0, [])
  | [a] => (0, [a])
  | a :: b :: rest =>
    let l := a :: b :: rest
    let mid := l.length / 2
    let (cl, sl) := countInv (l.take mid)
    let (cr, sr) := countInv (l.drop mid)
    let (cm, merged) := mergeCount sl sr
    (cl + cr + cm, merged)
termination_by l => l.length
decreasing_by all_goals (simp only [List.length_take, List.length_drop, List.length_cons]; omega)
where
  mergeCount : List Int → List Int → Nat × List Int
    | [], r => (0, r)
    | l, [] => (0, l)
    | a :: as, b :: bs =>
      if a ≤ b then let (c, m) := mergeCount as (b :: bs); (c, a :: m)
      else let (c, m) := mergeCount (a :: as) bs; (c + (as.length + 1), b :: m)

def lexLe (a b : Int × Int) : Bool := a.1 < b.1 || (a.1 == b.1 && a.2 ≤ b.2)

/-- The three counts as `Checker::diff` computes them. -/
def diffCounts (xs : List (Int × Int)) : Nat × Nat × Nat :=
  let order := xs.mergeSort lexLe
  let incTies := tiePairs (order.map (·.1))
  let bothTies := tiePairs order
  let candTies := tiePairs ((xs.map (·.2)).mergeSort (fun a b => decide (a ≤ b)))
  let reversed := (countInv (order.map (·.2))).1
  (reversed, incTies - bothTies, candTies - bothTies)

theorem countInv_spec (l : List Int) :
    (countInv l).1 = ((pairs l).filter fun (a, b) => b < a).length := by
  sorry

theorem tiePairs_spec {α : Type} [BEq α] [LawfulBEq α] (l : List α)
    (hgrouped : ∀ (i j k : Nat) (a : α), i ≤ k → k ≤ j →
      l[i]? = some a → l[j]? = some a → l[k]? = some a) :
    tiePairs l = ((pairs l).filter fun (a, b) => a == b).length := by
  sorry

/-- V2b: the exact counts are exact. -/
theorem diffCounts_exact (xs : List (Int × Int)) :
    diffCounts xs = (reversedBrute xs, newlyOrderedBrute xs, newlyTiedBrute xs) := by
  sorry

end Weights
```

Sanity runs, not proofs (box, 23 Nov 2026), with small `set` helpers on `fixedRuleTable`:

```text
check fixedRuleTable                                  = ok { tieSpread := 56, maxPrimaryStep := 11000, maxTieStep := 8 }
rtt[0]=100, loss[3]=100, delivery[6]=-100            = error [direction rtt 0 100, direction loss 3 100, direction delivery 6 (-100)]
rtt[2]=-150                                           = error [primaryNotQuantized rtt 2 (-150)]
age = 7 × 16                                          = error [tieSpreadTooLarge 168]
age = 16,-16,16,-16,16,-16,16                         = ok
rtt[1]=-20100, balance[0]=17, base=1000001            = error [stepLimit rtt 1 (-20100) 20000, stepLimit balance 0 17 16, baseLimit 1000001]
(spread [5,-10,3], spread [1;7])                      = (10, 7)
diffCounts = brute force, 30 random lists of 40       = true
countInv = brute force, 30 random lists of 40         = true
```

## 6. Side lemmas likely needed

1. `clampI64_of_inI64`, and `satAdd_eq_add` when the sum is in range (shared with V3).
2. `checkOk_iff`: `checkOk t = true` iff every step passes its direction, quantization and limit test, the tie spread is below `QUANT`, and |base| ≤ `MAX_BASE`. Everything else follows from this unpacked form, so prove it first.
3. `step_bounds`: under `checkOk`, every primary step has |w| ≤ 20000 and `QUANT ∣ w`; every tie step has |w| ≤ 16.
4. `contribution_eq_plain`: under the step bounds, `contribution = plainContribution` (no partial sum clamps: at most 15 × 20000).
5. `score_eq_plain`: under the bounds, `score t f = tablePrimary t f + tableTie t f`. This gives V2-L.
6. `plainContribution_mono`: for rtt and loss (steps ≤ 0) the partial sum is non-increasing in the level; for delivery (steps ≥ 0) non-decreasing. Then V2-D, since the other contributions don't change.
7. `primary_diff_dvd`: `QUANT ∣ tablePrimary t f - tablePrimary t g` (the base cancels; every primary step is a multiple of `QUANT`). With `0 < diff`, that gives `diff ≥ QUANT`.
8. `spread_bounds`: every partial sum of a step list lies in `[lo, hi]` of `spread`, so two partial sums differ by at most `spread` (no clamping under the tie bounds: |acc| ≤ 7 × 16). Then the tie part differs by at most `spread age + spread balance < QUANT`. With 7 that gives V2-R by `omega`.
9. For V2b: `mergeSort` is a permutation (`List.mergeSort_perm` in core) and sorted (`List.sorted_mergeSort`); counts over `pairs` are invariant under permutation when the predicate is symmetric; on a lexicographically sorted list, a pair `i < j` with `cand i > cand j` forces `inc i < inc j`; `tiePairs` on a list with equal elements contiguous counts equal pairs (`tiePairs_spec`); merge-count correctness for `countInv` (`countInv_spec`), by strong induction on length.

## 7. How the Lean model maps to the Rust

| Rust | Lean | Note |
|---|---|---|
| `MAX_STEP = 200 * QUANT`, `MAX_TIE_STEP = 16`, `MAX_BASE = 1_000_000` | same names | |
| `CheckFailure` (5 variants), `CheckReport` | same, `step : Nat` for `usize` | |
| `Checker::check` loop order and pushes | `check`, `stepFailures` | same order; `Except` for `Result` |
| `weight % QUANT != 0` | `w % QUANT != 0` (`Int.emod`) | same zero test; lemma |
| `weight.saturating_abs()` | `satAbs` | |
| `spread` | `spread` | same fold |
| `tie_spread = spread(age).saturating_add(spread(balance))` | `tieSpread` | |
| `Checker::diff` counts | `diffCounts` on `List (Int × Int)` | abstract list; Rust builds it from `enumerate_all` |
| `sort_by_key(|&i| (inc[i], cand[i]))` | `List.mergeSort lexLe` | counts don't depend on stability |
| `tie_pairs` | `tiePairs` | |
| `count_strict_inversions` | `countInv` (+ `mergeCount`) | same merge rule (`<=` takes left) |
| `deltas`, `changed_inputs`, examples | not modelled yet | open question 5 |
| `DiffReport::preserves_existing_preferences` | `reversed = 0 ∧ newlyTied = 0` | follows from V2b |

## 8. What the differential test should compare

A test, not a proof. Add `checker.rs` to `reference/`, then a Rust dump binary and a Lean executable, like PR #1's pair.

1. **`check` on many tables.** Seeded random tables biased to the edges: steps of either sign, multiples and non-multiples of `QUANT`, magnitudes around `MAX_STEP` and `MAX_TIE_STEP` (±1), tie steps whose spread sums to 99, 100 and 101, base around ±`MAX_BASE`, and `i64::MIN`/`i64::MAX` anywhere. Compare the whole result: `Ok(report)` with its three fields, or the full ordered failure list.
2. **The `rule_and_checker.rs` tables** (as named cases), including the fixed rule's table.
3. **`diff` counts.** For a handful of scorer pairs over all 65,536 inputs (fixed rule against its table, its negation, a constant, the age-edit table, random tables), compare `reversed_pairs`, `newly_ordered_pairs`, `newly_tied_pairs`, `changed_inputs`, and a hash or the full list of `deltas`. Once examples are modelled, compare `reversed_examples` and `newly_ordered_examples` too.
4. **Brute force on small inputs.** On short random lists (not 65,536), compare the Rust `count_strict_inversions` and `tie_pairs` with the Lean brute-force definitions. This tests the brute-force definitions themselves, which V2b relies on.

## 9. Open questions

1. **What "checker soundness" means.** No source defines it. The proposal is V2-L, V2-D and V2-R (from the checker's own doc comments and the study's Figure 5 and p26 table), with V2b (exact diff) optional. David and Neon should confirm this is the target before proof work starts.
2. **Is V2b in V2?** The diff is in poc-spec section 5 under "The checker", so it could be. It's a proof about sorting and counting, much harder than V2-L/D/R, and not needed for the "checks read off the weights" claim.
3. **Completeness.** Is the optional direction-completeness theorem wanted? Roles completeness is false in general, because the spread test is a sufficient condition.
4. **Rung 3.** The design says that with hidden units "the policy is first run on every input it can see, and the checks run on that table" (study p24). Rung 3 is "Specified, switched off. One hidden unit prototyped" (`docs/architecture.md`). There is no Rust checker for it in `policy-poc`, so it's out of this spec.
5. **`deltas`, `changed_inputs`, examples.** Should these be modelled and proved (V2c), or only compared in the differential test?
6. **Which checker?** The spec pins `checker.rs` at commit 0b6dc5a. Limits (`MAX_STEP`, `MAX_TIE_STEP`, `MAX_BASE`) are constants there. If they become per-node or Charter-set values, V2 should be stated over parameters.
7. **Audit scope**, as in V3: extend `AuditCmd.lean` to the new namespace.
8. **Verus.** A Verus proof on the Rust `check` would link V2 to the shipped code. Not designed yet.

## 10. Done means

- `lake build` passes in CI on the pinned toolchain with no `sorry`, no `admit`, no `native_decide`, no new `axiom`. The environment audit covers the new namespace and shows only the standard axioms for `check_noSaturation`, `check_directions`, `check_roles`, `check_roles_tiePart` and `fixedRuleTable_checkOk` (and V2b's theorems if in scope).
- The differential test in section 8 passes in CI. It is a test, not a proof.
- Docs never describe V2 as a harm bound. It says how a passing table orders inputs, not what it costs.
