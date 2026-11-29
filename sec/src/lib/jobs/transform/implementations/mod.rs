//! # Implementations
//!
//! The backends of the [`RawDocumentSource`](crate::jobs::transform::RawDocumentSource) port and
//! of the [`UnitWork`](crate::jobs::transform::UnitWork) port.
//!
//! ## Modules
//!
//! - [`notes_unit_work`]: The [`NotesUnitWork`] of a Notes unit and its [`NotesUnitError`].
//! - [`raw_store_listing`]: The [`RawStoreListing`] of the raw store and its [`Listing`].

pub mod notes_unit_work;
pub mod raw_store_listing;

pub use notes_unit_work::{NotesUnitError, NotesUnitWork};
pub use raw_store_listing::{Listing, RawStoreListing};
