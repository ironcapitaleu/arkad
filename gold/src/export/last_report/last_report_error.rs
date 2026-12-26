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
    /// This variant adds no fact, so it prints the error of the store.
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

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_last_report_error() {
        implements_auto_traits::<LastReportError>();
    }
}
