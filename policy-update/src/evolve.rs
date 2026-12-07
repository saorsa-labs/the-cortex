//! Mechanism A: seeded integer evolution of STEPS44 tables (spec §6).
//!
//! Runs off-kernel on the node's own logs. Nothing here is live: children
//! are scored on logged samples, and only the Trial ([`crate::trial`], run
//! by [`crate::node`]) may expose a proposal to live decisions.
//!
//! * **Perturbation.** Antithetic pairs: for each pair a sparse random mask
//!   over the 43 steps and integer deltas `u ∈ -max_units..=max_units`; the
//!   pair is `parent + delta` and `parent - delta`. One unit is
//!   `quant_units × QUANT` on a primary step and 1 point on a tie step (a
//!   QUANT-sized tie step would always be repaired away).
//! * **Randomness.** [`Prf`] seeded by [`evo_seed`] =
//!   `hash_domain("cortex-evo-v1", params || parent_id || epoch || node_id
//!   || generation || log_hash)`, where `params` is every [`EvoParams`]
//!   field and `parent_id` is derived from the parent table. This differs
//!   from the spec §6 formula (DEFAULTS-USED D15).
//! * **Repair.** Every child is passed through [`repair`] before it is
//!   returned, so it passes the step checker (tested); admission re-checks.
//! * **Fitness.** The integer sum, over logged samples, of the logged
//!   outcome of the candidate a table would pick inside the Band. This is
//!   off-policy and overfits the log. That is safe because the Trial
//!   decides, but it wastes trial budget, so a best child that scores no
//!   better than the parent is not proposed.
//! * **Replay.** [`replay_proposal`] rebuilds the unsigned proposal bytes
//!   from `(params, parent, epoch, node_id, generation, log)`; the origin
//!   carries the seed, which commits to all of them. A mismatch shows only
//!   that an origin claim was false; nothing depends on it. "Bytes are a
//!   pure function of the inputs" is tested, not proved.

use std::collections::BTreeMap;

use policy_poc::{band_pick, Candidate, Feature, Features, FixedRule, PointsTable, QUANT};

use crate::hash::{domain_hasher, Hash32};
use crate::prf::Prf;
use crate::proposal::{steps44_id, EncodeError, Kind, Origin, Proposal};
use crate::repair::repair;
use crate::steps44::Steps44;

/// Domain tag of the evolution seed.
pub const EVO_SEED_DOMAIN: &[u8] = b"cortex-evo-v1";
/// Most children per generation.
pub const MAX_CHILDREN: u32 = 256;
/// Most units per masked entry.
pub const MAX_UNITS: i64 = 16;
/// Most QUANTs per primary unit.
pub const MAX_QUANT_UNITS: i64 = 200;
/// Most logged samples a fitness log may hold.
pub const MAX_LOG_SAMPLES: usize = 4096;
/// Most candidates per logged sample.
pub const MAX_LOG_CANDIDATES: usize = 64;
/// Logged outcomes are clamped to `-OUTCOME_CLAMP..=OUTCOME_CLAMP`.
pub const OUTCOME_CLAMP: i64 = 1_000_000;

const PPM: u64 = 1_000_000;
const STEP_COUNT: usize = 43;
const PRIMARY_STEPS: usize = 15 + 7 + 7;

/// Evolution parameters. All integers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvoParams {
    /// Algorithm version, recorded in the origin.
    pub algo_ver: u32,
    /// QUANTs per unit on a primary step (`1..=MAX_QUANT_UNITS`).
    pub quant_units: i64,
    /// Chance, in parts per million, that a step is in a pair's mask
    /// (`1..=1_000_000`).
    pub mask_density_ppm: u32,
    /// Children per generation: even, `2..=MAX_CHILDREN`.
    pub children_per_generation: u32,
    /// Largest |units| per masked step (`1..=MAX_UNITS`).
    pub max_units: i64,
}

