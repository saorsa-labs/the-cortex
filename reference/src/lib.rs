//! # policy-poc (reference subset)
//!
//! The reference Rust for the Band rule, taken from the design-study
//! prototype (commit 0b6dc5a, crate `policy-poc`), trimmed to the modules that
//! `band_pick` and its property test need. `band_pick` and the fixed-rule
//! score call the proved functions in `band_core`. The other modules are the
//! reference scorers and the feature encoding.

#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod band;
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
