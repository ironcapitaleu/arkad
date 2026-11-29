//! # Traits
//!
//! The port of the transform jobs.
//!
//! ## Modules
//!
//! - [`raw_document_source`]: The [`RawDocumentSource`] port and what one take hands out,
//!   [`Taken`].

pub mod raw_document_source;

pub use raw_document_source::{RawDocumentSource, Taken};