impl Default for EvoParams {
    /// The spec §6 suggestion: ±2 units on a sparse mask, 32 children per
    /// generation. Mask density 10% is this crate's choice.
    fn default() -> Self {
        Self {
            algo_ver: 1,
            quant_units: 1,
            mask_density_ppm: 100_000,
            children_per_generation: 32,
            max_units: 2,
        }
    }
}

impl EvoParams {
    /// Check the ranges in the field docs.
    ///
    /// # Errors
    /// [`EvoError::InvalidParams`] naming the bad field.
    pub fn validate(&self) -> Result<(), EvoError> {
        let c = self.children_per_generation;
        if !(2..=MAX_CHILDREN).contains(&c) || c % 2 != 0 {
            return Err(EvoError::InvalidParams("children_per_generation"));
        }
        if !(1..=MAX_QUANT_UNITS).contains(&self.quant_units) {
            return Err(EvoError::InvalidParams("quant_units"));
        }
        if !(1..=MAX_UNITS).contains(&self.max_units) {
            return Err(EvoError::InvalidParams("max_units"));
        }
        if self.mask_density_ppm == 0 || u64::from(self.mask_density_ppm) > PPM {
            return Err(EvoError::InvalidParams("mask_density_ppm"));
        }
        Ok(())
    }
}

/// Errors from the generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvoError {
    /// A parameter is out of range.
    InvalidParams(&'static str),
    /// The fitness log exceeds [`MAX_LOG_SAMPLES`] or
    /// [`MAX_LOG_CANDIDATES`].
    LogTooLarge,
    /// A proposal for this point was already made this epoch.
    AlreadyProposed,
    /// The epoch is older than the last one a proposal was made in for
    /// this point.
    StaleEpoch,
    /// The proposal could not be encoded.
    Encode(EncodeError),
}

impl std::fmt::Display for EvoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EvoError::InvalidParams(field) => write!(f, "invalid parameter: {field}"),
            EvoError::LogTooLarge => f.write_str("fitness log too large"),
            EvoError::AlreadyProposed => f.write_str("already proposed for this point this epoch"),
            EvoError::StaleEpoch => f.write_str("epoch older than the last proposal's"),
            EvoError::Encode(e) => write!(f, "encode: {e}"),
        }
    }
}

impl std::error::Error for EvoError {}

/// One child of a generation: its index and its repaired table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Child {
    /// Index in the generation (`2k` is `+delta`, `2k + 1` is `-delta`).
    pub member: u32,
    /// The repaired table (base 0).
    pub table: PointsTable,
}

/// The evolution seed (see module docs). Every parameter is hashed in, so
/// the seed in an origin claim commits to the full replay tuple.
#[must_use]
pub fn evo_seed(
    params: &EvoParams,
    parent_id: Hash32,
    epoch: u64,
    node_id: u64,
    generation: u32,
    log_hash: Hash32,
) -> Hash32 {
    let mut h = domain_hasher(EVO_SEED_DOMAIN);
    h.update(&params.algo_ver.to_be_bytes());
    h.update(&params.quant_units.to_be_bytes());
    h.update(&params.mask_density_ppm.to_be_bytes());
    h.update(&params.children_per_generation.to_be_bytes());
    h.update(&params.max_units.to_be_bytes());
    h.update(&parent_id.0);
    h.update(&epoch.to_be_bytes());
    h.update(&node_id.to_be_bytes());
    h.update(&generation.to_be_bytes());
    h.update(&log_hash.0);
    h.finish()
}

fn flat_steps(table: &PointsTable) -> [i64; STEP_COUNT] {
    let mut out = [0i64; STEP_COUNT];
    let all = Feature::ALL.iter().flat_map(|f| table.steps.of(*f).iter());
    for (slot, v) in out.iter_mut().zip(all) {
        *slot = *v;
    }
    out
}

