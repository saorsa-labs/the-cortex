//! Runs trials through the crate's real [`Trial`] state machine.
//!
//! Nothing here computes a z statistic: every sample goes to
//! [`Trial::observe_paired`] or [`Trial::observe_live`], every slot comes
//! from [`TrialBudget::try_start`], and the deadline is the crate's
//! [`TrialDeadline`] ([`Trial::expire`] when it passes).
//!
//! One decision at the point per step. With `contest_pct` = P, a decision
//! is contested with probability P/100. On copies a contested decision is
//! sampled one in five ([`SampleRate::COPIES`]) and gives a pair (policy
//! copy, rule). Live, a contested decision is decided by the policy one in
//! ten ([`SampleRate::LIVE`], a counted candidate sample) and by the rule
//! otherwise (a rule-arm sample). The two choices are made by one uniform
//! draw, `u < P` (sampled) and `u < rate·P` (contested), out of
//! `0..100·rate`.
//!
//! **Deviation:** the sample flag is drawn from the trial's PRF stream at
//! the sampler's rate instead of through `sampler::Sampler`'s keyed hash.
//! The flags are drawn independently of the outcomes (with or without an
//! added effect), so only the rate matters; the keyed hash would add one
//! SHA-256 per decision.

use std::thread;

use cortex_policy_update::budget::{BudgetError, TrialBudget, TrialSlot};
use cortex_policy_update::hash::{hash_domain, Hash32};
use cortex_policy_update::outcome::Outcome;
use cortex_policy_update::sampler::SampleRate;
use cortex_policy_update::shadow::TrialDeadline;
use cortex_policy_update::trial::{LiveSample, Trial, TrialError};
use cortex_policy_update::{Feedback, Verdict};

use crate::dist::{with_effect, Dist, Draws};

/// Why a run failed. None of these is expected; each ends the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimError {
    /// The trial refused a sample (wrong mode).
    Trial(TrialError),
    /// The budget refused a slot.
    Budget(BudgetError),
    /// A worker thread panicked.
    Worker,
}

impl From<TrialError> for SimError {
    fn from(e: TrialError) -> Self {
        SimError::Trial(e)
    }
}

impl From<BudgetError> for SimError {
    fn from(e: BudgetError) -> Self {
        SimError::Budget(e)
    }
}

impl std::fmt::Display for SimError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SimError::Trial(e) => write!(f, "trial: {e}"),
            SimError::Budget(e) => write!(f, "budget: {e}"),
            SimError::Worker => f.write_str("worker thread panicked"),
        }
    }
}

/// Paired (trial on copies) or live (split).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Trial on copies, paired test.
    Paired,
    /// Live trial, split test, n counts policy-decided samples.
    Live,
}

impl Mode {
    /// Both modes, in report order.
    pub const ALL: [Mode; 2] = [Mode::Paired, Mode::Live];

    /// The CLI name.
    pub const fn name(self) -> &'static str {
        match self {
            Mode::Paired => "paired",
            Mode::Live => "live",
        }
    }

    /// Parse a CLI name.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == s)
    }

    const fn rate(self) -> SampleRate {
        match self {
            Mode::Paired => SampleRate::COPIES,
            Mode::Live => SampleRate::LIVE,
        }
    }
}

/// What a run simulates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Model {
    /// Paired or live.
    pub mode: Mode,
    /// Outcome distribution, the same for both arms.
    pub dist: Dist,
    /// Added to the policy arm's values; 0 is the null model.
    pub effect: i64,
    /// Percent of decisions at the point that are contested (1..=100).
    pub contest_pct: u32,
}

/// Counts over a set of trials (integers only; floats only in the report).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    /// Trials run.
    pub trials: u64,
    /// Verdict adopted.
    pub adopted: u64,
    /// Verdict stopped worse.
    pub stopped: u64,
    /// Verdict not adopted (last look or deadline).
    pub not_adopted: u64,
    /// Of those, ended by the deadline.
    pub expired: u64,
    /// Sum of the counted n at the verdict.
    pub sum_n: u64,
}

