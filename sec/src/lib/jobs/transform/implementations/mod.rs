//! # Implementations
//!
//! The backends of the [`RawDocumentSource`](crate::jobs::transform::RawDocumentSource) port and
//! of the [`UnitWork`](crate::jobs::transform::UnitWork) port.
//!
//! ## Modules
//!
//! - [`filing_day_unit_work`]: The [`FilingDayUnitWork`] of a filing day unit and its
//!   [`FilingDayUnitError`].
//! - [`notes_unit_work`]: The [`NotesUnitWork`] of a Notes unit and its [`NotesUnitError`].
//! - [`raw_store_listing`]: The [`RawStoreListing`] of the raw store and its [`Listing`].

pub mod filing_day_unit_work;
pub mod notes_unit_work;
pub mod raw_store_listing;

pub use filing_day_unit_work::{FilingDayUnitError, FilingDayUnitWork};
pub use notes_unit_work::{NotesUnitError, NotesUnitWork};
pub use raw_store_listing::{Listing, RawStoreListing, RawStoreReaders};
