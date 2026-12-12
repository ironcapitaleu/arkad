//! # Raw Document Source Error
//!
//! Provides [`RawDocumentSourceError`], the error when a
//! [`RawDocumentSource`](crate::jobs::transform::RawDocumentSource) cannot hand out or acknowledge
//! its references.

use storage::ReadError;
use thiserror::Error;

use crate::shared::form_index_row::FormIndexError;
use crate::shared::notes_period::NotesPeriodError;

/// Error of a source that did not hand out or acknowledge its references.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RawDocumentSourceError {
    /// The store fails to list the documents under a folder.
    #[error(
        "[FailedListing] Failed to list the stored documents under '{folder}', Caused by: {source}"
    )]
    FailedListing {
        /// The folder, for example `sec/notes/`.
        folder: String,
        /// The error of the store.
        #[source]
        source: ReadError,
    },

    /// The store fails to read a daily index.
    #[error("[FailedDailyIndexRead] Failed to read the daily index '{key}', Caused by: {source}")]
    FailedDailyIndexRead {
        /// The key of the daily index, for example `sec/daily-index/index.20261027.json`.
        key: String,
        /// The error of the store.
        #[source]
        source: ReadError,
    },

    /// A stored daily index does not parse.
    #[error("[InvalidDailyIndex] Failed to parse the daily index '{key}', Caused by: {source}")]
    InvalidDailyIndex {
        /// The key of the daily index.
        key: String,
        /// The error of the parser.
        #[source]
        source: FormIndexError,
    },

    /// The file name of a stored Notes file names no Notes period.
    #[error(
        "[InvalidNotesKey] Failed to read the Notes period of the key '{key}', Caused by: {source}"
    )]
    InvalidNotesKey {
        /// The key of the Notes file.
        key: String,
        /// The error of the period text.
        #[source]
        source: NotesPeriodError,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_raw_document_source_error() {
        implements_auto_traits::<RawDocumentSourceError>();
    }
}
