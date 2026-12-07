//! Mechanism A: seeded integer evolution of STEPS44 tables (spec §6).
//!
//! Runs off-kernel on the node's own logs. Nothing here is live: children
//! are scored on logged samples, and only the Trial (not in this crate yet)
//! may expose a proposal to live decisions.
//!
//! * **Perturbation.** Antithetic pairs: for each pair a sparse random mask
//!   over the 43 steps and integer deltas `u ∈ -max_units..=max_units`; the
//!   pair is `parent + delta` and `parent - delta`. One unit is
//!   `quant_units × QUANT` on a primary step and 1 point on a tie step (a
//!   QUANT-sized tie step would always be repaired away).
//! * **Randomness.** [`Prf`] seeded by [`evo_seed`] =
//!   `hash_domain("cortex-evo-v1", parent_id || epoch || node_id ||
//!   generation || log_hash)`.
//! * **Repair.** Every child is passed through [`repair`] before it is
//!   returned, so it passes the step checker (tested); admission re-checks.
//! * **Fitness.** [`score_child`]: the integer sum, over logged samples, of
//!   the logged outcome of the candidate the child would pick inside the
//!   Band. This is off-policy and overfits the log. That is safe because the
//!   Trial decides, but it wastes trial budget.
//! * **Replay.** [`replay_proposal`] rebuilds the unsigned proposal bytes
//!   from `(algo_ver, seed inputs, parent, log)`. A mismatch shows only that
//!   an origin claim was false; nothing depends on it. "Bytes are a pure
//!   function of the inputs" is tested, not proved.

use std::collections::BTreeMap;

use policy_poc::{band_pick, Candidate, Feature, Features, FixedRule, PointsTable, QUANT};

use crate::hash::{domain_hasher, hash_domain, Hash32};
use crate::prf::Prf;
use crate::proposal::{Kind, Origin, Proposal};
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
    /// Gemini's suggestion in spec §6: ±2 units on a sparse mask, 32
    /// children per generation. Mask density 10% is this crate's choice.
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
}

impl std::fmt::Display for EvoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EvoError::InvalidParams(field) => write!(f, "invalid parameter: {field}"),
            EvoError::LogTooLarge => f.write_str("fitness log too large"),
            EvoError::AlreadyProposed => f.write_str("already proposed for this point this epoch"),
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

