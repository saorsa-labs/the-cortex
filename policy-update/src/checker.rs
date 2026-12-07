//! The checker (spec §4 step 5; V2 spec).
//!
//! Two checks, both tested and neither proved:
//!
//! * [`check_steps`] is a port of the V2 step checker (`Checker::check` in
//!   PROOF-SPEC-V2-CHECKER.md §2): directions (rtt and loss steps ≤ 0,
//!   delivery steps ≥ 0), roles (primary steps are multiples of [`QUANT`];
//!   the tie features' combined spread is below `QUANT`), and limits
//!   ([`MAX_STEP`], [`MAX_TIE_STEP`], [`MAX_BASE`]). It reports every failure
//!   in the V2 push order; [`CheckErrors::first`] gives the first.
//! * [`check_dense`] checks the same intent semantically on the expanded
//!   table, by enumeration: every |score| is at most [`MAX_ABS_SCORE`]; the
//!   table is additive (each score is the score at the all-zero input plus
//!   one offset per feature level, which every points table is); single-level
//!   moves go the declared way for the primary features; and tie features
//!   reorder only inputs whose primary score is equal. The roles check
//!   relies on additivity, which is why additivity is checked, not assumed:
//!   a non-additive table is rejected. Its cost is O(INPUT_SPACE) plus a
//!   sort of the 1,024 primary groups.
//!
//! Tested: the step checker accepting a table implies `check_dense` accepting
//! its expansion (property test over seeded random tables).

use policy_poc::{Feature, Features, PointsTable, INPUT_SPACE, QUANT};

use crate::steps44::DenseTable;

/// Largest allowed |step| for a primary feature (200 quanta).
pub const MAX_STEP: i64 = 200 * QUANT;
/// Largest allowed |step| for a tie feature.
pub const MAX_TIE_STEP: i64 = 16;
/// Largest allowed |base|.
pub const MAX_BASE: i64 = 1_000_000;
/// Largest |score| [`check_dense`] accepts: the V2-L bound
/// `MAX_BASE + 29 * MAX_STEP + 14 * MAX_TIE_STEP`.
pub const MAX_ABS_SCORE: i64 = MAX_BASE + 29 * MAX_STEP + 14 * MAX_TIE_STEP;

/// One reason a table fails the step checker (V2 `CheckFailure`).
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

/// Every step-checker failure, in V2 push order. Never empty when returned
/// by [`check_steps`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckErrors(pub Vec<CheckFailure>);

impl CheckErrors {
    /// The first failure in push order.
    #[must_use]
    pub fn first(&self) -> Option<&CheckFailure> {
        self.0.first()
    }
}

impl std::fmt::Display for CheckErrors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.first() {
            Some(first) => write!(f, "{first} ({} failure(s) in total)", self.0.len()),
            None => f.write_str("no failures"),
        }
    }
}

impl std::error::Error for CheckErrors {}

/// What a passing table looks like, read off its weights (V2 `CheckReport`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckReport {
    /// Combined spread of the tie features (< [`QUANT`]).
    pub tie_spread: i64,
    /// Largest |primary step|.
    pub max_primary_step: i64,
    /// Largest |tie step|.
    pub max_tie_step: i64,
}

