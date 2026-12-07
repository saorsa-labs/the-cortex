//! A counter-mode PRF over SHA-256.
//!
//! Block `b` is `hash_domain("cortex-prf-v1", seed || b as u64 BE)`; each block
//! yields four big-endian `u64` words. Word `n` of the stream is word `n % 4`
//! of block `n / 4`, so every output is a pure function of the seed and the
//! word counter.
//!
//! The design text suggests ChaCha8. This crate uses SHA-256 in counter mode
//! instead, so it needs no new dependency and can be tested against the FIPS
//! 180-4 vectors (see `DEFAULTS-USED.md`).

use crate::hash::{domain_hasher, Hash32};

const PRF_DOMAIN: &[u8] = b"cortex-prf-v1";

/// Most words [`Prf::below`] draws for one value.
pub const MAX_DRAWS: u32 = 64;

/// Deterministic random stream keyed by a 32-byte seed.
#[derive(Debug, Clone)]
pub struct Prf {
    seed: Hash32,
    counter: u64,
    block: [u8; 32],
    block_index: Option<u64>,
}

impl Prf {
    /// A stream at word 0 for `seed`.
    #[must_use]
    pub const fn new(seed: Hash32) -> Self {
        Self {
            seed,
            counter: 0,
            block: [0; 32],
            block_index: None,
        }
    }

    /// Number of `u64` words drawn so far.
    #[must_use]
    pub const fn counter(&self) -> u64 {
        self.counter
    }

    /// The next 64 pseudo-random bits.
    pub fn next_u64(&mut self) -> u64 {
        let block_index = self.counter / 4;
        if self.block_index != Some(block_index) {
            let mut h = domain_hasher(PRF_DOMAIN);
            h.update(&self.seed.0);
            h.update(&block_index.to_be_bytes());
            self.block = h.finish().0;
            self.block_index = Some(block_index);
        }
        let word = (self.counter % 4) as usize * 8;
        self.counter = self.counter.wrapping_add(1);
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(&self.block[word..word + 8]);
        u64::from_be_bytes(bytes)
    }

    /// Uniform in `0..n` by rejection sampling (no modulo bias). Returns 0
    /// when `n == 0`.
    ///
    /// Each draw is rejected with probability below 1/2, so the loop is
    /// capped at [`MAX_DRAWS`] draws; if every one is rejected (probability
    /// below 2^-64) the last draw is reduced mod `n`, with a small bias.
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            return 0;
        }
        // Values below `threshold` are rejected; the accepted range
        // `threshold..2^64` has a length that is a multiple of `n`.
        let threshold = n.wrapping_neg() % n;
        let mut x = self.next_u64();
        for _ in 1..MAX_DRAWS {
            if x >= threshold {
                break;
            }
            x = self.next_u64();
        }
        x % n
    }

    /// Uniform in `lo..=hi`. The bounds are swapped if `lo > hi`.
    pub fn signed_in(&mut self, lo: i64, hi: i64) -> i64 {
        let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        let span = i128::from(hi) - i128::from(lo) + 1;
        match u64::try_from(span) {
            // `lo + k` with `k < span` stays inside `lo..=hi`.
            Ok(span) => (i128::from(lo) + i128::from(self.below(span))) as i64,
            // The span is the whole of i64: every bit pattern is in range.
            Err(_) => self.next_u64() as i64,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::sha256;

    #[test]
    fn deterministic_from_seed() {
        let mut a = Prf::new(sha256(b"seed"));
        let mut b = Prf::new(sha256(b"seed"));
        let mut c = Prf::new(sha256(b"other"));
        let xs: Vec<u64> = (0..64).map(|_| a.next_u64()).collect();
        let ys: Vec<u64> = (0..64).map(|_| b.next_u64()).collect();
        let zs: Vec<u64> = (0..64).map(|_| c.next_u64()).collect();
        assert_eq!(xs, ys);
        assert_ne!(xs, zs);
    }

    #[test]
    fn pure_function_of_seed_and_counter() {
        let seed = sha256(b"pure");
        let mut whole = Prf::new(seed);
        let all: Vec<u64> = (0..13).map(|_| whole.next_u64()).collect();
        // Word n of the stream is word n % 4 of block n / 4.
        for (n, want) in all.iter().enumerate() {
            let mut h = domain_hasher(PRF_DOMAIN);
            h.update(&seed.0);
            h.update(&(n as u64 / 4).to_be_bytes());
            let block = h.finish().0;
            let at = (n % 4) * 8;
            let mut w = [0u8; 8];
            w.copy_from_slice(&block[at..at + 8]);
            assert_eq!(u64::from_be_bytes(w), *want);
        }
    }

    /// Regression pin, not an independent vector: the values were printed
    /// once by this implementation (re-pinned when the domain length prefix
    /// became a u64) and any change to the PRF changes them.
    #[test]
    fn known_answer() {
        let mut p = Prf::new(sha256(b"cortex"));
        let got: Vec<u64> = (0..5).map(|_| p.next_u64()).collect();
        assert_eq!(got, PINNED.to_vec(), "got {got:#018x?}");
    }

    const PINNED: [u64; 5] = [
        0xf4ef_9086_ab4d_182a,
        0x15f4_0812_1e67_ce5b,
        0x50a7_aa2d_525e_15b9,
        0x33ee_f048_5670_ba7a,
        0xc33f_8158_f5aa_f2ce,
    ];

    #[test]
    fn below_is_in_range_and_roughly_uniform() {
        let mut p = Prf::new(sha256(b"uniform"));
        for n in [1u64, 2, 3, 5, 7, 10] {
            let draws = 6_000u64;
            let mut counts = vec![0u64; n as usize];
            for _ in 0..draws {
                let x = p.below(n);
                assert!(x < n);
                counts[x as usize] += 1;
            }
            let expect = draws / n;
            for c in counts {
                // Loose: within 20% of the expected count.
                assert!(c * 5 >= expect * 4 && c * 5 <= expect * 6, "n={n} c={c}");
            }
        }
        assert_eq!(p.below(0), 0);
    }

    #[test]
    fn signed_in_bounds() {
        let mut p = Prf::new(sha256(b"signed"));
        for _ in 0..2_000 {
            let x = p.signed_in(-3, 3);
            assert!((-3..=3).contains(&x));
            let y = p.signed_in(5, -5);
            assert!((-5..=5).contains(&y));
        }
        assert_eq!(p.signed_in(9, 9), 9);
        // Whole range must not overflow.
        let _ = p.signed_in(i64::MIN, i64::MAX);
        let z = p.signed_in(i64::MAX - 1, i64::MAX);
        assert!(z >= i64::MAX - 1);
    }
}
