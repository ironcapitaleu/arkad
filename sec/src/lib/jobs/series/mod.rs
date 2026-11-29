//! # Series
//!
//! Provides the code of the series job: the plan that its plan step writes and every task of a run
//! reads.
//!
//! ## Modules
//!
//! - [`series_plan`]: The [`SeriesPlan`] of one run, with its [`InputUnit`] and [`PlannedEntity`],
//!   and the [`InvalidSeriesPlan`] of its decode.

pub mod series_plan;

pub use series_plan::{InputUnit, InvalidSeriesPlan, PlannedEntity, SeriesPlan};