/// The V2 step checker.
///
/// # Errors
/// Every failure found, in V2 push order: per feature in `Feature::ALL`
/// order, per step in index order (direction, then not quantized, then step
/// limit), then tie spread, then base.
pub fn check_steps(table: &PointsTable) -> Result<CheckReport, CheckErrors> {
    let mut failures = Vec::new();
    let mut max_primary_step = 0i64;
    let mut max_tie_step = 0i64;

    for feature in Feature::ALL {
        for (step, &weight) in table.steps.of(feature).iter().enumerate() {
            if wrong_way(feature, weight) {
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

    let tie_spread = tie_spread(table);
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
        Err(CheckErrors(failures))
    }
}

/// True if `weight` points against `feature`'s declared direction.
#[must_use]
pub fn wrong_way(feature: Feature, weight: i64) -> bool {
    match feature {
        Feature::Rtt | Feature::Loss => weight > 0,
        Feature::Delivery => weight < 0,
        Feature::Age | Feature::Balance => false,
    }
}

/// Combined spread of the age and balance steps (V2 `tie_spread`).
#[must_use]
pub fn tie_spread(table: &PointsTable) -> i64 {
    spread(table.steps.of(Feature::Age)).saturating_add(spread(table.steps.of(Feature::Balance)))
}

/// Max minus min of the partial sums (including the empty sum 0).
#[must_use]
pub fn spread(steps: &[i64]) -> i64 {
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

/// One reason an expanded table fails [`check_dense`]. Indices are
/// [`Features::index`] values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DenseFailure {
    /// |score| exceeds [`MAX_ABS_SCORE`].
    ScoreBound {
        /// Input index.
        index: usize,
        /// The offending score.
        score: i64,
    },
    /// The score at `index` is not the sum of the all-zero score and the
    /// per-feature offsets, so the table is not a points table.
    NotAdditive {
        /// Input index.
        index: usize,
    },
    /// Moving `feature` up one level from `index` goes the wrong way.
    Direction {
        /// Feature moved.
        feature: Feature,
        /// Input index before the move.
        index: usize,
    },
    /// An input of a group with strictly higher primary score does not score
    /// strictly above an input of a group with lower primary score.
    Roles {
        /// Input in the higher primary group.
        higher: usize,
        /// Input in the lower primary group that scores at least as high.
        lower: usize,
    },
}

impl std::fmt::Display for DenseFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let at =
            |i: usize| Features::from_index(i).map_or_else(|| i.to_string(), |x| x.to_string());
        match self {
            DenseFailure::ScoreBound { index, score } => write!(
                f,
                "bound: score {score} at {} exceeds |{MAX_ABS_SCORE}|",
                at(*index)
            ),
            DenseFailure::NotAdditive { index } => {
                write!(f, "additivity: score at {} is not additive", at(*index))
            }
            DenseFailure::Direction { feature, index } => write!(
                f,
                "direction: raising {feature} from {} goes the wrong way",
                at(*index)
            ),
            DenseFailure::Roles { higher, lower } => write!(
                f,
                "roles: {} has higher primary score but does not outscore {}",
                at(*higher),
                at(*lower)
            ),
        }
    }
}

impl std::error::Error for DenseFailure {}

/// Number of tie-feature combinations (age × balance) per primary group.
const TIE_POINTS: usize = Feature::Age.levels() as usize * Feature::Balance.levels() as usize;
/// Number of primary groups (rtt × loss × delivery).
const GROUPS: usize = INPUT_SPACE / TIE_POINTS;

/// Semantic check of an expanded table, by enumeration (see module docs).
///
/// Argued (not proved) to be sound for any [`DenseTable`], and tested on
/// two non-additive tables (see `dense_rejects_non_additive_table`): a
/// table that is not additive is rejected first. For an additive table every score is `P(group) + T(age, balance)`
/// with `T(0, 0) = 0`, so the score at age = 0, balance = 0 is the group's
/// primary score up to a shared constant. For groups G, H with
/// primary(G) > primary(H) it then requires min(G) > max(H); groups with
/// equal primary score are unconstrained between themselves.
///
/// # Errors
/// The first failure found: bounds, additivity, directions, then roles.
pub fn check_dense(dense: &DenseTable) -> Result<(), DenseFailure> {
    check_bounds(dense)?;
    check_additive(dense)?;
    check_dense_directions(dense)?;
    check_dense_roles(dense)
}

