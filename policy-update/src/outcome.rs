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
//! outcome). The logarithm is [`log2_fixed`], a fixed-point lookup table
//! with [`LOG_FRAC_BITS`] fraction bits; no floats are used.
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
//! On the clamped range [1, 65,536], [`log2_fixed`] reads a fixed lookup
//! table of `floor(256 · log2 x)`: 65,536 `u16` entries, the largest 4,096.
//! The table is built at compile time by a `const fn` from the classic
//! bit-by-bit algorithm, which is used only to build it: take the integer
//! part from the highest set bit, normalise the input to `[1, 2)` in Q30,
//! then square repeatedly, reading one fraction bit per squaring. Above the
//! clamped range (which [`costs`] never reaches) [`log2_fixed`] keeps its
//! old meaning and runs the same routine at run time; there each squaring
//! truncates, so in general the low bit can be one below the true floor.
//!
//! Tested: at every input of the clamped range the table equals
//! `floor(256 · log2 x)` checked with exact integer arithmetic (`x^256`
//! has `floor(256 · log2 x) + 1` bits; no floats) and equals the bit-by-bit
//! routine; the result is non-decreasing over the whole outcome range
//! (exhaustively over [1, 131,072], and on random `u64` pairs) and exact at
//! every power of two in `u64`.
//!
//! Matches the accepted default (fixed-point lookup table;
//! `DEFAULTS-USED.md` D4).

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

/// Entries of [`LOG2_TABLE`]: one per input in [1, 65,536].
const TABLE_LEN: usize = 1 << 16;

/// `LOG2_TABLE[x - 1] = floor(256 · log2 x)` for x in [1, 65,536]; built at
/// compile time by [`log2_bitwise`].
static LOG2_TABLE: [u16; TABLE_LEN] = build_table();

/// Fill the table from the bit-by-bit routine. Every value is at most
/// 4,096, so the `u16` conversion is exact.
const fn build_table() -> [u16; TABLE_LEN] {
    let mut table = [0u16; TABLE_LEN];
    let mut i = 0;
    while i < TABLE_LEN {
        table[i] = log2_bitwise(i as u64 + 1) as u16;
        i += 1;
    }
    table
}

/// The bit-by-bit fixed-point `log2` (0 for `x = 0`). Builds
/// [`LOG2_TABLE`], and serves [`log2_fixed`] above the table's range.
const fn log2_bitwise(x: u64) -> u32 {
    if x == 0 {
        return 0;
    }
    let k = 63 - x.leading_zeros();
    // Normalise to y in [2^Q, 2^(Q+1)), i.e. x / 2^k in Q30.
    let mut y = if k >= Q { x >> (k - Q) } else { x << (Q - k) };
    let mut frac = 0u32;
    let mut bit = 0;
    while bit < LOG_FRAC_BITS {
        y = (y * y) >> Q;
        frac <<= 1;
        if y >= 2 << Q {
            y >>= 1;
            frac |= 1;
        }
        bit += 1;
    }
    (k << LOG_FRAC_BITS) | frac
}

