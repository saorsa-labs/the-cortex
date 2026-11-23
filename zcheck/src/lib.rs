//! The floating comparison is a test of `clearly_better_i`.
//! It is not a proof.

/// Sample mean and sample standard error of `xs`.
pub fn mean_and_se(xs: &[i64]) -> Option<(f64, f64)> {
    if xs.len() < 2 {
        return None;
    }
    let n = xs.len() as f64;
    let mut sum = 0.0;
    for x in xs {
        sum += *x as f64;
    }
    let mean = sum / n;
    let mut m2 = 0.0;
    for x in xs {
        let d = *x as f64 - mean;
        m2 += d * d;
    }
    let se = (m2 / ((n - 1.0) * n)).sqrt();
    Some((mean, se))
}

/// `mean > z * se` with `z = sqrt(z_sq)`, using the floating sample error.
pub fn float_better(z_sq: u64, xs: &[i64]) -> bool {
    let Some((mean, se)) = mean_and_se(xs) else {
        return false;
    };
    if mean <= 0.0 {
        return false;
    }
    let z = (z_sq as f64).sqrt();
    mean > z * se
}

pub fn tally(xs: &[i64]) -> (u64, i128, i128) {
    let mut sum: i128 = 0;
    let mut sum_sq: i128 = 0;
    for x in xs {
        let v = *x as i128;
        sum += v;
        sum_sq += v * v;
    }
    (xs.len() as u64, sum, sum_sq)
}
