//! # File Source Error
//!
//! Provides the [`FileSourceError`] that a [`FileSource`](super::FileSource) returns when it
//! cannot read a page.

use storage::BackendError;
use thiserror::Error;

/// The error of a [`FileSource`](super::FileSource) that cannot read a page of the files table.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileSourceError {
    /// The HTTP client of the source cannot start, or the API URL cannot take the path of the
    /// table.
    #[error(
        "[FailedClientCreation] Failed to create the client of table '{table}', Reason: '{reason}'"
    )]
    FailedClientCreation {
        /// The table, as `project.dataset.table`.
        table: String,
        /// The cause, such as an error of the TLS backend.
        reason: String,
    },
    /// The request for a page failed before an answer arrived, or the API answered with a status
    /// other than 200.
    #[error("[FailedTableRead] Failed to read a page of table '{table}', Reason: '{reason}'")]
    FailedTableRead {
        /// The table, as `project.dataset.table`.
        table: String,
        /// The cause, such as the status and the body of the answer.
        reason: String,
    },
    /// The API answered with a page that is not JSON, or that lacks a value the row needs.
    #[error(
        "[InvalidTablePage] The answer for a page of table '{table}' is not a valid page, Reason: '{reason}'"
    )]
    InvalidTablePage {
        /// The table, as `project.dataset.table`.
        table: String,
        /// What the page lacks or holds in the wrong form.
        reason: String,
    },
    /// The access token source gave no token for the request.
    #[error(
        "[FailedAccessToken] Failed to get an access token to read table '{table}', Caused by: {source}"
    )]
    FailedAccessToken {
        /// The table, as `project.dataset.table`.
        table: String,
        /// The error of the token source.
        #[source]
        source: BackendError,
    },
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_name_the_table_and_the_reason_when_displaying_a_failed_table_read() {
        let error = FileSourceError::FailedTableRead {
            table: "project.dataset.files".to_owned(),
            reason: "BigQuery answered status 403".to_owned(),
        };

        let expected_result = "[FailedTableRead] Failed to read a page of table 'project.dataset.files', Reason: 'BigQuery answered status 403'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_file_source_error() {
        implements_auto_traits::<FileSourceError>();
    }
}
