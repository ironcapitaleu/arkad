//! # Sample Template
//!
//! Provides the facts and the registry for the tests of the industry template.
//!
//! ## Modules
//!
//! - [`builders`]: The helpers that build a fact at the quarter end and the US GAAP registry.

pub mod builders;

pub use builders::{QUARTER_END, US_GAAP, instant, over, since, us_gaap_registry};
