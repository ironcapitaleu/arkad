//! # Transform
//!
//! Provides the parts of the transform jobs: the [`RawDocumentSource`] port, through which a plan
//! step takes references to stored raw documents, its backends, the [`RawDocumentRef`] it hands
//! out, the plan step [`plan_transform`] with the [`TransformPlan`] it writes, and the task runner
//! [`run_task`], which writes one unit of the plan through the [`UnitWork`] port.
//!
//! ## Modules
//!
//! - [`traits`]: The [`RawDocumentSource`] port and what one take hands out, [`Taken`], the
//!   [`UnitWork`] port with its [`UnitOutcome`], and the [`UnitFailure`] of its error.
//! - [`implementations`]: The [`RawStoreListing`] backend and its [`Listing`], and the
//!   [`NotesUnitWork`] of a Notes unit.
//! - [`failure_kind`]: The [`FailureKind`] of a failed unit, and the kinds of the shared errors.
//! - [`filing_day_pipeline`]: [`write_filing_day`] and [`read_filing_day_inputs`], the threads of
//!   a filing day, and its [`FilingDayPipelineError`].
//! - [`notes_pipeline`]: [`write_notes_filings`], the threads of a Notes unit, and its
//!   [`NotesPipelineError`].
//! - [`plan_step`]: The plan step [`plan_transform`] and its [`PlanStepError`].
//! - [`task_runner`]: The task runner [`run_task`], its [`TaskSpec`], and its [`TaskError`], and
//!   [`read_plan_run`], the [`PlanRun`] of the plan of a task.
//! - [`transform_plan`]: The [`TransformPlan`] with the fields of its run, its [`PlannedUnit`], and
//!   the [`FiledDateRange`] of a run.
//! - [`raw_document_ref`]: The [`RawDocumentRef`] and its unit key.
//! - [`raw_document_source_error`]: The [`RawDocumentSourceError`] of a source.
//! - [`rejection_hook`]: The [`RejectionHook`], which receives each rejected filing of a unit.

pub mod failure_kind;
pub mod filing_day_pipeline;
mod filing_workers;
pub mod implementations;
pub mod notes_pipeline;
pub mod plan_step;
pub mod raw_document_ref;
pub mod raw_document_source_error;
pub mod rejection_hook;
pub mod task_runner;
pub mod traits;
pub mod transform_plan;

pub use failure_kind::FailureKind;
pub use filing_day_pipeline::{
    FilingDayPipelineError, FilingDayStores, read_filing_day_inputs, write_filing_day,
};
pub use implementations::{
    FilingDayUnitError, FilingDayUnitWork, Listing, NotesUnitError, NotesUnitWork, RawStoreListing,
    RawStoreReaders,
};
pub use notes_pipeline::{NotesPipelineError, write_notes_filings};
pub use plan_step::{PlanStepError, WrittenPlan, plan_transform};
pub use raw_document_ref::RawDocumentRef;
pub use raw_document_source_error::RawDocumentSourceError;
pub use rejection_hook::RejectionHook;
pub use task_runner::{
    LostLeaseReason, PlanRun, TaskError, TaskOutcome, TaskSpec, read_plan_run, run_task,
};
pub use traits::{RawDocumentSource, Taken, UnitFailure, UnitOutcome, UnitWork};
pub use transform_plan::{FiledDateRange, PlannedUnit, TransformPlan};
