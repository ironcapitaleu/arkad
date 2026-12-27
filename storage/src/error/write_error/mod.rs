//! # Write Error
//!
//! Provides [`WriteError`], the error raised when the store cannot complete a write.
//!
//! ## Usage
//!
//! ```rust
//! use storage::WriteError;
//!
//! let reason = "balance sheet identity violated";
//!
//! let _err = WriteError::failed_integrity_check(reason);
//! ```

use thiserror::Error;

use super::ErrorKind;
use super::backend_error::BackendError;

#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, PartialOrd, Hash, Eq, Ord)]
/// Error occurring while writing to the store.
///
/// Separates the different kinds of write failures so a caller can tell them apart.
pub enum WriteError {
    /// The write conflicts with data already present (unique violation, already-exists).
    #[error("[ConflictingWrite] Write conflicts with existing data, Reason: '{reason}'")]
    ConflictingWrite {
        /// Human-readable explanation of the conflict.
        reason: String,
    },

    /// The write gives a record a name that another record of the same owner holds.
    ///
    /// The store defines who the owner is and when two names are the same.
    #[error("[DuplicateName] Another record of the owner holds the name, Reason: '{reason}'")]
    DuplicateName {
        /// Human-readable explanation of which name is a duplicate.
        reason: String,
    },

    /// The write violates a data-integrity invariant (check constraint, balance sheet identity).
    #[error("[FailedIntegrityCheck] Data integrity or invariant violated, Reason: '{reason}'")]
    FailedIntegrityCheck {
        /// Human-readable explanation of the violated invariant.
        reason: String,
    },

    /// The write failed at the storage backend.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    Backend(BackendError),
}

impl WriteError {
    /// Creates a [`WriteError::ConflictingWrite`] from the given reason.
    #[must_use]
    pub fn conflicting_write(reason: impl Into<String>) -> Self {
        Self::ConflictingWrite {
            reason: reason.into(),
        }
    }

    /// Creates a [`WriteError::DuplicateName`] from the given reason.
    #[must_use]
    pub fn duplicate_name(reason: impl Into<String>) -> Self {
        Self::DuplicateName {
            reason: reason.into(),
        }
    }

    /// Creates a [`WriteError::FailedIntegrityCheck`] from the given reason.
    #[must_use]
    pub fn failed_integrity_check(reason: impl Into<String>) -> Self {
        Self::FailedIntegrityCheck {
            reason: reason.into(),
        }
    }
}

impl From<BackendError> for WriteError {
    /// Converts a [`BackendError`] into a [`WriteError::Backend`] variant.
    fn from(error: BackendError) -> Self {
        Self::Backend(error)
    }
}

impl TryFrom<WriteError> for BackendError {
    type Error = ErrorKind;

