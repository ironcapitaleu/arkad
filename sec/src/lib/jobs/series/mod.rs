//! # Series
//!
//! Provides the code of the series job: its plan step, and the plan that the step writes and every
//! task of a run reads.
//!
//! ## Modules
//!
//! - [`plan_step`]: [`plan_series`], the step that takes the lease and writes the plan, with its
//!   [`WrittenSeriesPlan`], [`SeriesPlanStepError`], [`FailedAfterLease`], and [`AfterLeaseError`].
//! - [`series_plan`]: The [`SeriesPlan`] of one run, with its [`InputUnit`] and [`PlannedEntity`],
//!   and the [`InvalidSeriesPlan`] of its decode.

pub mod plan_step;
pub mod series_plan;

pub use plan_step::{
    AfterLeaseError, FailedAfterLease, SeriesPlanStepError, WrittenSeriesPlan, plan_series,
};
pub use series_plan::{InputUnit, InvalidSeriesPlan, PlannedEntity, SeriesPlan};
