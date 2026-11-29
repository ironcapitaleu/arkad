//! # Implementations
//!
//! The backends of the [`RawDocumentSource`](crate::jobs::transform::RawDocumentSource) port.
//!
//! ## Modules
//!
//! - [`raw_store_listing`]: The [`RawStoreListing`] of the raw store and its [`Listing`].

pub mod raw_store_listing;

pub use raw_store_listing::{Listing, RawStoreListing};
