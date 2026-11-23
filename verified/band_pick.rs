//! Band pick checked by Verus.
//!
//! `Scorer::spec_score` is a pure function of the features. `Scorer::score`
//! returns that value and takes a shared reference. This module does not
//! prove the reference crate's rule or its closures. The `main` below is a
//! test: it compares this function with scores the reference crate already
//! computed. Loops replace iterator adapters; the decision is the reference
//! one (maximum, then the preferred index on a tie, otherwise the least
//! `(id, index)`).

use vstd::prelude::*;

verus! {

pub trait Scorer<F: Copy> {
    spec fn spec_score(&self, features: F) -> int;

    fn score(&self, features: F) -> (s: i64)
        ensures
            s as int == self.spec_score(features),
    ;
}

pub struct Candidate<F> {
    pub id: u32,
    pub features: F,
}

pub open spec fn key_lt(id1: int, i1: int, id2: int, i2: int) -> bool {
    id1 < id2 || (id1 == id2 && i1 < i2)
}

pub open spec fn key_le(id1: int, i1: int, id2: int, i2: int) -> bool {
    id1 < id2 || (id1 == id2 && i1 <= i2)
}

fn collect_scores<F: Copy, S: Scorer<F>>(scorer: &S, cands: &[Candidate<F>]) -> (scores: Vec<i64>)
    ensures
        scores@.len() == cands@.len(),
        forall|j: int|
            0 <= j < cands@.len() ==> scores@[j] as int == scorer.spec_score(cands@[j].features),
{
    let mut scores: Vec<i64> = Vec::new();
    let mut i: usize = 0;
    while i < cands.len()
        invariant
            i <= cands.len(),
            scores@.len() == i as int,
            forall|j: int|
                0 <= j < i as int ==> scores@[j] as int == #[trigger] scorer.spec_score(
                    cands@[j].features,
                ),
        decreases cands.len() - i,
    {
        let s = scorer.score(cands[i].features);
        scores.push(s);
        i = i + 1;
    }
    scores
}

fn all_allowed(n: usize) -> (mask: Vec<bool>)
    ensures
        mask@.len() == n as int,
        forall|j: int| 0 <= j < n as int ==> mask@[j],
{
    let mut mask: Vec<bool> = Vec::new();
    let mut i: usize = 0;
    while i < n
        invariant
            i <= n,
            mask@.len() == i as int,
            forall|j: int| 0 <= j < i as int ==> mask@[j],
        decreases n - i,
    {
        mask.push(true);
        i = i + 1;
    }
    mask
}

pub open spec fn count_ge(scores: Seq<i64>, floor: i64, n: int) -> int
    recommends
        0 <= n <= scores.len(),
    decreases n,
{
    if n <= 0 {
        0
    } else {
        count_ge(scores, floor, n - 1) + if scores[n - 1] >= floor {
            1int
        } else {
            0int
        }
    }
}

fn count_at_least(scores: &[i64], floor: i64) -> (count: usize)
    ensures
        count as int == count_ge(scores@, floor, scores@.len() as int),
        count <= scores.len(),
{
    let mut count: usize = 0;
    let mut i: usize = 0;
    while i < scores.len()
        invariant
            i <= scores.len(),
            count <= i,
            count as int == count_ge(scores@, floor, i as int),
        decreases scores.len() - i,
    {
        if scores[i] >= floor {
            count = count + 1;
        }
        i = i + 1;
    }
    count
}

