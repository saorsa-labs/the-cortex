//! Exact integer z tests (V5 spec §4.2), with no square roots and no floats.
//!
//! The design study's simulation computes a z statistic in floating point
//! and compares it with a threshold `c`. For a rational `c = num/den > 0`,
//! `z ≤ −c` holds exactly when the mean difference has the "worse" sign and
//! its square is at least `c²` times the squared standard error. Clearing
//! denominators gives integer tests (V5 spec §4.2):
//!
//! * **paired worse:** `s1 > 0 ∧ num²·(n·s2 − s1²) ≤ den²·n·s1²`;
//! * **paired better:** the same with `s1 < 0`;
//! * **split worse:** with `diff = S_p·n_r − S_r·n_p`,
//!   `n_p > 0 ∧ n_r > 0 ∧ diff > 0 ∧
//!    num²·(n_r³·(n_p·S2_p − S_p²) + n_p³·(n_r·S2_r − S_r²)) ≤ den²·n_p·n_r·diff²`;
//! * **split better:** the same with `diff < 0`.
//!
//! **Orientation.** As in the study, the inputs are oriented so that larger
//! is worse for the policy (the study's outcomes are costs). Paired inputs
//! are `policy − rule` per pair; split inputs are the two arms, `p` the
//! policy's arm and `r` the other one. [`crate::outcome::costs`] gives this
//! orientation for outcomes where larger is better.
//!
//! **Zero variance.** The simulation clamps a zero variance at 1e-12, so
//! the test then fires exactly on the sign of the mean. The integer forms
//! do the same without a special case: with zero variance the left side is
//! 0 and the right side is positive exactly when the mean is non-zero.
//! Otherwise the clamp does not matter at the Trial's and Watch's arm
//! sizes. For `n ≥ 2` integers that are not all equal, `n·s2 − s1²` is the
//! sum of `(x_i − x_j)²` over pairs, at least `n − 1`, so the population
//! variance is at least `(n − 1)/n²` and the squared standard error of one
//! arm, `var/n`, at least `(n − 1)/n³`; both fall as n grows. The
//! simulation clamps the variance in the paired form (n at most 4,096:
//! `var ≥ 4,095/4,096² > 2.4e-4`) and the squared standard error
//! `var_p/n_p + var_r/n_r` in the split form, which is at least the term
//! of a non-constant arm (each arm at most 32,768: `se² ≥ 32,767/32,768³ >
//! 9.3e-10`). Both are above 1e-12. Beyond these caps (a direct caller
//! with larger sums) the bound can fall below 1e-12, and the exact test
//! may then fire where the clamped float z would not.
//!
//! **Overflow.** Every product is computed with checked `i128` arithmetic.
//! On overflow a test returns [`ZError::Overflow`]; it never wraps and
//! never panics. With inputs in `[0, 2¹⁶]` (or `[−2¹⁶, 2¹⁶]` for paired
//! differences), the counted arm at most 4,096 and the other arm at most
//! 32,768, the largest term is below 2¹²⁷ (the bound is worked in
//! [`crate::trial`] and tested at the caps), so the Trial and Watch never
//! meet the error; they still handle it, conservatively.

use std::cmp::Ordering;

use crate::budget::STOP_Z_HUNDREDTHS;

/// A positive rational threshold `num/den` for `|z|`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Threshold {
    num: u32,
    den: u32,
}

/// The stop threshold, [`STOP_Z_HUNDREDTHS`] hundredths = 2.33 (stop when
/// z ≤ −2.33 on either measure).
pub const STOP: Threshold = Threshold {
    num: STOP_Z_HUNDREDTHS as u32,
    den: 100,
};

impl Threshold {
    /// `num/den`; `None` if either is zero.
    #[must_use]
    pub const fn new(num: u32, den: u32) -> Option<Self> {
        if num == 0 || den == 0 {
            None
        } else {
            Some(Self { num, den })
        }
    }

    /// A threshold in hundredths (the ladder's unit); `None` for zero.
    #[must_use]
    pub const fn hundredths(h: u16) -> Option<Self> {
        Self::new(h as u32, 100)
    }

    /// Numerator.
    #[must_use]
    pub const fn num(&self) -> u32 {
        self.num
    }

    /// Denominator.
    #[must_use]
    pub const fn den(&self) -> u32 {
        self.den
    }
}

/// Integer arithmetic left `i128`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZError {
    /// A sum or product does not fit in `i128`.
    Overflow,
}

impl std::fmt::Display for ZError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("z test arithmetic overflow")
    }
}

