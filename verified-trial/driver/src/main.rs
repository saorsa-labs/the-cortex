//! Differential driver, not a proof.
//!
//! Reads the same lines as `lake exe twdiff`: each line is a stream of paired
//! samples, typical then total. Prints the trial verdict and the watch
//! outcome with the count at which the step stopped updating.

use std::io::{self, Read};
use trial_watch::{PairedStats, Period, PeriodOutcome, Sums, Trial, Verdict};

fn verdict_name(v: Option<Verdict>) -> &'static str {
    match v {
        None => "none",
        Some(Verdict::Adopted) => "adopted",
        Some(Verdict::Stopped) => "stopped",
        Some(Verdict::Rejected) => "rejected",
    }
}

fn outcome_name(o: PeriodOutcome) -> &'static str {
    match o {
        PeriodOutcome::Running => "running",
        PeriodOutcome::Removed => "removed",
        PeriodOutcome::PeriodEnd => "periodEnd",
    }
}

fn fresh_stats() -> PairedStats {
    PairedStats {
        typical: Sums::empty(),
        total: Sums::empty(),
    }
}

fn report(xs: &[(i64, i64)]) -> String {
    let mut trial = Trial {
        stats: fresh_stats(),
        verdict: None,
    };
    let mut period = Period {
        stats: fresh_stats(),
        outcome: PeriodOutcome::Running,
    };
    for (typical, total) in xs {
        trial.step(*typical, *total);
        period.step(*typical, *total);
    }
    format!(
        "trial {} {} period {} {}",
        verdict_name(trial.verdict),
        trial.stats.typical.n,
        outcome_name(period.outcome),
        period.stats.typical.n
    )
}

fn parse_line(line: &str) -> Result<Vec<(i64, i64)>, String> {
    let nums: Result<Vec<i64>, _> = line.split_whitespace().map(|t| t.parse::<i64>()).collect();
    let nums = nums.map_err(|e| e.to_string())?;
    if nums.len() % 2 != 0 {
        return Err("a stream needs an even number of integers".to_string());
    }
    Ok(nums.chunks(2).map(|p| (p[0], p[1])).collect())
}

fn main() {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).expect("read stdin");
    let mut n = 0usize;
    for line in text.lines() {
        if line.split_whitespace().next().is_none() {
            continue;
        }
        let xs = parse_line(line).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1);
        });
        println!("{}", report(&xs));
        n += 1;
    }
    if n == 0 {
        eprintln!("no streams");
        std::process::exit(1);
    }
}