fn best_index<F: Copy>(
    cands: &[Candidate<F>],
    scores: &[i64],
    allowed: &[bool],
    prefer: Option<usize>,
) -> (idx: Option<usize>)
    requires
        cands.len() == scores.len(),
        scores.len() == allowed.len(),
        match prefer {
            Some(p) => p < cands.len(),
            None => true,
        },
    ensures
        match idx {
            None => forall|j: int| 0 <= j < cands@.len() ==> !allowed@[j],
            Some(i) => {
                &&& 0 <= i < cands.len()
                &&& allowed@[i as int]
                &&& forall|j: int|
                    0 <= j < cands@.len() && allowed@[j] ==> scores@[j] <= scores@[i as int]
                &&& match prefer {
                    Some(p) => {
                        if allowed@[p as int] && scores@[p as int] == scores@[i as int] {
                            i == p
                        } else {
                            &&& !(allowed@[p as int] && scores@[p as int] == scores@[i as int])
                            &&& forall|j: int|
                                0 <= j < cands@.len() && allowed@[j] && scores@[j] == scores@[i as int]
                                    ==> key_le(
                                    cands@[i as int].id as int,
                                    i as int,
                                    cands@[j].id as int,
                                    j,
                                )
                        }
                    },
                    None => forall|j: int|
                        0 <= j < cands@.len() && allowed@[j] && scores@[j] == scores@[i as int]
                            ==> key_le(
                            cands@[i as int].id as int,
                            i as int,
                            cands@[j].id as int,
                            j,
                        ),
                }
            },
        },
{
    let n = cands.len();
    let mut best: Option<i64> = None;
    let mut i: usize = 0;
    while i < n
        invariant
            n == cands.len(),
            cands.len() == scores.len(),
            scores.len() == allowed.len(),
            i <= n,
            match best {
                None => forall|j: int| 0 <= j < i as int ==> !allowed@[j],
                Some(b) => {
                    &&& exists|k: int| 0 <= k < i as int && allowed@[k] && scores@[k] == b
                    &&& forall|j: int| 0 <= j < i as int && allowed@[j] ==> scores@[j] <= b
                },
            },
        decreases n - i,
    {
        if allowed[i] {
            match best {
                None => {
                    best = Some(scores[i]);
                },
                Some(b) => {
                    if scores[i] > b {
                        best = Some(scores[i]);
                    }
                },
            }
        }
        i = i + 1;
    }
    let Some(best_score) = best else {
        return None;
    };
    if let Some(p) = prefer {
        if allowed[p] && scores[p] == best_score {
            return Some(p);
        }
    }
    let mut champ: Option<usize> = None;
    i = 0;
    while i < n
        invariant
            n == cands.len(),
            cands.len() == scores.len(),
            scores.len() == allowed.len(),
            i <= n,
            exists|k: int| 0 <= k < n as int && allowed@[k] && scores@[k] == best_score,
            match champ {
                None => forall|j: int|
                    0 <= j < i as int ==> !(allowed@[j] && scores@[j] == best_score),
                Some(c) => {
                    &&& 0 <= c < i
                    &&& allowed@[c as int]
                    &&& scores@[c as int] == best_score
                    &&& forall|j: int|
                        0 <= j < i as int && allowed@[j] && scores@[j] == best_score ==> key_le(
                            cands@[c as int].id as int,
                            c as int,
                            cands@[j].id as int,
                            j,
                        )
                },
            },
        decreases n - i,
    {
        if allowed[i] && scores[i] == best_score {
            match champ {
                None => {
                    champ = Some(i);
                },
                Some(c) => {
                    if cands[i].id < cands[c].id || (cands[i].id == cands[c].id && i < c) {
                        champ = Some(i);
                    }
                },
            }
        }
        i = i + 1;
    }
    champ
}

pub open spec fn spec_clamp_margin(m: int) -> int {
    if m > 0 {
        m
    } else {
        0
    }
}

pub open spec fn spec_saturating_sub(a: int, b: int) -> int {
    let d = a - b;
    if d < (i64::MIN as int) {
        i64::MIN as int
    } else if d > (i64::MAX as int) {
        i64::MAX as int
    } else {
        d
    }
}

pub open spec fn eligible_prefix<F: Copy, R: Scorer<F>>(
    rule: &R,
    cands: Seq<Candidate<F>>,
    floor: int,
    n: int,
) -> int
    recommends
        0 <= n <= cands.len(),
    decreases n,
{
    if n <= 0 {
        0
    } else {
        eligible_prefix(rule, cands, floor, n - 1) + if rule.spec_score(cands[n - 1].features)
            >= floor {
            1int
        } else {
            0int
        }
    }
}

