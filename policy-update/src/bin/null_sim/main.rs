//! Null-proposal simulation: how often does the crate's Trial adopt a
//! policy that has no real effect?
//!
//! ```text
//! null_sim --preset [--seed S] [--threads T]
//! null_sim [--trials N] [--seed S] [--mode paired|live] [--dist uniform|heavy|timeouts]
//!          [--ladder-ordinal 0..3] [--epochs E] [--effect X] [--contest-pct P] [--threads T]
//! ```
//!
//! Writes a Markdown report to stdout and progress to stderr. Every trial
//! runs through `cortex_policy_update::trial::Trial`; see [`sim`]. Floats
//! are used only in [`report`], for rates and intervals. The results are
//! measurements of this harness under its null model, not proofs.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

mod dist;
mod report;
mod sim;

use std::process::ExitCode;

use dist::Dist;
use report::{all_pairs, Cell, EpochRun, Report};
use sim::{Mode, Model, SimError};

/// Preset: trials per cell. Ordinal 0 on copies is the headline cell.
const PRESET_TRIALS_PAIRED_0: u64 = 200_000;
/// Preset: trials per cell for paired ordinals 1..3.
const PRESET_TRIALS_PAIRED: u64 = 50_000;
/// Preset: trials per cell for live mode, every ordinal.
const PRESET_TRIALS_LIVE: u64 = 20_000;
/// Preset: epochs per (mode, dist), paired.
const PRESET_EPOCHS_PAIRED: u64 = 50_000;
/// Preset: epochs per (mode, dist), live.
const PRESET_EPOCHS_LIVE: u64 = 10_000;
/// Preset default seed.
const PRESET_SEED: u64 = 20_261_207;

const USAGE: &str = "usage: null_sim --preset [--seed S] [--threads T]\n       \
null_sim [--trials N] [--seed S] [--mode paired|live] [--dist uniform|heavy|timeouts] \
[--ladder-ordinal 0..3] [--epochs E] [--effect X] [--contest-pct 1..100] [--threads T]";

#[derive(Debug, Clone, PartialEq, Eq)]
struct Args {
    preset: bool,
    trials: u64,
    seed: Option<u64>,
    mode: Mode,
    dist: Dist,
    ordinal: u8,
    epochs: u64,
    effect: i64,
    contest_pct: u32,
    threads: Option<usize>,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            preset: false,
            trials: 10_000,
            seed: None,
            mode: Mode::Paired,
            dist: Dist::Uniform,
            ordinal: 0,
            epochs: 0,
            effect: 0,
            contest_pct: 100,
            threads: None,
        }
    }
}

/// Flags the preset fixes; giving one with `--preset` is refused so the
/// report's echoed command line cannot misstate what ran.
const PRESET_FIXED: [&str; 7] = [
    "--trials",
    "--mode",
    "--dist",
    "--ladder-ordinal",
    "--epochs",
    "--effect",
    "--contest-pct",
];

fn num<T: std::str::FromStr>(flag: &str, v: Option<&String>) -> Result<T, String> {
    v.and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("{flag} needs a number"))
}

