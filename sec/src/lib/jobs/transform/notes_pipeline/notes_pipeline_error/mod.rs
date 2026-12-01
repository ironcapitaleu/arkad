//! # Notes Pipeline Error
//!
//! Provides [`NotesPipelineError`], the error when the threads of a Notes unit do not hand every
//! filing of the Notes file to the writer.

use thiserror::Error;

use crate::datasets::UnitWriteError;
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

    /// The writer took a different number of filings than the reader sent, written and rejected.
    #[error(
        "[UnexpectedFilingCount] The reader sent {sent} filings, and the writer took {received}"
    )]
    UnexpectedFilingCount {
        /// The filings the reader sent.
        sent: u64,
        /// The filings the writer took.
        received: u64,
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
