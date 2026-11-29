//! # Filing Day Reader Error
//!
//! Provides [`FilingDayReaderError`], the error of a read of the stored documents of one filed
//! date into filings.

use storage::ReadError;
use thiserror::Error;

use crate::shared::form_index_row::FormIndexError;
use crate::shared::stored_submissions::StoredSubmissionsError;

/// The reason a read of the stored documents of one filed date into filings fails.
///
/// Every variant fails the whole filing day, not one filing.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FilingDayReaderError {
    /// The read of a stored document failed, for example on a timeout, or because its bytes have
    /// another SHA-256 than its metadata.
    #[error("[FailedDocumentRead] Failed to read the stored document '{key}', Caused by: {source}")]
    FailedDocumentRead {
        /// The key of the document.
        key: String,
        /// The error of the read.
        #[source]
        source: ReadError,
    },

    /// The store holds no daily index for the filed date.
    #[error("[MissingDailyIndex] No daily index is stored under '{key}'")]
    MissingDailyIndex {
        /// The key of the daily index.
        key: String,
    },

    /// The stored daily index does not parse.
    #[error("[InvalidDailyIndex] Failed to parse the daily index '{key}', Caused by: {source}")]
    InvalidDailyIndex {
        /// The key of the daily index.
        key: String,
        /// The error of the parser.
        #[source]
        source: FormIndexError,
    },

    /// A stored `submissions` file is not a JSON object with at most one `sic` field, or a JSON
    /// array with at most one element.
    #[error("[InvalidSubmissions] Failed to read the SIC of '{key}', Caused by: {source}")]
    InvalidSubmissions {
        /// The key of the `submissions` file.
        key: String,
        /// The error of the read of the SIC.
        #[source]
        source: StoredSubmissionsError,
    },

    /// The receiver of the channel of the filings is gone, so the reader cannot send a filing.
    #[error("[ClosedChannel] Failed to send a filing, the receiver of the channel is gone")]
    ClosedChannel,
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_filing_day_reader_error() {
        implements_auto_traits::<FilingDayReaderError>();
    }

    #[test]
    fn should_display_the_key_and_the_cause_when_a_read_fails() {
        let error = FilingDayReaderError::FailedDocumentRead {
            key: "sec/daily-index/form.20261027.idx".to_owned(),
            source: ReadError::missing_record("form.20261027.idx"),
        };

        let expected_result = "[FailedDocumentRead] Failed to read the stored document 'sec/daily-index/form.20261027.idx', Caused by: [MissingRecord] Requested record 'form.20261027.idx' not found";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}