fn clamp_margin(m: i64) -> (r: i64)
    ensures
        r as int == spec_clamp_margin(m as int),
        r >= 0,
{
    if m > 0 {
        m
    } else {
        0
    }
}

fn saturating_sub(a: i64, b: i64) -> (r: i64)
    ensures
        r as int == spec_saturating_sub(a as int, b as int),
{
    if b >= 0 {
        let t = i64::MIN + b;
        if a >= t {
            a - b
        } else {
            i64::MIN
        }
    } else {
        let t = i64::MAX + b;
        if a <= t {
            a - b
        } else {
            i64::MAX
        }
    }
}

proof fn sat_bounds(a: int, m: int)
    requires
        i64::MIN as int <= a <= i64::MAX as int,
        0 <= m,
    ensures
        a - m <= spec_saturating_sub(a, m),
        spec_saturating_sub(a, m) <= a,
{
}

proof fn count_matches<F: Copy, R: Scorer<F>>(
    rule: &R,
    cands: Seq<Candidate<F>>,
    scores: Seq<i64>,
    floor: i64,
    n: int,
)
    requires
        scores.len() == cands.len(),
        0 <= n <= cands.len(),
        forall|j: int|
            0 <= j < cands.len() ==> scores[j] as int == #[trigger] rule.spec_score(cands[j].features),
    ensures
        count_ge(scores, floor, n) == eligible_prefix(rule, cands, floor as int, n),
    decreases n,
{
    if n > 0 {
        count_matches(rule, cands, scores, floor, n - 1);
    }
}

proof fn eligible_nonneg<F: Copy, R: Scorer<F>>(
    rule: &R,
    cands: Seq<Candidate<F>>,
    floor: int,
    n: int,
)
    requires
        0 <= n <= cands.len(),
    ensures
        eligible_prefix(rule, cands, floor, n) >= 0,
    decreases n,
{
    if n > 0 {
        eligible_nonneg(rule, cands, floor, n - 1);
    }
}

proof fn eligible_at_least_one<F: Copy, R: Scorer<F>>(
    rule: &R,
    cands: Seq<Candidate<F>>,
    floor: int,
    n: int,
    k: int,
)
    requires
        0 <= k < n <= cands.len(),
        rule.spec_score(cands[k].features) >= floor,
    ensures
        eligible_prefix(rule, cands, floor, n) >= 1,
    decreases n - k,
{
    if n == k + 1 {
        eligible_nonneg(rule, cands, floor, n - 1);
        assert(rule.spec_score(cands[k].features) >= floor);
        assert(eligible_prefix(rule, cands, floor, n) == eligible_prefix(rule, cands, floor, n - 1) + 1);
    } else {
        eligible_at_least_one(rule, cands, floor, n - 1, k);
        assert(eligible_prefix(rule, cands, floor, n) == eligible_prefix(rule, cands, floor, n - 1) + (
            if rule.spec_score(cands[n - 1].features) >= floor {
                1int
            } else {
                0int
            }
        ));
    }
}

proof fn key_le_anti(id1: int, i1: int, id2: int, i2: int)
    requires
        key_le(id1, i1, id2, i2),
        key_le(id2, i2, id1, i1),
    ensures
        i1 == i2 && id1 == id2,
{
}

