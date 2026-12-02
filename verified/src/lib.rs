//! Proved band selector and fixed-rule score.
//!
//! `cargo test` in the reference crate compiles this file with ordinary rustc,
//! which erases ghost code. `cargo verus verify` checks the ghost code.
//! `Scorer::spec_score` is a pure function of the features, and `score`
//! returns that value. `fixed_rule_score` is the fixed rule: its result is
//! `spec_fixed_rule_score` of rtt, loss, delivery, and balance.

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

#[allow(unused_variables)]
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

#[allow(unused_variables)]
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


pub const QUANT: i64 = 100;

pub open spec fn spec_delivery_quanta(level: int) -> int {
    if level == 0 {
        -200
    } else if level == 1 {
        -150
    } else if level == 2 {
        -40
    } else if level == 3 {
        -30
    } else if level == 4 {
        -20
    } else if level == 5 {
        -12
    } else if level == 6 {
        -6
    } else {
        0
    }
}

pub open spec fn spec_fixed_rule_primary(rtt: int, loss: int, delivery: int) -> int {
    -15 * 100 * rtt + -12 * 100 * loss + spec_delivery_quanta(delivery) * 100
}

pub open spec fn spec_fixed_rule_score(rtt: int, loss: int, delivery: int, balance: int) -> int {
    spec_fixed_rule_primary(rtt, loss, delivery) + 8 * balance
}

fn add_i64(a: i64, b: i64) -> (s: i64)
    requires
        i64::MIN as int <= (a as int) + (b as int) <= i64::MAX as int,
    ensures
        s as int == (a as int) + (b as int),
{
    a + b
}

pub fn rtt_term(level: u8) -> (s: i64)
    ensures
        s as int == -15 * 100 * (level as int),
{
    let level_i: i64 = i64::from(level);
    let coeff: i64 = -15i64 * QUANT;
    proof {
        assert(0 <= level_i as int <= 255);
        assert(coeff as int == -1500);
        assert(-1500 * (level_i as int) >= i64::MIN as int && -1500 * (level_i as int) <= i64::MAX as int)
            by (nonlinear_arith)
            requires
                0 <= level_i as int <= 255,
        ;
    }
    coeff * level_i
}

pub fn loss_term(level: u8) -> (s: i64)
    ensures
        s as int == -12 * 100 * (level as int),
{
    let level_i: i64 = i64::from(level);
    let coeff: i64 = -12i64 * QUANT;
    proof {
        assert(0 <= level_i as int <= 255);
        assert(coeff as int == -1200);
        assert(-1200 * (level_i as int) >= i64::MIN as int && -1200 * (level_i as int) <= i64::MAX as int)
            by (nonlinear_arith)
            requires
                0 <= level_i as int <= 255,
        ;
    }
    coeff * level_i
}

pub fn delivery_term(level: u8) -> (s: i64)
    ensures
        s as int == spec_delivery_quanta(level as int) * 100,
{
    let quanta: i64 = if level == 0 {
        -200
    } else if level == 1 {
        -150
    } else if level == 2 {
        -40
    } else if level == 3 {
        -30
    } else if level == 4 {
        -20
    } else if level == 5 {
        -12
    } else if level == 6 {
        -6
    } else {
        0
    };
    proof {
        assert(-200 <= quanta as int <= 0);
        assert((quanta as int) * 100 >= i64::MIN as int && (quanta as int) * 100 <= i64::MAX as int)
            by (nonlinear_arith)
            requires
                -200 <= quanta as int <= 0,
        ;
    }
    quanta * QUANT
}

pub fn balance_term(level: u8) -> (s: i64)
    ensures
        s as int == 8 * (level as int),
{
    let level_i: i64 = i64::from(level);
    proof {
        assert(0 <= level_i as int <= 255);
        assert(8 * (level_i as int) >= i64::MIN as int && 8 * (level_i as int) <= i64::MAX as int)
            by (nonlinear_arith)
            requires
                0 <= level_i as int <= 255,
        ;
    }
    8 * level_i
}

