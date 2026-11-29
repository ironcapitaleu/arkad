//! # Transform
//!
//! Provides the parts of the transform jobs: the [`RawDocumentSource`] port, through which a plan
//! step takes references to stored raw documents, its backends, and the [`RawDocumentRef`] it
//! hands out.
//!
//! ## Modules
//!
//! - [`traits`]: The [`RawDocumentSource`] port and what one take hands out, [`Taken`].
//! - [`implementations`]: The [`RawStoreListing`] backend and its [`Listing`].
//! - [`raw_document_ref`]: The [`RawDocumentRef`] and its unit key.
//! - [`raw_document_source_error`]: The [`RawDocumentSourceError`] of a source.

pub mod implementations;
pub mod raw_document_ref;
pub mod raw_document_source_error;
pub mod traits;

pub use implementations::{Listing, RawStoreListing};
pub use raw_document_ref::RawDocumentRef;
pub use raw_document_source_error::RawDocumentSourceError;
pub use traits::{RawDocumentSource, Taken};
