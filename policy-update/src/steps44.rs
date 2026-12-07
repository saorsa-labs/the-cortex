//! STEPS44: a points table written as 44 integers (spec §3.1).
//!
//! The body is `base` followed by the 43 steps in feature order (15 rtt, then
//! 7 each for loss, delivery, age and balance). It maps one-to-one onto
//! [`policy_poc::PointsTable`].
//!
//! Adding a constant to every score changes no pick, so the proposal id is
//! computed over the canonical form with `base = 0`. The table that runs keeps
//! its own base, which the checker bounds.
//!
//! [`expand_dense`] evaluates a table on all 65,536 inputs, and [`fingerprint`]
//! hashes the dense rank of every score, so two scorers that induce the same
//! weak order on the input space share a fingerprint. "Same fingerprint, same
//! pick" is tested here, not proved.

use policy_poc::{Feature, FeatureSteps, Features, PointsTable, Scorer, INPUT_SPACE};

use crate::hash::{domain_hasher, Hash32};

/// Number of integers in a STEPS44 body: base plus 43 steps.
pub const STEPS44_LEN: usize = 1 + FeatureSteps::COUNT;

const FINGERPRINT_DOMAIN: &[u8] = b"cortex-fingerprint-v1";

/// A STEPS44 body: a base and 43 step weights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Steps44 {
    /// The points table this body encodes.
    pub table: PointsTable,
}

impl Steps44 {
    /// Wrap a points table.
    #[must_use]
    pub const fn new(table: PointsTable) -> Self {
        Self { table }
    }

    /// Parse a body of exactly [`STEPS44_LEN`] integers.
    #[must_use]
    pub fn from_body(body: &[i64]) -> Option<Self> {
        if body.len() != STEPS44_LEN {
            return None;
        }
        let (base, mut rest) = body.split_first()?;
        let mut table = PointsTable::zero();
        table.base = *base;
        for feature in Feature::ALL {
            let slot = table.steps.of_mut(feature);
            let (head, tail) = rest.split_at(slot.len());
            slot.copy_from_slice(head);
            rest = tail;
        }
        Some(Self { table })
    }

    /// The 44 integers, base first.
    #[must_use]
    pub fn to_body(&self) -> Vec<i64> {
        let mut out = Vec::with_capacity(STEPS44_LEN);
        out.push(self.table.base);
        for feature in Feature::ALL {
            out.extend_from_slice(self.table.steps.of(feature));
        }
        out
    }

    /// The canonical form used for the id: the same steps with `base = 0`.
    #[must_use]
    pub fn canonical(&self) -> Self {
        let mut table = self.table;
        table.base = 0;
        Self { table }
    }

    /// The fixed rule written as a table (exact on all 65,536 inputs: stated
    /// in the V3 spec, tested here, not proved).
    #[must_use]
    pub fn fixed_rule() -> Self {
        Self::new(PointsTable::from_scorer(&policy_poc::FixedRule))
    }
}

/// A scorer stored as one `i64` per input, indexed by [`Features::index`].
#[derive(Clone, PartialEq, Eq)]
pub struct DenseTable {
    scores: Vec<i64>,
}

impl std::fmt::Debug for DenseTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DenseTable")
            .field("len", &self.scores.len())
            .finish()
    }
}

impl DenseTable {
    /// Wrap exactly [`INPUT_SPACE`] scores; `None` for any other length.
    #[must_use]
    pub fn from_scores(scores: Vec<i64>) -> Option<Self> {
        (scores.len() == INPUT_SPACE).then_some(Self { scores })
    }

    /// Evaluate any scorer on every input.
    #[must_use]
    pub fn from_scorer(scorer: &impl Scorer) -> Self {
        Self {
            scores: Features::enumerate_all().map(|f| scorer.score(f)).collect(),
        }
    }

    /// All scores in index order.
    #[must_use]
    pub fn scores(&self) -> &[i64] {
        &self.scores
    }