fn table_from_flat(steps: &[i64; STEP_COUNT]) -> PointsTable {
    let mut t = PointsTable::zero();
    let mut it = steps.iter();
    for feature in Feature::ALL {
        for (slot, v) in t.steps.of_mut(feature).iter_mut().zip(&mut it) {
            *slot = *v;
        }
    }
    t
}

fn unit(params: &EvoParams, step: usize) -> i64 {
    if step < PRIMARY_STEPS {
        params.quant_units * QUANT
    } else {
        1
    }
}

/// One antithetic delta: a sparse mask with at least one entry.
fn draw_delta(prf: &mut Prf, params: &EvoParams) -> [i64; STEP_COUNT] {
    let mut delta = [0i64; STEP_COUNT];
    let ppm = u64::from(params.mask_density_ppm);
    for (j, d) in delta.iter_mut().enumerate() {
        if prf.below(PPM) < ppm {
            *d = prf.signed_in(-params.max_units, params.max_units) * unit(params, j);
        }
    }
    if delta.iter().all(|d| *d == 0) {
        let j = prf.below(STEP_COUNT as u64) as usize;
        let magnitude = prf.signed_in(1, params.max_units);
        let sign = if prf.below(2) == 0 { 1 } else { -1 };
        if let Some(d) = delta.get_mut(j) {
            *d = sign * magnitude * unit(params, j);
        }
    }
    delta
}

/// Generate one generation of repaired antithetic children (see module
/// docs). The parent id is derived from `parent` ([`steps44_id`]). The
/// parent's base is ignored; children have base 0.
///
/// # Errors
/// [`EvoError::InvalidParams`] if `params` fails [`EvoParams::validate`].
pub fn generate_children(
    params: &EvoParams,
    parent: &Steps44,
    epoch: u64,
    node_id: u64,
    generation: u32,
    log_hash: Hash32,
) -> Result<Vec<Child>, EvoError> {
    params.validate()?;
    let seed = evo_seed(
        params,
        steps44_id(parent),
        epoch,
        node_id,
        generation,
        log_hash,
    );
    let mut prf = Prf::new(seed);
    let base = flat_steps(&parent.table);
    let pairs = params.children_per_generation / 2;
    let mut out = Vec::with_capacity(params.children_per_generation as usize);
    for pair in 0..pairs {
        let delta = draw_delta(&mut prf, params);
        for (k, sign) in [(0u32, 1i64), (1, -1)] {
            let mut steps = base;
            for (s, d) in steps.iter_mut().zip(delta) {
                *s = s.saturating_add(sign * d);
            }
            out.push(Child {
                member: 2 * pair + k,
                table: repair(&table_from_flat(&steps)),
            });
        }
    }
    Ok(out)
}

/// One logged candidate: features and the integer outcome observed for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoggedCandidate {
    /// Features as measured.
    pub features: Features,
    /// Integer outcome (higher is better), clamped to
    /// `±OUTCOME_CLAMP` when scored.
    pub outcome: i64,
}

/// One logged decision with an outcome known for every candidate (paired
/// samples: copies and Watch rule-arm data).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoggedSample {
    /// The candidates of the decision.
    pub candidates: Vec<LoggedCandidate>,
}

/// Logged samples plus the Band margin they were decided under.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FitnessLog {
    /// Band margin for replayed picks.
    pub margin: i64,
    /// The samples.
    pub samples: Vec<LoggedSample>,
}

impl FitnessLog {
    /// Check the size caps.
    ///
    /// # Errors
    /// [`EvoError::LogTooLarge`].
    pub fn validate(&self) -> Result<(), EvoError> {
        let too_many = self.samples.len() > MAX_LOG_SAMPLES
            || self
                .samples
                .iter()
                .any(|s| s.candidates.len() > MAX_LOG_CANDIDATES);
        if too_many {
            Err(EvoError::LogTooLarge)
        } else {
            Ok(())
        }
    }

