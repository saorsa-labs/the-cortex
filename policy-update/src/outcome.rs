//! Integer outcomes and their fixed-point logarithm (`DEFAULTS-USED.md`
//! Q4; V5 spec §4.1 and Q7).
//!
//! An outcome is one decision's result as an integer where **larger is
//! better** (for example a delivery score). Before any statistic sees it,
//! it is clamped into `[OUTCOME_MIN, OUTCOME_MAX]`. A timeout, a zero
//! delivery, or any value below the range scores [`OUTCOME_MIN`], the worst
//! value ([`Outcome::clamped`]).
//!
//! The Trial and the Watch use two measures (V5 spec §2.1): the **typical**
//! outcome (the mean of the logarithm) and the **total** (the mean of the raw
//! outcome). The logarithm is [`log2_fixed`], an integer algorithm with
//! [`LOG_FRAC_BITS`] fraction bits; no floats are used.
//!
//! The z tests in [`crate::ztest`] follow the design study's orientation,
//! where larger means worse for the policy. [`costs`] turns an outcome into
//! that orientation: `typical = LOG_MAX - log2_fixed(v)` and
//! `total = OUTCOME_MAX - v`. Both lie in `[0, MEASURE_BOUND]`. A z test is
//! unchanged by adding a constant and flips sign with a negation, so testing
//! the costs is the same as testing the outcomes the other way round.
//!
//! ## The constants (need simulation)
//!
//! * [`OUTCOME_MIN`] = 1: the log needs a positive input, and a floor of 1
//!   puts a zero outcome exactly 16 doublings below the top. That bounds
//!   how far one timeout can pull the typical measure, so a single zero
//!   cannot swamp the variance (the reason Q4 gives for the clamp).
//! * [`OUTCOME_MAX`] = 65,536 (2¹⁶): a caller scales its outcome into this
//!   range (for example delivered fraction × 65,536). The bound keeps every
//!   cost below 2¹⁶ + 1, which is what keeps the exact split z test inside
//!   `i128` at the arm caps in [`crate::trial`] (see [`crate::ztest`]).
//! * [`LOG_FRAC_BITS`] = 8: the log resolves 1/256 of a doubling (about
//!   0.27%), and `LOG_MAX` = 16 × 256 = 4,096.
//!
//! Nothing here shows these values are right; they need simulation.
//!
//! ## The logarithm
//!
//! [`log2_fixed`] is the classic bit-by-bit algorithm: take the integer part
//! from the highest set bit, normalise the input to `[1, 2)` in Q30, then
//! square repeatedly, reading one fraction bit per squaring. Each squaring
//! truncates, so in general the low bit can be one below the true floor.
//! The result is non-decreasing in the input and exact at powers of two
//! (tested over the whole range), and on every input of the clamped range
//! [1, 65,536] it equals `floor(256 · log2 x)` computed in `f64` (tested
//! exhaustively), the values a lookup table would hold.
//!
//! **Deviation** from the confirmed Q4 default, which names a fixed-point
//! lookup table: this build uses the bit-by-bit integer algorithm. The
//! owner has not yet confirmed this deviation (`DEFAULTS-USED.md` D4).

/// Smallest (worst) outcome. Timeouts and zero delivery score this.
pub const OUTCOME_MIN: i64 = 1;

/// Largest (best) outcome.
pub const OUTCOME_MAX: i64 = 1 << 16;

/// Fraction bits of [`log2_fixed`].
pub const LOG_FRAC_BITS: u32 = 8;

/// `log2_fixed(OUTCOME_MAX)`: 16 in Q8.
pub const LOG_MAX: i64 = 16 << LOG_FRAC_BITS;

/// Every cost from [`costs`] lies in `[0, MEASURE_BOUND]`.
pub const MEASURE_BOUND: i64 = OUTCOME_MAX;

/// Working precision of the squaring loop (fraction bits of the
/// normalised mantissa). `y < 2^31`, so `y * y < 2^62` fits a `u64`.
const Q: u32 = 30;

/// One decision's observed result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    /// A measured value, larger is better. Clamped before use.
    Value(i64),
    /// No result in time. Scores [`OUTCOME_MIN`].
    Timeout,
}

impl Outcome {
    /// The value clamped into `[OUTCOME_MIN, OUTCOME_MAX]`; a timeout is
    /// [`OUTCOME_MIN`].
    #[must_use]
    pub fn clamped(self) -> i64 {
        match self {
            Outcome::Value(v) => v.clamp(OUTCOME_MIN, OUTCOME_MAX),
            Outcome::Timeout => OUTCOME_MIN,
        }
    }
}

/// The two measures of one outcome, as costs (larger is worse).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Costs {
    /// `LOG_MAX - log2_fixed(v)`, in `[0, LOG_MAX]`.
    pub typical: i64,
    /// `OUTCOME_MAX - v`, in `[0, OUTCOME_MAX - OUTCOME_MIN]`.
    pub total: i64,
}

impl Costs {
    /// The cost for `measure`.
    #[must_use]
    pub const fn get(&self, measure: Measure) -> i64 {
        match measure {
            Measure::Typical => self.typical,
            Measure::Total => self.total,
        }
    }
}