    /// Score at a dense index (`0` if out of range, which cannot happen for
    /// an index from [`Features::index`]).
    #[must_use]
    pub fn at(&self, index: usize) -> i64 {
        self.scores.get(index).copied().unwrap_or(0)
    }
}

impl Scorer for DenseTable {
    fn score(&self, f: Features) -> i64 {
        self.at(f.index())
    }
}

/// Evaluate a table on all 65,536 inputs. Each entry equals
/// `table.score(f)` exactly, including saturation (tested).
#[must_use]
pub fn expand_dense(table: &PointsTable) -> DenseTable {
    // Per-feature contributions per level, then the same saturating fold
    // order as `PointsTable::score`: base, rtt, loss, delivery, age, balance.
    let contrib: Vec<Vec<i64>> = Feature::ALL
        .iter()
        .map(|&feature| {
            (0..feature.levels())
                .map(|level| table.contribution(feature, level))
                .collect()
        })
        .collect();
    let scores = Features::enumerate_all()
        .map(|f| {
            Feature::ALL
                .iter()
                .zip(&contrib)
                .fold(table.base, |acc, (feature, levels)| {
                    let c = levels.get(usize::from(f.get(*feature))).copied();
                    acc.saturating_add(c.unwrap_or(0))
                })
        })
        .collect();
    DenseTable { scores }
}

/// Dense rank of every score: 0 for the lowest distinct score, 1 for the
/// next, and so on. Equal scores get equal ranks.
#[must_use]
pub fn dense_ranks(dense: &DenseTable) -> Vec<u32> {
    let mut distinct = dense.scores.clone();
    distinct.sort_unstable();
    distinct.dedup();
    dense
        .scores
        .iter()
        .map(|s| distinct.binary_search(s).map_or(0, |r| r as u32))
        .collect()
}

