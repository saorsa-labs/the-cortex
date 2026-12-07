//! Integer outcome distributions for the null model, drawn from the
//! crate's SHA-256 counter-mode PRF.
//!
//! Every draw is integer-only. [`Draws`] cuts each 64-bit PRF word into
//! four 16-bit chunks, so one PRF block (four words) serves sixteen small
//! draws; [`Draws::below`] rejects out-of-range chunks, so it has negligible
//! modulo bias (fallback after 64 rejections).

use cortex_policy_update::hash::Hash32;
use cortex_policy_update::outcome::Outcome;
use cortex_policy_update::prf::{Prf, MAX_DRAWS};

/// A stream of small uniform integers from the crate PRF.
pub struct Draws {
    prf: Prf,
    word: u64,
    chunks_left: u32,
}

impl Draws {
    /// A stream keyed by `seed`.
    pub fn new(seed: Hash32) -> Self {
        Self {
            prf: Prf::new(seed),
            word: 0,
            chunks_left: 0,
        }
    }

    fn chunk16(&mut self) -> u32 {
        if self.chunks_left == 0 {
            self.word = self.prf.next_u64();
            self.chunks_left = 4;
        }
        self.chunks_left -= 1;
        let c = (self.word & 0xFFFF) as u32;
        self.word >>= 16;
        c
    }

    /// Uniform in `0..n` for `1 <= n <= 65,536` (0 for `n = 0`; `n` above
    /// 65,536 is treated as 65,536). Rejection sampling on 16-bit chunks,
    /// capped at the PRF's [`MAX_DRAWS`] tries (each rejected with
    /// probability below 1/2), then reduced mod `n`.
    pub fn below(&mut self, n: u32) -> u32 {
        let n = n.min(1 << 16);
        if n == 0 {
            return 0;
        }
        let threshold = ((1u32 << 16) - n) % n;
        let mut x = self.chunk16();
        for _ in 1..MAX_DRAWS {
            if x >= threshold {
                break;
            }
            x = self.chunk16();
        }
        x % n
    }
}

/// A named integer outcome distribution (larger is better).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dist {
    /// Uniform on `1..=65,536`, the whole clamp range.
    Uniform,
    /// Log-normal-like: a log2 value in 1/256 doublings, `11·256` plus the
    /// sum of four uniform `0..1,024` draws minus 2,046 (mean 11 doublings,
    /// sd about 2.3), turned into a value by a piecewise-linear `2^x`
    /// (`(256 + frac) << int >> 8`). Median about 2,048; about 1.5% of
    /// draws pass 65,536 and are clamped to it.
    Heavy,
    /// 10% timeouts, 5% zero delivery (both clamp to `OUTCOME_MIN`), and
    /// otherwise uniform on `30,000..=60,000`.
    Timeouts,
}

impl Dist {
    /// Every distribution, in report order.
    pub const ALL: [Dist; 3] = [Dist::Uniform, Dist::Heavy, Dist::Timeouts];

    /// The CLI name.
    pub const fn name(self) -> &'static str {
        match self {
            Dist::Uniform => "uniform",
            Dist::Heavy => "heavy",
            Dist::Timeouts => "timeouts",
        }
    }

    /// Stable code for seed derivation.
    pub const fn code(self) -> u8 {
        match self {
            Dist::Uniform => 0,
            Dist::Heavy => 1,
            Dist::Timeouts => 2,
        }
    }

    /// Parse a CLI name.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.name() == s)
    }

    /// One-line definition for the report.
    pub const fn definition(self) -> &'static str {
        match self {
            Dist::Uniform => "uniform integer on 1..=65,536 (the whole clamp range)",
            Dist::Heavy => {
                "log-normal-like: L = 11*256 + (sum of 4 uniform 0..1,024) - 2,046 in 1/256 \
                 doublings (mean 11, sd about 2.3 doublings); value = ((256 + L mod 256) << (L / 256)) >> 8 \
                 (piecewise-linear 2^x); median about 2,048; values above 65,536 clamp to 65,536"
            }
            Dist::Timeouts => {
                "10% Timeout, 5% Value(0) (both clamp to OUTCOME_MIN = 1, the worst), \
                 85% uniform on 30,000..=60,000"
            }
        }
    }

    /// One outcome.
    pub fn draw(self, d: &mut Draws) -> Outcome {
        match self {
            Dist::Uniform => Outcome::Value(1 + i64::from(d.below(1 << 16))),
            Dist::Heavy => Outcome::Value(heavy_value(d)),
            Dist::Timeouts => match d.below(100) {
                0..=9 => Outcome::Timeout,
                10..=14 => Outcome::Value(0),
                _ => Outcome::Value(30_000 + i64::from(d.below(30_001))),
            },
        }
    }
}

fn heavy_value(d: &mut Draws) -> i64 {
    let sum: i64 = (0..4).map(|_| i64::from(d.below(1_024))).sum();
    // Always in 770..=4,862, so positive and the shift is at most 18.
    let l = 11 * 256 + sum - 2_046;
    ((256 + (l & 255)) << (l >> 8)) >> 8
}

/// Add a real effect to the policy arm (0 under the null). A timeout stays
/// a timeout; values are clamped later by the crate's `costs`.
pub fn with_effect(o: Outcome, effect: i64) -> Outcome {
    match o {
        Outcome::Value(v) => Outcome::Value(v.saturating_add(effect)),
        Outcome::Timeout => Outcome::Timeout,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cortex_policy_update::outcome::{costs, OUTCOME_MAX, OUTCOME_MIN};
    use cortex_policy_update::sha256;

    #[test]
    fn below_in_range_and_covers_small_ranges() {
        let mut d = Draws::new(sha256(b"below"));
        for n in [1u32, 2, 3, 10, 500, 1_000, 30_001, 65_536] {
            let mut seen_top = false;
            for _ in 0..20_000 {
                let x = d.below(n);
                assert!(x < n);
                seen_top |= x == n - 1;
            }
            assert!(seen_top || n > 1_000, "{n}");
        }
        assert_eq!(d.below(0), 0);
    }

    #[test]
    fn distributions_stay_in_shape() {
        let mut d = Draws::new(sha256(b"dists"));
        let mut timeouts = 0;
        let mut floor = 0;
        let mut heavy_top = 0;
        for _ in 0..20_000 {
            let u = Dist::Uniform.draw(&mut d).clamped();
            assert!((OUTCOME_MIN..=OUTCOME_MAX).contains(&u));
            let Outcome::Value(h) = Dist::Heavy.draw(&mut d) else {
                panic!("heavy gives values");
            };
            assert!((8..=(1 << 19)).contains(&h), "{h}");
            heavy_top += i32::from(h >= OUTCOME_MAX);
            let t = Dist::Timeouts.draw(&mut d);
            timeouts += i32::from(t == Outcome::Timeout);
            floor += i32::from(costs(t) == costs(Outcome::Timeout));
        }
        // About 10% timeouts and 15% at the floor (loose bounds).
        assert!((1_600..2_400).contains(&timeouts), "{timeouts}");
        assert!((2_500..3_500).contains(&floor), "{floor}");
        assert!((100..600).contains(&heavy_top), "{heavy_top}");
    }

    #[test]
    fn effect_shifts_values_only() {
        assert_eq!(with_effect(Outcome::Value(5), 7), Outcome::Value(12));
        assert_eq!(with_effect(Outcome::Timeout, 7), Outcome::Timeout);
    }
}
