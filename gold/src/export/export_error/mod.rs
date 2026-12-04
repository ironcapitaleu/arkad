//! # Export Error
//!
//! Provides the [`ExportError`] of an export that writes no pointer.

use thiserror::Error;

use crate::contract::FileCheck;
use crate::file_source::FileSourceError;
use crate::release_store::ReleaseStoreError;

/// The error of an export that stops before it writes the pointer to the release.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExportError {
    /// The source cannot read a page of the files table.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedFileRead(#[from] FileSourceError),
    /// A file fails a check of the contract.
    #[error("[FailedFileCheck] File '{path}' failed the check '{check}', Reason: '{reason}'")]
    FailedFileCheck {
        /// The path of the file, such as `companies/0000320193.json`.
        path: String,
        /// The check that failed.
        check: FileCheck,
        /// What in the file breaks the check.
        reason: String,
    },
    /// The files table holds no row for a file that every release needs, such as
    /// `companies.json`.
    #[error("[MissingFile] Required file '{path}' not found in the files table")]
    MissingFile {
        /// The path of the missing file.
        path: String,
    },
    /// The archive cannot take a file, or its gzip stream cannot end.
    #[error("[FailedArchiveWrite] Failed to write the archive, Reason: '{reason}'")]
    FailedArchiveWrite {
        /// The cause of the input and output error.
        reason: String,
    },
    /// The store cannot write an object of the release.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedReleaseWrite(#[from] ReleaseStoreError),
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_name_the_file_and_the_check_when_displaying_a_failed_file_check() {
        let error = ExportError::FailedFileCheck {
            path: "companies/0000320193.json".to_owned(),
            check: FileCheck::TableLengths,
            reason: "Table 'shares' has 2 entries in 'period_ends' and 1 in 'split_factor'"
                .to_owned(),
        };

        let expected_result = "[FailedFileCheck] File 'companies/0000320193.json' failed the check 'table_lengths', Reason: 'Table 'shares' has 2 entries in 'period_ends' and 1 in 'split_factor''";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_inner_error_when_displaying_a_failed_release_write() {
        let error = ExportError::FailedReleaseWrite(ReleaseStoreError::FailedObjectWrite {
            object: "bucket/latest.json".to_owned(),
            reason: "GCS answered status 503".to_owned(),
        });

        let expected_result = "[FailedObjectWrite] Failed to write object 'bucket/latest.json', Reason: 'GCS answered status 503'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_export_error() {
        implements_auto_traits::<ExportError>();
    }
}
