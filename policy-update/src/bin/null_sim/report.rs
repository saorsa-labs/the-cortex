//! The Markdown report. Floats appear only here, and only to turn integer
//! counts into rates and intervals for reading.

use std::fmt::Write as _;

use cortex_policy_update::budget::{
    ADOPT_Z_LADDER, MIN_ADOPT_N, STOP_Z_HUNDREDTHS, T_MAX_TRIALS_PER_EPOCH,
};
use cortex_policy_update::outcome::{LOG_FRAC_BITS, OUTCOME_MAX, OUTCOME_MIN};
use cortex_policy_update::sampler::SampleRate;
use cortex_policy_update::shadow::TRIAL_DEADLINE_DECISIONS;
use cortex_policy_update::trial::{LOOKS, MIN_OTHER_ARM, OTHER_ARM_CAP};

use crate::dist::Dist;
use crate::sim::{EpochTally, Mode, Model, Tally};

/// One per-trial cell.
pub struct Cell {
    /// What was simulated.
    pub model: Model,
    /// Ladder ordinal.
    pub ordinal: u8,
    /// The counts.
    pub tally: Tally,
}

/// One per-epoch run.
pub struct EpochRun {
    /// What was simulated.
    pub model: Model,
    /// The counts.
    pub tally: EpochTally,
}

/// Everything the report prints.
pub struct Report {
    /// The command line, as `null_sim` plus its arguments.
    pub command: String,
    /// The seed.
    pub seed: u64,
    /// Per-trial cells.
    pub cells: Vec<Cell>,
    /// Per-epoch runs.
    pub epochs: Vec<EpochRun>,
}

/// 97.5% normal quantile for a 95% two-sided interval.
const Z95: f64 = 1.959_963_984_540_054;

/// Wilson score interval for `k` successes in `n` trials. The low end is
/// exactly 0 when `k` is 0 and the high end exactly 1 when `k` ≥ `n`
/// (the closed form gives those only up to rounding).
pub fn wilson(k: u64, n: u64) -> (f64, f64) {
    if n == 0 {
        return (0.0, 1.0);
    }
    let (kf, nf) = (k as f64, n as f64);
    let p = (kf / nf).min(1.0);
    let z2 = Z95 * Z95;
    let centre = (p + z2 / (2.0 * nf)) / (1.0 + z2 / nf);
    let half = Z95 / (1.0 + z2 / nf) * (p * (1.0 - p) / nf + z2 / (4.0 * nf * nf)).sqrt();
    let lo = if k == 0 {
        0.0
    } else {
        (centre - half).max(0.0)
    };
    let hi = if k >= n {
        1.0
    } else {
        (centre + half).min(1.0)
    };
    (lo, hi)
}

/// `erfc(x)` by the Chebyshev fit in Numerical Recipes (`erfcc`), with
/// fractional error below 1.2e-7 everywhere.
fn erfc(x: f64) -> f64 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.5 * z);
    let poly = -z * z - 1.265_512_23
        + t * (1.000_023_68
            + t * (0.374_091_96
                + t * (0.096_784_18
                    + t * (-0.186_288_06
                        + t * (0.278_868_07
                            + t * (-1.135_203_98
                                + t * (1.488_515_87 + t * (-0.822_152_23 + t * 0.170_872_77))))))));
    let r = t * poly.exp();
    if x >= 0.0 {
        r
    } else {
        2.0 - r
    }
}

/// `1 − Φ(x)`, the standard normal upper tail.
pub fn normal_upper_tail(x: f64) -> f64 {
    0.5 * erfc(x / std::f64::consts::SQRT_2)
}

/// The smallest whole number of independent tries at rate `p` giving at
/// least a 50% chance of at least one success: the ceiling of
/// `ln(0.5) / ln(1 − p)`, at least 1. `None` when `p` is 0 (or not a
/// number); 1 when `p` ≥ 1.
pub fn tries_for_half(p: f64) -> Option<u64> {
    if p >= 1.0 {
        return Some(1);
    }
    if p.is_nan() || p <= 0.0 {
        return None;
    }
    // ln(1 − p) as `ln_1p(−p)`: strictly negative for every 0 < p < 1, even
    // where `1.0 - p` rounds to 1 (p ≤ 2^-54), so n is positive. n may
    // exceed u64::MAX for tiny p; the `as` cast saturates it there.
    let n = (0.5f64.ln() / (-p).ln_1p()).ceil();
    Some((n as u64).max(1))
}

