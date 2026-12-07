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
//! Under the null model the outcomes do not depend on which decisions are
//! sampled, so only the rate matters; the keyed hash would add one SHA-256
//! per decision.

use std::thread;

use cortex_policy_update::budget::{BudgetError, TrialBudget, TrialSlot};
use cortex_policy_update::hash::{hash_domain, Hash32};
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

/// Feed one decision; returns the feedback once the trial ends.
fn step(t: &mut Trial, m: &Model, d: &mut Draws) -> Result<Option<Feedback>, TrialError> {
    let rate = m.mode.rate().get();
    let u = d.below(100 * rate);
    if u >= rate * m.contest_pct {
        return Ok(None); // not contested
    }
    let sampled = u < m.contest_pct;
    match m.mode {
        Mode::Paired if sampled => {
            let policy = with_effect(m.dist.draw(d), m.effect);
            let rule = m.dist.draw(d);
            t.observe_paired(policy, rule)
        }
        Mode::Paired => Ok(None),
        Mode::Live => {
            let o = m.dist.draw(d);
            let s = if sampled {
                LiveSample::Candidate {
                    outcome: with_effect(o, m.effect),
                    differs_from_incumbent: true,
                }
            } else {
                LiveSample::Rule(o)
            };
            t.observe_live(s)
        }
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

/// Split `0..n` into `threads` contiguous ranges, run `f` on each in its
/// own thread, and return the results in order. The split does not change
/// any result: each item's randomness comes from its own index.
fn par_ranges<T: Send>(
    n: u64,
    threads: usize,
    f: impl Fn(u64, u64) -> Result<T, SimError> + Sync,
) -> Result<Vec<T>, SimError> {
    let threads = threads.max(1) as u64;
    let chunk = n.div_ceil(threads).max(1);
    thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|k| {
                let (lo, hi) = ((k * chunk).min(n), ((k + 1) * chunk).min(n));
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
/// running a null trial in each, and stop at the first adoption.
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
    while let Ok(s) = b.try_start(0, epoch) {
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
