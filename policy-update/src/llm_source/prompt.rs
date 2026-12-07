//! The canonical prompt (spec §7, "Input is integers only").
//!
//! # No free-text path
//!
//! [`PromptInput`] holds integers and fieldless enums only: the decision
//! point, the current table as 44 integers, capped per-level histograms and
//! coarse past verdict counts. It has no `String`, `Vec<u8>`, `&str` or other
//! byte field, so nothing a peer sends (ids, names, log lines) can reach the
//! prompt. [`CanonicalPrompt::build`] renders a fixed template in which every
//! variable part is a decimal integer. The test
//! `prompt_input_fields_are_integers_only` destructures every field with
//! its type spelled out, so adding a field, or changing one to a text type,
//! breaks that test at compile time.
//!
//! The rendering is deterministic, and its hash, [`prompt_hash`], is
//! `hash_domain("cortex-llm-prompt-v1", prompt bytes)`. It goes into the
//! proposal's origin for audit only.

use policy_poc::QUANT;

use crate::checker::{MAX_STEP, MAX_TIE_STEP};
use crate::hash::{hash_domain, Hash32};
use crate::steps44::{Steps44, STEPS44_LEN};

/// Domain of [`prompt_hash`].
pub const PROMPT_DOMAIN: &[u8] = b"cortex-llm-prompt-v1";
/// Cap applied to every histogram count and verdict count when rendered.
pub const COUNT_CAP: u32 = 65_535;

/// How often each feature level was seen, per feature (16 rtt levels, 8 for
/// each other feature). Counts above [`COUNT_CAP`] render as the cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LevelHistograms {
    /// Counts per rtt level.
    pub rtt: [u32; 16],
    /// Counts per loss level.
    pub loss: [u32; 8],
    /// Counts per delivery level.
    pub delivery: [u32; 8],
    /// Counts per age level.
    pub age: [u32; 8],
    /// Counts per balance level.
    pub balance: [u32; 8],
}

/// A coarse past trial verdict (spec §8, "Coarse feedback only").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Verdict {
    /// The Trial stopped the candidate as worse.
    StoppedWorse,
    /// The Trial ended without adoption.
    NotAdopted,
    /// The candidate was adopted.
    Adopted,
}

impl Verdict {
    /// Every verdict, in render order.
    pub const ALL: [Verdict; 3] = [Verdict::StoppedWorse, Verdict::NotAdopted, Verdict::Adopted];

    /// Fixed label used in the prompt template.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Verdict::StoppedWorse => "stopped_worse",
            Verdict::NotAdopted => "not_adopted",
            Verdict::Adopted => "adopted",
        }
    }
}

/// Counts of past verdicts on this decision point. Counts above
/// [`COUNT_CAP`] render as the cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VerdictCounts {
    /// Indexed by the position of the verdict in [`Verdict::ALL`].
    pub counts: [u32; 3],
}

impl VerdictCounts {
    /// The count for `v`.
    #[must_use]
    pub const fn get(&self, v: Verdict) -> u32 {
        self.counts[v as usize]
    }

    /// Add one `v` (saturating).
    pub fn add(&mut self, v: Verdict) {
        let c = &mut self.counts[v as usize];
        *c = c.saturating_add(1);
    }
}

/// Everything the prompt may contain. Integers only, by construction (see
/// the module docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PromptInput {
    /// The decision point.
    pub point: u16,
    /// The current table: base, then 43 steps.
    pub table: [i64; STEPS44_LEN],
    /// Per-level histograms.
    pub histograms: LevelHistograms,
    /// Past verdict counts.
    pub verdicts: VerdictCounts,
}

impl PromptInput {
    /// The input for `table` at `point`.
    #[must_use]
    pub fn new(
        point: u16,
        table: &Steps44,
        histograms: LevelHistograms,
        verdicts: VerdictCounts,
    ) -> Self {
        let mut body = [0i64; STEPS44_LEN];
        for (dst, src) in body.iter_mut().zip(table.to_body()) {
            *dst = src;
        }
        Self {
            point,
            table: body,
            histograms,
            verdicts,
        }
    }
}

/// The rendered prompt bytes. Built only by [`CanonicalPrompt::build`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalPrompt {
    bytes: Vec<u8>,
}