fn pct(x: f64) -> String {
    format!("{:.4}%", x * 100.0)
}

fn rate(k: u64, n: u64) -> f64 {
    if n == 0 {
        0.0
    } else {
        k as f64 / n as f64
    }
}

fn z_of(k: u8) -> String {
    let h = ADOPT_Z_LADDER[usize::from(k)];
    format!("{}.{:02}", h / 100, h % 100)
}

fn tries(p: f64) -> String {
    match tries_for_half(p) {
        None => "n/a (rate 0)".to_string(),
        Some(_) if p >= 1.0 => "1 (rate 1)".to_string(),
        Some(t) => t.to_string(),
    }
}

impl Report {
    /// Render the whole report.
    pub fn render(&self) -> String {
        let mut o = String::new();
        self.header(&mut o);
        self.trial_table(&mut o);
        self.epoch_table(&mut o);
        self.derived(&mut o);
        analytical(&mut o, self.effect().is_some());
        o
    }

    fn header(&self, o: &mut String) {
        let ladder: Vec<String> = (0..T_MAX_TRIALS_PER_EPOCH).map(z_of).collect();
        let title = if self.effect().is_none() {
            "Null-proposal simulation of the Trial"
        } else {
            "Trial simulation with an added effect"
        };
        let _ = writeln!(o, "# {title}\n");
        let _ = writeln!(o, "## Reproduce\n");
        let _ = writeln!(
            o,
            "- Command: `cargo run --release --locked --manifest-path policy-update/Cargo.toml --bin null_sim -- {}`",
            self.command
        );
        let _ = writeln!(o, "- Seed: {}", self.seed);
        let _ = writeln!(
            o,
            "- Crate: cortex-policy-update {}",
            env!("CARGO_PKG_VERSION")
        );
        let _ = writeln!(
            o,
            "- The report depends only on the arguments: each trial's randomness is the crate PRF \
             (SHA-256 counter mode) keyed by a domain hash of (seed, mode, distribution, effect, \
             contest rate, trial or epoch index, ladder ordinal), so the thread count does not change it."
        );
        let _ = writeln!(o, "\n## Parameters (crate constants)\n");
        let looks: Vec<String> = LOOKS.iter().map(u32::to_string).collect();
        for line in [
            format!("Looks at counted n = {}", looks.join(", ")),
            format!(
                "Stop: z <= -{}.{:02} on either measure (checked first at every look)",
                STOP_Z_HUNDREDTHS / 100,
                STOP_Z_HUNDREDTHS % 100
            ),
            format!(
                "Adopt: z >= ladder threshold on both measures (typical = log2, total = raw) and n >= {MIN_ADOPT_N}; ladder by ordinal 0..3: {}",
                ladder.join(", ")
            ),
            format!("Budget: at most {T_MAX_TRIALS_PER_EPOCH} trials per point per epoch (`TrialBudget::try_start`)"),
            format!(
                "Sampling: copies one contested decision in {}, live one in {}; live looks need >= {MIN_OTHER_ARM} rule-arm samples; other arm capped at {OTHER_ARM_CAP}",
                SampleRate::COPIES.get(),
                SampleRate::LIVE.get()
            ),
            format!("Deadline: {TRIAL_DEADLINE_DECISIONS} decisions at the point from the trial's start, then not adopted (`TrialDeadline`, `Trial::expire`)"),
            format!(
                "Outcomes clamped to [{OUTCOME_MIN}, {OUTCOME_MAX}], timeout and zero score {OUTCOME_MIN}; log2 with {LOG_FRAC_BITS} fraction bits (`outcome::costs`)"
            ),
        ] {
            let _ = writeln!(o, "- {line}");
        }
        match self.effect() {
            None => {
                let _ = writeln!(o, "\n## Null model\n");
                let _ = write!(
                    o,
                    "Every sample's policy-arm outcome and rule-arm outcome are drawn independently from the \
                     same integer distribution, so the policy has no real effect."
                );
            }
            Some(x) => {
                let _ = writeln!(o, "\n## Model (real effect added)\n");
                let verdict = if x > 0 {
                    format!(
                        "the policy arm is better than the rule arm by {x}, so its adoptions are true \
                         adoptions, not false ones"
                    )
                } else {
                    format!(
                        "the policy arm is worse than the rule arm by {}, so every adoption is a \
                         harmful (false) adoption",
                        x.unsigned_abs()
                    )
                };
                let _ = writeln!(
                    o,
                    "**This run adds an effect of {x} to every policy-arm value, so it is not the \
                     null model: {verdict}.**\n"
                );
                let _ = write!(
                    o,
                    "Every sample's policy-arm outcome and rule-arm outcome are drawn independently from the \
                     same integer distribution, and then {x} is added to the policy-arm value."
                );
            }
        }
        let flags = if self.effect().is_none() {
            "(not through `Sampler`'s keyed hash; under the null the outcomes do not depend on which \
             decisions are sampled)"
        } else {
            "independently of the outcomes (not through `Sampler`'s keyed hash)"
        };
        let _ = writeln!(
            o,
            " Paired: each sampled \
             contested decision gives a pair (policy copy, rule). Live: the policy decides one sampled \
             contested decision in ten (a counted sample) and the rule the other contested ones (the \
             rule arm). Every trial runs through the crate's `Trial` (`observe_paired` / \
             `observe_live`); no z statistic is computed outside it. Sample flags are drawn from the \
             trial's PRF stream at the sampler's rate {flags}.\n"
        );
        let mut models: Vec<Model> = self.cells.iter().map(|c| c.model).collect();
        models.extend(self.epochs.iter().map(|e| e.model));
        models.dedup();
        let mut dists: Vec<Dist> = models.iter().map(|m| m.dist).collect();
        dists.dedup();
        for d in Dist::ALL.into_iter().filter(|d| dists.contains(d)) {
            let _ = writeln!(o, "- `{}`: {}", d.name(), d.definition());
        }
        if let Some(m) = models.first() {
            let _ = writeln!(
                o,
                "- Contested share of decisions: {}%; effect added to policy-arm values: {}",
                m.contest_pct, m.effect
            );
        }
    }