/// `log2(x)` in fixed point with [`LOG_FRAC_BITS`] fraction bits, rounded
/// down; `None` for `x = 0`. On [1, 65,536] it reads the lookup table, exactly
/// the floor (tested). Above that range it runs the bit-by-bit routine,
/// which can be one unit in the last place below the floor.
#[must_use]
pub fn log2_fixed(x: u64) -> Option<u32> {
    if x == 0 {
        return None;
    }
    let from_table = usize::try_from(x - 1).ok().and_then(|i| LOG2_TABLE.get(i));
    Some(match from_table {
        Some(&v) => u32::from(v),
        None => log2_bitwise(x),
    })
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

    /// `a * a` for a little-endian `u64`-limb integer, exactly (schoolbook;
    /// each step is at most `(2^64 - 1)^2 + 2 (2^64 - 1) < 2^128`).
    fn square(a: &[u64]) -> Vec<u64> {
        let mut out = vec![0u64; 2 * a.len()];
        for (i, &ai) in a.iter().enumerate() {
            let mut carry = 0u128;
            for (j, &aj) in a.iter().enumerate() {
                let cur = u128::from(out[i + j]) + u128::from(ai) * u128::from(aj) + carry;
                out[i + j] = cur as u64;
                carry = cur >> 64;
            }
            out[i + a.len()] = carry as u64;
        }
        while out.last() == Some(&0) {
            out.pop();
        }
        out
    }

    /// Against exact integer arithmetic (no floats), over every input of
    /// the clamped range [1, 65,536]: `t = floor(256 · log2 x)` exactly
    /// when `2^t <= x^256 < 2^(t+1)`, that is when `x^256` has `t + 1`
    /// bits. `x^256` is computed exactly by eight squarings.
    #[test]
    fn equals_the_exact_floor_on_the_clamped_range() {
        assert_eq!(1u32 << LOG_FRAC_BITS, 256);
        let mut equal = 0u32;
        for x in 1..=(OUTCOME_MAX as u64) {
            let mut p = vec![x];
            for _ in 0..LOG_FRAC_BITS {
                p = square(&p);
            }
            let top = *p.last().unwrap();
            let bits = 64 * (p.len() as u64 - 1) + u64::from(64 - top.leading_zeros());
            let got = u64::from(log2_fixed(x).unwrap());
            assert_eq!(got, bits - 1, "{x}");
            equal += 1;
        }
        println!("log2_fixed equals the exact floor on {equal} of {OUTCOME_MAX} inputs");
        assert_eq!(i64::from(equal), OUTCOME_MAX);
    }

    /// The exact-power helper itself, on values small enough to check by
    /// `u128` arithmetic, and across limb boundaries.
    #[test]
    fn square_is_exact() {
        for x in [0u64, 1, 2, 3, 0xFFFF_FFFF, u64::MAX] {
            let want = u128::from(x) * u128::from(x);
            let got = square(&[x]);
            let lo = got.first().copied().unwrap_or(0);
            let hi = got.get(1).copied().unwrap_or(0);
            assert_eq!((u128::from(hi) << 64) | u128::from(lo), want, "{x}");
        }
        // (2^64)^2 = 2^128; (2^128 - 1)^2 = 2^256 - 2^129 + 1.
        assert_eq!(square(&[0, 1]), [0, 0, 1]);
        assert_eq!(
            square(&[u64::MAX, u64::MAX]),
            [1, 0, u64::MAX - 1, u64::MAX]
        );
    }

    /// The table holds exactly what the bit-by-bit routine computes at
    /// every input it covers, `log2_fixed` reads it there, and above the
    /// table `log2_fixed` is the bit-by-bit routine.
    #[test]
    fn table_equals_the_bitwise_routine() {
        assert_eq!(LOG2_TABLE.len() as i64, OUTCOME_MAX);
        for x in 1..=(OUTCOME_MAX as u64) {
            let entry = u32::from(LOG2_TABLE[(x - 1) as usize]);
            assert_eq!(entry, log2_bitwise(x), "{x}");
            assert_eq!(log2_fixed(x), Some(entry), "{x}");
        }
        assert_eq!(i64::from(*LOG2_TABLE.iter().max().unwrap()), LOG_MAX);
        let mut rng = policy_poc::rng::SplitMix64::new(0x7AB1E);
        for x in [OUTCOME_MAX as u64 + 1, u64::MAX] {
            assert_eq!(log2_fixed(x), Some(log2_bitwise(x)), "{x}");
        }
        for _ in 0..10_000 {
            let x = (rng.next_u64() >> rng.below(47)).max(OUTCOME_MAX as u64 + 1);
            assert_eq!(log2_fixed(x), Some(log2_bitwise(x)), "{x}");
        }
    }
}