impl std::error::Error for ZError {}

/// Count, sum and sum of squares of one stream of integers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sums {
    n: u64,
    s1: i128,
    s2: i128,
}

impl Sums {
    /// Empty sums.
    #[must_use]
    pub const fn new() -> Self {
        Self { n: 0, s1: 0, s2: 0 }
    }

    /// Add one value.
    ///
    /// # Errors
    /// [`ZError::Overflow`] if a sum would leave `i128` or the count would
    /// leave `u64`; nothing changes then.
    pub fn push(&mut self, x: i64) -> Result<(), ZError> {
        let x = i128::from(x);
        let n = self.n.checked_add(1).ok_or(ZError::Overflow)?;
        let s1 = self.s1.checked_add(x).ok_or(ZError::Overflow)?;
        let sq = x.checked_mul(x).ok_or(ZError::Overflow)?;
        let s2 = self.s2.checked_add(sq).ok_or(ZError::Overflow)?;
        *self = Self { n, s1, s2 };
        Ok(())
    }

    /// Number of values.
    #[must_use]
    pub const fn n(&self) -> u64 {
        self.n
    }

    /// Sum of the values.
    #[must_use]
    pub const fn s1(&self) -> i128 {
        self.s1
    }

    /// Sum of the squared values.
    #[must_use]
    pub const fn s2(&self) -> i128 {
        self.s2
    }
}

fn mul(a: i128, b: i128) -> Result<i128, ZError> {
    a.checked_mul(b).ok_or(ZError::Overflow)
}

fn sub(a: i128, b: i128) -> Result<i128, ZError> {
    a.checked_sub(b).ok_or(ZError::Overflow)
}

fn add(a: i128, b: i128) -> Result<i128, ZError> {
    a.checked_add(b).ok_or(ZError::Overflow)
}

fn squared(c: Threshold) -> (i128, i128) {
    let num = i128::from(c.num);
    let den = i128::from(c.den);
    (num * num, den * den)
}

/// `n·s2 − s1²`, which is `n²` times the population variance.
fn scaled_var(s: &Sums) -> Result<i128, ZError> {
    sub(mul(i128::from(s.n), s.s2)?, mul(s.s1, s.s1)?)
}

/// The paired test's sign term and the two sides of its inequality,
/// `(s1, num²·(n·s2 − s1²), den²·n·s1²)`.
pub(crate) fn paired_sides(s: &Sums, c: Threshold) -> Result<(i128, i128, i128), ZError> {
    let (num2, den2) = squared(c);
    let lhs = mul(num2, scaled_var(s)?)?;
    let rhs = mul(mul(den2, i128::from(s.n))?, mul(s.s1, s.s1)?)?;
    Ok((s.s1, lhs, rhs))
}

/// The split test's sign term and the two sides of its inequality,
/// `(diff, num²·(n_r³·A_p + n_p³·A_r), den²·n_p·n_r·diff²)`; the sign term
/// is 0 when either arm is empty.
pub(crate) fn split_sides(p: &Sums, r: &Sums, c: Threshold) -> Result<(i128, i128, i128), ZError> {
    if p.n == 0 || r.n == 0 {
        return Ok((0, 0, 0));
    }
    let (num2, den2) = squared(c);
    let np = i128::from(p.n);
    let nr = i128::from(r.n);
    let diff = sub(mul(p.s1, nr)?, mul(r.s1, np)?)?;
    let nr3 = mul(mul(nr, nr)?, nr)?;
    let np3 = mul(mul(np, np)?, np)?;
    let var = add(mul(nr3, scaled_var(p)?)?, mul(np3, scaled_var(r)?)?)?;
    let lhs = mul(num2, var)?;
    let rhs = mul(mul(den2, mul(np, nr)?)?, mul(diff, diff)?)?;
    Ok((diff, lhs, rhs))
}

fn fires(sign: i128, want: Ordering, lhs: i128, rhs: i128) -> bool {
    sign.cmp(&0) == want && lhs <= rhs
}

/// Paired test: z ≤ −c, the policy clearly worse.
///
/// # Errors
/// [`ZError::Overflow`].
pub fn paired_worse(s: &Sums, c: Threshold) -> Result<bool, ZError> {
    let (sign, lhs, rhs) = paired_sides(s, c)?;
    Ok(fires(sign, Ordering::Greater, lhs, rhs))
}