    fn trial_table(&self, o: &mut String) {
        let _ = writeln!(o, "\n## Per-trial results (measured)\n");
        let _ = writeln!(
            o,
            "| mode | dist | ordinal (adopt z) | trials | adopted | adoption rate | 95% Wilson interval | stopped worse | not adopted | of which deadline | mean n at verdict |"
        );
        let _ = writeln!(o, "|---|---|---|---:|---:|---:|---|---:|---:|---:|---:|");
        for c in &self.cells {
            let t = &c.tally;
            let (lo, hi) = wilson(t.adopted, t.trials);
            let _ = writeln!(
                o,
                "| {} | {} | {} ({}) | {} | {} | {} | [{}, {}] | {} | {} | {} | {:.1} |",
                c.model.mode.name(),
                c.model.dist.name(),
                c.ordinal,
                z_of(c.ordinal),
                t.trials,
                t.adopted,
                pct(rate(t.adopted, t.trials)),
                pct(lo),
                pct(hi),
                t.stopped,
                t.not_adopted,
                t.expired,
                rate(t.sum_n, t.trials),
            );
        }
    }

    fn epoch_table(&self, o: &mut String) {
        if self.epochs.is_empty() {
            return;
        }
        let _ = writeln!(o, "\n## Per point per epoch (measured)\n");
        let (trial, event) = match self.effect() {
            None => ("a null trial", "at least one false adoption"),
            Some(x) if x > 0 => (
                "a trial (policy arm better)",
                "at least one (true) adoption",
            ),
            Some(_) => (
                "a trial (policy arm worse)",
                "at least one harmful (false) adoption",
            ),
        };
        let _ = writeln!(
            o,
            "Each epoch takes slots from a fresh epoch of the crate's `TrialBudget` until it refuses \
             (4 slots, thresholds {}) and runs {trial} in each. An epoch stops at its first \
             adoption, since the event \"{event}\" has then happened.\n",
            (0..T_MAX_TRIALS_PER_EPOCH).map(z_of).collect::<Vec<_>>().join(", ")
        );
        let _ = writeln!(
            o,
            "| mode | dist | epochs | epochs with >= 1 adoption | rate per point per epoch | 95% Wilson interval | trials run | derived: 1 - prod(1 - p_k) from the per-trial table |"
        );
        let _ = writeln!(o, "|---|---|---:|---:|---:|---|---:|---:|");
        for e in &self.epochs {
            let t = &e.tally;
            let (lo, hi) = wilson(t.with_adoption, t.epochs);
            let _ = writeln!(
                o,
                "| {} | {} | {} | {} | {} | [{}, {}] | {} | {} |",
                e.model.mode.name(),
                e.model.dist.name(),
                t.epochs,
                t.with_adoption,
                pct(rate(t.with_adoption, t.epochs)),
                pct(lo),
                pct(hi),
                t.trials,
                self.ladder_product(&e.model).map_or("n/a".to_string(), pct),
            );
        }
    }

