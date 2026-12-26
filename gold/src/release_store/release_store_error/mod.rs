//! # Release Store Error
//!
//! Provides the [`ReleaseStoreError`] of a [`ReleaseStore`](super::ReleaseStore) that cannot write
//! an object, or of a [`ReleaseReader`](super::ReleaseReader) that cannot read one.

use storage::BackendError;
use thiserror::Error;

/// The error of a [`ReleaseStore`](super::ReleaseStore) that cannot write an object, or of a
/// [`ReleaseReader`](super::ReleaseReader) that cannot read one.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReleaseStoreError {
    /// The HTTP client of the store cannot start, or the storage URL cannot take a path.
    #[error(
        "[FailedClientCreation] Failed to create the client of bucket '{bucket}', Reason: '{reason}'"
    )]
    FailedClientCreation {
        /// The name of the bucket.
        bucket: String,
        /// The cause, such as an error of the TLS backend.
        reason: String,
    },
    /// The write failed before an answer arrived, or the store answered with a status other than
    /// 200.
    #[error("[FailedObjectWrite] Failed to write object '{object}', Reason: '{reason}'")]
    FailedObjectWrite {
        /// The name of the object.
        object: String,
        /// The cause, such as the status and the body of the answer.
        reason: String,
    },
    /// The read failed before the whole answer arrived, or the store answered with a status other
    /// than 200 and 404.
    #[error("[FailedObjectRead] Failed to read object '{object}', Reason: '{reason}'")]
    FailedObjectRead {
        /// The name of the object.
        object: String,
        /// The cause, such as the status and the body of the answer.
        reason: String,
    },
    /// The access token source gave no token for the request.
    #[error(
        "[FailedAccessToken] Failed to get an access token for object '{object}', Caused by: {source}"
    )]
    FailedAccessToken {
        /// The name of the object.
        object: String,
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
    fn should_name_the_object_and_the_reason_when_displaying_a_failed_object_write() {
        let error = ReleaseStoreError::FailedObjectWrite {
            object: "latest.json".to_owned(),
            reason: "GCS answered status 403".to_owned(),
        };

        let expected_result = "[FailedObjectWrite] Failed to write object 'latest.json', Reason: 'GCS answered status 403'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_object_and_the_reason_when_displaying_a_failed_object_read() {
        let error = ReleaseStoreError::FailedObjectRead {
            object: "latest.json".to_owned(),
            reason: "GCS answered status 403".to_owned(),
        };

        let expected_result = "[FailedObjectRead] Failed to read object 'latest.json', Reason: 'GCS answered status 403'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_release_store_error() {
        implements_auto_traits::<ReleaseStoreError>();
    }
}