    /// Hash of a canonical encoding of the log (margin, then per sample the
    /// candidate count and each candidate's feature index and outcome).
    #[must_use]
    pub fn hash(&self) -> Hash32 {
        let mut h = domain_hasher(b"cortex-fitness-log-v1");
        h.update(&self.margin.to_be_bytes());
        h.update(&(self.samples.len() as u64).to_be_bytes());
        for s in &self.samples {
            h.update(&(s.candidates.len() as u64).to_be_bytes());
            for c in &s.candidates {
                h.update(&(c.features.index() as u32).to_be_bytes());
                h.update(&c.outcome.to_be_bytes());
            }
        }
        h.finish()
    }
}

/// Integer fitness of `table` on `log`: the sum of the clamped outcomes of
/// the candidates it picks inside the Band of the fixed rule. Off-policy and
/// overfit-prone; see module docs. Crate-private: the only caller,
/// [`build_proposal`], validates the log caps first.
#[must_use]
pub(crate) fn score_child(table: &PointsTable, log: &FitnessLog) -> i64 {
    log.samples.iter().fold(0i64, |acc, sample| {
        let cands: Vec<Candidate> = sample
            .candidates
            .iter()
            .enumerate()
            .map(|(i, c)| Candidate {
                id: i as u32,
                features: c.features,
            })
            .collect();
        let out = band_pick(&FixedRule, Some(table), &cands, log.margin);
        let outcome = out
            .chosen
            .and_then(|i| sample.candidates.get(i))
            .map_or(0, |c| c.outcome.clamp(-OUTCOME_CLAMP, OUTCOME_CLAMP));
        acc.saturating_add(outcome)
    })
}

/// Index of the highest score; ties go to the lowest index. `None` if
/// either slice is empty; extra entries in the longer slice are ignored.
#[must_use]
pub fn select_best(children: &[Child], scores: &[i64]) -> Option<usize> {
    let n = children.len().min(scores.len());
    (0..n).max_by_key(|&i| (scores[i], std::cmp::Reverse(i)))
}

/// Everything a mechanism A proposal is a function of.
#[derive(Debug, Clone, Copy)]
pub struct EvoInputs<'a> {
    /// Parameters (including `algo_ver`).
    pub params: EvoParams,
    /// Decision point.
    pub point: u16,
    /// Parent table. Its id ([`steps44_id`]) is the proposal's `parent`.
    pub parent: &'a Steps44,
    /// Epoch.
    pub epoch: u64,
    /// This node's id (also the proposer).
    pub node_id: u64,
    /// Generation counter.
    pub generation: u32,
    /// The fitness log.
    pub log: &'a FitnessLog,
}

/// Build the unsigned proposal: one generation, score every child, take the
/// best (ties to the lowest member). Pure function of `inputs`.
///
/// Returns `Ok(None)` when the best child scores no better than the parent
/// on the log: proposing it would only spend trial budget.
///
/// # Errors
/// Invalid parameters or an over-large log.
pub fn build_proposal(inputs: &EvoInputs<'_>) -> Result<Option<Proposal>, EvoError> {
    inputs.log.validate()?;
    let log_hash = inputs.log.hash();
    let parent_id = steps44_id(inputs.parent);
    let children = generate_children(
        &inputs.params,
        inputs.parent,
        inputs.epoch,
        inputs.node_id,
        inputs.generation,
        log_hash,
    )?;
    let scores: Vec<i64> = children
        .iter()
        .map(|c| score_child(&c.table, inputs.log))
        .collect();
    let best = select_best(&children, &scores)
        .and_then(|i| Some((children.get(i)?, *scores.get(i)?)))
        .ok_or(EvoError::InvalidParams("children_per_generation"))?;
    if best.1 <= score_child(&inputs.parent.table, inputs.log) {
        return Ok(None);
    }
    Ok(Some(Proposal {
        point: inputs.point,
        kind: Kind::Steps44,
        parent: parent_id,
        body: Steps44::new(best.0.table).to_body(),
        origin: Origin::A {
            algo_ver: inputs.params.algo_ver,
            seed: evo_seed(
                &inputs.params,
                parent_id,
                inputs.epoch,
                inputs.node_id,
                inputs.generation,
                log_hash,
            ),
            generation: inputs.generation,
            member: best.0.member,
            log_hash,
        },
        proposer: inputs.node_id,
        signature: Vec::new(),
    }))
}