    /// The first non-zero effect among the run's models; `None` for the
    /// null model.
    fn effect(&self) -> Option<i64> {
        self.cells
            .iter()
            .map(|c| c.model.effect)
            .chain(self.epochs.iter().map(|e| e.model.effect))
            .find(|&x| x != 0)
    }

    /// `1 − ∏(1 − p_k)` over ordinals 0..3 for `m`, if all four cells ran.
    fn ladder_product(&self, m: &Model) -> Option<f64> {
        let mut keep = 1.0;
        for k in 0..T_MAX_TRIALS_PER_EPOCH {
            let c = self
                .cells
                .iter()
                .find(|c| c.model == *m && c.ordinal == k)?;
            keep *= 1.0 - rate(c.tally.adopted, c.tally.trials);
        }
        Some(1.0 - keep)
    }

    fn derived(&self, o: &mut String) {
        let (proposals, event) = match self.effect() {
            None => ("null proposals", "at least one false adoption"),
            Some(x) if x > 0 => (
                "better proposals (effect added)",
                "at least one (true) adoption",
            ),
            Some(_) => (
                "worse proposals (effect added)",
                "at least one harmful (false) adoption",
            ),
        };
        let _ = writeln!(o, "\n## Derived: {proposals} for a 50% chance of {event}\n");
        let _ = writeln!(
            o,
            "Derived, not measured: the smallest N, the ceiling of ln(0.5) / ln(1 - p) (at least 1), \
             of independent tries at the measured rate p giving at least a 50% chance of one success, \
             and the same at each end of its 95% Wilson interval (a higher rate gives a smaller N).\n"
        );
        let _ = writeln!(
            o,
            "| basis | mode | dist | measured p | N at p | N at interval [high p, low p] |"
        );
        let _ = writeln!(o, "|---|---|---|---:|---:|---|");
        for c in self.cells.iter().filter(|c| c.ordinal == 0) {
            let t = &c.tally;
            let (lo, hi) = wilson(t.adopted, t.trials);
            let _ = writeln!(
                o,
                "| {proposals}, each a trial at ordinal 0 (z 3.09) | {} | {} | {} | {} | [{}, {}] |",
                c.model.mode.name(),
                c.model.dist.name(),
                pct(rate(t.adopted, t.trials)),
                tries(rate(t.adopted, t.trials)),
                tries(hi),
                tries(lo),
            );
        }
        for e in &self.epochs {
            let t = &e.tally;
            let (lo, hi) = wilson(t.with_adoption, t.epochs);
            let _ = writeln!(
                o,
                "| point-epochs at the full budget of {} trials | {} | {} | {} | {} | [{}, {}] |",
                T_MAX_TRIALS_PER_EPOCH,
                e.model.mode.name(),
                e.model.dist.name(),
                pct(rate(t.with_adoption, t.epochs)),
                tries(rate(t.with_adoption, t.epochs)),
                tries(hi),
                tries(lo),
            );
        }
    }
}