impl CanonicalPrompt {
    /// Render `input` into the fixed template (ASCII, `\n` line ends).
    #[must_use]
    pub fn build(input: &PromptInput) -> Self {
        let mut s = String::with_capacity(2048);
        s.push_str(HEADER);
        s.push_str(&format!(
            "Constraints: rtt and loss steps <= 0; delivery steps >= 0; \
             rtt, loss and delivery steps are multiples of {QUANT} with |step| <= {MAX_STEP}; \
             age and balance steps have |step| <= {MAX_TIE_STEP} and a combined spread below {QUANT}. \
             Out-of-range values are repaired before submission, and the base (index 0) is always set to 0.\n"
        ));
        s.push_str("--- data ---\n");
        s.push_str(&format!("point: {}\n", input.point));
        push_list(&mut s, "table", input.table.iter().copied());
        let h = &input.histograms;
        push_counts(&mut s, "hist rtt", &h.rtt);
        push_counts(&mut s, "hist loss", &h.loss);
        push_counts(&mut s, "hist delivery", &h.delivery);
        push_counts(&mut s, "hist age", &h.age);
        push_counts(&mut s, "hist balance", &h.balance);
        s.push_str("verdicts:");
        for v in Verdict::ALL {
            let c = input.verdicts.get(v).min(COUNT_CAP);
            s.push_str(&format!(" {}={c}", v.label()));
        }
        s.push_str("\n--- end ---\n");
        Self {
            bytes: s.into_bytes(),
        }
    }

