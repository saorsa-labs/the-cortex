//! Integer trial and watch.
//!
//! The twelve answers in the Lean model are assumptions here too. This crate
//! does not compute a logarithm and does not use the floating prototype.
//! `z_sq` is the square of the threshold. `9` is three squared.

use vstd::prelude::*;

verus! {

pub open spec fn moment(n: int, sum: int, sum_sq: int) -> int {
    n * sum_sq - sum * sum
}

pub open spec fn pushed(n: int, sum: int, sum_sq: int, x: int) -> (int, int, int) {
    (n + 1, sum + x, sum_sq + x * x)
}

pub open spec fn clearly_better(z_sq: int, n: int, sum: int, sum_sq: int) -> bool {
    &&& 2 <= n
    &&& 0 < sum
    &&& sum * sum * (n - 1) > z_sq * moment(n, sum, sum_sq)
}

pub open spec fn clearly_worse(z_sq: int, n: int, sum: int, sum_sq: int) -> bool {
    &&& 2 <= n
    &&& sum < 0
    &&& sum * sum * (n - 1) > z_sq * moment(n, sum, sum_sq)
}

pub open spec fn is_look(n: int) -> bool {
    n == 8 || n == 16 || n == 32 || n == 64 || n == 128 || n == 256 || n == 512 || n == 1024
        || n == 2048 || n == 4096
}

pub struct Config {
    pub z_adopt_sq: int,
    pub z_stop_sq: int,
    pub min_adopt: int,
    pub max_samples: int,
    pub copy_every: int,
    pub live_every: int,
    pub watch_every: int,
    pub cooling_len: int,
}

pub open spec fn design_config() -> Config {
    Config {
        z_adopt_sq: 9,
        z_stop_sq: 9,
        min_adopt: 64,
        max_samples: 4096,
        copy_every: 5,
        live_every: 10,
        watch_every: 10,
        cooling_len: 4096,
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Verdict {
    Pending,
    Adopt,
    RejectWorse,
    Inconclusive,
}

pub open spec fn judge(
    cfg: Config,
    tn: int,
    tsum: int,
    tsq: int,
    un: int,
    usum: int,
    usq: int,
    v: Verdict,
) -> Verdict {
    match v {
        Verdict::Pending => {
            if !is_look(tn) {
                Verdict::Pending
            } else if clearly_worse(cfg.z_stop_sq, tn, tsum, tsq) || clearly_worse(
                cfg.z_stop_sq,
                un,
                usum,
                usq,
            ) {
                Verdict::RejectWorse
            } else if tn >= cfg.min_adopt && clearly_better(cfg.z_adopt_sq, tn, tsum, tsq)
                && clearly_better(cfg.z_adopt_sq, un, usum, usq) {
                Verdict::Adopt
            } else if tn >= cfg.max_samples {
                Verdict::Inconclusive
            } else {
                Verdict::Pending
            }
        },
        other => other,
    }
}

pub open spec fn sampled(every: int, k: int) -> bool {
    every != 0 && k != 0 && k % every == 0
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Phase {
    Idle,
    Shadow,
    Trial { copies: bool },
    Adopted,
    Cooling { left: nat },
}

pub struct Point {
    pub phase: Phase,
    pub z_adopt_sq: int,
    pub z_stop_sq: int,
    pub min_adopt: int,
    pub max_samples: int,
    pub copy_every: int,
    pub live_every: int,
    pub watch_every: int,
    pub cooling_len: int,
}

pub open spec fn user_is_rule(phase: Phase, contested: bool, seen: int, live_every: int) -> bool {
    match phase {
        Phase::Trial { copies: false } => !(contested && sampled(live_every, seen + 1)),
        Phase::Adopted => false,
        _ => true,
    }
}

pub open spec fn open_trial(phase: Phase, copies: bool) -> Phase {
    match phase {
        Phase::Idle => Phase::Trial { copies },
        other => other,
    }
}

pub open spec fn step_phase(phase: Phase, cooling_len: nat) -> Phase {
    match phase {
        Phase::Cooling { left } => {
            if left <= 1 {
                Phase::Idle
            } else {
                Phase::Cooling { left: (left - 1) as nat }
            }
        },
        Phase::Idle => Phase::Idle,
        Phase::Shadow => Phase::Shadow,
        Phase::Trial { copies } => Phase::Trial { copies },
        Phase::Adopted => Phase::Adopted,
    }
}

proof fn push_n(n: int, sum: int, sum_sq: int, x: int)
    ensures
        pushed(n, sum, sum_sq, x).0 == n + 1,
{
}

proof fn push_sum(n: int, sum: int, sum_sq: int, x: int)
    ensures
        pushed(n, sum, sum_sq, x).1 == sum + x,
{
}

proof fn push_sum_sq(n: int, sum: int, sum_sq: int, x: int)
    ensures
        pushed(n, sum, sum_sq, x).2 == sum_sq + x * x,
{
}

proof fn moment_zero()
    ensures
        moment(0, 0, 0) == 0,
{
}

#[verifier::rlimit(50)]
proof fn moment_push_eq(n: int, sum: int, sum_sq: int, x: int)
    ensures
        moment(n + 1, sum + x, sum_sq + x * x) == moment(n, sum, sum_sq) + sum_sq + n * x * x
            - 2 * sum * x,
{
    assert(moment(n + 1, sum + x, sum_sq + x * x) == (n + 1) * (sum_sq + x * x) - (sum + x) * (sum
        + x)) by (nonlinear_arith);
    assert((n + 1) * (sum_sq + x * x) - (sum + x) * (sum + x) == n * sum_sq - sum * sum + sum_sq
        + n * x * x - 2 * sum * x) by (nonlinear_arith);
}

proof fn clearly_better_requires_two(z_sq: int, n: int, sum: int, sum_sq: int)
    requires
        clearly_better(z_sq, n, sum, sum_sq),
    ensures
        2 <= n,
{
}

proof fn clearly_better_pos_sum(z_sq: int, n: int, sum: int, sum_sq: int)
    requires
        clearly_better(z_sq, n, sum, sum_sq),
    ensures
        0 < sum,
{
}

proof fn clearly_worse_neg_sum(z_sq: int, n: int, sum: int, sum_sq: int)
    requires
        clearly_worse(z_sq, n, sum, sum_sq),
    ensures
        sum < 0,
{
}

proof fn not_both_clear(z_sq: int, w_sq: int, n: int, sum: int, sum_sq: int)
    ensures
        !(clearly_better(z_sq, n, sum, sum_sq) && clearly_worse(w_sq, n, sum, sum_sq)),
{
}

proof fn zero_moment_pos_is_better(z_sq: int, n: int, sum: int, sum_sq: int)
    requires
        2 <= n,
        0 < sum,
        moment(n, sum, sum_sq) == 0,
    ensures
        clearly_better(z_sq, n, sum, sum_sq),
{
    assert(0 < sum * sum) by (nonlinear_arith)
        requires
            0 < sum,
    ;
    assert(0 < n - 1) by (nonlinear_arith)
        requires
            2 <= n,
    ;
    assert(0 < sum * sum * (n - 1)) by (nonlinear_arith)
        requires
            0 < sum * sum,
            0 < n - 1,
    ;
}

proof fn verdict_sticky(cfg: Config, tn: int, tsum: int, tsq: int, un: int, usum: int, usq: int, v: Verdict)
    requires
        v != Verdict::Pending,
    ensures
        judge(cfg, tn, tsum, tsq, un, usum, usq, v) == v,
{
}

proof fn checks_only_at_looks(cfg: Config, tn: int, tsum: int, tsq: int, un: int, usum: int, usq: int)
    requires
        !is_look(tn),
    ensures
        judge(cfg, tn, tsum, tsq, un, usum, usq, Verdict::Pending) == Verdict::Pending,
{
}

proof fn stop_before_adopt(cfg: Config, tn: int, tsum: int, tsq: int, un: int, usum: int, usq: int)
    requires
        is_look(tn),
        clearly_worse(cfg.z_stop_sq, tn, tsum, tsq) || clearly_worse(cfg.z_stop_sq, un, usum, usq),
    ensures
        judge(cfg, tn, tsum, tsq, un, usum, usq, Verdict::Pending) == Verdict::RejectWorse,
{
}

proof fn no_adopt_before_min(cfg: Config, tn: int, tsum: int, tsq: int, un: int, usum: int, usq: int)
    requires
        tn < cfg.min_adopt,
    ensures
        judge(cfg, tn, tsum, tsq, un, usum, usq, Verdict::Pending) != Verdict::Adopt,
{
}

proof fn adopt_needs_both(cfg: Config, tn: int, tsum: int, tsq: int, un: int, usum: int, usq: int)
    requires
        judge(cfg, tn, tsum, tsq, un, usum, usq, Verdict::Pending) == Verdict::Adopt,
    ensures
        is_look(tn),
        !clearly_worse(cfg.z_stop_sq, tn, tsum, tsq),
        !clearly_worse(cfg.z_stop_sq, un, usum, usq),
        tn >= cfg.min_adopt,
        clearly_better(cfg.z_adopt_sq, tn, tsum, tsq),
        clearly_better(cfg.z_adopt_sq, un, usum, usq),
{
}

proof fn stop_needs_either(cfg: Config, tn: int, tsum: int, tsq: int, un: int, usum: int, usq: int)
    requires
        judge(cfg, tn, tsum, tsq, un, usum, usq, Verdict::Pending) == Verdict::RejectWorse,
    ensures
        is_look(tn),
        clearly_worse(cfg.z_stop_sq, tn, tsum, tsq) || clearly_worse(cfg.z_stop_sq, un, usum, usq),
{
}

proof fn inconclusive_only_at_cap(
    cfg: Config,
    tn: int,
    tsum: int,
    tsq: int,
    un: int,
    usum: int,
    usq: int,
)
    requires
        judge(cfg, tn, tsum, tsq, un, usum, usq, Verdict::Pending) == Verdict::Inconclusive,
    ensures
        is_look(tn),
        !clearly_worse(cfg.z_stop_sq, tn, tsum, tsq),
        !clearly_worse(cfg.z_stop_sq, un, usum, usq),
        !(tn >= cfg.min_adopt && clearly_better(cfg.z_adopt_sq, tn, tsum, tsq) && clearly_better(
            cfg.z_adopt_sq,
            un,
            usum,
            usq,
        )),
        tn >= cfg.max_samples,
{
}

proof fn copy_samples_every_fifth(k: int)
    ensures
        sampled(5, k) == (5int != 0 && k != 0 && k % 5 == 0),
{
}

proof fn live_samples_every_tenth(k: int)
    ensures
        sampled(10, k) == (k != 0 && k % 10 == 0),
{
}

proof fn watch_samples_every_tenth(k: int)
    ensures
        sampled(10, k) == (k != 0 && k % 10 == 0),
{
}

proof fn copy_trial_user_sees_rule(contested: bool, seen: int, live_every: int)
    ensures
        user_is_rule(Phase::Trial { copies: true }, contested, seen, live_every),
{
}

proof fn shadow_user_sees_rule(contested: bool, seen: int, live_every: int)
    ensures
        user_is_rule(Phase::Shadow, contested, seen, live_every),
{
}

pub open spec fn step_point(p: Point) -> Point {
    Point {
        phase: step_phase(p.phase, p.cooling_len as nat),
        z_adopt_sq: p.z_adopt_sq,
        z_stop_sq: p.z_stop_sq,
        min_adopt: p.min_adopt,
        max_samples: p.max_samples,
        copy_every: p.copy_every,
        live_every: p.live_every,
        watch_every: p.watch_every,
        cooling_len: p.cooling_len,
    }
}

proof fn cooling_blocks_point(left: nat, copies: bool)
    requires
        left >= 1,
    ensures
        user_is_rule(Phase::Cooling { left: left }, false, 0, 10),
        open_trial(Phase::Cooling { left: left }, copies) == (Phase::Cooling { left: left }),
        step_phase(Phase::Cooling { left: left }, 1) == (if left == 1 {
            Phase::Idle
        } else {
            Phase::Cooling { left: (left - 1) as nat }
        }),
{
}

proof fn later_period_same_thresholds(p: Point)
    ensures
        step_point(p).z_adopt_sq == p.z_adopt_sq,
        step_point(p).z_stop_sq == p.z_stop_sq,
        step_point(p).min_adopt == p.min_adopt,
        step_point(p).max_samples == p.max_samples,
        step_point(p).copy_every == p.copy_every,
        step_point(p).live_every == p.live_every,
        step_point(p).watch_every == p.watch_every,
        step_point(p).cooling_len == p.cooling_len,
{
}

proof fn cooling_end_not_restore(len: nat)
    ensures
        step_phase(Phase::Cooling { left: 1 }, len) == Phase::Idle,
{
}

/// Executable comparison. The bounds keep every product inside `i128`.
pub fn clearly_better_i(z_sq: u64, n: u64, sum: i128, sum_sq: i128) -> (b: bool)
    requires
        z_sq <= 100,
        n <= 10_000,
        -1_000_000 <= sum <= 1_000_000,
        0 <= sum_sq <= 1_000_000_000_000,
    ensures
        b == clearly_better(z_sq as int, n as int, sum as int, sum_sq as int),
{
    if n < 2 || sum <= 0 {
        proof {
            if n < 2 {
                assert(!clearly_better(z_sq as int, n as int, sum as int, sum_sq as int));
            }
            if sum <= 0 {
                assert(!clearly_better(z_sq as int, n as int, sum as int, sum_sq as int));
            }
        }
        return false;
    }
    proof {
        assert(2 <= n);
        assert(0 < sum);
        assert(sum <= 1_000_000);
        assert(0 < (sum as int) * (sum as int) <= 1_000_000_000_000) by (nonlinear_arith)
            requires
                0 < sum <= 1_000_000,
        ;
        assert(0 <= (n as int) <= 10_000);
        assert(0 <= (n as int) * (sum_sq as int) <= 10_000_000_000_000_000) by (nonlinear_arith)
            requires
                0 <= (n as int) <= 10_000,
                0 <= sum_sq <= 1_000_000_000_000,
        ;
    }
    let sum2 = sum * sum;
    let n_i: i128 = n as i128;
    let scaled = n_i * sum_sq;
    let moment_i = scaled - sum2;
    proof {
        assert(0 < n_i - 1 <= 10_000);
        assert(0 < (sum2 as int) * ((n_i as int) - 1) <= 10_000_000_000_000_000) by (nonlinear_arith)
            requires
                0 < sum2 <= 1_000_000_000_000,
                0 < n_i - 1 <= 10_000,
        ;
        assert(-1_000_000_000_000 <= moment_i <= 10_000_000_000_000_000);
        assert(-100_000_000_000_000 <= (z_sq as int) * (moment_i as int) <= 1_000_000_000_000_000_000)
            by (nonlinear_arith)
            requires
                0 <= z_sq <= 100,
                -1_000_000_000_000 <= moment_i <= 10_000_000_000_000_000,
        ;
    }
    let left = sum2 * (n_i - 1);
    let right = (z_sq as i128) * moment_i;
    proof {
        assert(moment_i as int == moment(n as int, sum as int, sum_sq as int));
        assert(left as int == (sum as int) * (sum as int) * ((n as int) - 1));
        assert(right as int == (z_sq as int) * moment(n as int, sum as int, sum_sq as int));
    }
    left > right
}

} // verus!