/// Local evolution output gate: at most one proposal per point per epoch.
#[derive(Debug, Clone, Default)]
pub struct EvoProposer {
    last_epoch: BTreeMap<u16, u64>,
}

impl EvoProposer {
    /// A gate with no history.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// [`build_proposal`], at most once per point per epoch. The gate keeps
    /// the newest epoch per point, so an older epoch cannot reopen a slot.
    ///
    /// # Errors
    /// [`EvoError::AlreadyProposed`] on a second proposal for the same point
    /// and epoch, [`EvoError::StaleEpoch`] for an epoch older than the last
    /// proposal's, or any [`build_proposal`] error. Errors and `Ok(None)` do
    /// not use up the epoch's slot.
    pub fn propose_one_per_point_per_epoch(
        &mut self,
        inputs: &EvoInputs<'_>,
    ) -> Result<Option<Proposal>, EvoError> {
        match self.last_epoch.get(&inputs.point) {
            Some(&last) if inputs.epoch < last => return Err(EvoError::StaleEpoch),
            Some(&last) if inputs.epoch == last => return Err(EvoError::AlreadyProposed),
            _ => {}
        }
        let p = build_proposal(inputs)?;
        if p.is_some() {
            self.last_epoch.insert(inputs.point, inputs.epoch);
        }
        Ok(p)
    }
}

/// Rebuild the unsigned proposal bytes from the inputs (`None` if the
/// inputs yield no proposal).
///
/// # Errors
/// As [`build_proposal`].
pub fn replay_proposal(inputs: &EvoInputs<'_>) -> Result<Option<Vec<u8>>, EvoError> {
    match build_proposal(inputs)? {
        Some(p) => p.unsigned_bytes().map(Some).map_err(EvoError::Encode),
        None => Ok(None),
    }
}

/// Result of an audit replay. Logged only; nothing depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayOutcome {
    /// The rebuilt bytes equal the proposal's unsigned bytes.
    Match,
    /// They differ, or the inputs yield no proposal: the origin claim (or
    /// the inputs given) is false.
    Mismatch,
    /// The proposal bytes do not decode, or the inputs are invalid.
    Unreplayable,
}