pub fn age_term(level: u8) -> (s: i64)
    ensures
        s == 0,
{
    let _ignored = level;
    0
}

pub fn fixed_rule_primary(rtt: u8, loss: u8, delivery: u8) -> (s: i64)
    ensures
        s as int == spec_fixed_rule_primary(rtt as int, loss as int, delivery as int),
{
    let r = rtt_term(rtt);
    let l = loss_term(loss);
    let d = delivery_term(delivery);
    proof {
        assert(r as int == -1500 * (rtt as int));
        assert(l as int == -1200 * (loss as int));
        assert(d as int == spec_delivery_quanta(delivery as int) * 100);
        assert(0 <= rtt as int <= 255);
        assert(0 <= loss as int <= 255);
        assert(-200 <= spec_delivery_quanta(delivery as int) <= 0);
        assert(-382_500 <= r as int <= 0) by (nonlinear_arith)
            requires
                r as int == -1500 * (rtt as int),
                0 <= rtt as int <= 255,
        ;
        assert(-306_000 <= l as int <= 0) by (nonlinear_arith)
            requires
                l as int == -1200 * (loss as int),
                0 <= loss as int <= 255,
        ;
        assert(-20_000 <= d as int <= 0) by (nonlinear_arith)
            requires
                d as int == spec_delivery_quanta(delivery as int) * 100,
                -200 <= spec_delivery_quanta(delivery as int) <= 0,
        ;
    }
    let rl = add_i64(r, l);
    add_i64(rl, d)
}

/// The fixed rule's score. `age` does not appear in the postcondition: the
/// age term is zero, so the result is a function of rtt, loss, delivery, and
/// balance.
pub fn fixed_rule_score(rtt: u8, loss: u8, delivery: u8, age: u8, balance: u8) -> (s: i64)
    ensures
        s as int == spec_fixed_rule_score(rtt as int, loss as int, delivery as int, balance as int),
{
    let primary = fixed_rule_primary(rtt, loss, delivery);
    let age_s = age_term(age);
    let balance_s = balance_term(balance);
    proof {
        assert(primary as int == spec_fixed_rule_primary(rtt as int, loss as int, delivery as int));
        assert(0 <= rtt as int <= 255 && 0 <= loss as int <= 255 && 0 <= delivery as int <= 255);
        assert(-200 <= spec_delivery_quanta(delivery as int) <= 0);
        assert(-382_500 <= -1500 * (rtt as int) <= 0) by (nonlinear_arith)
            requires
                0 <= rtt as int <= 255,
        ;
        assert(-306_000 <= -1200 * (loss as int) <= 0) by (nonlinear_arith)
            requires
                0 <= loss as int <= 255,
        ;
        assert(-20_000 <= spec_delivery_quanta(delivery as int) * 100 <= 0) by (nonlinear_arith)
            requires
                -200 <= spec_delivery_quanta(delivery as int) <= 0,
        ;
        assert(-708_500 <= primary as int <= 0);
        assert(age_s == 0);
        assert(0 <= balance as int <= 255);
        assert(0 <= balance_s as int <= 2_040) by (nonlinear_arith)
            requires
                balance_s as int == 8 * (balance as int),
                0 <= balance as int <= 255,
        ;
    }
    let with_age = add_i64(primary, age_s);
    add_i64(with_age, balance_s)
}

pub fn fixed_rule_score_ignores_age(
    rtt: u8,
    loss: u8,
    delivery: u8,
    age_a: u8,
    age_b: u8,
    balance: u8,
) -> (same: bool)
    ensures
        same,
{
    fixed_rule_score(rtt, loss, delivery, age_a, balance)
        == fixed_rule_score(rtt, loss, delivery, age_b, balance)
}