fn analytical(o: &mut String, effect: bool) {
    let z = f64::from(ADOPT_Z_LADDER[0]) / 100.0;
    let _ = writeln!(o, "\n## Analytical reference (not a result of this run)\n");
    let _ = writeln!(
        o,
        "1 - Phi({z:.2}) = {} for one look on one measure under a normal model (computed with the \
         Numerical Recipes `erfcc` fit, fractional error below 1.2e-7). The Trial instead adopts at \
         any of 7 looks (n = 64 ... 4,096) and needs both measures; compare the ordinal 0 paired rows \
         above with this figure. The design text's estimates for one null trial are about 0.4% \
         (Fable, central), at most about 0.7% (Fable, union bound over 7 looks) and about 0.45% (Gemini).",
        pct(normal_upper_tail(z))
    );
    if effect {
        let _ = writeln!(
            o,
            "\nThese figures are for the null model. This run adds a real effect, so its rates are \
             not comparable with them."
        );
    }
}

/// Every (mode, dist) pair, in report order.
pub fn all_pairs() -> impl Iterator<Item = (Mode, Dist)> {
    Mode::ALL
        .into_iter()
        .flat_map(|m| Dist::ALL.into_iter().map(move |d| (m, d)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_tail_reference_points() {
        assert!((normal_upper_tail(0.0) - 0.5).abs() < 1e-7);
        assert!((normal_upper_tail(1.959_963_984_540_054) - 0.025).abs() < 1e-8);
        // Printed normal tables give 1.0008e-3 at 3.09 (five digits).
        assert!((normal_upper_tail(3.09) / 0.001_000_8 - 1.0).abs() < 1e-4);
        assert!((normal_upper_tail(-1.0) - 0.841_344_746).abs() < 1e-7);
    }

    #[test]
    fn wilson_contains_rate_and_narrows() {
        let (lo, hi) = wilson(10, 1_000);
        assert!(lo < 0.01 && 0.01 < hi);
        let (lo2, hi2) = wilson(100, 10_000);
        assert!(hi2 - lo2 < hi - lo);
        assert_eq!(wilson(0, 0), (0.0, 1.0));
        assert!(wilson(0, 100).0 < 1e-12);
    }

    #[test]
    fn tries_for_half_matches_known_value() {
        // 0.4% gives about 173 (the design text's figure).
        // ln(0.5)/ln(0.996) = 172.94, so the smallest N is 173.
        assert_eq!(tries_for_half(0.004), Some(173));
        assert_eq!(tries_for_half(0.5), Some(1));
        assert_eq!(tries_for_half(0.3), Some(2));
        assert_eq!(tries_for_half(1.0), Some(1));
        assert_eq!(tries_for_half(0.0), None);
        assert_eq!(tries(0.0), "n/a (rate 0)");
        assert_eq!(tries(1.0), "1 (rate 1)");
        assert_eq!(tries(0.004), "173");
    }

    #[test]
    fn tries_for_half_tiny_rates_are_huge() {
        // 1 - 1e-18 rounds to 1.0, so the old ln(1 - p) form gave Some(1).
        let t = tries_for_half(1e-18).unwrap_or(0);
        assert!(t > 1_000_000_000_000_000, "{t}");
        assert!(tries_for_half(2f64.powi(-54)).unwrap_or(0) > 1 << 50);
        // Below about 4e-20 the quotient exceeds u64::MAX and saturates.
        assert_eq!(tries_for_half(1e-30), Some(u64::MAX));
        assert_eq!(tries_for_half(f64::MIN_POSITIVE), Some(u64::MAX));
    }

    #[test]
    fn wilson_ends_are_exact_at_zero_and_all() {
        for n in [1, 2, 10, 1_000, 10_000, 1_000_000] {
            assert_eq!(wilson(0, n).0, 0.0, "n = {n}");
            assert_eq!(tries(wilson(0, n).0), "n/a (rate 0)", "n = {n}");
            assert_eq!(wilson(n, n).1, 1.0, "n = {n}");
            assert!(wilson(0, n).1 > 0.0 && wilson(n, n).0 < 1.0, "n = {n}");
        }
    }
}
