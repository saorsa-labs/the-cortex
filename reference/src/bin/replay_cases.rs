//! Test, not a proof. Replays `dump_cases` text through `band_core::band_pick`
//! and checks every output field. The scores are the ones the reference already
//! computed.

use band_core::{band_pick, Candidate, Scorer};
use std::io::Read;

struct Table {
    scores: Vec<i64>,
}

impl Scorer<usize> for Table {
    fn score(&self, features: usize) -> i64 {
        self.scores.get(features).copied().unwrap_or(0)
    }
}

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

fn parse_i64(text: &str, what: &str) -> i64 {
    text.parse().unwrap_or_else(|_| fail(&format!("bad {what}")))
}

fn parse_index(text: &str) -> Option<usize> {
    let value = parse_i64(text, "index");
    if value < 0 {
        None
    } else {
        Some(value as usize)
    }
}

fn main() {
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .unwrap_or_else(|_| fail("could not read stdin"));
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    let mut cursor = 0usize;
    let mut compared = 0u64;
    while cursor < lines.len() {
        let header: Vec<&str> = lines[cursor].split_whitespace().collect();
        cursor += 1;
        if header.len() != 3 {
            fail(&format!("bad header at case {compared}"));
        }
        let margin = parse_i64(header[0], "margin");
        let has_policy: u8 = header[1]
            .parse()
            .unwrap_or_else(|_| fail("bad policy flag"));
        let n: usize = header[2].parse().unwrap_or_else(|_| fail("bad count"));
        if cursor + n + 1 > lines.len() {
            fail(&format!("truncated case {compared}"));
        }
        let mut cands = Vec::with_capacity(n);
        let mut rule_scores = Vec::with_capacity(n);
        let mut policy_scores = Vec::with_capacity(n);
        for index in 0..n {
            let cols: Vec<&str> = lines[cursor + index].split_whitespace().collect();
            if cols.len() != 3 {
                fail(&format!("bad candidate at case {compared}"));
            }
            let id: u32 = cols[0].parse().unwrap_or_else(|_| fail("bad id"));
            rule_scores.push(parse_i64(cols[1], "rule score"));
            policy_scores.push(parse_i64(cols[2], "policy score"));
            cands.push(Candidate { id, features: index });
        }
        cursor += n;
        let out_cols: Vec<&str> = lines[cursor].split_whitespace().collect();
        cursor += 1;
        if out_cols.len() != 5 {
            fail(&format!("bad outcome at case {compared}"));
        }
        let rule = Table { scores: rule_scores };
        let pol = Table { scores: policy_scores };
        let got = if has_policy == 0 {
            band_pick(&rule, None::<&Table>, &cands, margin)
        } else {
            band_pick(&rule, Some(&pol), &cands, margin)
        };
        let exp_chosen = parse_index(out_cols[0]);
        let exp_rule = parse_index(out_cols[1]);
        let exp_best = parse_i64(out_cols[2], "best");
        let exp_chosen_score = parse_i64(out_cols[3], "chosen score");
        let exp_eligible: usize = out_cols[4]
            .parse()
            .unwrap_or_else(|_| fail("bad eligible"));
        if got.chosen != exp_chosen
            || got.rule_choice != exp_rule
            || got.rule_best_score != exp_best
            || got.chosen_rule_score != exp_chosen_score
            || got.eligible != exp_eligible
        {
            fail(&format!("mismatch at case {compared}"));
        }
        compared += 1;
    }
    println!("compared {compared}");
}