    /// Extracts the [`BackendError`] from a [`WriteError::Backend`].
    ///
    /// # Errors
    ///
    /// Returns [`ErrorKind::DowncastNotPossible`] if the value is not a [`WriteError::Backend`].
    fn try_from(value: WriteError) -> Result<Self, Self::Error> {
        match value {
            WriteError::Backend(backend) => Ok(backend),
            _ => Err(ErrorKind::DowncastNotPossible),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{fmt::Debug, hash::Hash};

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::error::BackendCause;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_write_error() {
        implements_auto_traits::<WriteError>();
    }

    const fn implements_send<T: Send>() {}
    const fn implements_sync<T: Sync>() {}

    #[test]
    const fn should_implement_send_for_write_error() {
        implements_send::<WriteError>();
    }

    #[test]
    const fn should_implement_sync_for_write_error() {
        implements_sync::<WriteError>();
    }

    const fn implements_sized<T: Sized>() {}
    #[test]
    const fn should_be_able_to_rely_on_error_being_sized_for_write_error() {
        implements_sized::<WriteError>();
    }

    const fn implements_hash<T: Hash>() {}
    #[test]
    const fn should_be_able_to_rely_on_hash_implementation_for_write_error() {
        implements_hash::<WriteError>();
    }

    const fn implements_partial_eq<T: PartialEq>() {}
    #[test]
    const fn should_be_able_to_rely_on_partial_eq_implementation_for_write_error() {
        implements_partial_eq::<WriteError>();
    }

    const fn implements_eq<T: Eq>() {}
    #[test]
    const fn should_be_able_to_rely_on_eq_implementation_for_write_error() {
        implements_eq::<WriteError>();
    }

    const fn implements_partial_ord<T: PartialOrd>() {}
    #[test]
    const fn should_be_able_to_rely_on_partial_ord_implementation_for_write_error() {
        implements_partial_ord::<WriteError>();
    }

    const fn implements_ord<T: Ord>() {}
    #[test]
    const fn should_be_able_to_rely_on_ord_implementation_for_write_error() {
        implements_ord::<WriteError>();
    }

    const fn implements_debug<T: Debug>() {}
    #[test]
    const fn should_be_able_to_rely_on_debug_implementation_for_write_error() {
        implements_debug::<WriteError>();
    }

    const fn implements_clone<T: Clone>() {}
    #[test]
    const fn should_be_able_to_rely_on_clone_implementation_for_write_error() {
        implements_clone::<WriteError>();
    }

    const fn implements_unpin<T: Unpin>() {}
    #[test]
    const fn should_be_able_to_rely_on_unpin_implementation_for_write_error() {
        implements_unpin::<WriteError>();
    }

    #[test]
    fn should_wrap_backend_error_into_backend_variant_when_converting_from_backend_error() {
        let backend_error = BackendError::failed_operation("disk full");

        let expected_result = WriteError::Backend(BackendError::FailedOperation {
            cause: BackendCause::Reason("disk full".to_owned()),
        });

        let result = WriteError::from(backend_error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_downcast_to_backend_error_when_write_error_is_a_backend_variant() {
        let write_error = WriteError::Backend(BackendError::unreachable_storage("timeout"));

        let expected_result = BackendError::UnreachableStorage {
            cause: BackendCause::Reason("timeout".to_owned()),
        };

        let result = BackendError::try_from(write_error)
            .expect("Given a `WriteError::Backend`, the downcast to `BackendError` should succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_downcast_to_backend_error_when_write_error_is_not_a_backend_variant() {
        let write_error = WriteError::conflicting_write("duplicate accession");
        let expected_result = ErrorKind::DowncastNotPossible;

        let result = BackendError::try_from(write_error)
            .expect_err("A non-backend `WriteError` should not downcast into a `BackendError`");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_format_display_with_bracketed_name_and_reason_when_write_conflicts() {
        let error = WriteError::conflicting_write("duplicate accession");

        let expected_result =
            "[ConflictingWrite] Write conflicts with existing data, Reason: 'duplicate accession'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_format_display_with_bracketed_name_and_reason_when_the_name_is_a_duplicate() {
        let error = WriteError::duplicate_name("two keys named 'CI'");

        let expected_result = "[DuplicateName] Another record of the owner holds the name, Reason: 'two keys named 'CI''";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_format_display_with_bracketed_name_and_reason_when_integrity_check_fails() {
        let error = WriteError::failed_integrity_check("balance sheet identity violated");

        let expected_result = "[FailedIntegrityCheck] Data integrity or invariant violated, Reason: 'balance sheet identity violated'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_backend_error_as_it_is_when_write_error_wraps_backend() {
        let error = WriteError::Backend(BackendError::failed_operation("disk full"));

        let expected_result =
            "[FailedOperation] Storage backend operation failed, Reason: 'disk full'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_source_when_write_error_wraps_backend() {
        let error = WriteError::Backend(BackendError::unreachable_storage("timeout"));

        let expected_result: Option<String> = None;

        let result = std::error::Error::source(&error).map(ToString::to_string);

        assert_eq!(result, expected_result);
    }
}