proof fn rule_index_unique<F: Copy, R: Scorer<F>>(rule: &R, cands: Seq<Candidate<F>>, i: int, j: int)
    requires
        0 <= i < cands.len(),
        0 <= j < cands.len(),
        forall|k: int|
            0 <= k < cands.len() ==> rule.spec_score(cands[k].features) <= #[trigger] rule.spec_score(
                cands[i].features,
            ),
        forall|k: int|
            0 <= k < cands.len() ==> rule.spec_score(cands[k].features) <= #[trigger] rule.spec_score(
                cands[j].features,
            ),
        forall|k: int|
            0 <= k < cands.len() && rule.spec_score(cands[k].features) == rule.spec_score(
                cands[i].features,
            ) ==> key_le(cands[i].id as int, i, cands[k].id as int, k),
        forall|k: int|
            0 <= k < cands.len() && rule.spec_score(cands[k].features) == rule.spec_score(
                cands[j].features,
            ) ==> key_le(cands[j].id as int, j, cands[k].id as int, k),
    ensures
        i == j,
{
    assert(rule.spec_score(cands[i].features) == rule.spec_score(cands[j].features));
    assert(key_le(cands[i].id as int, i, cands[j].id as int, j));
    assert(key_le(cands[j].id as int, j, cands[i].id as int, i));
    key_le_anti(cands[i].id as int, i, cands[j].id as int, j);
}

fn band_mask(scores: &[i64], floor: i64) -> (mask: Vec<bool>)
    ensures
        mask@.len() == scores@.len(),
        forall|j: int| 0 <= j < scores@.len() ==> mask@[j] == (scores@[j] >= floor),
{
    let mut mask: Vec<bool> = Vec::new();
    let mut i: usize = 0;
    while i < scores.len()
        invariant
            i <= scores.len(),
            mask@.len() == i as int,
            forall|j: int| 0 <= j < i as int ==> mask@[j] == (scores@[j] >= floor),
        decreases scores.len() - i,
    {
        mask.push(scores[i] >= floor);
        i = i + 1;
    }
    mask
}

fn rule_choice<F: Copy, R: Scorer<F>>(rule: &R, cands: &[Candidate<F>], scores: &[i64]) -> (idx: usize)
    requires
        cands.len() == scores.len(),
        cands.len() > 0,
        forall|j: int|
            0 <= j < cands@.len() ==> scores@[j] as int == #[trigger] rule.spec_score(
                cands@[j].features,
            ),
    ensures
        idx < cands.len(),
        scores@[idx as int] as int == rule.spec_score(cands@[idx as int].features),
        forall|j: int|
            0 <= j < cands@.len() ==> rule.spec_score(cands@[j].features) <= rule.spec_score(
                cands@[idx as int].features,
            ),
        forall|j: int|
            0 <= j < cands@.len() && rule.spec_score(cands@[j].features) == rule.spec_score(
                cands@[idx as int].features,
            ) ==> key_le(cands@[idx as int].id as int, idx as int, cands@[j].id as int, j),
{
    let mask = all_allowed(cands.len());
    let found = best_index(cands, scores, &mask, None);
    proof {
        assert(mask@[0]);
    }
    let idx = found.unwrap();
    proof {
        assert forall|j: int|
            0 <= j < cands@.len() implies rule.spec_score(cands@[j].features) <= rule.spec_score(
            cands@[idx as int].features,
        ) by {
            assert(mask@[j]);
            assert(scores@[j] <= scores@[idx as int]);
        };
        assert forall|j: int|
            0 <= j < cands@.len() && rule.spec_score(cands@[j].features) == rule.spec_score(
                cands@[idx as int].features,
            ) implies key_le(cands@[idx as int].id as int, idx as int, cands@[j].id as int, j) by {
            assert(mask@[j]);
            assert(scores@[j] == scores@[idx as int]);
        };
    }
    idx
}