/// The evolution seed (see module docs).
#[must_use]
pub fn evo_seed(
    parent_id: Hash32,
    epoch: u64,
    node_id: u64,
    generation: u32,
    log_hash: Hash32,
) -> Hash32 {
    let mut data = Vec::with_capacity(32 + 8 + 8 + 4 + 32);
    data.extend_from_slice(&parent_id.0);
    data.extend_from_slice(&epoch.to_be_bytes());
    data.extend_from_slice(&node_id.to_be_bytes());
    data.extend_from_slice(&generation.to_be_bytes());
    data.extend_from_slice(&log_hash.0);
    hash_domain(EVO_SEED_DOMAIN, &data)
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
/// docs). The parent's base is ignored; children have base 0.
///
/// # Errors
/// [`EvoError::InvalidParams`] if `params` fails [`EvoParams::validate`].
pub fn generate_children(
    params: &EvoParams,
    parent: &Steps44,
    parent_id: Hash32,
    epoch: u64,
    node_id: u64,
    generation: u32,
    log_hash: Hash32,
) -> Result<Vec<Child>, EvoError> {
    params.validate()?;
    let mut prf = Prf::new(evo_seed(parent_id, epoch, node_id, generation, log_hash));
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
/// overfit-prone; see module docs.
#[must_use]
pub fn score_child(table: &PointsTable, log: &FitnessLog) -> i64 {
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
    /// Parent table.
    pub parent: &'a Steps44,
    /// Parent id.
    pub parent_id: Hash32,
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
/// # Errors
/// Invalid parameters or an over-large log.
pub fn build_proposal(inputs: &EvoInputs<'_>) -> Result<Proposal, EvoError> {
    inputs.log.validate()?;
    let log_hash = inputs.log.hash();
    let children = generate_children(
        &inputs.params,
        inputs.parent,
        inputs.parent_id,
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
        .and_then(|i| children.get(i))
        .ok_or(EvoError::InvalidParams("children_per_generation"))?;
    Ok(Proposal {
        point: inputs.point,
        kind: Kind::Steps44,
        parent: inputs.parent_id,
        body: Steps44::new(best.table).to_body(),
        origin: Origin::A {
            algo_ver: inputs.params.algo_ver,
            seed: evo_seed(
                inputs.parent_id,
                inputs.epoch,
                inputs.node_id,
                inputs.generation,
                log_hash,
            ),
            generation: inputs.generation,
            member: best.member,
            log_hash,
        },
        proposer: inputs.node_id,
        signature: Vec::new(),
    })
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

    /// [`build_proposal`], at most once per point per epoch.
    ///
    /// # Errors
    /// [`EvoError::AlreadyProposed`] on a second call for the same point and
    /// epoch, or any [`build_proposal`] error (which does not use up the
    /// epoch's slot).
    pub fn propose_one_per_point_per_epoch(
        &mut self,
        inputs: &EvoInputs<'_>,
    ) -> Result<Proposal, EvoError> {
        if self.last_epoch.get(&inputs.point) == Some(&inputs.epoch) {
            return Err(EvoError::AlreadyProposed);
        }
        let p = build_proposal(inputs)?;
        self.last_epoch.insert(inputs.point, inputs.epoch);
        Ok(p)
    }
}

/// Rebuild the unsigned proposal bytes from the inputs.
///
/// # Errors
/// As [`build_proposal`].
pub fn replay_proposal(inputs: &EvoInputs<'_>) -> Result<Vec<u8>, EvoError> {
    build_proposal(inputs).map(|p| p.unsigned_bytes())
}

/// Result of an audit replay. Logged only; nothing depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayOutcome {
    /// The rebuilt bytes equal the proposal's unsigned bytes.
    Match,
    /// They differ: the origin claim (or the inputs given) is false.
    Mismatch,
    /// The proposal bytes do not decode, or the inputs are invalid.
    Unreplayable,
}

/// Compare a proposal's unsigned bytes with a replay from `inputs`.
#[must_use]
pub fn check_replay(proposal_bytes: &[u8], inputs: &EvoInputs<'_>) -> ReplayOutcome {
    let Ok(p) = Proposal::decode(proposal_bytes) else {
        return ReplayOutcome::Unreplayable;
    };
    match replay_proposal(inputs) {
        Ok(rebuilt) if rebuilt == p.unsigned_bytes() => ReplayOutcome::Match,
        Ok(_) => ReplayOutcome::Mismatch,
        Err(_) => ReplayOutcome::Unreplayable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checker::check_steps;
    use crate::hash::sha256;
    use policy_poc::rng::SplitMix64;
    use policy_poc::INPUT_SPACE;

    pub(crate) fn random_log(rng: &mut SplitMix64, samples: usize) -> FitnessLog {
        FitnessLog {
            margin: rng.below(30) as i64 * QUANT,
            samples: (0..samples)
                .map(|_| LoggedSample {
                    candidates: (0..2 + rng.below(4))
                        .map(|_| LoggedCandidate {
                            features: Features::from_index(rng.below(INPUT_SPACE as u64) as usize)
                                .unwrap(),
                            outcome: rng.below(2_001) as i64 - 1_000,
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    fn small_params() -> EvoParams {
        EvoParams {
            children_per_generation: 8,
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
        let id = sha256(b"parent");
        let kids = generate_children(&params, &parent, id, 3, 9, 1, Hash32::ZERO).unwrap();
        assert_eq!(kids.len(), 32);
        assert_eq!(
            kids,
            generate_children(&params, &parent, id, 3, 9, 1, Hash32::ZERO).unwrap()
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
        let other = generate_children(&params, &parent, id, 4, 9, 1, Hash32::ZERO).unwrap();
        assert_ne!(kids, other);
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

    fn inputs<'a>(parent: &'a Steps44, log: &'a FitnessLog, rng: &mut SplitMix64) -> EvoInputs<'a> {
        EvoInputs {
            params: small_params(),
            point: rng.below(4) as u16,
            parent,
            parent_id: sha256(&rng.next_u64().to_be_bytes()),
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
        let mut body_differs = 0;
        let runs = 1_000;
        for _ in 0..runs {
            let log = random_log(&mut rng, 4);
            let inp = inputs(&parent, &log, &mut rng);
            let p = build_proposal(&inp).unwrap();
            let bytes = p.encode();
            assert_eq!(replay_proposal(&inp).unwrap(), bytes);
            assert_eq!(check_replay(&bytes, &inp), ReplayOutcome::Match);

            // Different log, so different log hash: bytes always differ.
            let log2 = random_log(&mut rng, 4);
            let q = build_proposal(&EvoInputs { log: &log2, ..inp }).unwrap();
            assert_ne!(q.encode(), bytes);
            if q.body != p.body {
                body_differs += 1;
            }

            // A false origin claim is detected.
            let mut forged = p.clone();
            if let Origin::A { member, .. } = &mut forged.origin {
                *member ^= 1;
            }
            assert_eq!(
                check_replay(&forged.encode(), &inp),
                ReplayOutcome::Mismatch
            );
        }
        // Loose: the seed changes with the log hash, so bodies differ in
        // most runs.
        assert!(body_differs * 2 > runs, "{body_differs}");
    }

    #[test]
    fn one_proposal_per_point_per_epoch() {
        let parent = Steps44::fixed_rule();
        let log = random_log(&mut SplitMix64::new(1), 3);
        let mut rng = SplitMix64::new(2);
        let inp = inputs(&parent, &log, &mut rng);
        let mut gate = EvoProposer::new();
        assert!(gate.propose_one_per_point_per_epoch(&inp).is_ok());
        assert_eq!(
            gate.propose_one_per_point_per_epoch(&inp),
            Err(EvoError::AlreadyProposed)
        );
        let next = EvoInputs {
            epoch: inp.epoch + 1,
            ..inp
        };
        assert!(gate.propose_one_per_point_per_epoch(&next).is_ok());
        let other_point = EvoInputs {
            point: inp.point.wrapping_add(1),
            ..inp
        };
        assert!(gate.propose_one_per_point_per_epoch(&other_point).is_ok());
    }
}
