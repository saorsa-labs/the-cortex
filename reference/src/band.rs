//! The band and the pick (design study §5, "the band"; poc-spec §6).
//!
//! The kernel, not the policy, decides which candidates a policy may choose
//! from. Eligible candidates are those whose **rule** score is within
//! `margin` of the rule's best. A policy only reorders the eligible set, so
//! whatever it does, the pick's rule score is within `margin` of the rule's
//! best. That property is the proved `band_core::band_pick`. This module
//! adapts the reference [`Scorer`](crate::rule::Scorer) and [`Features`] onto
//! that function. The adapter is ordinary Rust. The selector it calls is the
//! function Verus checks.

use crate::features::Features;
use crate::rule::Scorer;

struct ScoreAdapter<S>(S);

impl<S: Scorer> band_core::Scorer<Features> for ScoreAdapter<&S> {
    fn score(&self, features: Features) -> i64 {
        self.0.score(features)
    }
}

/// A candidate peer: an identifier plus the features the node measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate {
    /// Stable identifier; ties break toward the lower id.
    pub id: u32,
    /// Features measured by this node.
    pub features: Features,
}

/// Result of one banded pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickOutcome {
    /// Index (into the candidate slice) of the pick; `None` if there were no
    /// candidates.
    pub chosen: Option<usize>,
    /// Index of the rule's own choice; `None` if there were no candidates.
    pub rule_choice: Option<usize>,
    /// The rule's best score over all candidates.
    pub rule_best_score: i64,
    /// The rule's score of the chosen candidate.
    pub chosen_rule_score: i64,
    /// Number of candidates inside the band.
    pub eligible: usize,
}

impl PickOutcome {
    /// True when a policy chose a different candidate than the rule would.
    #[must_use]
    pub fn contested(&self) -> bool {
        self.chosen != self.rule_choice
    }
}

/// Pick a candidate by calling the proved selector.
///
/// With no policy, the rule's best (ties to the lower id). With a policy, the
/// policy's best among candidates whose rule score is at least
/// `rule_best - margin`; a policy tie that includes the rule's choice goes to
/// the rule's choice, other ties to the lower id. A negative `margin` is
/// treated as zero.
pub fn band_pick<R: Scorer, P: Scorer>(
    rule: &R,
    policy: Option<&P>,
    candidates: &[Candidate],
    margin: i64,
) -> PickOutcome {
    let proved: Vec<band_core::Candidate<Features>> = candidates
        .iter()
        .map(|candidate| band_core::Candidate {
            id: candidate.id,
            features: candidate.features,
        })
        .collect();
    let rule_adapter = ScoreAdapter(rule);
    let policy_adapter = policy.map(ScoreAdapter);
    let out = band_core::band_pick(&rule_adapter, policy_adapter.as_ref(), &proved, margin);
    PickOutcome {
        chosen: out.chosen,
        rule_choice: out.rule_choice,
        rule_best_score: out.rule_best_score,
        chosen_rule_score: out.chosen_rule_score,
        eligible: out.eligible,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule::{FixedRule, FnScorer};
    use crate::table::PointsTable;

    fn cand(id: u32, rtt: u8) -> Candidate {
        Candidate {
            id,
            features: Features::new(rtt, 0, 7, 0, 0).unwrap(),
        }
    }

    #[test]
    fn no_policy_picks_rule_best_and_breaks_ties_on_id() {
        let cs = [cand(9, 3), cand(2, 1), cand(1, 1)];
        let out = band_pick(&FixedRule, None::<&PointsTable>, &cs, 0);
        assert_eq!(out.chosen, Some(2));
    }

    #[test]
    fn policy_restricted_to_band() {
        let cs = [cand(1, 0), cand(2, 1), cand(3, 15)];
        let slow_lover = FnScorer(|f: Features| i64::from(f.rtt()));
        let out = band_pick(&FixedRule, Some(&slow_lover), &cs, 1500);
        assert_eq!(out.chosen, Some(1));
        assert!(out.contested());
    }

    #[test]
    fn policy_tie_goes_to_rule() {
        let cs = [cand(1, 1), cand(0, 0)];
        let flat = FnScorer(|_f: Features| 0);
        let out = band_pick(&FixedRule, Some(&flat), &cs, 10_000);
        assert_eq!(out.chosen, Some(1));
        assert!(!out.contested());
    }

    #[test]
    fn empty_candidates() {
        let out = band_pick(&FixedRule, None::<&PointsTable>, &[], 10);
        assert_eq!(out.chosen, None);
    }
}