    /// The prompt bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// `hash_domain("cortex-llm-prompt-v1", prompt bytes)`.
#[must_use]
pub fn prompt_hash(prompt: &CanonicalPrompt) -> Hash32 {
    hash_domain(PROMPT_DOMAIN, prompt.as_bytes())
}

/// Fixed lines. None starts with `TABLE:` or `EDIT:`, so a model that echoes
/// the prompt does not produce a directive line.
const HEADER: &str = "cortex policy prompt v1\n\
Propose a points table for one decision point. All data below are integers.\n\
Reply with exactly one directive line, in one of two forms:\n\
- full table: the word TABLE, a colon, then 44 comma-separated integers \
(base, 15 rtt steps, 7 loss, 7 delivery, 7 age, 7 balance)\n\
- edit: the word EDIT, a colon, then index=value pairs separated by commas \
(indices 0 to 43; other cells keep their current value)\n";

fn push_list(s: &mut String, label: &str, values: impl Iterator<Item = i64>) {
    s.push_str(label);
    s.push(':');
    for (i, v) in values.enumerate() {
        s.push(if i == 0 { ' ' } else { ',' });
        s.push_str(&v.to_string());
    }
    s.push('\n');
}

fn push_counts(s: &mut String, label: &str, counts: &[u32]) {
    push_list(
        s,
        label,
        counts.iter().map(|c| i64::from((*c).min(COUNT_CAP))),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn sample_input() -> PromptInput {
        let mut verdicts = VerdictCounts::default();
        verdicts.add(Verdict::StoppedWorse);
        verdicts.add(Verdict::Adopted);
        verdicts.add(Verdict::Adopted);
        let mut h = LevelHistograms::default();
        for (i, c) in h.rtt.iter_mut().enumerate() {
            *c = i as u32 * 10;
        }
        h.loss[0] = 70_000; // capped to 65535 when rendered
        h.delivery[7] = 5;
        h.age[3] = 1;
        h.balance[1] = 2;
        PromptInput::new(3, &Steps44::fixed_rule(), h, verdicts)
    }

    /// Byte-exact pin of the template for a fixed input.
    #[test]
    fn pinned_render() {
        // The fixed rule written as a table (base, 15 rtt, 7 loss, 7
        // delivery, 7 age, 7 balance), as `PointsTable::from_scorer` gives it.
        let table = "-20000,\
-1500,-1500,-1500,-1500,-1500,-1500,-1500,-1500,-1500,-1500,-1500,-1500,-1500,-1500,-1500,\
-1200,-1200,-1200,-1200,-1200,-1200,-1200,\
5000,11000,1000,1000,800,600,600,\
0,0,0,0,0,0,0,\
8,8,8,8,8,8,8";
        let expected = format!(
            "cortex policy prompt v1\n\
Propose a points table for one decision point. All data below are integers.\n\
Reply with exactly one directive line, in one of two forms:\n\
- full table: the word TABLE, a colon, then 44 comma-separated integers (base, 15 rtt steps, 7 loss, 7 delivery, 7 age, 7 balance)\n\
- edit: the word EDIT, a colon, then index=value pairs separated by commas (indices 0 to 43; other cells keep their current value)\n\
Constraints: rtt and loss steps <= 0; delivery steps >= 0; rtt, loss and delivery steps are multiples of 100 with |step| <= 20000; age and balance steps have |step| <= 16 and a combined spread below 100. Out-of-range values are repaired before submission, and the base (index 0) is always set to 0.\n\
--- data ---\n\
point: 3\n\
table: {}\n\
hist rtt: 0,10,20,30,40,50,60,70,80,90,100,110,120,130,140,150\n\
hist loss: 65535,0,0,0,0,0,0,0\n\
hist delivery: 0,0,0,0,0,0,0,5\n\
hist age: 0,0,0,1,0,0,0,0\n\
hist balance: 0,2,0,0,0,0,0,0\n\
verdicts: stopped_worse=1 not_adopted=0 adopted=2\n\
--- end ---\n",
            table
        );
        let got = CanonicalPrompt::build(&sample_input());
        assert_eq!(
            String::from_utf8(got.as_bytes().to_vec()).unwrap(),
            expected
        );
        assert!(got.as_bytes().is_ascii());
    }

    #[test]
    fn deterministic() {
        let a = CanonicalPrompt::build(&sample_input());
        let b = CanonicalPrompt::build(&sample_input());
        assert_eq!(a, b);
        assert_eq!(prompt_hash(&a), prompt_hash(&b));
    }

    #[test]
    fn hash_changes_when_any_integer_changes() {
        // Start every count below the cap, so a bump of any of them shows.
        let mut base = sample_input();
        base.histograms.loss[0] = 100;
        let h0 = prompt_hash(&CanonicalPrompt::build(&base));
        let mut variants = Vec::new();
        let mut v = base;
        v.point += 1;
        variants.push(v);
        for i in 0..STEPS44_LEN {
            let mut v = base;
            v.table[i] += 1;
            variants.push(v);
        }
        // Every histogram count.
        let n = 16 + 8 + 8 + 8 + 8;
        for i in 0..n {
            let mut v = base;
            bump_hist(&mut v.histograms, i);
            variants.push(v);
        }
        for k in 0..3 {
            let mut v = base;
            v.verdicts.counts[k] += 1;
            variants.push(v);
        }
        let mut seen = std::collections::BTreeSet::new();
        seen.insert(h0);
        for v in &variants {
            assert!(seen.insert(prompt_hash(&CanonicalPrompt::build(v))));
        }
        assert_eq!(seen.len(), 1 + 1 + STEPS44_LEN + n + 3);
    }

    /// Increment the `i`-th histogram count.
    fn bump_hist(h: &mut LevelHistograms, i: usize) {
        let mut slots: Vec<&mut u32> = h
            .rtt
            .iter_mut()
            .chain(h.loss.iter_mut())
            .chain(h.delivery.iter_mut())
            .chain(h.age.iter_mut())
            .chain(h.balance.iter_mut())
            .collect();
        assert_eq!(slots.len(), 48);
        *slots[i] += 1;
    }

    #[test]
    fn counts_above_the_cap_render_the_same() {
        let mut a = sample_input();
        let mut b = sample_input();
        a.histograms.age[0] = COUNT_CAP + 1;
        b.histograms.age[0] = u32::MAX;
        a.verdicts.counts[1] = COUNT_CAP;
        b.verdicts.counts[1] = u32::MAX;
        assert_eq!(CanonicalPrompt::build(&a), CanonicalPrompt::build(&b));
    }

    /// The no-free-text test. Every field is destructured with its type
    /// written out and no `..`: adding a field, or changing any field to a
    /// `String`, `Vec<u8>` or other byte type, stops this from compiling.
    #[test]
    fn prompt_input_fields_are_integers_only() {
        let PromptInput {
            point,
            table,
            histograms,
            verdicts,
        } = sample_input();
        let _: u16 = point;
        let _: [i64; STEPS44_LEN] = table;
        let LevelHistograms {
            rtt,
            loss,
            delivery,
            age,
            balance,
        } = histograms;
        let _: [u32; 16] = rtt;
        let _: [[u32; 8]; 4] = [loss, delivery, age, balance];
        let VerdictCounts { counts } = verdicts;
        let _: [u32; 3] = counts;
        // Verdict is fieldless: its labels are fixed strings.
        let labels: Vec<&str> = Verdict::ALL.iter().map(|v| v.label()).collect();
        assert_eq!(labels, ["stopped_worse", "not_adopted", "adopted"]);
    }

    #[test]
    fn no_template_line_is_a_directive() {
        let p = CanonicalPrompt::build(&sample_input());
        let text = std::str::from_utf8(p.as_bytes()).unwrap();
        for line in text.lines() {
            let t = line.trim();
            assert!(
                !t.starts_with("TABLE:") && !t.starts_with("EDIT:"),
                "{line}"
            );
        }
    }
}
