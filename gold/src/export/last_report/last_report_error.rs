//! # Last Report Error
//!
//! Provides the [`LastReportError`] of a failed read of the last plausibility report.

use thiserror::Error;

use crate::release_store::ReleaseStoreError;

/// The error of a failed read of the plausibility report of the last release.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LastReportError {
    /// The store cannot read the pointer or the report.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedObjectRead(#[from] ReleaseStoreError),
    /// The pointer or the report is not the expected JSON.
    #[error("[InvalidReleaseObject] Failed to parse object '{object}', Reason: '{reason}'")]
    InvalidReleaseObject {
        /// The name of the object.
        object: String,
        /// The text of the JSON parser.
        reason: String,
    },
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_name_the_object_when_displaying_an_invalid_release_object() {
        let error = LastReportError::InvalidReleaseObject {
            object: "latest.json".to_owned(),
            reason: "expected value".to_owned(),
        };

        let expected_result =
            "[InvalidReleaseObject] Failed to parse object 'latest.json', Reason: 'expected value'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_inner_error_when_displaying_a_failed_object_read() {
        let error = LastReportError::FailedObjectRead(ReleaseStoreError::FailedObjectRead {
            object: "bucket/latest.json".to_owned(),
            reason: "GCS answered status 503".to_owned(),
        });

        let expected_result = "[FailedObjectRead] Failed to read object 'bucket/latest.json', Reason: 'GCS answered status 503'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_last_report_error() {
        implements_auto_traits::<LastReportError>();
    }
}
