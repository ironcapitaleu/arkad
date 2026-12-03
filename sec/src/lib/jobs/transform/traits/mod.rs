//! # Traits
//!
//! The ports of the transform jobs.
//!
//! ## Modules
//!
//! - [`raw_document_source`]: The [`RawDocumentSource`] port and what one take hands out,
//!   [`Taken`].
//! - [`unit_work`]: The [`UnitWork`] port of a worker task and its [`UnitOutcome`].
//! - [`unit_failure`]: The [`UnitFailure`], which names the kind of the error of a unit work.

pub mod raw_document_source;
pub mod unit_failure;
pub mod unit_work;

pub use raw_document_source::{RawDocumentSource, Taken};
pub use unit_failure::UnitFailure;
pub use unit_work::{UnitOutcome, UnitWork};
