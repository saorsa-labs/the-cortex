//! The Band guard: every decision with an admitted policy goes through
//! [`policy_poc::band_pick`], and the result is re-checked against the Band
//! bound before it is returned.
//!
//! V1 (`bandPick_sound`, accepted in CI) proves the bound for the Lean model
//! of `band_pick`. This guard is a defensive run-time check on the Rust; it
//! returns an error instead of panicking, and its own tests are tests, not
//! proofs.

use policy_poc::{band_pick, Candidate, PickOutcome, PointsTable, Scorer};

use crate::hash::Hash32;
use crate::steps44::DenseTable;

/// A policy that has passed admission. It can only be built inside this
/// crate by the admission pipeline.
#[derive(Clone, PartialEq, Eq)]
pub struct AdmittedPolicy {
    point: u16,
    id: Hash32,
    fingerprint: Hash32,
    table: PointsTable,
    dense: DenseTable,
}

impl std::fmt::Debug for AdmittedPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdmittedPolicy")
            .field("point", &self.point)
            .field("id", &self.id.to_string())
            .field("fingerprint", &self.fingerprint.to_string())
            .finish()
    }
}

impl AdmittedPolicy {
    pub(crate) fn new(
        point: u16,
        id: Hash32,
        fingerprint: Hash32,
        table: PointsTable,
        dense: DenseTable,
    ) -> Self {
        Self {
            point,
            id,
            fingerprint,
            table,
            dense,
        }
    }

    /// Decision point.
    #[must_use]
    pub const fn point(&self) -> u16 {
        self.point
    }

    /// Proposal id.
    #[must_use]
    pub const fn id(&self) -> Hash32 {
        self.id
    }

    /// Behaviour fingerprint.
    #[must_use]
    pub const fn fingerprint(&self) -> Hash32 {
        self.fingerprint
    }

    /// The points table as proposed (its own base kept).
    #[must_use]
    pub const fn table(&self) -> &PointsTable {
        &self.table
    }

    /// The expanded table used at decision time (a lookup).
    #[must_use]
    pub const fn dense(&self) -> &DenseTable {
        &self.dense
    }
}

/// The pick broke the Band bound. Not expected to happen; returned rather
/// than panicking so the caller can fall back to the rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BandViolation {
    /// The rule's best score over the candidates.
    pub rule_best: i64,
    /// The rule's score of the chosen candidate.
    pub chosen_rule_score: i64,
    /// The margin used (negative treated as zero).
    pub margin: i64,
}

impl std::fmt::Display for BandViolation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "band violated: chosen rule score {} < best {} - margin {}",
            self.chosen_rule_score, self.rule_best, self.margin
        )
    }
}

impl std::error::Error for BandViolation {}

/// Why [`decide`] refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecideError {
    /// The policy was admitted for a different decision point.
    WrongPoint {
        /// The point the policy was admitted for.
        admitted: u16,
        /// The point the decision is for.
        requested: u16,
    },
    /// The pick broke the Band bound.
    Band(BandViolation),
}

impl std::fmt::Display for DecideError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecideError::WrongPoint {
                admitted,
                requested,
            } => write!(
                f,
                "policy admitted for point {admitted} used at point {requested}"
            ),
            DecideError::Band(v) => v.fmt(f),
        }
    }
}

impl std::error::Error for DecideError {}

/// Decide at decision point `point`: refuse unless `policy` was admitted for
/// `point`, then pick with `policy` inside the Band and check that the
/// chosen candidate's rule score is at least `rule_best - max(margin, 0)`,
/// recomputing both from `rule` rather than trusting the outcome's fields.
///
/// # Errors
/// [`DecideError::WrongPoint`] on a point mismatch, [`DecideError::Band`]
/// if the bound does not hold.
pub fn decide(
    rule: &impl Scorer,
    policy: &AdmittedPolicy,
    point: u16,
    candidates: &[Candidate],
    margin: i64,
) -> Result<PickOutcome, DecideError> {
    if policy.point != point {
        return Err(DecideError::WrongPoint {
            admitted: policy.point,
            requested: point,
        });
    }
    check_band(rule, policy, candidates, margin).map_err(DecideError::Band)
}