impl Tally {
    fn add(&mut self, o: &Tally) {
        self.trials += o.trials;
        self.adopted += o.adopted;
        self.stopped += o.stopped;
        self.not_adopted += o.not_adopted;
        self.expired += o.expired;
        self.sum_n += o.sum_n;
    }

    fn record(&mut self, f: Feedback, expired: bool) {
        self.trials += 1;
        self.sum_n += u64::from(f.n);
        match f.verdict {
            Verdict::Adopted => self.adopted += 1,
            Verdict::StoppedWorse => self.stopped += 1,
            Verdict::NotAdopted => {
                self.not_adopted += 1;
                self.expired += u64::from(expired);
            }
        }
    }
}

/// Per point per epoch counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EpochTally {
    /// Epochs run.
    pub epochs: u64,
    /// Epochs in which at least one trial was adopted.
    pub with_adoption: u64,
    /// Trials run in all (an epoch stops at its first adoption).
    pub trials: u64,
}

impl EpochTally {
    fn add(&mut self, o: &EpochTally) {
        self.epochs += o.epochs;
        self.with_adoption += o.with_adoption;
        self.trials += o.trials;
    }
}

/// Seed of one trial: a domain hash of every input that defines it.
fn trial_seed(seed: u64, m: &Model, kind: u8, index: u64, ordinal: u8) -> Hash32 {
    let mut b = Vec::with_capacity(40);
    b.extend_from_slice(&seed.to_be_bytes());
    b.push(m.mode as u8);
    b.push(m.dist.code());
    b.extend_from_slice(&m.effect.to_be_bytes());
    b.extend_from_slice(&m.contest_pct.to_be_bytes());
    b.push(kind);
    b.extend_from_slice(&index.to_be_bytes());
    b.push(ordinal);
    hash_domain(b"cortex-null-sim-v1", &b)
}

/// Classify one decision: `None` if not contested, else `Some(sampled)`.
/// One draw out of `0..100·rate`: contested if `u < rate·P`, sampled if
/// `u < P`.
fn classify(m: &Model, d: &mut Draws) -> Option<bool> {
    let rate = m.mode.rate().get();
    let u = d.below(100 * rate);
    (u < rate * m.contest_pct).then_some(u < m.contest_pct)
}

/// What one decision gives the trial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Obs {
    /// Copies: (policy copy, rule).
    Pair(Outcome, Outcome),
    /// Live: a candidate (policy-decided) or rule-arm sample.
    Live(LiveSample),
}

/// Draw one decision: `None` if it gives the trial nothing (not contested,
/// or contested but not sampled on copies).
fn decide(m: &Model, d: &mut Draws) -> Option<Obs> {
    let sampled = classify(m, d)?;
    match m.mode {
        Mode::Paired if sampled => {
            let policy = with_effect(m.dist.draw(d), m.effect);
            let rule = m.dist.draw(d);
            Some(Obs::Pair(policy, rule))
        }
        Mode::Paired => None,
        Mode::Live => {
            let o = m.dist.draw(d);
            Some(Obs::Live(if sampled {
                LiveSample::Candidate {
                    outcome: with_effect(o, m.effect),
                    differs_from_incumbent: false,
                }
            } else {
                LiveSample::Rule(o)
            }))
        }
    }
}

/// Feed one decision; returns the feedback once the trial ends.
fn step(t: &mut Trial, m: &Model, d: &mut Draws) -> Result<Option<Feedback>, TrialError> {
    match decide(m, d) {
        None => Ok(None),
        Some(Obs::Pair(policy, rule)) => t.observe_paired(policy, rule),
        Some(Obs::Live(s)) => t.observe_live(s),
    }
}

/// Run one trial in `slot` to its verdict. Returns the feedback and whether
/// the deadline ended it.
pub fn run_trial(m: &Model, slot: TrialSlot, seed: Hash32) -> Result<(Feedback, bool), TrialError> {
    let mut t = match m.mode {
        Mode::Paired => Trial::copies(slot),
        Mode::Live => Trial::live(slot, false),
    };
    let mut d = Draws::new(seed);
    let deadline = TrialDeadline::new(0);
    let mut i = 0u64;
    while deadline.is_some_and(|dl| dl.in_trial(i)) {
        if let Some(f) = step(&mut t, m, &mut d)? {
            return Ok((f, false));
        }
        i += 1;
    }
    Ok((t.expire(), true))
}