/// Every score must equal the all-zero score plus, per feature, the offset
/// of that feature's level measured with every other feature at 0. Exact
/// integer arithmetic in `i128` (no saturation).
fn check_additive(dense: &DenseTable) -> Result<(), DenseFailure> {
    let zero = Features::zero();
    let origin = i128::from(dense.at(zero.index()));
    let offsets: Vec<Vec<i128>> = Feature::ALL
        .iter()
        .map(|&feature| {
            (0..feature.levels())
                .map(|level| {
                    zero.with(feature, level)
                        .map_or(0, |f| i128::from(dense.at(f.index())) - origin)
                })
                .collect()
        })
        .collect();
    for f in Features::enumerate_all() {
        let predicted = Feature::ALL
            .iter()
            .zip(&offsets)
            .fold(origin, |acc, (feature, levels)| {
                acc + levels
                    .get(usize::from(f.get(*feature)))
                    .copied()
                    .unwrap_or(0)
            });
        if predicted != i128::from(dense.at(f.index())) {
            return Err(DenseFailure::NotAdditive { index: f.index() });
        }
    }
    Ok(())
}

fn check_bounds(dense: &DenseTable) -> Result<(), DenseFailure> {
    match dense
        .scores()
        .iter()
        .position(|s| s.saturating_abs() > MAX_ABS_SCORE)
    {
        Some(index) => Err(DenseFailure::ScoreBound {
            index,
            score: dense.at(index),
        }),
        None => Ok(()),
    }
}

fn check_dense_directions(dense: &DenseTable) -> Result<(), DenseFailure> {
    for f in Features::enumerate_all() {
        let here = dense.at(f.index());
        for feature in [Feature::Rtt, Feature::Loss, Feature::Delivery] {
            let Some(up) = f.with(feature, f.get(feature) + 1) else {
                continue;
            };
            let there = dense.at(up.index());
            let bad = if feature == Feature::Delivery {
                there < here
            } else {
                there > here
            };
            if bad {
                return Err(DenseFailure::Direction {
                    feature,
                    index: f.index(),
                });
            }
        }
    }
    Ok(())
}

/// Per group: (primary score, index of min, index of max).
fn group_summaries(dense: &DenseTable) -> Vec<(i64, usize, usize)> {
    (0..GROUPS)
        .map(|g| {
            let start = g * TIE_POINTS;
            let mut lo = start;
            let mut hi = start;
            for i in start..start + TIE_POINTS {
                if dense.at(i) < dense.at(lo) {
                    lo = i;
                }
                if dense.at(i) > dense.at(hi) {
                    hi = i;
                }
            }
            // Balance varies fastest, then age, so the group's first index is
            // age = 0, balance = 0.
            (dense.at(start), lo, hi)
        })
        .collect()
}