fn check_band(
    rule: &impl Scorer,
    policy: &AdmittedPolicy,
    candidates: &[Candidate],
    margin: i64,
) -> Result<PickOutcome, BandViolation> {
    let out = band_pick(rule, Some(&policy.dense), candidates, margin);
    let margin = margin.max(0);
    let rule_best = candidates.iter().map(|c| rule.score(c.features)).max();
    let chosen = out.chosen.and_then(|i| candidates.get(i));
    match (rule_best, chosen) {
        (None, None) => Ok(out),
        (Some(best), Some(c)) => {
            let chosen_rule_score = rule.score(c.features);
            if chosen_rule_score >= best.saturating_sub(margin)
                && chosen_rule_score == out.chosen_rule_score
                && best == out.rule_best_score
            {
                Ok(out)
            } else {
                Err(BandViolation {
                    rule_best: best,
                    chosen_rule_score,
                    margin,
                })
            }
        }
        _ => Err(BandViolation {
            rule_best: rule_best.unwrap_or(0),
            chosen_rule_score: out.chosen_rule_score,
            margin,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admission::tests::{admit_table, ADMIT_POINT as POINT};
    use crate::evolve::{generate_children, EvoParams};
    use crate::hash::sha256;
    use crate::repair::repair;
    use crate::steps44::Steps44;
    use policy_poc::rng::SplitMix64;
    use policy_poc::{Feature, Features, FixedRule, INPUT_SPACE};

    fn random_candidates(rng: &mut SplitMix64) -> Vec<Candidate> {
        let n = rng.below(9) as usize;
        (0..n)
            .map(|_| Candidate {
                id: rng.below(4) as u32,
                features: Features::from_index(rng.below(INPUT_SPACE as u64) as usize).unwrap(),
            })
            .collect()
    }

    fn random_margin(rng: &mut SplitMix64) -> i64 {
        match rng.below(5) {
            0 => 0,
            1 => -(rng.below(10_000) as i64),
            2 => rng.below(10_000) as i64,
            3 => i64::MIN + rng.below(3) as i64,
            _ => rng.next_u64() as i64,
        }
    }

    fn hostile_table(rng: &mut SplitMix64) -> PointsTable {
        let mut t = PointsTable::zero();
        t.base = rng.next_u64() as i64;
        for feature in Feature::ALL {
            for s in t.steps.of_mut(feature) {
                *s = (rng.next_u64() as i64) >> rng.below(64);
            }
        }
        t
    }

    /// Admitted policies from three sources: the fixed rule as a table,
    /// mechanism A children, and repaired hostile tables.
    fn admitted_policies(rng: &mut SplitMix64) -> Vec<AdmittedPolicy> {
        let mut out = vec![admit_table(&Steps44::fixed_rule().table, 0)];
        let parent = Steps44::fixed_rule();
        let kids =
            generate_children(&EvoParams::default(), &parent, 1, 2, 3, sha256(b"log")).unwrap();
        for (i, k) in kids.iter().take(8).enumerate() {
            out.push(admit_table(&k.table, i as u64 + 1));
        }
        for i in 0..8 {
            out.push(admit_table(&repair(&hostile_table(rng)), 100 + i));
        }
        out
    }

    /// Tested here; V1 proves the bound for the Lean model only.
    #[test]
    fn every_pick_is_in_band_and_contested_semantics_hold() {
        let mut rng = SplitMix64::new(0xBA9D);
        let policies = admitted_policies(&mut rng);
        for (k, policy) in policies.iter().enumerate() {
            for _ in 0..1_500 {
                let cands = random_candidates(&mut rng);
                let margin = random_margin(&mut rng);
                let out = decide(&FixedRule, policy, POINT, &cands, margin).unwrap();
                if cands.is_empty() {
                    assert_eq!(out.chosen, None);
                    assert!(!out.contested());
                    continue;
                }
                let best = cands
                    .iter()
                    .map(|c| FixedRule.score(c.features))
                    .max()
                    .unwrap();
                let chosen = FixedRule.score(cands[out.chosen.unwrap()].features);
                assert!(chosen >= best.saturating_sub(margin.max(0)));
                if out.eligible == 1 {
                    assert!(!out.contested());
                }
                // The fixed rule written as a table never contests the rule.
                if k == 0 {
                    assert!(!out.contested());
                }
            }
        }
    }

    /// A rule that scores differently on every call makes the recomputed
    /// bound disagree with the outcome; `decide` reports it without panicking.
    #[test]
    fn inconsistent_rule_is_reported_not_panicked() {
        struct Drifting(std::cell::Cell<i64>);
        impl Scorer for Drifting {
            fn score(&self, _f: Features) -> i64 {
                let v = self.0.get();
                self.0.set(v - 1_000);
                v
            }
        }
        let p = admit_table(&Steps44::fixed_rule().table, 0);
        let cands = [Candidate {
            id: 0,
            features: Features::zero(),
        }];
        let r = decide(&Drifting(std::cell::Cell::new(0)), &p, POINT, &cands, 0);
        assert!(matches!(r, Err(DecideError::Band(_))));
    }

    #[test]
    fn decide_on_empty_candidates() {
        let p = admit_table(&Steps44::fixed_rule().table, 0);
        assert_eq!(decide(&FixedRule, &p, POINT, &[], 5).unwrap().chosen, None);
    }

    #[test]
    fn decide_refuses_another_point() {
        let p = admit_table(&Steps44::fixed_rule().table, 0);
        let cands = [Candidate {
            id: 0,
            features: Features::zero(),
        }];
        assert_eq!(
            decide(&FixedRule, &p, POINT + 1, &cands, 0),
            Err(DecideError::WrongPoint {
                admitted: POINT,
                requested: POINT + 1
            })
        );
    }
}
