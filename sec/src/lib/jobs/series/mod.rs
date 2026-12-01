//! # Series
//!
//! Provides the code of the series job: its plan step, the plan that the step writes, and the task
//! of the worker step that reads the plan.
//!
//! ## Modules
//!
//! - [`plan_step`]: [`plan_series`], the step that takes the lease and writes the plan, with its
//!   [`WrittenSeriesPlan`], [`SeriesPlanStepError`], [`FailedAfterLease`], and [`AfterLeaseError`].
//! - [`series_plan`]: The [`SeriesPlan`] of one run, with its [`InputUnit`] and [`PlannedEntity`],
//!   and the [`InvalidSeriesPlan`] of its decode.
//! - [`task_step`]: [`run_series_job_task`], one task of the worker step, with its
//!   [`SeriesTaskSpec`] and [`SeriesTaskStepError`].

pub mod plan_step;
pub mod series_plan;
pub mod task_step;

pub use plan_step::{
    AfterLeaseError, FailedAfterLease, SeriesPlanStepError, WrittenSeriesPlan, plan_series,
};
pub use series_plan::{InputUnit, InvalidSeriesPlan, PlannedEntity, SeriesPlan};
pub use task_step::{SeriesTaskSpec, SeriesTaskStepError, run_series_job_task};