/// The slot with ladder ordinal `k`, taken through a real budget.
pub fn slot(k: u8) -> Result<TrialSlot, BudgetError> {
    let mut b = TrialBudget::new();
    let mut s = b.try_start(0, 0)?;
    for _ in 0..k {
        s = b.try_start(0, 0)?;
    }
    Ok(s)
}

/// Most worker threads `par_ranges` starts, whatever `--threads` asks for.
const MAX_WORKERS: u64 = 64;

/// Split `0..n` into at most `min(threads, max(n, 1), 64)` contiguous
/// ranges, run `f` on each in its own thread, and return the results in
/// order. The split does not change any result: each item's randomness
/// comes from its own index.
fn par_ranges<T: Send>(
    n: u64,
    threads: usize,
    f: impl Fn(u64, u64) -> Result<T, SimError> + Sync,
) -> Result<Vec<T>, SimError> {
    let workers = u64::try_from(threads)
        .unwrap_or(u64::MAX)
        .min(n.max(1))
        .clamp(1, MAX_WORKERS);
    let chunk = n.div_ceil(workers).max(1);
    thread::scope(|s| {
        let handles: Vec<_> = (0..workers)
            .map(|k| {
                let lo = k.saturating_mul(chunk).min(n);
                let hi = k.saturating_add(1).saturating_mul(chunk).min(n);
                let f = &f;
                s.spawn(move || f(lo, hi))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(Err(SimError::Worker)))
            .collect()
    })
}

/// `trials` independent trials of `m` at ladder ordinal `k`.
pub fn run_cell(
    m: &Model,
    k: u8,
    trials: u64,
    seed: u64,
    threads: usize,
) -> Result<Tally, SimError> {
    let s = slot(k)?;
    let parts = par_ranges(trials, threads, |lo, hi| {
        let mut t = Tally::default();
        for i in lo..hi {
            let (f, expired) = run_trial(m, s, trial_seed(seed, m, 0, i, k))?;
            t.record(f, expired);
        }
        Ok(t)
    })?;
    let mut total = Tally::default();
    parts.iter().for_each(|p| total.add(p));
    Ok(total)
}

/// One epoch at one point: take slots from the budget until it refuses,
/// running a trial in each, and stop at the first adoption.
fn run_epoch(
    m: &Model,
    b: &mut TrialBudget,
    epoch: u64,
    seed: u64,
) -> Result<EpochTally, SimError> {
    let mut t = EpochTally {
        epochs: 1,
        ..EpochTally::default()
    };
    loop {
        let s = match b.try_start(0, epoch) {
            Ok(s) => s,
            Err(BudgetError::Exhausted { .. }) => break,
            Err(e) => return Err(SimError::Budget(e)),
        };
        t.trials += 1;
        let (f, _) = run_trial(m, s, trial_seed(seed, m, 1, epoch, s.ordinal()))?;
        if f.verdict == Verdict::Adopted {
            t.with_adoption = 1;
            break;
        }
    }
    Ok(t)
}

/// `epochs` epochs at one point, each with the full budget of trials.
pub fn run_epochs(
    m: &Model,
    epochs: u64,
    seed: u64,
    threads: usize,
) -> Result<EpochTally, SimError> {
    let parts = par_ranges(epochs, threads, |lo, hi| {
        // One budget per range; epochs only increase within it.
        let mut b = TrialBudget::new();
        let mut t = EpochTally::default();
        for e in lo..hi {
            t.add(&run_epoch(m, &mut b, e, seed)?);
        }
        Ok(t)
    })?;
    let mut total = EpochTally::default();
    parts.iter().for_each(|p| total.add(p));
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cortex_policy_update::sha256;

    /// Counts `classify` (the only source of `step`'s sampling choice) over
    /// many decisions: contested share P/100; of the contested, about one
    /// in five sampled on copies and one in ten policy-decided live (the
    /// rest rule-arm). Fixed seed; tolerances of several standard errors.
    #[test]
    fn step_sampling_rates() {
        const N: u64 = 200_000;
        for (mode, rate) in [(Mode::Paired, 5u64), (Mode::Live, 10)] {
            for pct in [100u32, 30] {
                let m = Model {
                    mode,
                    dist: Dist::Uniform,
                    effect: 0,
                    contest_pct: pct,
                };
                let mut d = Draws::new(sha256(format!("rates {mode:?} {pct}").as_bytes()));
                let (mut contested, mut sampled) = (0u64, 0u64);
                for _ in 0..N {
                    if let Some(s) = classify(&m, &mut d) {
                        contested += 1;
                        sampled += u64::from(s);
                    }
                }
                // Contested share within 1 percentage point of P.
                let want_c = N * u64::from(pct) / 100;
                assert!(
                    contested.abs_diff(want_c) * 100 <= N,
                    "{mode:?} {pct}: {contested}"
                );
                // Sampled share of the contested within 10% (relative) of
                // 1/rate; the rest are unsampled (rule arm when live).
                let want_s = contested / rate;
                assert!(
                    sampled.abs_diff(want_s) * 10 <= want_s,
                    "{mode:?} {pct}: {sampled}/{contested}"
                );
            }
        }
    }

    /// What `step` feeds the trial. Live: sampled contested decisions go to
    /// the candidate (policy) arm and the other contested ones to the rule
    /// arm, about 1:9; copies: sampled decisions give pairs and nothing
    /// else. Then a real `Trial` driven by `step` on the same draws counts
    /// exactly the candidate samples (live) or pairs (copies) `decide` gave
    /// up to its verdict, so `step` forwards each one to its arm.
    #[test]
    fn step_routes_samples_to_arms() {
        const N: u64 = 100_000;
        for mode in Mode::ALL {
            let m = Model {
                mode,
                dist: Dist::Uniform,
                effect: 0,
                contest_pct: 100,
            };
            let seed = sha256(format!("arms {mode:?}").as_bytes());
            let (mut cand, mut rule, mut pairs, mut none) = (0u64, 0u64, 0u64, 0u64);
            let mut d = Draws::new(seed);
            for _ in 0..N {
                match decide(&m, &mut d) {
                    Some(Obs::Live(LiveSample::Candidate { .. })) => cand += 1,
                    Some(Obs::Live(LiveSample::Rule(_))) => rule += 1,
                    Some(Obs::Live(LiveSample::Incumbent(_))) => panic!("incumbent sample"),
                    Some(Obs::Pair(..)) => pairs += 1,
                    None => none += 1,
                }
            }
            match mode {
                Mode::Live => {
                    assert_eq!((pairs, none), (0, 0), "live: {pairs} pairs, {none} none");
                    assert_eq!(cand + rule, N);
                    // Rule-arm samples within 10% (relative) of 9 per candidate.
                    assert!(
                        (cand * 9).abs_diff(rule) * 10 <= cand * 9,
                        "live: {cand} candidate, {rule} rule"
                    );
                }
                Mode::Paired => {
                    assert_eq!((cand, rule), (0, 0), "paired: {cand} cand, {rule} rule");
                    assert_eq!(pairs + none, N);
                    assert!(pairs.abs_diff(N / 5) * 10 <= N / 5, "paired: {pairs} pairs");
                }
            }

            let slot = slot(0).unwrap();
            let mut t = match mode {
                Mode::Paired => Trial::copies(slot),
                Mode::Live => Trial::live(slot, false),
            };
            let (mut by_step, mut by_decide) = (Draws::new(seed), Draws::new(seed));
            let mut counted = 0u32;
            let mut fed = None;
            for _ in 0..N {
                counted += u32::from(matches!(
                    decide(&m, &mut by_decide),
                    Some(Obs::Pair(..) | Obs::Live(LiveSample::Candidate { .. }))
                ));
                if let Some(f) = step(&mut t, &m, &mut by_step).unwrap() {
                    fed = Some(f);
                    break;
                }
            }
            let f = fed.unwrap_or_else(|| t.expire());
            assert!(counted > 0, "{mode:?}");
            assert_eq!(f.n, counted, "{mode:?} {f:?}");
        }
    }
}
