//! This is a test. It is not a proof.
//!
//! A few exact integer cases of the paired comparison, checked against the
//! population z with the variance clamped at `1e-12`.

use trial_watch::{paired_better, paired_worse, Sums, Threshold, Z_ADOPT, Z_STOP};
use zcheck::population_z;

fn sums(xs: &[i64]) -> Sums {
    let mut s1: i64 = 0;
    let mut s2: i128 = 0;
    for x in xs {
        s1 += *x;
        let v = *x as i128;
        s2 += v * v;
    }
    Sums {
        n: xs.len() as u32,
        s1,
        s2,
    }
}

fn agrees(c: &Threshold, xs: &[i64], better: bool) {
    let s = sums(xs);
    let integer = if better {
        paired_better(c, &s)
    } else {
        paired_worse(c, &s)
    };
    let z = population_z(xs).unwrap();
    let floating = if better { z >= 3.09 } else { z <= -2.33 };
    assert_eq!(integer, floating, "z {z} sample {xs:?}");
}

#[test]
fn constant_positive_is_worse() {
    agrees(&Z_STOP, &[10, 10, 10, 10, 10, 10, 10, 10], false);
}

#[test]
fn constant_positive_is_not_better() {
    agrees(&Z_ADOPT, &[10, 10, 10, 10, 10, 10, 10, 10], true);
}

#[test]
fn constant_negative_is_better() {
    agrees(&Z_ADOPT, &[-4, -4, -4, -4, -4, -4, -4, -4], true);
}

#[test]
fn constant_negative_is_not_worse() {
    agrees(&Z_STOP, &[-4, -4, -4, -4, -4, -4, -4, -4], false);
}

#[test]
fn zero_mean_is_neither() {
    let xs = [2, -2, 3, -3, 1, -1, 4, -4];
    agrees(&Z_STOP, &xs, false);
    agrees(&Z_ADOPT, &xs, true);
}