/// Behaviour fingerprint: the hash of the dense rank vector over all 65,536
/// inputs (ranks as `u32` big-endian, in index order).
///
/// Two scorers inducing the same weak order on the input space have the same
/// fingerprint, so a base shift or any strictly increasing remap of the
/// scores leaves it unchanged.
#[must_use]
pub fn fingerprint(dense: &DenseTable) -> Hash32 {
    let mut h = domain_hasher(FINGERPRINT_DOMAIN);
    for r in dense_ranks(dense) {
        h.update(&r.to_be_bytes());
    }
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use policy_poc::rng::SplitMix64;
    use policy_poc::{band_pick, Candidate, FixedRule};

    fn random_table(rng: &mut SplitMix64, hostile: bool) -> PointsTable {
        let mut t = PointsTable::zero();
        t.base = if hostile {
            rng.next_u64() as i64 >> rng.below(64)
        } else {
            rng.below(2_000_001) as i64 - 1_000_000
        };
        for feature in Feature::ALL {
            for s in t.steps.of_mut(feature) {
                *s = if hostile {
                    (rng.next_u64() as i64) >> rng.below(64)
                } else {
                    rng.below(7) as i64 - 3
                };
            }
        }
        t
    }

    fn random_candidates(rng: &mut SplitMix64) -> Vec<Candidate> {
        let n = 1 + rng.below(8) as usize;
        (0..n)
            .map(|_| Candidate {
                id: rng.below(4) as u32,
                features: Features::from_index(rng.below(INPUT_SPACE as u64) as usize).unwrap(),
            })
            .collect()
    }

    #[test]
    fn body_round_trip() {
        let mut rng = SplitMix64::new(44);
        for _ in 0..200 {
            let s = Steps44::new(random_table(&mut rng, true));
            let body = s.to_body();
            assert_eq!(body.len(), STEPS44_LEN);
            assert_eq!(Steps44::from_body(&body), Some(s));
        }
        assert_eq!(Steps44::from_body(&[0; 43]), None);
        assert_eq!(Steps44::from_body(&[0; 45]), None);
    }

    #[test]
    fn expand_matches_table_score() {
        let mut rng = SplitMix64::new(7);
        for hostile in [false, true, true] {
            let t = random_table(&mut rng, hostile);
            let d = expand_dense(&t);
            for f in Features::enumerate_all() {
                assert_eq!(d.score(f), t.score(f));
            }
        }
    }

    #[test]
    fn fixed_rule_table_equals_fixed_rule_everywhere() {
        let d = expand_dense(&Steps44::fixed_rule().table);
        for f in Features::enumerate_all() {
            assert_eq!(d.score(f), FixedRule.score(f));
        }
    }

    #[test]
    fn base_shift_and_monotone_remap_keep_fingerprint() {
        let rule = Steps44::fixed_rule();
        let d = expand_dense(&rule.table);
        let fp = fingerprint(&d);
        assert_eq!(fingerprint(&expand_dense(&rule.canonical().table)), fp);
        let mut shifted = rule.table;
        shifted.base += 12_345;
        assert_eq!(fingerprint(&expand_dense(&shifted)), fp);
        let remap = DenseTable::from_scores(d.scores().iter().map(|s| 3 * s - 7).collect());
        assert_eq!(fingerprint(&remap.unwrap()), fp);
        // A real change of order changes the fingerprint.
        let mut changed = rule.table;
        changed.steps.age[0] = 1;
        assert_ne!(fingerprint(&expand_dense(&changed)), fp);
    }

    /// Tested, not proved: equal fingerprints give identical picks.
    #[test]
    fn same_fingerprint_same_picks() {
        let mut rng = SplitMix64::new(0xF1);
        for _ in 0..6 {
            let t = random_table(&mut rng, false);
            let a = expand_dense(&t);
            // A strictly increasing remap: scale by 5 and shift.
            let b =
                DenseTable::from_scores(a.scores().iter().map(|s| 5 * s + 11).collect()).unwrap();
            let mut shifted = t;
            shifted.base = shifted.base.wrapping_sub(99);
            let c = expand_dense(&shifted);
            assert_eq!(fingerprint(&a), fingerprint(&b));
            assert_eq!(fingerprint(&a), fingerprint(&c));
            for _ in 0..500 {
                let cands = random_candidates(&mut rng);
                let margin = rng.below(4_000) as i64;
                let pa = band_pick(&FixedRule, Some(&a), &cands, margin);
                assert_eq!(pa, band_pick(&FixedRule, Some(&b), &cands, margin));
                assert_eq!(pa, band_pick(&FixedRule, Some(&c), &cands, margin));
            }
        }
        // Two tables with different steps (not a remap of each other's
        // scores by construction) that happen to induce the same order: the
        // fixed rule, and the fixed rule with balance steps 9 instead of 8.
        let rule = Steps44::fixed_rule().table;
        let mut other = rule;
        other.steps.balance = [9; 7];
        let (a, b) = (expand_dense(&rule), expand_dense(&other));
        assert_ne!(a, b);
        assert_eq!(fingerprint(&a), fingerprint(&b));
        for _ in 0..2_000 {
            let cands = random_candidates(&mut rng);
            let margin = rng.below(4_000) as i64;
            assert_eq!(
                band_pick(&FixedRule, Some(&a), &cands, margin),
                band_pick(&FixedRule, Some(&b), &cands, margin)
            );
        }
    }

    #[test]
    fn dense_ranks_are_dense() {
        let d = DenseTable::from_scores(
            (0..INPUT_SPACE as i64)
                .map(|i| if i % 3 == 0 { -5 } else { 10 })
                .collect(),
        )
        .unwrap();
        let r = dense_ranks(&d);
        assert_eq!(r[0], 0);
        assert_eq!(r[1], 1);
        assert_eq!(*r.iter().max().unwrap(), 1);
    }
}
