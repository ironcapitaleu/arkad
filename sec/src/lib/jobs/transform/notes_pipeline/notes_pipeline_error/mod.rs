//! # Notes Pipeline Error
//!
//! Provides [`NotesPipelineError`], the error when the threads of a Notes unit do not hand every
//! filing of the Notes file to the writer.

use thiserror::Error;

use crate::datasets::UnitWriteError;
use crate::error::StateMachine as StateMachineError;
use crate::shared::notes_archive::NotesTable;
use crate::shared::notes_reader::NotesReaderError;

/// Error of a Notes unit whose filings did not all reach the writer.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum NotesPipelineError {
    /// The reader fails to read the Notes file.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedNotesRead(NotesReaderError),

    /// The writer does not take the rows of a filing.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedUnitWrite(UnitWriteError),

    /// The filing machine rejected a filing, so the unit fails.
    #[error(
        "[RejectedFiling] The filing machine rejected the filing '{filing}', Caused by: {source}"
    )]
    RejectedFiling {
        /// The accession number of the filing.
        filing: String,
        /// The error of the state or the transition that failed.
        #[source]
        source: StateMachineError,
    },

    /// A row of `num.tsv` or `txt.tsv` has a smaller `adsh` than the row before it, so the reader
    /// sent the writer the restart message. The unit needs the bucket split.
    #[error(
        "[UnexpectedRowOrder] A row of '{table}' with adsh '{adsh}' follows adsh '{previous_adsh}'"
    )]
    UnexpectedRowOrder {
        /// The table of the row.
        table: NotesTable,
        /// The `adsh` of the row.
        adsh: String,
        /// The `adsh` of the row before it.
        previous_adsh: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_notes_pipeline_error() {
        implements_auto_traits::<NotesPipelineError>();
    }
}
