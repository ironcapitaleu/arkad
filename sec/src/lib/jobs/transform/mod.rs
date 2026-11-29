//! # Transform
//!
//! Provides the parts of the transform jobs: the [`RawDocumentSource`] port, through which a plan
//! step takes references to stored raw documents, its backends, the [`RawDocumentRef`] it hands
//! out, and the plan step [`plan_transform`] with the [`TransformPlan`] it writes.
//!
//! ## Modules
//!
//! - [`traits`]: The [`RawDocumentSource`] port and what one take hands out, [`Taken`].
//! - [`implementations`]: The [`RawStoreListing`] backend and its [`Listing`].
//! - [`notes_pipeline`]: [`write_notes_filings`], the threads of a Notes unit, and its
//!   [`NotesPipelineError`].
//! - [`plan_step`]: The plan step [`plan_transform`] and its [`PlanStepError`].
//! - [`transform_plan`]: The [`TransformPlan`] and its [`PlannedUnit`].
//! - [`raw_document_ref`]: The [`RawDocumentRef`] and its unit key.
//! - [`raw_document_source_error`]: The [`RawDocumentSourceError`] of a source.

pub mod implementations;
pub mod notes_pipeline;
pub mod plan_step;
pub mod raw_document_ref;
pub mod raw_document_source_error;
pub mod traits;
pub mod transform_plan;

pub use implementations::{Listing, RawStoreListing};
pub use notes_pipeline::{NotesPipelineError, write_notes_filings};
pub use plan_step::{PlanStepError, WrittenPlan, plan_transform};
pub use raw_document_ref::RawDocumentRef;
pub use raw_document_source_error::RawDocumentSourceError;
pub use traits::{RawDocumentSource, Taken};
pub use transform_plan::{PlannedUnit, TransformPlan};