fn policy_choice<F: Copy, R: Scorer<F>, P: Scorer<F>>(
    rule: &R,
    pol: &P,
    cands: &[Candidate<F>],
    rule_scores: &[i64],
    policy_scores: &[i64],
    floor: i64,
    prefer: usize,
) -> (idx: usize)
    requires
        cands.len() == rule_scores.len(),
        cands.len() == policy_scores.len(),
        cands.len() > 0,
        prefer < cands.len(),
        rule_scores@[prefer as int] >= floor,
        forall|j: int|
            0 <= j < cands@.len() ==> rule_scores@[j] as int == #[trigger] rule.spec_score(
                cands@[j].features,
            ),
        forall|j: int|
            0 <= j < cands@.len() ==> policy_scores@[j] as int == #[trigger] pol.spec_score(
                cands@[j].features,
            ),
    ensures
        idx < cands.len(),
        rule.spec_score(cands@[idx as int].features) >= floor as int,
        forall|j: int|
            0 <= j < cands@.len() && rule.spec_score(cands@[j].features) >= floor as int
                ==> pol.spec_score(cands@[j].features) <= pol.spec_score(cands@[idx as int].features),
        pol.spec_score(cands@[prefer as int].features) == pol.spec_score(cands@[idx as int].features)
            ==> idx == prefer,
        !(pol.spec_score(cands@[prefer as int].features) == pol.spec_score(
            cands@[idx as int].features,
        )) ==> forall|j: int|
            0 <= j < cands@.len() && rule.spec_score(cands@[j].features) >= floor as int
                && pol.spec_score(cands@[j].features) == pol.spec_score(cands@[idx as int].features)
                ==> key_le(cands@[idx as int].id as int, idx as int, cands@[j].id as int, j),
{
    let mask = band_mask(rule_scores, floor);
    let found = best_index(cands, policy_scores, &mask, Some(prefer));
    proof {
        assert(mask@[prefer as int]);
    }
    let idx = found.unwrap();
    proof {
        assert(mask@[idx as int]);
        assert forall|j: int|
            0 <= j < cands@.len() && rule.spec_score(cands@[j].features) >= floor as int implies
            pol.spec_score(cands@[j].features) <= pol.spec_score(cands@[idx as int].features) by {
            assert(rule_scores@[j] >= floor);
            assert(mask@[j]);
            assert(policy_scores@[j] <= policy_scores@[idx as int]);
        };
    }
    idx
}

pub struct PickOutcome {
    pub chosen: Option<usize>,
    pub rule_choice: Option<usize>,
    pub rule_best_score: i64,
    pub chosen_rule_score: i64,
    pub eligible: usize,
}