/// Compare a proposal's unsigned bytes with a replay from `inputs`.
#[must_use]
pub fn check_replay(proposal_bytes: &[u8], inputs: &EvoInputs<'_>) -> ReplayOutcome {
    let Ok(unsigned) = Proposal::decode(proposal_bytes).map(|p| p.unsigned_bytes()) else {
        return ReplayOutcome::Unreplayable;
    };
    match (replay_proposal(inputs), unsigned) {
        (Ok(Some(rebuilt)), Ok(claimed)) if rebuilt == claimed => ReplayOutcome::Match,
        (Ok(_), Ok(_)) => ReplayOutcome::Mismatch,
        _ => ReplayOutcome::Unreplayable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checker::check_steps;
    use policy_poc::rng::SplitMix64;
    use policy_poc::INPUT_SPACE;

    /// A random log whose candidates are near-ties for the rule (same loss
    /// and delivery, rtt within two levels, random tie features), so that
    /// several fall inside the Band and a child can pick differently.
    pub(crate) fn random_log(rng: &mut SplitMix64, samples: usize) -> FitnessLog {
        FitnessLog {
            margin: (20 + rng.below(30) as i64) * QUANT,
            samples: (0..samples)
                .map(|_| {
                    let base =
                        Features::from_index(rng.below(INPUT_SPACE as u64) as usize).unwrap();
                    let rtt = base.rtt().min(13);
                    LoggedSample {
                        candidates: (0..2 + rng.below(4))
                            .map(|_| LoggedCandidate {
                                features: Features::new(
                                    rtt + rng.below(3) as u8,
                                    base.loss(),
                                    base.delivery(),
                                    rng.below(8) as u8,
                                    rng.below(8) as u8,
                                )
                                .unwrap(),
                                outcome: rng.below(2_001) as i64 - 1_000,
                            })
                            .collect(),
                    }
                })
                .collect(),
        }
    }

    /// Eight children with coarse, dense steps, so that children often pick
    /// differently from the parent and some beat it on a random log.
    fn small_params() -> EvoParams {
        EvoParams {
            children_per_generation: 8,
            quant_units: 40,
            max_units: 8,
            mask_density_ppm: 400_000,
            ..EvoParams::default()
        }
    }

    #[test]
    fn params_validation() {
        assert!(EvoParams::default().validate().is_ok());
        let bad = [
            EvoParams {
                children_per_generation: 3,
                ..EvoParams::default()
            },
            EvoParams {
                children_per_generation: 0,
                ..EvoParams::default()
            },
            EvoParams {
                max_units: 0,
                ..EvoParams::default()
            },
            EvoParams {
                quant_units: 0,
                ..EvoParams::default()
            },
            EvoParams {
                mask_density_ppm: 1_000_001,
                ..EvoParams::default()
            },
        ];
        for p in bad {
            assert!(matches!(p.validate(), Err(EvoError::InvalidParams(_))));
        }
    }

    #[test]
    fn children_are_antithetic_repaired_and_deterministic() {
        let parent = Steps44::fixed_rule().canonical();
        let params = EvoParams::default();
        let kids = generate_children(&params, &parent, 3, 9, 1, Hash32::ZERO).unwrap();
        assert_eq!(kids.len(), 32);
        assert_eq!(
            kids,
            generate_children(&params, &parent, 3, 9, 1, Hash32::ZERO).unwrap()
        );
        for (i, k) in kids.iter().enumerate() {
            assert_eq!(k.member as usize, i);
            assert!(check_steps(&k.table).is_ok());
        }
        // Before repair the pair is parent ± delta; repair can only clip, so
        // on unclipped entries the two children straddle the parent.
        let p = flat_steps(&parent.table);
        for pair in kids.chunks(2) {
            let (a, b) = (flat_steps(&pair[0].table), flat_steps(&pair[1].table));
            assert_ne!(a, b);
            for j in 0..PRIMARY_STEPS {
                let (da, db) = (a[j] - p[j], b[j] - p[j]);
                assert!(da == 0 || db == 0 || da.signum() != db.signum());
            }
        }
        let other = generate_children(&params, &parent, 4, 9, 1, Hash32::ZERO).unwrap();
        assert_ne!(kids, other);
    }

    /// Every parameter is part of the seed, so changing any one changes the
    /// seed and the proposal bytes.
    #[test]
    fn every_param_changes_the_output() {
        let parent = Steps44::fixed_rule();
        let mut rng = SplitMix64::new(0x9A7);
        // Find inputs that yield a proposal under the base parameters.
        let (log, inp_seed) = (0..10_000)
            .map(|_| (random_log(&mut rng, 6), rng.next_u64()))
            .find(|(log, s)| {
                let inp = inputs(&parent, log, &mut SplitMix64::new(*s));
                build_proposal(&inp).unwrap().is_some()
            })
            .unwrap();
        let base = inputs(&parent, &log, &mut SplitMix64::new(inp_seed));
        let p = base.params;
        let variants = [
            EvoParams {
                algo_ver: p.algo_ver + 1,
                ..p
            },
            EvoParams {
                quant_units: p.quant_units + 1,
                ..p
            },
            EvoParams {
                mask_density_ppm: p.mask_density_ppm + 1,
                ..p
            },
            EvoParams {
                children_per_generation: p.children_per_generation + 2,
                ..p
            },
            EvoParams {
                max_units: p.max_units + 1,
                ..p
            },
        ];
        let seed = |q: &EvoParams| {
            evo_seed(
                q,
                steps44_id(&parent),
                base.epoch,
                base.node_id,
                base.generation,
                log.hash(),
            )
        };
        let bytes = replay_proposal(&base).unwrap().unwrap();
        for v in variants {
            assert_ne!(seed(&v), seed(&p), "{v:?}");
            let other = EvoInputs { params: v, ..base };
            assert_ne!(
                replay_proposal(&other).unwrap(),
                Some(bytes.clone()),
                "{v:?}"
            );
        }
    }

    #[test]
    fn select_best_ties_to_lowest() {
        let c = Child {
            member: 0,
            table: PointsTable::zero(),
        };
        assert_eq!(select_best(&[c, c, c], &[1, 5, 5]), Some(1));
        assert_eq!(select_best(&[], &[1]), None);
    }

    #[test]
    fn score_child_sums_band_picks() {
        let f = |rtt| Features::new(rtt, 0, 7, 0, 0).unwrap();
        let log = FitnessLog {
            margin: 10_000,
            samples: vec![LoggedSample {
                candidates: vec![
                    LoggedCandidate {
                        features: f(0),
                        outcome: 3,
                    },
                    LoggedCandidate {
                        features: f(2),
                        outcome: 50,
                    },
                ],
            }],
        };
        // The rule itself picks rtt 0.
        assert_eq!(score_child(&Steps44::fixed_rule().table, &log), 3);
        // A table that loves slow rtt picks rtt 2 (inside the band).
        let mut slow = PointsTable::zero();
        slow.steps.rtt = [QUANT; 15];
        assert_eq!(score_child(&slow, &log), 50);
    }

    /// A log on which every pick scores the same: no child can beat the
    /// parent, so nothing is proposed.
    #[test]
    fn no_proposal_without_improvement() {
        let parent = Steps44::fixed_rule();
        let mut log = random_log(&mut SplitMix64::new(4), 8);
        for s in &mut log.samples {
            for c in &mut s.candidates {
                c.outcome = 5;
            }
        }
        let inp = inputs(&parent, &log, &mut SplitMix64::new(5));
        assert_eq!(build_proposal(&inp), Ok(None));
        assert_eq!(replay_proposal(&inp), Ok(None));
        let mut gate = EvoProposer::new();
        assert_eq!(gate.propose_one_per_point_per_epoch(&inp), Ok(None));
    }

    fn inputs<'a>(parent: &'a Steps44, log: &'a FitnessLog, rng: &mut SplitMix64) -> EvoInputs<'a> {
        EvoInputs {
            params: small_params(),
            point: rng.below(4) as u16,
            parent,
            epoch: rng.below(1_000),
            node_id: rng.next_u64(),
            generation: rng.below(100) as u32,
            log,
        }
    }

    #[test]
    fn replay_is_pure_and_detects_tampering() {
        let mut rng = SplitMix64::new(0xE7);
        let parent = Steps44::fixed_rule();
        let mut proposed = 0;
        let mut body_differs = 0;
        let runs = 1_000;
        for _ in 0..runs {
            let log = random_log(&mut rng, 4);
            let inp = inputs(&parent, &log, &mut rng);
            let Some(p) = build_proposal(&inp).unwrap() else {
                assert_eq!(replay_proposal(&inp), Ok(None));
                continue;
            };
            proposed += 1;
            assert_eq!(p.parent, steps44_id(&parent));
            let bytes = p.encode().unwrap();
            assert_eq!(replay_proposal(&inp).unwrap(), Some(bytes.clone()));
            assert_eq!(check_replay(&bytes, &inp), ReplayOutcome::Match);

            // A signature does not change the replayed (unsigned) bytes.
            let mut signed = p.clone();
            signed.signature = vec![0xAB; 64];
            assert_eq!(
                check_replay(&signed.encode().unwrap(), &inp),
                ReplayOutcome::Match
            );

            // Different log, so different log hash: bytes always differ.
            let log2 = random_log(&mut rng, 4);
            if let Some(q) = build_proposal(&EvoInputs { log: &log2, ..inp }).unwrap() {
                assert_ne!(q.encode().unwrap(), bytes);
                if q.body != p.body {
                    body_differs += 1;
                }
            }

            // A false origin claim is detected.
            let mut forged = p.clone();
            if let Origin::A { member, .. } = &mut forged.origin {
                *member ^= 1;
            }
            assert_eq!(
                check_replay(&forged.encode().unwrap(), &inp),
                ReplayOutcome::Mismatch
            );

            // A tampered body under a true origin is detected.
            let mut tampered = p.clone();
            tampered.body[1] = tampered.body[1].wrapping_sub(QUANT);
            assert_eq!(
                check_replay(&tampered.encode().unwrap(), &inp),
                ReplayOutcome::Mismatch
            );

            // Undecodable bytes or invalid inputs cannot be replayed.
            assert_eq!(
                check_replay(&bytes[..bytes.len() - 1], &inp),
                ReplayOutcome::Unreplayable
            );
            let bad_params = EvoInputs {
                params: EvoParams {
                    max_units: 0,
                    ..inp.params
                },
                ..inp
            };
            assert_eq!(
                check_replay(&bytes, &bad_params),
                ReplayOutcome::Unreplayable
            );
        }
        // Loose: most runs propose, and the seed changes with the log hash,
        // so bodies differ in most of those.
        assert!(proposed * 2 > runs, "{proposed}");
        assert!(body_differs * 3 > proposed, "{body_differs} of {proposed}");
    }

    fn proposing_inputs<'a>(parent: &'a Steps44, log: &'a FitnessLog) -> EvoInputs<'a> {
        let mut rng = SplitMix64::new(2);
        (0..1_000)
            .map(|_| inputs(parent, log, &mut rng))
            .find(|inp| inp.epoch > 0 && build_proposal(inp).unwrap().is_some())
            .unwrap()
    }

    #[test]
    fn one_proposal_per_point_per_epoch() {
        let parent = Steps44::fixed_rule();
        let log = random_log(&mut SplitMix64::new(1), 8);
        let inp = proposing_inputs(&parent, &log);
        let mut gate = EvoProposer::new();
        assert!(gate
            .propose_one_per_point_per_epoch(&inp)
            .unwrap()
            .is_some());
        assert_eq!(
            gate.propose_one_per_point_per_epoch(&inp),
            Err(EvoError::AlreadyProposed)
        );
        let other_point = EvoInputs {
            point: inp.point.wrapping_add(1),
            ..inp
        };
        assert!(gate.propose_one_per_point_per_epoch(&other_point).is_ok());
    }

    /// Epochs 5, 4, 5 on one point: the older 4 is refused and cannot
    /// reopen epoch 5.
    #[test]
    fn out_of_order_epoch_cannot_reopen_the_gate() {
        let parent = Steps44::fixed_rule();
        let log = random_log(&mut SplitMix64::new(1), 8);
        let inp = proposing_inputs(&parent, &log);
        let e = inp.epoch;
        let at = |epoch| EvoInputs { epoch, ..inp };
        let mut gate = EvoProposer::new();
        assert!(gate
            .propose_one_per_point_per_epoch(&at(e))
            .unwrap()
            .is_some());
        assert_eq!(
            gate.propose_one_per_point_per_epoch(&at(e - 1)),
            Err(EvoError::StaleEpoch)
        );
        assert_eq!(
            gate.propose_one_per_point_per_epoch(&at(e)),
            Err(EvoError::AlreadyProposed)
        );
    }
}