fn check_dense_roles(dense: &DenseTable) -> Result<(), DenseFailure> {
    let mut groups = group_summaries(dense);
    groups.sort_by_key(|g| g.0);
    // Largest max over all groups with strictly lower primary score.
    let mut lower_max: Option<usize> = None;
    for level in groups.chunk_by(|a, b| a.0 == b.0) {
        if let Some(lower) = lower_max {
            for &(_, lo, _) in level {
                if dense.at(lo) <= dense.at(lower) {
                    return Err(DenseFailure::Roles { higher: lo, lower });
                }
            }
        }
        for &(_, _, hi) in level {
            if lower_max.is_none_or(|m| dense.at(hi) > dense.at(m)) {
                lower_max = Some(hi);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steps44::{expand_dense, Steps44};
    use policy_poc::rng::SplitMix64;

    fn rule_table() -> PointsTable {
        Steps44::fixed_rule().table
    }

    fn failures(t: &PointsTable) -> Vec<CheckFailure> {
        check_steps(t).err().map(|e| e.0).unwrap_or_default()
    }

    #[test]
    fn fixed_rule_passes_both() {
        let t = rule_table();
        assert_eq!(
            check_steps(&t),
            Ok(CheckReport {
                tie_spread: 56,
                max_primary_step: 11_000,
                max_tie_step: 8,
            })
        );
        assert_eq!(check_dense(&expand_dense(&t)), Ok(()));
    }

    /// The V2 spec header's sanity runs, reproduced.
    #[test]
    fn v2_doc_examples() {
        let mut t = rule_table();
        t.steps.rtt[0] = 100;
        t.steps.loss[3] = 100;
        t.steps.delivery[6] = -100;
        assert_eq!(
            failures(&t),
            vec![
                CheckFailure::Direction {
                    feature: Feature::Rtt,
                    step: 0,
                    weight: 100
                },
                CheckFailure::Direction {
                    feature: Feature::Loss,
                    step: 3,
                    weight: 100
                },
                CheckFailure::Direction {
                    feature: Feature::Delivery,
                    step: 6,
                    weight: -100
                },
            ]
        );

        let mut t = rule_table();
        t.steps.rtt[2] = -150;
        assert_eq!(
            failures(&t),
            vec![CheckFailure::PrimaryNotQuantized {
                feature: Feature::Rtt,
                step: 2,
                weight: -150
            }]
        );

        let mut t = rule_table();
        t.steps.age = [16; 7];
        assert_eq!(
            failures(&t),
            vec![CheckFailure::TieSpreadTooLarge { spread: 168 }]
        );

        let mut t = rule_table();
        t.steps.age = [16, -16, 16, -16, 16, -16, 16];
        assert!(check_steps(&t).is_ok());

        let mut t = rule_table();
        t.steps.rtt[1] = -20_100;
        t.steps.balance[0] = 17;
        t.base = 1_000_001;
        assert_eq!(
            failures(&t),
            vec![
                CheckFailure::StepLimit {
                    feature: Feature::Rtt,
                    step: 1,
                    weight: -20_100,
                    limit: 20_000
                },
                CheckFailure::StepLimit {
                    feature: Feature::Balance,
                    step: 0,
                    weight: 17,
                    limit: 16
                },
                CheckFailure::BaseLimit { base: 1_000_001 },
            ]
        );

        assert_eq!((spread(&[5, -10, 3]), spread(&[1; 7])), (10, 7));
    }

    #[test]
    fn known_bad_tables_rejected_with_specific_error() {
        // rtt step +1: wrong way and not quantized; the first failure is the
        // direction failure. The dense check sees the direction too.
        let mut t = rule_table();
        t.steps.rtt[4] = 1;
        let e = check_steps(&t).unwrap_err();
        assert_eq!(
            e.first(),
            Some(&CheckFailure::Direction {
                feature: Feature::Rtt,
                step: 4,
                weight: 1
            })
        );
        assert!(matches!(
            check_dense(&expand_dense(&t)),
            Err(DenseFailure::Direction {
                feature: Feature::Rtt,
                ..
            })
        ));

        // -150 rtt step.
        let mut t = rule_table();
        t.steps.rtt[0] = -150;
        assert!(matches!(
            check_steps(&t).unwrap_err().first(),
            Some(CheckFailure::PrimaryNotQuantized { weight: -150, .. })
        ));

        // Age steps 7 x 16: spread 112 + 56 = 168.
        let mut t = rule_table();
        t.steps.age = [16; 7];
        assert_eq!(
            check_steps(&t).unwrap_err().first(),
            Some(&CheckFailure::TieSpreadTooLarge { spread: 168 })
        );

        // Over limit.
        let mut t = rule_table();
        t.steps.loss[0] = -20_100;
        assert!(matches!(
            check_steps(&t).unwrap_err().first(),
            Some(CheckFailure::StepLimit {
                feature: Feature::Loss,
                limit: MAX_STEP,
                ..
            })
        ));
    }

    #[test]
    fn dense_rejects_tie_feature_overriding_primary() {
        // Balance worth more than a quantum flips groups whose primary scores
        // differ by one quantum (delivery 6 -> 7 is 6 quanta, so use a
        // tie step big enough to cross it).
        let mut t = PointsTable::zero();
        t.steps.delivery[0] = QUANT;
        t.steps.balance[0] = 2 * QUANT;
        assert!(matches!(
            check_dense(&expand_dense(&t)),
            Err(DenseFailure::Roles { .. })
        ));
    }

    /// A non-additive table where age overrides rtt. The score at
    /// age = 0, balance = 0 is 0 for every group, so the roles check alone
    /// (which assumes additivity) sees one level and accepts it; the
    /// additivity check rejects it.
    #[test]
    fn dense_rejects_non_additive_table() {
        let scores = Features::enumerate_all()
            .map(|f| {
                let age = i64::from(f.age());
                let rtt = i64::from(f.rtt());
                500 * age - if age > 0 { 100 * rtt } else { 0 }
            })
            .collect();
        let d = DenseTable::from_scores(scores).unwrap();
        // The gap this closes: bounds, directions and roles all pass.
        assert_eq!(check_bounds(&d), Ok(()));
        assert_eq!(check_dense_directions(&d), Ok(()));
        assert_eq!(check_dense_roles(&d), Ok(()));
        assert!(matches!(
            check_dense(&d),
            Err(DenseFailure::NotAdditive { .. })
        ));

        // One perturbed cell of a valid table is caught too.
        let mut scores = expand_dense(&rule_table()).scores().to_vec();
        let i = Features::new(3, 2, 5, 1, 4).unwrap().index();
        scores[i] -= 1;
        let d = DenseTable::from_scores(scores).unwrap();
        assert_eq!(check_dense(&d), Err(DenseFailure::NotAdditive { index: i }));
    }

    #[test]
    fn dense_rejects_score_bound() {
        let mut t = PointsTable::zero();
        t.base = MAX_ABS_SCORE + 1;
        assert!(matches!(
            check_dense(&expand_dense(&t)),
            Err(DenseFailure::ScoreBound { .. })
        ));
    }

    fn random_table(rng: &mut SplitMix64) -> PointsTable {
        let mut t = PointsTable::zero();
        t.base = rng.below(2 * MAX_BASE as u64 + 3) as i64 - MAX_BASE - 1;
        for feature in Feature::ALL {
            for s in t.steps.of_mut(feature) {
                *s = if feature.is_primary() {
                    let q = rng.below(203) as i64 - 1;
                    let sign = if feature == Feature::Delivery { 1 } else { -1 };
                    sign * q * QUANT + if rng.below(20) == 0 { 1 } else { 0 }
                } else {
                    rng.below(2 * MAX_TIE_STEP as u64 + 3) as i64 - MAX_TIE_STEP - 1
                };
            }
        }
        t
    }

    /// Tested, not proved: step checker accepts => dense check accepts.
    #[test]
    fn step_accept_implies_dense_accept() {
        let mut rng = SplitMix64::new(0xC4EC);
        let mut accepted = 0;
        let mut tries = 0;
        while accepted < 25 && tries < 20_000 {
            tries += 1;
            let mut t = random_table(&mut rng);
            // Shrink tie steps half the time so that some tables pass.
            if rng.below(2) == 0 {
                for f in [Feature::Age, Feature::Balance] {
                    for s in t.steps.of_mut(f) {
                        *s /= 4;
                    }
                }
            }
            if check_steps(&t).is_ok() {
                accepted += 1;
                assert_eq!(check_dense(&expand_dense(&t)), Ok(()), "{t:?}");
            }
        }
        assert_eq!(accepted, 25);
    }

    #[test]
    #[ignore = "slow: larger property run"]
    fn step_accept_implies_dense_accept_large() {
        let mut rng = SplitMix64::new(0xC4ED);
        let mut accepted = 0;
        let mut tries = 0;
        while accepted < 1_000 && tries < 1_000_000 {
            tries += 1;
            let mut t = random_table(&mut rng);
            for f in [Feature::Age, Feature::Balance] {
                for s in t.steps.of_mut(f) {
                    *s /= 4;
                }
            }
            if check_steps(&t).is_ok() {
                accepted += 1;
                assert_eq!(check_dense(&expand_dense(&t)), Ok(()));
            }
        }
        assert_eq!(accepted, 1_000, "too few accepted in {tries} tries");
    }
}
