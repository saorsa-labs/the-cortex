//! Helpers for the floating comparison.
//!
//! The comparison in `tests/` is a test of the integer rule. It is not a proof.

/// Population mean and standard error of `xs`, with the variance clamped at `1e-12`.
pub fn population_z(xs: &[i64]) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    let n = xs.len() as f64;
    let sum: i128 = xs.iter().map(|x| *x as i128).sum();
    let sum_sq: i128 = xs.iter().map(|x| (*x as i128) * (*x as i128)).sum();
    let mean = sum as f64 / n;
    let variance = (sum_sq as f64) / n - mean * mean;
    let clamped = variance.max(1e-12);
    Some(-mean / (clamped / n).sqrt())
}