fn parse_args(argv: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = argv.iter();
    // A flag that the preset fixes, if one was given.
    let mut single_run_flag: Option<&str> = None;
    while let Some(flag) = it.next() {
        if PRESET_FIXED.contains(&flag.as_str()) {
            single_run_flag.get_or_insert(flag);
        }
        match flag.as_str() {
            "--preset" => a.preset = true,
            "--trials" => a.trials = num(flag, it.next())?,
            "--seed" => a.seed = Some(num(flag, it.next())?),
            "--epochs" => a.epochs = num(flag, it.next())?,
            "--effect" => a.effect = num(flag, it.next())?,
            "--contest-pct" => a.contest_pct = num(flag, it.next())?,
            "--threads" => a.threads = Some(num(flag, it.next())?),
            "--ladder-ordinal" => a.ordinal = num(flag, it.next())?,
            "--mode" => {
                a.mode = it
                    .next()
                    .and_then(|s| Mode::parse(s))
                    .ok_or("--mode needs paired or live")?;
            }
            "--dist" => {
                a.dist = it
                    .next()
                    .and_then(|s| Dist::parse(s))
                    .ok_or("--dist needs uniform, heavy or timeouts")?;
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if let (true, Some(f)) = (a.preset, single_run_flag) {
        return Err(format!(
            "--preset fixes its own runs and cannot be combined with {f} (only --seed and --threads)"
        ));
    }
    if a.ordinal >= cortex_policy_update::budget::T_MAX_TRIALS_PER_EPOCH {
        return Err("--ladder-ordinal must be 0..3".into());
    }
    if !(1..=100).contains(&a.contest_pct) {
        return Err("--contest-pct must be 1..100".into());
    }
    Ok(a)
}

fn threads(a: &Args) -> usize {
    a.threads.unwrap_or_else(|| {
        std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
    })
}

fn cell(m: Model, k: u8, trials: u64, seed: u64, th: usize) -> Result<Cell, SimError> {
    eprintln!(
        "cell {} {} ordinal {k}: {trials} trials",
        m.mode.name(),
        m.dist.name()
    );
    let tally = sim::run_cell(&m, k, trials, seed, th)?;
    Ok(Cell {
        model: m,
        ordinal: k,
        tally,
    })
}

fn epochs(m: Model, n: u64, seed: u64, th: usize) -> Result<EpochRun, SimError> {
    eprintln!("epochs {} {}: {n} epochs", m.mode.name(), m.dist.name());
    let tally = sim::run_epochs(&m, n, seed, th)?;
    Ok(EpochRun { model: m, tally })
}

fn preset_trials(mode: Mode, k: u8) -> u64 {
    match (mode, k) {
        (Mode::Paired, 0) => PRESET_TRIALS_PAIRED_0,
        (Mode::Paired, _) => PRESET_TRIALS_PAIRED,
        (Mode::Live, _) => PRESET_TRIALS_LIVE,
    }
}

fn preset_epochs(mode: Mode) -> u64 {
    match mode {
        Mode::Paired => PRESET_EPOCHS_PAIRED,
        Mode::Live => PRESET_EPOCHS_LIVE,
    }
}

fn run(a: &Args, command: String) -> Result<Report, SimError> {
    let th = threads(a);
    let seed = a.seed.unwrap_or(if a.preset { PRESET_SEED } else { 1 });
    let mut r = Report {
        command,
        seed,
        cells: vec![],
        epochs: vec![],
    };
    if a.preset {
        for (mode, dist) in all_pairs() {
            let m = Model {
                mode,
                dist,
                effect: 0,
                contest_pct: 100,
            };
            for k in 0..cortex_policy_update::budget::T_MAX_TRIALS_PER_EPOCH {
                r.cells.push(cell(m, k, preset_trials(mode, k), seed, th)?);
            }
            r.epochs.push(epochs(m, preset_epochs(mode), seed, th)?);
        }
    } else {
        let m = Model {
            mode: a.mode,
            dist: a.dist,
            effect: a.effect,
            contest_pct: a.contest_pct,
        };
        r.cells.push(cell(m, a.ordinal, a.trials, seed, th)?);
        if a.epochs > 0 {
            r.epochs.push(epochs(m, a.epochs, seed, th)?);
        }
    }
    Ok(r)
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let a = match parse_args(&argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&a, argv.join(" ")) {
        Ok(r) => {
            print!("{}", r.render());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("null_sim failed: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cortex_policy_update::Verdict;

    fn model(mode: Mode, dist: Dist, effect: i64) -> Model {
        Model {
            mode,
            dist,
            effect,
            contest_pct: 100,
        }
    }

    fn args(s: &str) -> Result<Args, String> {
        let v: Vec<String> = s.split_whitespace().map(String::from).collect();
        parse_args(&v)
    }

    #[test]
    fn parses_flags_and_refuses_bad_ones() {
        let a = args("--trials 5 --seed 9 --mode live --dist heavy --ladder-ordinal 3 --epochs 2")
            .unwrap();
        assert_eq!(
            (a.trials, a.seed, a.mode, a.dist, a.ordinal, a.epochs),
            (5, Some(9), Mode::Live, Dist::Heavy, 3, 2)
        );
        assert!(args("--preset").unwrap().preset);
        assert!(args("--seed 3 --preset --threads 2").unwrap().preset);
        for bad in [
            "--preset --trials 5",
            "--mode live --preset",
            "--preset --dist heavy",
            "--preset --ladder-ordinal 1",
            "--preset --epochs 2",
            "--preset --effect 0",
            "--preset --contest-pct 50",
            "--ladder-ordinal 4",
            "--mode both",
            "--dist cauchy",
            "--trials",
            "--trials x",
            "--contest-pct 0",
            "--frobnicate",
        ] {
            assert!(args(bad).is_err(), "{bad}");
        }
    }

    /// The same seed gives the same counts at the thread counts tried; a
    /// different seed gives different counts.
    #[test]
    fn deterministic_for_a_seed() {
        let m = model(Mode::Paired, Dist::Timeouts, 0);
        let a = sim::run_cell(&m, 0, 300, 7, 1).unwrap();
        let b = sim::run_cell(&m, 0, 300, 7, 5).unwrap();
        let c = sim::run_cell(&m, 0, 300, 8, 3).unwrap();
        assert_eq!(a, b);
        assert_ne!(a, c);
        let l = model(Mode::Live, Dist::Heavy, 2_000);
        assert_eq!(
            sim::run_cell(&l, 1, 200, 7, 1).unwrap(),
            sim::run_cell(&l, 1, 200, 7, 4).unwrap()
        );
        let e = sim::run_epochs(&m, 40, 7, 1).unwrap();
        assert_eq!(e, sim::run_epochs(&m, 40, 7, 3).unwrap());
        assert_eq!(e.epochs, 40);
        assert!(e.trials >= 40 && e.trials <= 160);
    }

    /// Sanity: the harness detects a policy with a large real effect, in
    /// both modes and at the strictest ladder threshold.
    #[test]
    fn large_effect_is_adopted() {
        for mode in Mode::ALL {
            for dist in Dist::ALL {
                let m = model(mode, dist, 20_000);
                let t = sim::run_cell(&m, 3, 2_000, 11, 8).unwrap();
                assert!(t.adopted * 100 >= t.trials * 95, "{mode:?} {dist:?} {t:?}");
            }
        }
    }

    /// The wording keys on the effect's sign: a null run keeps the null
    /// wording; a positive effect calls adoptions true ones; a negative
    /// effect calls them harmful (false) ones. Neither non-zero run makes a
    /// null-model claim.
    #[test]
    fn report_wording_follows_effect() {
        let render = |effect: i64| {
            let a = args(&format!(
                "--trials 20 --epochs 4 --threads 2 --effect {effect}"
            ))
            .unwrap();
            run(&a, String::new()).unwrap().render()
        };
        let null_claims = [
            "# Null-proposal simulation",
            "## Null model",
            "has no real effect",
            "under the null the outcomes do not depend",
            "a null trial in each",
            "null proposals",
        ];

        let null = render(0);
        assert!(null.starts_with("# Null-proposal simulation of the Trial"));
        assert!(null.contains("so the policy has no real effect"));
        assert!(null.contains("under the null the outcomes do not depend"));
        assert!(null.contains("at least one false adoption"));
        assert!(!null.contains("real effect added"));

        let better = render(500);
        assert!(better.starts_with("# Trial simulation with an added effect"));
        assert!(better.contains("effect of 500"), "{better}");
        assert!(better.contains("policy arm is better than the rule arm by 500"));
        assert!(better.contains("true adoptions, not false ones"));
        assert!(better.contains("independently of the outcomes"));
        assert!(!better.contains("at least one false adoption"));
        assert!(!better.contains("harmful"));

        let worse = render(-500);
        assert!(worse.starts_with("# Trial simulation with an added effect"));
        assert!(worse.contains("effect of -500"), "{worse}");
        assert!(worse.contains("policy arm is worse than the rule arm by 500"));
        assert!(worse.contains("every adoption is a harmful (false) adoption"));
        assert!(worse.contains("at least one harmful (false) adoption"));
        assert!(worse.contains("independently of the outcomes"));
        assert!(!worse.contains("true adoption"));

        for (name, text) in [("better", &better), ("worse", &worse)] {
            for claim in null_claims {
                assert!(!text.contains(claim), "{name}: {claim}");
            }
        }
    }

    /// Loose bound on a small null run: under 5% adopted.
    #[test]
    fn null_rate_small_run_below_five_percent() {
        let m = model(Mode::Paired, Dist::Uniform, 0);
        let t = sim::run_cell(&m, 0, 2_000, 13, 8).unwrap();
        assert_eq!(t.trials, 2_000);
        assert!(t.adopted * 20 < t.trials, "{t:?}");
        assert_eq!(t.adopted + t.stopped + t.not_adopted, t.trials);
        // No real effect: most trials run to the last look.
        assert!(t.not_adopted * 2 > t.trials, "{t:?}");
    }

    /// A low contest rate makes the crate's deadline end live trials before
    /// the last look: 1% contested, one in ten sampled, so about 66
    /// counted samples in 65,536 decisions.
    #[test]
    fn deadline_ends_sparse_trials() {
        let m = Model {
            contest_pct: 1,
            ..model(Mode::Live, Dist::Uniform, 0)
        };
        let t = sim::run_cell(&m, 0, 16, 17, 8).unwrap();
        assert!(t.expired > 0, "{t:?}");
        assert_eq!(t.expired, t.not_adopted, "{t:?}");
        assert!(t.sum_n < 16 * 128, "{t:?}");
        let s = sim::slot(0).unwrap();
        let seed = cortex_policy_update::sha256(b"sparse");
        let (f, expired) = sim::run_trial(&m, s, seed).unwrap();
        assert_eq!(expired, f.verdict == Verdict::NotAdopted);
    }
}