pub fn band_pick<F: Copy, R: Scorer<F>, P: Scorer<F>>(
    rule: &R,
    policy: Option<&P>,
    cands: &[Candidate<F>],
    margin: i64,
) -> (out: PickOutcome)
    ensures
        cands@.len() == 0 ==> (out.chosen is None) && (out.rule_choice is None)
            && out.rule_best_score == 0 && out.chosen_rule_score == 0 && out.eligible == 0,
        cands@.len() > 0 ==> (out.chosen is Some) && out.chosen.unwrap() < cands.len(),
        cands@.len() > 0 ==> (out.rule_choice is Some) && out.rule_choice.unwrap() < cands.len(),
        cands@.len() > 0 ==> out.rule_best_score as int == rule.spec_score(
            cands@[out.rule_choice.unwrap() as int].features,
        ),
        cands@.len() > 0 ==> out.chosen_rule_score as int == rule.spec_score(
            cands@[out.chosen.unwrap() as int].features,
        ),
        cands@.len() > 0 ==> forall|j: int|
            0 <= j < cands@.len() ==> rule.spec_score(cands@[j].features) <= out.rule_best_score as int,
        cands@.len() > 0 ==> forall|j: int|
            0 <= j < cands@.len() && rule.spec_score(cands@[j].features) == out.rule_best_score as int
                ==> key_le(
                cands@[out.rule_choice.unwrap() as int].id as int,
                out.rule_choice.unwrap() as int,
                cands@[j].id as int,
                j,
            ),
        cands@.len() > 0 ==> out.chosen_rule_score as int >= spec_saturating_sub(
            out.rule_best_score as int,
            spec_clamp_margin(margin as int),
        ),
        cands@.len() > 0 ==> forall|j: int|
            0 <= j < cands@.len() ==> rule.spec_score(cands@[j].features) - spec_clamp_margin(
                margin as int,
            ) <= out.chosen_rule_score as int,
        cands@.len() > 0 ==> out.eligible as int == eligible_prefix(
            rule,
            cands@,
            spec_saturating_sub(out.rule_best_score as int, spec_clamp_margin(margin as int)),
            cands@.len() as int,
        ),
        cands@.len() > 0 ==> 1 <= out.eligible && out.eligible <= cands.len(),
        (policy is None) ==> out.chosen == out.rule_choice,
        (policy is Some) && cands@.len() > 0 ==> {
            let pol = policy.unwrap();
            let floor = spec_saturating_sub(
                out.rule_best_score as int,
                spec_clamp_margin(margin as int),
            );
            let i = out.chosen.unwrap() as int;
            let rc = out.rule_choice.unwrap() as int;
            &&& rule.spec_score(cands@[i].features) >= floor
            &&& forall|j: int|
                0 <= j < cands@.len() && rule.spec_score(cands@[j].features) >= floor
                    ==> pol.spec_score(cands@[j].features) <= pol.spec_score(cands@[i].features)
            &&& (pol.spec_score(cands@[rc].features) == pol.spec_score(cands@[i].features) ==> i == rc)
            &&& (!(pol.spec_score(cands@[rc].features) == pol.spec_score(cands@[i].features))
                ==> forall|j: int|
                0 <= j < cands@.len() && rule.spec_score(cands@[j].features) >= floor
                    && pol.spec_score(cands@[j].features) == pol.spec_score(cands@[i].features)
                    ==> key_le(cands@[i].id as int, i, cands@[j].id as int, j))
        },
{
    let margin_c = clamp_margin(margin);
    let rule_scores = collect_scores(rule, cands);
    if cands.len() == 0 {
        return PickOutcome {
            chosen: None,
            rule_choice: None,
            rule_best_score: 0,
            chosen_rule_score: 0,
            eligible: 0,
        };
    }
    let rc = rule_choice(rule, cands, &rule_scores);
    let best = rule_scores[rc];
    let floor = saturating_sub(best, margin_c);
    let eligible = count_at_least(&rule_scores, floor);
    let chosen = match policy {
        None => rc,
        Some(pol) => {
            let policy_scores = collect_scores(pol, cands);
            policy_choice(rule, pol, cands, &rule_scores, &policy_scores, floor, rc)
        },
    };
    proof {
        sat_bounds(best as int, margin_c as int);
        count_matches(rule, cands@, rule_scores@, floor, cands@.len() as int);
        assert(rule_scores@[rc as int] >= floor);
        assert(rule.spec_score(cands@[rc as int].features) >= floor as int);
        eligible_at_least_one(rule, cands@, floor as int, cands@.len() as int, rc as int);
    }
    PickOutcome {
        chosen: Some(chosen),
        rule_choice: Some(rc),
        rule_best_score: best,
        chosen_rule_score: rule_scores[chosen],
        eligible,
    }
}

pub fn band_pick_neg_margin<F: Copy, R: Scorer<F>, P: Scorer<F>>(
    rule: &R,
    policy: Option<&P>,
    cands: &[Candidate<F>],
    margin: i64,
) -> (same: bool)
    requires
        margin <= 0,
    ensures
        same,
{
    let a = band_pick(rule, policy, cands, margin);
    let b = band_pick(rule, policy, cands, 0);
    proof {
        assert(spec_clamp_margin(margin as int) == 0);
        assert(spec_clamp_margin(0int) == 0);
        if cands@.len() > 0 {
            match (a.rule_choice, b.rule_choice) {
                (Some(i), Some(j)) => {
                    rule_index_unique(rule, cands@, i as int, j as int);
                },
                _ => {
                    assert(false);
                },
            }
        }
    }
    a.chosen == b.chosen && a.rule_choice == b.rule_choice && a.rule_best_score == b.rule_best_score
        && a.chosen_rule_score == b.chosen_rule_score && a.eligible == b.eligible
}

/// Lookup scorer used by the differential test. The score of feature `f` is
/// the `f`th stored score. Out of range returns 0, so `score` does not panic.
pub struct Table {
    pub scores: Vec<i64>,
}

