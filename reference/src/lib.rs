//! # policy-poc (reference subset)
//!
//! The reference Rust for the Band rule, taken unchanged from the design-study
//! prototype (commit 0b6dc5a, crate `policy-poc`), trimmed to the modules that
//! `band_pick`, the points table, and the checker need. Kept only as the
//! reference that the Lean model is checked against.

#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod band;
pub mod checker;
pub mod error;
pub mod features;
pub mod rng;
pub mod rule;
pub mod table;

pub use band::{band_pick, Candidate, PickOutcome};
pub use error::PolicyError;
pub use features::{Feature, Features, INPUT_SPACE};
pub use rule::{FixedRule, FnScorer, Scorer, QUANT};
pub use table::{FeatureSteps, PointsTable};
pub use checker::{CheckFailure, CheckReport, Checker};