/// The Trial's and Watch's two measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    /// Mean of the logarithm of the outcome.
    Typical,
    /// Mean of the raw outcome.
    Total,
}

impl Measure {
    /// Both measures, typical first.
    pub const BOTH: [Measure; 2] = [Measure::Typical, Measure::Total];

    /// Index into a two-element array.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Measure::Typical => 0,
            Measure::Total => 1,
        }
    }
}

/// The costs of an outcome on both measures.
#[must_use]
pub fn costs(outcome: Outcome) -> Costs {
    let v = outcome.clamped();
    // `v >= 1`, so the conversion and the log cannot fail; 0 is a safe
    // fallback that is never used.
    let log = u64::try_from(v).ok().and_then(log2_fixed).unwrap_or(0);
    Costs {
        typical: LOG_MAX - i64::from(log),
        total: OUTCOME_MAX - v,
    }
}

/// `log2(x)` in fixed point with [`LOG_FRAC_BITS`] fraction bits, rounded
/// down (by up to one unit in the last place in general; exactly the floor
/// on [1, 65,536], tested); `None` for `x = 0`.
#[must_use]
pub fn log2_fixed(x: u64) -> Option<u32> {
    if x == 0 {
        return None;
    }
    let k = 63 - x.leading_zeros();
    // Normalise to y in [2^Q, 2^(Q+1)), i.e. x / 2^k in Q30.
    let mut y = if k >= Q { x >> (k - Q) } else { x << (Q - k) };
    let mut frac = 0u32;
    for _ in 0..LOG_FRAC_BITS {
        y = (y * y) >> Q;
        frac <<= 1;
        if y >= 2 << Q {
            y >>= 1;
            frac |= 1;
        }
    }
    Some((k << LOG_FRAC_BITS) | frac)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_and_timeout_score_worst() {
        assert_eq!(Outcome::Timeout.clamped(), OUTCOME_MIN);
        assert_eq!(Outcome::Value(0).clamped(), OUTCOME_MIN);
        assert_eq!(Outcome::Value(i64::MIN).clamped(), OUTCOME_MIN);
        assert_eq!(Outcome::Value(i64::MAX).clamped(), OUTCOME_MAX);
        assert_eq!(Outcome::Value(1234).clamped(), 1234);
        let worst = costs(Outcome::Timeout);
        assert_eq!(worst, costs(Outcome::Value(0)));
        assert_eq!(worst.typical, LOG_MAX);
        assert_eq!(worst.total, OUTCOME_MAX - 1);
        let best = costs(Outcome::Value(OUTCOME_MAX));
        assert_eq!(
            best,
            Costs {
                typical: 0,
                total: 0
            }
        );
    }

    #[test]
    fn exact_at_powers_of_two() {
        assert_eq!(log2_fixed(0), None);
        for k in 0..64u32 {
            assert_eq!(log2_fixed(1u64 << k), Some(k << LOG_FRAC_BITS), "{k}");
        }
        assert_eq!(i64::from(log2_fixed(OUTCOME_MAX as u64).unwrap()), LOG_MAX);
    }

    /// Exhaustive over the clamped range and a margin above it: the log is
    /// non-decreasing, and the costs are non-increasing in the outcome and
    /// stay in `[0, MEASURE_BOUND]`.
    #[test]
    fn monotone_over_the_whole_range() {
        let mut prev = 0u32;
        let mut prev_costs = costs(Outcome::Value(OUTCOME_MIN));
        for x in 1..=(OUTCOME_MAX as u64 * 2) {
            let l = log2_fixed(x).unwrap();
            assert!(l >= prev, "{x}");
            prev = l;
            let c = costs(Outcome::Value(x as i64));
            assert!(c.typical <= prev_costs.typical && c.total <= prev_costs.total);
            assert!((0..=MEASURE_BOUND).contains(&c.typical));
            assert!((0..=MEASURE_BOUND).contains(&c.total));
            prev_costs = c;
        }
    }

    /// Monotone on random pairs across the whole `u64` range too.
    #[test]
    fn monotone_on_random_u64_pairs() {
        let mut rng = policy_poc::rng::SplitMix64::new(0x1062);
        for _ in 0..100_000 {
            let a = rng.next_u64() >> rng.below(64);
            let b = rng.next_u64() >> rng.below(64);
            let (lo, hi) = (a.min(b).max(1), a.max(b).max(1));
            assert!(log2_fixed(lo) <= log2_fixed(hi), "{lo} {hi}");
        }
    }

    /// Against `f64::log2` (floats in this test only), over every input of
    /// the clamped range [1, 65,536]: the result equals the floor of
    /// `log2(x) * 256` computed in `f64`, which is what a lookup table of
    /// those floors would hold.
    #[test]
    fn equals_the_f64_floor_on_the_clamped_range() {
        let mut equal = 0u32;
        for x in 1..=(OUTCOME_MAX as u64) {
            let exact = ((x as f64).log2() * f64::from(1u32 << LOG_FRAC_BITS)).floor() as i64;
            let got = i64::from(log2_fixed(x).unwrap());
            assert_eq!(got, exact, "{x}");
            equal += 1;
        }
        println!("log2_fixed equals the f64 floor on {equal} of {OUTCOME_MAX} inputs");
        assert_eq!(i64::from(equal), OUTCOME_MAX);
    }
}
