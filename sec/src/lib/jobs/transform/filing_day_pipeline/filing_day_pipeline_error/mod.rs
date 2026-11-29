//! # Filing Day Pipeline Error
//!
//! Provides [`FilingDayPipelineError`], the error when the threads of a filing day do not hand
//! every filing of the day to the writer.

use thiserror::Error;

use crate::datasets::UnitWriteError;
use crate::error::StateMachine as StateMachineError;
use crate::shared::filing_day_reader::FilingDayReaderError;

/// Error of a filing day whose filings did not all reach the writer.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum FilingDayPipelineError {
    /// The reader fails to read the stored documents of the day.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedDayRead(FilingDayReaderError),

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
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_filing_day_pipeline_error() {
        implements_auto_traits::<FilingDayPipelineError>();
    }
}
