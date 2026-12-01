//! # Error
//!
//! Provides [`NotesUnitError`], the error of a Notes unit that the [`NotesUnitWork`] neither wrote
//! nor skipped.
//!
//! [`NotesUnitWork`]: super::NotesUnitWork

use storage::ReadError;
use thiserror::Error;

use crate::datasets::UnitWriteError;
use crate::jobs::transform::failure_kind::{read_failure_kind, write_failure_kind};
use crate::jobs::transform::{FailureKind, NotesPipelineError, UnitFailure};
use crate::shared::notes_archive::NotesArchiveError;
use crate::shared::notes_period::NotesPeriodError;
use crate::shared::notes_reader::NotesReaderError;

/// Error of a Notes unit that the work neither wrote nor skipped.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum NotesUnitError {
    /// The unit key names no Notes period.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    InvalidUnitKey(NotesPeriodError),

    /// The raw store fails to read the Notes file.
    #[error("[FailedNotesFileRead] Failed to read the Notes file '{key}', Caused by: {source}")]
    FailedNotesFileRead {
        /// The key of the Notes file.
        key: String,
        /// The error of the raw store.
        #[source]
        source: ReadError,
    },

    /// The raw store holds no Notes file of the period.
    #[error("[MissingNotesFile] The raw store holds no Notes file '{key}'")]
    MissingNotesFile {
        /// The key of the Notes file.
        key: String,
    },

    /// The Notes file fails a container check.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedArchiveOpen(NotesArchiveError),

    /// The threads of the unit do not hand every filing to the writer.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedPipeline(NotesPipelineError),

    /// The writer does not start, finish, or record the units.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedUnitWrite(UnitWriteError),
}

impl UnitFailure for NotesUnitError {
    /// Returns [`FailureKind::Transient`] for a failed store read or write and a closed channel,
    /// and [`FailureKind::BadUnit`] for a Notes file that fails a check or has too many rejected
    /// filings.
    fn failure_kind(&self) -> FailureKind {
        match self {
            Self::FailedNotesFileRead { source, .. }
            | Self::FailedArchiveOpen(NotesArchiveError::FailedArchiveRead(source)) => {
                read_failure_kind(source)
            }
            Self::FailedPipeline(NotesPipelineError::FailedUnitWrite(error))
            | Self::FailedUnitWrite(error) => write_failure_kind(error),
            Self::FailedPipeline(NotesPipelineError::FailedNotesRead(
                NotesReaderError::ClosedChannel,
            )) => FailureKind::Transient,
            Self::InvalidUnitKey(_)
            | Self::MissingNotesFile { .. }
            | Self::FailedArchiveOpen(
                NotesArchiveError::MissingArchive { .. }
                | NotesArchiveError::MissingZipSignature
                | NotesArchiveError::InvalidZipIndex { .. }
                | NotesArchiveError::InvalidMemberName { .. }
                | NotesArchiveError::UnexpectedCompression { .. }
                | NotesArchiveError::OversizedMember { .. }
                | NotesArchiveError::OversizedArchive { .. }
                | NotesArchiveError::MissingMember { .. }
                | NotesArchiveError::UnexpectedMetadataMemberCount { .. }
                | NotesArchiveError::InvalidMetadata { .. },
            )
            | Self::FailedPipeline(
                NotesPipelineError::FailedNotesRead(
                    NotesReaderError::FailedTableRead(_)
                    | NotesReaderError::MissingColumn { .. }
                    | NotesReaderError::DuplicateSubRow { .. },
                )
                | NotesPipelineError::UnexpectedRowOrder { .. },
            ) => FailureKind::BadUnit,
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use storage::BackendError;

    use super::*;
    use crate::shared::notes_archive::NotesTable;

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

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_notes_unit_error() {
        implements_auto_traits::<NotesUnitError>();
    }
}
