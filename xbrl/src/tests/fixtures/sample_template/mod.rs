//! # Sample Template
//!
//! Provides the facts, the assignment, and the registry for the tests of the industry template.
//!
//! ## Modules
//!
//! - [`builders`]: The helpers that build a fact for a period and a template assignment, and the
//!   US GAAP registry.

pub mod builders;

pub use builders::{
    QUARTER_END, US_GAAP, assignment, instant, over, quarterly_report, since, us_gaap_registry,
};
