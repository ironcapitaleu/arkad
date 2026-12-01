//! # Failure Kind
//!
//! Provides [`FailureKind`], the kind of a failed unit in the run summary, and the kinds of the
//! errors that a unit work and a worker task share.

use std::fmt::{self, Display, Formatter};

use storage::implementations::repository::filesystem::FailedFilesystemOperationReason;
use storage::{BackendCause, BackendError, ReadError};

use crate::datasets::UnitWriteError;

/// The kind of a failed unit, as `failed_units` of the run summary names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FailureKind {
    /// A store or the network failed. A later attempt can write the unit.
    Transient,
    /// The raw inputs of the unit fail a check, or too many of its filings are rejected. Each
    /// attempt fails the same way until the inputs or the code change.
    BadUnit,
    /// The lease of the job kind does not cover the task.
    Lease,
}

impl FailureKind {
    /// Returns the text of the kind: `transient`, `bad_unit`, or `lease`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Transient => "transient",
            Self::BadUnit => "bad_unit",
            Self::Lease => "lease",
        }
    }
}

impl Display for FailureKind {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Returns the kind of a failed read of a raw document.
///
/// The kind is [`FailureKind::BadUnit`] if the store holds no record, or the stored bytes differ
/// in size or SHA-256 from their metadata, and [`FailureKind::Transient`] otherwise.
#[must_use]
pub fn read_failure_kind(error: &ReadError) -> FailureKind {
    match error {
        ReadError::MissingRecord { .. } => FailureKind::BadUnit,
        ReadError::Backend(BackendError::FailedOperation {
            cause: BackendCause::FailedFilesystemOperation(operation),
        }) if matches!(
            operation.reason,
            FailedFilesystemOperationReason::UnexpectedDocumentDigest { .. }
                | FailedFilesystemOperationReason::UnexpectedDocumentSize { .. }
        ) =>
        {
            FailureKind::BadUnit
        }
        _ => FailureKind::Transient,
    }
}

/// Returns the kind of a failed write of the units: [`FailureKind::BadUnit`] if too many filings
/// are rejected, and [`FailureKind::Transient`] otherwise.
#[must_use]
pub const fn write_failure_kind(error: &UnitWriteError) -> FailureKind {
    match error {
        UnitWriteError::TooManyRejectedFilings { .. } => FailureKind::BadUnit,
        _ => FailureKind::Transient,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::FailedFilesystemOperation;
    use storage::shared::Sha256Digest;

    use super::*;
    use crate::jobs::transform::{NotesPipelineError, NotesUnitError, UnitFailure};
    use crate::shared::notes_archive::NotesArchiveError;
    use crate::shared::notes_archive::NotesTable;
    use crate::shared::notes_reader::NotesReaderError;

    #[test]
    fn should_return_transient_when_a_read_times_out() {
        let error = ReadError::Backend(BackendError::unreachable_storage("timeout"));

        let expected_result = FailureKind::Transient;

        let result = read_failure_kind(&error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_bad_unit_when_the_stored_bytes_have_another_sha256() {
        let reason = FailedFilesystemOperationReason::UnexpectedDocumentDigest {
            found_digest: Sha256Digest::of(b"found"),
            expected_digest: Sha256Digest::of(b"expected"),
        };
        let error = ReadError::Backend(BackendError::from(FailedFilesystemOperation::new(
            reason,
            "sec/notes/2025q3_notes.zip",
        )));

        let expected_result = FailureKind::BadUnit;

        let result = read_failure_kind(&error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_bad_unit_when_too_many_filings_are_rejected() {
        let error = UnitWriteError::TooManyRejectedFilings {
            rejected: 6,
            selected: 100,
        };

        let expected_result = FailureKind::BadUnit;

        let result = write_failure_kind(&error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_bad_unit_when_the_notes_file_is_no_zip() {
        let error = NotesUnitError::FailedArchiveOpen(NotesArchiveError::MissingZipSignature);

        let expected_result = FailureKind::BadUnit;

        let result = error.failure_kind();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_bad_unit_when_a_table_lacks_a_column() {
        let error = NotesUnitError::FailedPipeline(NotesPipelineError::FailedNotesRead(
            NotesReaderError::MissingColumn {
                table: NotesTable::Num,
                column: "adsh".to_owned(),
            },
        ));

        let expected_result = FailureKind::BadUnit;

        let result = error.failure_kind();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_transient_when_the_notes_file_read_fails_at_the_backend() {
        let error = NotesUnitError::FailedNotesFileRead {
            key: "sec/notes/2025q3_notes.zip".to_owned(),
            source: ReadError::Backend(BackendError::unreachable_storage("connection reset")),
        };

        let expected_result = FailureKind::Transient;

        let result = error.failure_kind();

        assert_eq!(result, expected_result);
    }
}