pub open spec fn spec_sat_add(a: int, b: int) -> int {
    let d = a + b;
    if d < (i64::MIN as int) {
        i64::MIN as int
    } else if d > (i64::MAX as int) {
        i64::MAX as int
    } else {
        d
    }
}

pub open spec fn spec_prefix_sat(steps: Seq<i64>, n: int) -> int
    recommends
        0 <= n <= steps.len(),
    decreases n,
{
    if n <= 0 {
        0
    } else {
        spec_sat_add(spec_prefix_sat(steps, n - 1), steps[n - 1] as int)
    }
}

pub open spec fn spec_take(level: int, len: int) -> int {
    if level <= 0 {
        0
    } else if level < len {
        level
    } else {
        len
    }
}

fn saturating_add(a: i64, b: i64) -> (r: i64)
    ensures
        r as int == spec_sat_add(a as int, b as int),
{
    if b >= 0 {
        let limit = i64::MAX - b;
        if a > limit {
            i64::MAX
        } else {
            a + b
        }
    } else {
        let limit = i64::MIN - b;
        if a < limit {
            i64::MIN
        } else {
            a + b
        }
    }
}

pub fn saturating_prefix(steps: &[i64], level: u8) -> (s: i64)
    ensures
        s as int == spec_prefix_sat(steps@, spec_take(level as int, steps@.len() as int)),
{
    let n = if (level as usize) < steps.len() {
        level as usize
    } else {
        steps.len()
    };
    let mut acc: i64 = 0;
    let mut i: usize = 0;
    while i < n
        invariant
            n <= steps.len(),
            i <= n,
            n as int == spec_take(level as int, steps@.len() as int),
            acc as int == spec_prefix_sat(steps@, i as int),
        decreases n - i,
    {
        acc = saturating_add(acc, steps[i]);
        i = i + 1;
    }
    acc
}

pub open spec fn spec_points_table_score(
    base: int,
    rtt: Seq<i64>,
    loss: Seq<i64>,
    delivery: Seq<i64>,
    age: Seq<i64>,
    balance: Seq<i64>,
    rtt_level: int,
    loss_level: int,
    delivery_level: int,
    age_level: int,
    balance_level: int,
) -> int {
    let after_rtt = spec_sat_add(base, spec_prefix_sat(rtt, spec_take(rtt_level, rtt.len() as int)));
    let after_loss = spec_sat_add(after_rtt, spec_prefix_sat(loss, spec_take(loss_level, loss.len() as int)));
    let after_delivery = spec_sat_add(
        after_loss,
        spec_prefix_sat(delivery, spec_take(delivery_level, delivery.len() as int)),
    );
    let after_age = spec_sat_add(after_delivery, spec_prefix_sat(age, spec_take(age_level, age.len() as int)));
    spec_sat_add(after_age, spec_prefix_sat(balance, spec_take(balance_level, balance.len() as int)))
}

pub fn points_table_score(
    base: i64,
    rtt: &[i64],
    loss: &[i64],
    delivery: &[i64],
    age: &[i64],
    balance: &[i64],
    rtt_level: u8,
    loss_level: u8,
    delivery_level: u8,
    age_level: u8,
    balance_level: u8,
) -> (s: i64)
    ensures
        s as int == spec_points_table_score(
            base as int,
            rtt@,
            loss@,
            delivery@,
            age@,
            balance@,
            rtt_level as int,
            loss_level as int,
            delivery_level as int,
            age_level as int,
            balance_level as int,
        ),
{
    let after_rtt = saturating_add(base, saturating_prefix(rtt, rtt_level));
    let after_loss = saturating_add(after_rtt, saturating_prefix(loss, loss_level));
    let after_delivery = saturating_add(after_loss, saturating_prefix(delivery, delivery_level));
    let after_age = saturating_add(after_delivery, saturating_prefix(age, age_level));
    saturating_add(after_age, saturating_prefix(balance, balance_level))
}

} // verus!