impl Scorer<usize> for Table {
    open spec fn spec_score(&self, f: usize) -> int {
        if (f as int) < self.scores@.len() {
            self.scores@[f as int] as int
        } else {
            0
        }
    }

    fn score(&self, f: usize) -> (s: i64) {
        if f < self.scores.len() {
            self.scores[f]
        } else {
            0
        }
    }
}

} // verus!

/// Test harness. Not a proof. Reads the reference `dump_cases` text from
/// stdin and checks this module's `band_pick` against every recorded outcome.
fn main() {
    use std::io::Read;
    check_empty();
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).unwrap();
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    let mut cursor = 0usize;
    let mut compared = 0u64;
    while cursor < lines.len() {
        let header: Vec<&str> = lines[cursor].split_whitespace().collect();
        cursor += 1;
        if header.len() != 3 {
            eprintln!("bad header at case {compared}");
            std::process::exit(1);
        }
        let margin: i64 = header[0].parse().unwrap();
        let has_policy: u8 = header[1].parse().unwrap();
        let n: usize = header[2].parse().unwrap();
        if cursor + n + 1 > lines.len() {
            eprintln!("truncated case {compared}");
            std::process::exit(1);
        }
        let mut cands = Vec::with_capacity(n);
        let mut rule_scores = Vec::with_capacity(n);
        let mut policy_scores = Vec::with_capacity(n);
        for index in 0..n {
            let cols: Vec<&str> = lines[cursor + index].split_whitespace().collect();
            if cols.len() != 3 {
                eprintln!("bad candidate at case {compared}");
                std::process::exit(1);
            }
            let id: u32 = cols[0].parse().unwrap();
            rule_scores.push(cols[1].parse::<i64>().unwrap());
            policy_scores.push(cols[2].parse::<i64>().unwrap());
            cands.push(Candidate { id, features: index });
        }
        cursor += n;
        let out_cols: Vec<&str> = lines[cursor].split_whitespace().collect();
        cursor += 1;
        if out_cols.len() != 5 {
            eprintln!("bad outcome at case {compared}");
            std::process::exit(1);
        }
        let rule = Table { scores: rule_scores };
        let pol = Table { scores: policy_scores };
        let got = if has_policy == 0 {
            band_pick(&rule, None::<&Table>, &cands, margin)
        } else {
            band_pick(&rule, Some(&pol), &cands, margin)
        };
        let exp_chosen = parse_index(&out_cols[0]);
        let exp_rule = parse_index(&out_cols[1]);
        let exp_best: i64 = out_cols[2].parse().unwrap();
        let exp_chosen_score: i64 = out_cols[3].parse().unwrap();
        let exp_eligible: usize = out_cols[4].parse().unwrap();
        if got.chosen != exp_chosen || got.rule_choice != exp_rule || got.rule_best_score != exp_best
            || got.chosen_rule_score != exp_chosen_score
            || got.eligible != exp_eligible
        {
            eprintln!(
                "mismatch case {compared}: got {:?} {:?} {} {} {} ; expected {:?} {:?} {} {} {}",
                got.chosen,
                got.rule_choice,
                got.rule_best_score,
                got.chosen_rule_score,
                got.eligible,
                exp_chosen,
                exp_rule,
                exp_best,
                exp_chosen_score,
                exp_eligible
            );
            std::process::exit(1);
        }
        compared += 1;
    }
    println!("compared {compared}");
}

fn parse_index(text: &str) -> Option<usize> {
    let value: i64 = text.parse().unwrap();
    if value < 0 {
        None
    } else {
        Some(value as usize)
    }
}

fn check_empty() {
    let rule = Table { scores: Vec::new() };
    let cands: Vec<Candidate<usize>> = Vec::new();
    let out = band_pick(&rule, None::<&Table>, &cands, 10);
    if out.chosen.is_some() || out.rule_choice.is_some() || out.rule_best_score != 0
        || out.chosen_rule_score != 0 || out.eligible != 0
    {
        eprintln!("empty outcome mismatch");
        std::process::exit(1);
    }
}
