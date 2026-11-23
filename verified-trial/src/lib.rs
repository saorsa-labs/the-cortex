//! Paired trial and watch, integer only.
//!
//! The comparison is the design study's exact test: no square root, population
//! second moment, stop at 233/100 and adopt at 309/100. Inputs are bounded by
//! `B` so every product fits in `i128`. This is a new module. It does not
//! describe the prototype's window or its minimum bound.

use vstd::prelude::*;

verus! {

pub const LAST_LOOK: u32 = 4096;
pub const MIN_ADOPT: u32 = 64;
pub const B: i64 = 1_000_000_000;

pub struct Threshold {
    pub num: u32,
    pub den: u32,
}

pub const Z_STOP: Threshold = Threshold { num: 233, den: 100 };
pub const Z_ADOPT: Threshold = Threshold { num: 309, den: 100 };

#[derive(Clone, Copy)]
pub struct Sums {
    pub n: u32,
    pub s1: i64,
    pub s2: i128,
}

pub open spec fn is_look(n: int) -> bool {
    n == 8 || n == 16 || n == 32 || n == 64 || n == 128 || n == 256 || n == 512 || n == 1024
        || n == 2048 || n == 4096
}

pub open spec fn spec_worse(num: int, den: int, n: int, s1: int, s2: int) -> bool {
    0 < s1 && num * num * (n * s2 - s1 * s1) <= den * den * n * s1 * s1
}

pub open spec fn spec_better(num: int, den: int, n: int, s1: int, s2: int) -> bool {
    s1 < 0 && num * num * (n * s2 - s1 * s1) <= den * den * n * s1 * s1
}

pub open spec fn sums_inv(s: Sums) -> bool {
    s.n <= LAST_LOOK && -(s.n as int) * (B as int) <= s.s1 as int <= (s.n as int) * (B as int)
        && 0 <= s.s2 as int <= (s.n as int) * (B as int) * (B as int)
}

impl Sums {
    pub fn empty() -> (r: Sums)
        ensures
            r.n == 0,
            r.s1 == 0,
            r.s2 == 0,
            sums_inv(r),
    {
        Sums { n: 0, s1: 0, s2: 0 }
    }

    pub fn push(&mut self, x: i64)
        requires
            sums_inv(*old(self)),
            old(self).n < LAST_LOOK,
            -B <= x <= B,
        ensures
            sums_inv(*final(self)),
            final(self).n == old(self).n + 1,
            final(self).s1 == old(self).s1 + x,
            final(self).s2 == old(self).s2 + (x as int) * (x as int),
    {
        proof {
            let n = self.n as int;
            let s1 = self.s1 as int;
            let s2 = self.s2 as int;
            let b = B as int;
            let xv = x as int;
            assert(0 <= n < 4096);
            assert(-n * b <= s1 <= n * b);
            assert(0 <= s2 <= n * b * b);
            assert(-b <= xv <= b);
            assert(-((n + 1) * b) <= s1 + xv <= (n + 1) * b) by (nonlinear_arith)
                requires
                    -n * b <= s1 <= n * b,
                    -b <= xv <= b,
                    0 <= n,
            ;
            assert(0 <= xv * xv <= b * b) by (nonlinear_arith)
                requires
                    -b <= xv <= b,
                    0 <= b,
            ;
            assert(0 <= s2 + xv * xv <= (n + 1) * b * b) by (nonlinear_arith)
                requires
                    0 <= s2 <= n * b * b,
                    0 <= xv * xv <= b * b,
                    0 <= n,
                    0 <= b,
            ;
            assert(-4_096_000_000_000 <= s1 + xv <= 4_096_000_000_000) by (nonlinear_arith)
                requires
                    -((n + 1) * b) <= s1 + xv <= (n + 1) * b,
                    0 <= n < 4096,
                    b == 1_000_000_000,
            ;
            assert(i64::MIN as int <= s1 + xv && s1 + xv <= i64::MAX as int);
            assert(0 <= xv * xv <= 1_000_000_000_000_000_000) by (nonlinear_arith)
                requires
                    0 <= xv * xv <= b * b,
                    b == 1_000_000_000,
            ;
            assert(0 <= s2 + xv * xv <= 4_096_000_000_000_000_000_000) by (nonlinear_arith)
                requires
                    0 <= s2 + xv * xv <= (n + 1) * b * b,
                    0 <= n < 4096,
                    b == 1_000_000_000,
            ;
            assert(0 <= s2 + xv * xv <= i128::MAX as int);
        }
        self.n = self.n + 1;
        self.s1 = self.s1 + x;
        let xw = x as i128;
        let sq = xw * xw;
        self.s2 = self.s2 + sq;
    }
}

pub fn paired_worse(c: &Threshold, s: &Sums) -> (r: bool)
    requires
        sums_inv(*s),
        c.num <= 1000,
        c.den <= 1000,
    ensures
        r == spec_worse(c.num as int, c.den as int, s.n as int, s.s1 as int, s.s2 as int),
{
    if s.s1 <= 0 {
        return false;
    }
    proof {
        let n = s.n as int;
        let s1 = s.s1 as int;
        let s2 = s.s2 as int;
        assert(0 <= n <= 4096);
        assert(-n * 1_000_000_000 <= s1 <= n * 1_000_000_000);
        assert(0 <= s2 <= n * 1_000_000_000 * 1_000_000_000);
        assert(-4_096_000_000_000 <= s1 <= 4_096_000_000_000) by (nonlinear_arith)
            requires
                0 <= n <= 4096,
                -n * 1_000_000_000 <= s1 <= n * 1_000_000_000,
        ;
        assert(0 <= s1 * s1 <= 16_777_216_000_000_000_000_000_000) by (nonlinear_arith)
            requires
                -4_096_000_000_000 <= s1 <= 4_096_000_000_000,
        ;
        assert(0 <= n * s2 <= 16_777_216_000_000_000_000_000_000) by (nonlinear_arith)
            requires
                0 <= n <= 4096,
                0 <= s2 <= n * 1_000_000_000 * 1_000_000_000,
        ;
        assert(-16_777_216_000_000_000_000_000_000 <= n * s2 - s1 * s1
            <= 16_777_216_000_000_000_000_000_000);
        let num = c.num as int;
        let den = c.den as int;
        assert(0 <= num <= 1000);
        assert(0 <= den <= 1000);
        assert(0 <= num * num <= 1_000_000) by (nonlinear_arith)
            requires
                0 <= num <= 1000,
        ;
        assert(0 <= den * den <= 1_000_000) by (nonlinear_arith)
            requires
                0 <= den <= 1000,
        ;
        assert(-16_777_216_000_000_000_000_000_000_000_000 <= num * num * (n * s2 - s1 * s1)
            <= 16_777_216_000_000_000_000_000_000_000_000) by (nonlinear_arith)
            requires
                0 <= num * num <= 1_000_000,
                -16_777_216_000_000_000_000_000_000 <= n * s2 - s1 * s1
                    <= 16_777_216_000_000_000_000_000_000,
        ;
        assert(0 <= n * s1 * s1 <= 68_719_476_736_000_000_000_000_000_000) by (nonlinear_arith)
            requires
                0 <= n <= 4096,
                0 <= s1 * s1 <= 16_777_216_000_000_000_000_000_000,
        ;
        assert(0 <= den * den * n * s1 * s1 <= 68_719_476_736_000_000_000_000_000_000_000_000)
            by (nonlinear_arith)
            requires
                0 <= den * den <= 1_000_000,
                0 <= n * s1 * s1 <= 68_719_476_736_000_000_000_000_000_000,
        ;
    }
    let n_i: i128 = s.n as i128;
    let s1_i: i128 = s.s1 as i128;
    let s2_i: i128 = s.s2;
    let num_i: i128 = c.num as i128;
    let den_i: i128 = c.den as i128;
    let s1sq = s1_i * s1_i;
    let ns2 = n_i * s2_i;
    let moment = ns2 - s1sq;
    let numsq = num_i * num_i;
    let densq = den_i * den_i;
    let left = numsq * moment;
    proof {
        assert(s1sq as int == (s.s1 as int) * (s.s1 as int));
        assert(0 <= (n_i as int) <= 4096);
        assert(0 <= (s1sq as int) <= 16_777_216_000_000_000_000_000_000);
        assert(0 <= (n_i as int) * (s1sq as int) <= 68_719_476_736_000_000_000_000_000_000)
            by (nonlinear_arith)
            requires
                0 <= (n_i as int) <= 4096,
                0 <= (s1sq as int) <= 16_777_216_000_000_000_000_000_000,
        ;
    }
    let ns1sq = n_i * s1sq;
    proof {
        assert(0 <= (densq as int) <= 1_000_000);
        assert(0 <= (ns1sq as int) <= 68_719_476_736_000_000_000_000_000_000);
        assert(0 <= (densq as int) * (ns1sq as int)
            <= 68_719_476_736_000_000_000_000_000_000_000_000) by (nonlinear_arith)
            requires
                0 <= (densq as int) <= 1_000_000,
                0 <= (ns1sq as int) <= 68_719_476_736_000_000_000_000_000_000,
        ;
    }
    let right = densq * ns1sq;
    proof {
        assert(left as int == (c.num as int) * (c.num as int) * ((s.n as int) * (s.s2 as int)
            - (s.s1 as int) * (s.s1 as int)));
        assert(densq as int == (c.den as int) * (c.den as int));
        assert(ns1sq as int == (s.n as int) * ((s.s1 as int) * (s.s1 as int)));
        assert(right as int == (densq as int) * (ns1sq as int));
        assert(right as int == (c.den as int) * (c.den as int) * (s.n as int) * (s.s1 as int)
            * (s.s1 as int)) by (nonlinear_arith)
            requires
                right as int == ((c.den as int) * (c.den as int)) * ((s.n as int) * ((s.s1 as int)
                    * (s.s1 as int))),
        ;
    }
    left <= right
}

pub fn paired_better(c: &Threshold, s: &Sums) -> (r: bool)
    requires
        sums_inv(*s),
        c.num <= 1000,
        c.den <= 1000,
    ensures
        r == spec_better(c.num as int, c.den as int, s.n as int, s.s1 as int, s.s2 as int),
{
    if s.s1 >= 0 {
        return false;
    }
    proof {
        let n = s.n as int;
        let s1 = s.s1 as int;
        let s2 = s.s2 as int;
        assert(0 <= n <= 4096);
        assert(-n * 1_000_000_000 <= s1 <= n * 1_000_000_000);
        assert(0 <= s2 <= n * 1_000_000_000 * 1_000_000_000);
        assert(-4_096_000_000_000 <= s1 <= 4_096_000_000_000) by (nonlinear_arith)
            requires
                0 <= n <= 4096,
                -n * 1_000_000_000 <= s1 <= n * 1_000_000_000,
        ;
        assert(0 <= s1 * s1 <= 16_777_216_000_000_000_000_000_000) by (nonlinear_arith)
            requires
                -4_096_000_000_000 <= s1 <= 4_096_000_000_000,
        ;
        assert(0 <= n * s2 <= 16_777_216_000_000_000_000_000_000) by (nonlinear_arith)
            requires
                0 <= n <= 4096,
                0 <= s2 <= n * 1_000_000_000 * 1_000_000_000,
        ;
        assert(-16_777_216_000_000_000_000_000_000 <= n * s2 - s1 * s1
            <= 16_777_216_000_000_000_000_000_000);
        let num = c.num as int;
        let den = c.den as int;
        assert(0 <= num <= 1000);
        assert(0 <= den <= 1000);
        assert(0 <= num * num <= 1_000_000) by (nonlinear_arith)
            requires
                0 <= num <= 1000,
        ;
        assert(0 <= den * den <= 1_000_000) by (nonlinear_arith)
            requires
                0 <= den <= 1000,
        ;
        assert(-16_777_216_000_000_000_000_000_000_000_000 <= num * num * (n * s2 - s1 * s1)
            <= 16_777_216_000_000_000_000_000_000_000_000) by (nonlinear_arith)
            requires
                0 <= num * num <= 1_000_000,
                -16_777_216_000_000_000_000_000_000 <= n * s2 - s1 * s1
                    <= 16_777_216_000_000_000_000_000_000,
        ;
        assert(0 <= n * s1 * s1 <= 68_719_476_736_000_000_000_000_000_000) by (nonlinear_arith)
            requires
                0 <= n <= 4096,
                0 <= s1 * s1 <= 16_777_216_000_000_000_000_000_000,
        ;
        assert(0 <= den * den * n * s1 * s1 <= 68_719_476_736_000_000_000_000_000_000_000_000)
            by (nonlinear_arith)
            requires
                0 <= den * den <= 1_000_000,
                0 <= n * s1 * s1 <= 68_719_476_736_000_000_000_000_000_000,
        ;
    }
    let n_i: i128 = s.n as i128;
    let s1_i: i128 = s.s1 as i128;
    let s2_i: i128 = s.s2;
    let num_i: i128 = c.num as i128;
    let den_i: i128 = c.den as i128;
    let s1sq = s1_i * s1_i;
    let ns2 = n_i * s2_i;
    let moment = ns2 - s1sq;
    let numsq = num_i * num_i;
    let densq = den_i * den_i;
    let left = numsq * moment;
    proof {
        assert(s1sq as int == (s.s1 as int) * (s.s1 as int));
        assert(0 <= (n_i as int) <= 4096);
        assert(0 <= (s1sq as int) <= 16_777_216_000_000_000_000_000_000);
        assert(0 <= (n_i as int) * (s1sq as int) <= 68_719_476_736_000_000_000_000_000_000)
            by (nonlinear_arith)
            requires
                0 <= (n_i as int) <= 4096,
                0 <= (s1sq as int) <= 16_777_216_000_000_000_000_000_000,
        ;
    }
    let ns1sq = n_i * s1sq;
    proof {
        assert(0 <= (densq as int) <= 1_000_000);
        assert(0 <= (ns1sq as int) <= 68_719_476_736_000_000_000_000_000_000);
        assert(0 <= (densq as int) * (ns1sq as int)
            <= 68_719_476_736_000_000_000_000_000_000_000_000) by (nonlinear_arith)
            requires
                0 <= (densq as int) <= 1_000_000,
                0 <= (ns1sq as int) <= 68_719_476_736_000_000_000_000_000_000,
        ;
    }
    let right = densq * ns1sq;
    proof {
        assert(left as int == (c.num as int) * (c.num as int) * ((s.n as int) * (s.s2 as int)
            - (s.s1 as int) * (s.s1 as int)));
        assert(densq as int == (c.den as int) * (c.den as int));
        assert(ns1sq as int == (s.n as int) * ((s.s1 as int) * (s.s1 as int)));
        assert(right as int == (densq as int) * (ns1sq as int));
        assert(right as int == (c.den as int) * (c.den as int) * (s.n as int) * (s.s1 as int)
            * (s.s1 as int)) by (nonlinear_arith)
            requires
                right as int == ((c.den as int) * (c.den as int)) * ((s.n as int) * ((s.s1 as int)
                    * (s.s1 as int))),
        ;
    }
    left <= right
}

pub fn at_look(n: u32) -> (b: bool)
    ensures
        b == is_look(n as int),
{
    n == 8 || n == 16 || n == 32 || n == 64 || n == 128 || n == 256 || n == 512 || n == 1024
        || n == 2048 || n == 4096
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Adopted,
    Stopped,
    Rejected,
}

#[derive(Clone, Copy)]
pub struct PairedStats {
    pub typical: Sums,
    pub total: Sums,
}

pub open spec fn stats_inv(s: PairedStats) -> bool {
    sums_inv(s.typical) && sums_inv(s.total) && s.typical.n == s.total.n
}

pub struct Trial {
    pub stats: PairedStats,
    pub verdict: Option<Verdict>,
}

pub open spec fn look_worse(s: PairedStats) -> bool {
    spec_worse(233, 100, s.typical.n as int, s.typical.s1 as int, s.typical.s2 as int)
        || spec_worse(233, 100, s.total.n as int, s.total.s1 as int, s.total.s2 as int)
}

pub open spec fn look_better(s: PairedStats) -> bool {
    spec_better(309, 100, s.typical.n as int, s.typical.s1 as int, s.typical.s2 as int)
        && spec_better(309, 100, s.total.n as int, s.total.s1 as int, s.total.s2 as int)
}

impl Trial {
    pub fn step(&mut self, d_typical: i64, d_total: i64)
        requires
            stats_inv(old(self).stats),
            old(self).verdict is None ==> old(self).stats.typical.n < LAST_LOOK,
            -B <= d_typical <= B,
            -B <= d_total <= B,
        ensures
            stats_inv(final(self).stats),
            old(self).verdict is Some ==> final(self).verdict == old(self).verdict && final(self).stats
                == old(self).stats,
            old(self).verdict is None ==> {
                &&& final(self).stats.typical.n == old(self).stats.typical.n + 1
                &&& final(self).stats.typical.s1 == old(self).stats.typical.s1 + d_typical
                &&& final(self).stats.typical.s2 == old(self).stats.typical.s2 + (d_typical as int)
                    * (d_typical as int)
                &&& final(self).stats.total.n == old(self).stats.total.n + 1
                &&& final(self).stats.total.s1 == old(self).stats.total.s1 + d_total
                &&& final(self).stats.total.s2 == old(self).stats.total.s2 + (d_total as int)
                    * (d_total as int)
                &&& (final(self).verdict == Some(Verdict::Stopped) <==> is_look(
                    final(self).stats.typical.n as int,
                ) && look_worse(final(self).stats))
                &&& (final(self).verdict == Some(Verdict::Adopted) <==> is_look(
                    final(self).stats.typical.n as int,
                ) && !look_worse(final(self).stats) && look_better(final(self).stats)
                    && final(self).stats.typical.n >= MIN_ADOPT)
                &&& (final(self).verdict == Some(Verdict::Rejected) <==> final(self).stats.typical.n
                    == LAST_LOOK && !look_worse(final(self).stats) && !(look_better(final(self).stats)
                    && final(self).stats.typical.n >= MIN_ADOPT))
            },
    {
        if self.verdict.is_some() {
            return ;
        }
        self.stats.typical.push(d_typical);
        self.stats.total.push(d_total);
        let n = self.stats.typical.n;
        if !at_look(n) {
            return ;
        }
        let stop = Z_STOP;
        let adopt = Z_ADOPT;
        let worse = paired_worse(&stop, &self.stats.typical) || paired_worse(&stop, &self.stats.total);
        if worse {
            self.verdict = Some(Verdict::Stopped);
            return ;
        }
        let better = paired_better(&adopt, &self.stats.typical) && paired_better(
            &adopt,
            &self.stats.total,
        );
        if n >= MIN_ADOPT && better {
            self.verdict = Some(Verdict::Adopted);
            return ;
        }
        if n == LAST_LOOK {
            self.verdict = Some(Verdict::Rejected);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PeriodOutcome {
    Running,
    Removed,
    PeriodEnd,
}

pub struct Period {
    pub stats: PairedStats,
    pub outcome: PeriodOutcome,
}

impl Period {
    pub fn step(&mut self, d_typical: i64, d_total: i64)
        requires
            stats_inv(old(self).stats),
            old(self).outcome == PeriodOutcome::Running ==> old(self).stats.typical.n < LAST_LOOK,
            -B <= d_typical <= B,
            -B <= d_total <= B,
        ensures
            stats_inv(final(self).stats),
            old(self).outcome != PeriodOutcome::Running ==> final(self).outcome == old(self).outcome
                && final(self).stats == old(self).stats,
            old(self).outcome == PeriodOutcome::Running ==> {
                &&& final(self).stats.typical.n == old(self).stats.typical.n + 1
                &&& final(self).stats.typical.s1 == old(self).stats.typical.s1 + d_typical
                &&& final(self).stats.typical.s2 == old(self).stats.typical.s2 + (d_typical as int)
                    * (d_typical as int)
                &&& final(self).stats.total.n == old(self).stats.total.n + 1
                &&& final(self).stats.total.s1 == old(self).stats.total.s1 + d_total
                &&& final(self).stats.total.s2 == old(self).stats.total.s2 + (d_total as int)
                    * (d_total as int)
                &&& (final(self).outcome == PeriodOutcome::Removed <==> is_look(
                    final(self).stats.typical.n as int,
                ) && look_worse(final(self).stats))
                &&& (final(self).outcome == PeriodOutcome::PeriodEnd <==> final(self).stats.typical.n
                    == LAST_LOOK && !look_worse(final(self).stats))
                &&& (final(self).outcome == PeriodOutcome::Running <==> final(self).stats.typical.n
                    != LAST_LOOK && !(is_look(final(self).stats.typical.n as int) && look_worse(
                    final(self).stats,
                )))
            },
    {
        proof {
            assert(self.outcome == old(self).outcome);
            assert(self.stats == old(self).stats);
        }
        match self.outcome {
            PeriodOutcome::Running => {
                proof {
                    assert(old(self).outcome == PeriodOutcome::Running);
                    assert(self.stats.typical.n < LAST_LOOK);
                    assert(self.stats.total.n < LAST_LOOK);
                }
                self.stats.typical.push(d_typical);
                self.stats.total.push(d_total);
                let n = self.stats.typical.n;
                if at_look(n) {
                    let stop = Z_STOP;
                    let worse = paired_worse(&stop, &self.stats.typical) || paired_worse(
                        &stop,
                        &self.stats.total,
                    );
                    if worse {
                        self.outcome = PeriodOutcome::Removed;
                    } else if n == LAST_LOOK {
                        self.outcome = PeriodOutcome::PeriodEnd;
                    }
                }
            },
            PeriodOutcome::Removed | PeriodOutcome::PeriodEnd => {},
        }
    }
}

} // verus!
