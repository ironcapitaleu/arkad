//! # Common Test Fixtures
//!
//! Reusable test doubles and data for building `xbrl` tests.
//!
//! ## Modules
//!
//! - [`data`]: Real SEC files of one filing in both sources, and helpers that parse them.
//! - [`sample_fact`]: Builders of as-is facts, candidates, and standardized facts.
//! - [`sample_taxonomy`]: A fake [`Taxonomy`](crate::core::taxonomy::Taxonomy) that declares
//!   families and holds alias lists.
//! - [`sample_template`]: Facts at a quarter end, and the US GAAP registry with its template rules.

pub mod data;
pub mod sample_fact;
pub mod sample_taxonomy;
pub mod sample_template;
