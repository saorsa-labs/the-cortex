//! This is a test. It is not a proof.
//!
//! For integer samples that fit exactly in `f64`, the executable comparison
//! agrees with `mean > z * se` whenever the two sides are not tied.

use trial_watch::clearly_better_i;
use zcheck::{float_better, tally};

fn agrees(z_sq: u64, xs: &[i64]) {
    let (n, sum, sum_sq) = tally(xs);
    let integer = clearly_better_i(z_sq, n, sum, sum_sq);
    let floating = float_better(z_sq, xs);
    assert_eq!(integer, floating, "z_sq {z_sq} sample {xs:?}");
}

#[test]
fn zero_error_positive_mean_is_better() {
    agrees(9, &[4, 4, 4, 4]);
}

#[test]
fn negative_mean_is_not_better() {
    agrees(9, &[-3, -3, -1, -2]);
}

#[test]
fn zero_mean_is_not_better() {
    agrees(9, &[2, -2, 3, -3]);
}

#[test]
fn one_observation_is_not_better() {
    agrees(9, &[10]);
}

#[test]
fn spread_out_positive_sample() {
    agrees(9, &[8, 9, 10, 11, 12, 13, 14]);
}

#[test]
fn barely_positive_is_not_clear_at_z_three() {
    agrees(9, &[5, -4, 5, -4, 5, -4]);
}

#[test]
fn several_small_tables() {
    let tables: &[&[i64]] = &[
        &[1, 1],
        &[1, 2, 3],
        &[0, 0, 1],
        &[7, 7, 7, 8],
        &[-1, 0, 1, 2],
        &[20, 21, 19, 22, 18],
        &[1, 1, 1, 1, 1, 1, 1, 1],
        &[3, 3, 3, 0],
    ];
    for xs in tables {
        agrees(9, xs);
        agrees(1, xs);
        agrees(4, xs);
    }
}