/// Paired test: z ≥ c, the policy clearly better.
///
/// # Errors
/// [`ZError::Overflow`].
pub fn paired_better(s: &Sums, c: Threshold) -> Result<bool, ZError> {
    let (sign, lhs, rhs) = paired_sides(s, c)?;
    Ok(fires(sign, Ordering::Less, lhs, rhs))
}

/// Split (two-sample) test: z ≤ −c, the policy's arm `p` clearly worse
/// than the other arm `r`.
///
/// # Errors
/// [`ZError::Overflow`].
pub fn split_worse(p: &Sums, r: &Sums, c: Threshold) -> Result<bool, ZError> {
    let (sign, lhs, rhs) = split_sides(p, r, c)?;
    Ok(fires(sign, Ordering::Greater, lhs, rhs))
}

/// Split (two-sample) test: z ≥ c, the policy's arm `p` clearly better
/// than the other arm `r`.
///
/// # Errors
/// [`ZError::Overflow`].
pub fn split_better(p: &Sums, r: &Sums, c: Threshold) -> Result<bool, ZError> {
    let (sign, lhs, rhs) = split_sides(p, r, c)?;
    Ok(fires(sign, Ordering::Less, lhs, rhs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::budget::ADOPT_Z_LADDER;
    use policy_poc::rng::SplitMix64;

    fn sums(xs: &[i64]) -> Sums {
        let mut s = Sums::new();
        for &x in xs {
            s.push(x).unwrap();
        }
        s
    }

    #[test]
    fn threshold_constructors() {
        assert_eq!(Threshold::new(0, 1), None);
        assert_eq!(Threshold::new(1, 0), None);
        assert_eq!(Threshold::hundredths(STOP_Z_HUNDREDTHS), Some(STOP));
        assert_eq!((STOP.num(), STOP.den()), (233, 100));
        assert_eq!(Threshold::hundredths(0), None);
    }

    #[test]
    fn empty_never_fires() {
        let e = Sums::new();
        let x = sums(&[5, 6]);
        assert!(!paired_worse(&e, STOP).unwrap());
        assert!(!paired_better(&e, STOP).unwrap());
        for (p, r) in [(&e, &x), (&x, &e), (&e, &e)] {
            assert!(!split_worse(p, r, STOP).unwrap());
            assert!(!split_better(p, r, STOP).unwrap());
        }
    }

    /// Zero variance: fires exactly on the sign of the mean.
    #[test]
    fn zero_variance_fires_on_sign() {
        let big = Threshold::new(u32::MAX, 1).unwrap();
        assert!(paired_worse(&sums(&[3, 3, 3]), big).unwrap());
        assert!(!paired_better(&sums(&[3, 3, 3]), big).unwrap());
        assert!(paired_better(&sums(&[-1]), big).unwrap());
        assert!(!paired_worse(&sums(&[0, 0]), big).unwrap());
        assert!(!paired_better(&sums(&[0, 0]), big).unwrap());
        let (a, b) = (sums(&[7, 7]), sums(&[4, 4, 4]));
        assert!(split_worse(&a, &b, big).unwrap());
        assert!(split_better(&b, &a, big).unwrap());
        assert!(!split_worse(&a, &a, big).unwrap());
        assert!(!split_better(&a, &a, big).unwrap());
    }

    /// Worse and better never both hold (V5 E2).
    #[test]
    fn worse_and_better_exclusive() {
        let mut rng = SplitMix64::new(0xE2);
        for _ in 0..20_000 {
            let n = 1 + rng.below(20) as usize;
            let xs: Vec<i64> = (0..n).map(|_| rng.below(21) as i64 - 10).collect();
            let ys: Vec<i64> = (0..1 + rng.below(20))
                .map(|_| rng.below(21) as i64)
                .collect();
            let c = Threshold::new(1 + rng.below(400) as u32, 100).unwrap();
            let (s, t) = (sums(&xs), sums(&ys));
            assert!(!(paired_worse(&s, c).unwrap() && paired_better(&s, c).unwrap()));
            assert!(!(split_worse(&s, &t, c).unwrap() && split_better(&s, &t, c).unwrap()));
        }
    }

    #[test]
    fn overflow_is_an_error_not_a_panic() {
        let mut s = Sums::new();
        s.push(i64::MAX).unwrap();
        s.push(i64::MAX).unwrap();
        assert_eq!(paired_worse(&s, STOP), Err(ZError::Overflow));
        assert_eq!(split_worse(&s, &s, STOP), Err(ZError::Overflow));
        assert_eq!(split_better(&s, &sums(&[1]), STOP), Err(ZError::Overflow));
        // Push never wraps: the s2 sum overflows before the s1 sum.
        let mut t = Sums::new();
        let mut hit = false;
        for _ in 0..10 {
            if t.push(i64::MIN).is_err() {
                hit = true;
                break;
            }
        }
        assert!(hit);
        let before = t;
        assert_eq!(t.push(i64::MIN), Err(ZError::Overflow));
        assert_eq!(t, before);
    }

    /// The worst case the Trial and Watch can build: the counted arm at
    /// 4,096, the other arm at its cap 32,768, values at the ends of
    /// `[0, 2^16]` chosen to maximise each term, and the largest ladder
    /// threshold. No overflow.
    #[test]
    fn no_overflow_at_the_caps() {
        let b = crate::outcome::MEASURE_BOUND;
        let counted = 4_096u64;
        let other = crate::trial::OTHER_ARM_CAP;
        let fill = |n: u64, f: &dyn Fn(u64) -> i64| {
            let mut s = Sums::new();
            for i in 0..n {
                s.push(f(i)).unwrap();
            }
            s
        };
        let half = |i: u64| if i % 2 == 0 { 0 } else { b };
        let top = |_| b;
        let zero = |_| 0;
        let top_c = Threshold::hundredths(ADOPT_Z_LADDER[3]).unwrap();
        for (p, r) in [
            (fill(counted, &half), fill(other, &half)),
            (fill(counted, &top), fill(other, &zero)),
            (fill(counted, &zero), fill(other, &top)),
            (fill(other, &half), fill(counted, &half)),
            (fill(other, &top), fill(counted, &zero)),
        ] {
            for c in [STOP, top_c] {
                split_worse(&p, &r, c).unwrap();
                split_better(&p, &r, c).unwrap();
            }
        }
        let paired_half = fill(counted, &|i| if i % 2 == 0 { -b } else { b });
        let paired_top = fill(counted, &|_| b);
        for c in [STOP, top_c] {
            paired_worse(&paired_half, c).unwrap();
            paired_worse(&paired_top, c).unwrap();
        }
    }

    // ---- Exact versus floating-point z (floats in this test only). ----

    #[derive(Default)]
    struct Tally {
        cases: u64,
        decisions: u64,
        agree: u64,
        tie_mismatch: u64,
        tie_agree: u64,
        other_mismatch: u64,
    }

    impl Tally {
        fn record(&mut self, exact: bool, float: bool, tie: bool) {
            self.decisions += 1;
            match (exact == float, tie) {
                (true, false) => self.agree += 1,
                (true, true) => self.tie_agree += 1,
                (false, true) => self.tie_mismatch += 1,
                (false, false) => self.other_mismatch += 1,
            }
        }
    }

    /// Whether the worse and the better check sit on an exact threshold
    /// tie: `lhs == rhs` with that check's own sign (worse: positive, as
    /// in `fires`; better: negative). The check of the opposite sign is
    /// not a tie: it clearly does not fire.
    fn ties(sign: i128, lhs: i128, rhs: i128) -> (bool, bool) {
        let eq = lhs == rhs;
        (eq && sign > 0, eq && sign < 0)
    }

    fn mean_var(xs: &[i64]) -> (f64, f64) {
        let n = xs.len() as f64;
        let mean = xs.iter().map(|&x| x as f64).sum::<f64>() / n;
        let var = xs
            .iter()
            .map(|&x| {
                let d = x as f64 - mean;
                d * d
            })
            .sum::<f64>()
            / n;
        (mean, var)
    }

    /// A float paired z written here to the simulation's formula,
    /// `−mean / sqrt(max(var, 1e-12) / n)` (not the simulation's code).
    fn float_paired_z(d: &[i64]) -> f64 {
        let (mean, var) = mean_var(d);
        -mean / (var.max(1e-12) / d.len() as f64).sqrt()
    }

    /// A float split z written here to the simulation's formula,
    /// `(mean_r − mean_p) / se`, with the same
    /// 1e-12 clamp applied to the squared standard error.
    fn float_split_z(p: &[i64], r: &[i64]) -> f64 {
        let (mp, vp) = mean_var(p);
        let (mr, vr) = mean_var(r);
        let se2 = vp / p.len() as f64 + vr / r.len() as f64;
        (mr - mp) / se2.max(1e-12).sqrt()
    }

    fn as_f64(c: Threshold) -> f64 {
        f64::from(c.num) / f64::from(c.den)
    }

    fn random_threshold(rng: &mut SplitMix64) -> (Threshold, Threshold) {
        let adopt = ADOPT_Z_LADDER[rng.below(4) as usize];
        (STOP, Threshold::hundredths(adopt).unwrap())
    }

    /// Values with a random spread and a random shift, so that z lands near
    /// the thresholds often. Small ranges make exact ties possible.
    fn random_stream(rng: &mut SplitMix64, n: usize, shift: i64) -> Vec<i64> {
        let spread = [1, 2, 3, 5, 10, 100, 65_536][rng.below(7) as usize];
        (0..n)
            .map(|_| rng.below(spread as u64 + 1) as i64 - spread / 2 + shift)
            .collect()
    }

    fn random_n(rng: &mut SplitMix64) -> usize {
        match rng.below(10) {
            0..=5 => 1 + rng.below(16) as usize,
            6..=8 => 1 + rng.below(128) as usize,
            _ => 1 + rng.below(4_096) as usize,
        }
    }

    /// Tested, not proved: the exact paired test agrees with a float z
    /// written in this test to the simulation's formula on 200,000 random
    /// integer samples, at the stop
    /// threshold and a random ladder threshold, worse and better.
    /// Disagreements are counted in two classes: exact threshold ties
    /// (`lhs == rhs` with the sign condition holding, where the float may
    /// round either way) and all others. Both must be 0 at the fixed seed.
    /// The float reference uses only `f64` `+ - * /`, `max` and `sqrt` (no
    /// `powi` or `log2`); its result rests on the host's `f64` arithmetic,
    /// so on another target the tie count could differ. The exact tests
    /// themselves use no floats.
    #[test]
    fn exact_paired_matches_float_z() {
        let mut rng = SplitMix64::new(0x2A1_7E57);
        let mut t = Tally::default();
        for _ in 0..200_000 {
            let n = random_n(&mut rng);
            let shift = rng.below(7) as i64 - 3;
            let d = random_stream(&mut rng, n, shift);
            let s = sums(&d);
            let z = float_paired_z(&d);
            let (stop, adopt) = random_threshold(&mut rng);
            for c in [stop, adopt] {
                let (sign, lhs, rhs) = paired_sides(&s, c).unwrap();
                let (tie_worse, tie_better) = ties(sign, lhs, rhs);
                t.record(paired_worse(&s, c).unwrap(), z <= -as_f64(c), tie_worse);
                t.record(paired_better(&s, c).unwrap(), z >= as_f64(c), tie_better);
            }
            t.cases += 1;
        }
        report("paired", &t);
    }

    /// Tested, not proved: as above for the split (two-sample) test.
    #[test]
    fn exact_split_matches_float_z() {
        let mut rng = SplitMix64::new(0x5B1_7E57);
        let mut t = Tally::default();
        for _ in 0..200_000 {
            let (np, nr) = (random_n(&mut rng), random_n(&mut rng));
            let shift = rng.below(7) as i64 - 3;
            let p = random_stream(&mut rng, np, shift);
            let r = random_stream(&mut rng, nr, 0);
            let (sp, sr) = (sums(&p), sums(&r));
            let z = float_split_z(&p, &r);
            let (stop, adopt) = random_threshold(&mut rng);
            for c in [stop, adopt] {
                let (sign, lhs, rhs) = split_sides(&sp, &sr, c).unwrap();
                let (tie_worse, tie_better) = ties(sign, lhs, rhs);
                t.record(
                    split_worse(&sp, &sr, c).unwrap(),
                    z <= -as_f64(c),
                    tie_worse,
                );
                t.record(
                    split_better(&sp, &sr, c).unwrap(),
                    z >= as_f64(c),
                    tie_better,
                );
            }
            t.cases += 1;
        }
        report("split", &t);
    }

    fn report(name: &str, t: &Tally) {
        println!(
            "{name}: cases {} decisions {} agree {} tie-agree {} tie-mismatch {} other-mismatch {}",
            t.cases, t.decisions, t.agree, t.tie_agree, t.tie_mismatch, t.other_mismatch
        );
        assert_eq!(t.cases, 200_000);
        assert_eq!(t.decisions, 800_000);
        assert_eq!(
            t.agree + t.tie_agree + t.tie_mismatch + t.other_mismatch,
            t.decisions
        );
        assert_eq!(t.other_mismatch, 0, "{name}: non-tie mismatches");
        // The seeds are fixed, and at them no tie mismatches either.
        assert_eq!(t.tie_mismatch, 0, "{name}: tie mismatches");
    }
}
