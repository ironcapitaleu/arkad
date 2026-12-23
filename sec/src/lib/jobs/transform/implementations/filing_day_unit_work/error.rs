//! # Error
//!
//! Provides [`FilingDayUnitError`], the error of a filing day unit that the [`FilingDayUnitWork`]
//! neither wrote nor skipped.
//!
//! [`FilingDayUnitWork`]: super::FilingDayUnitWork

use thiserror::Error;

use crate::datasets::{UnitReadError, UnitWriteError};
use crate::jobs::transform::failure_kind::{
    read_failure_kind, unit_read_failure_kind, write_failure_kind,
};
use crate::jobs::transform::{FailureKind, FilingDayPipelineError, UnitFailure};
use crate::shared::filing_day_reader::FilingDayReaderError;

/// Error of a filing day unit that the work neither wrote nor skipped.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum FilingDayUnitError {
    /// The unit key names no day of a daily index.
    #[error("[InvalidUnitKey] The unit key names no day of a daily index, Reason: '{reason}'")]
    InvalidUnitKey {
        /// The text of the parse error.
        reason: String,
    },

    /// The work does not read the SIC codes of the Notes filings from the dataset store.
    #[error(
        "[FailedIndustryRead] Failed to read the SIC codes of the Notes filings, Caused by: {0}"
    )]
    FailedIndustryRead(#[source] UnitReadError),

    /// The reader, a filing worker, or the writer loop failed, in the pass that reads the inputs
    /// or in the pass that writes the unit.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedPipeline(FilingDayPipelineError),

    /// The stored documents of the day changed between the pass that read the inputs and the pass
    /// that wrote the unit, so the `input_digest` of the unit names other inputs.
    #[error(
        "[UnexpectedInputChange] The inputs of the day changed between the two reads, from {inputs_before} to {inputs_after} documents, First changed key: '{key}'"
    )]
    UnexpectedInputChange {
        /// The number of inputs of the first read.
        inputs_before: usize,
        /// The number of inputs of the second read.
        inputs_after: usize,
        /// The key of the first input that differs between the two reads.
        key: String,
    },

    /// The work does not read the list files, or the writer does not finish or record the units.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedUnitWrite(UnitWriteError),
}

impl UnitFailure for FilingDayUnitError {
    /// Returns [`FailureKind::Transient`] for a failed store read or write, a closed channel, and
    /// inputs that changed between the two reads. Returns [`FailureKind::BadUnit`] for every other
    /// error, which fails the same way in each attempt.
    fn failure_kind(&self) -> FailureKind {
        match self {
            Self::FailedIndustryRead(error) => unit_read_failure_kind(error),
            Self::FailedPipeline(FilingDayPipelineError::FailedDayRead(
                FilingDayReaderError::FailedDocumentRead { source, .. },
            )) => read_failure_kind(source),
            Self::FailedPipeline(FilingDayPipelineError::FailedUnitWrite(error))
            | Self::FailedUnitWrite(error) => write_failure_kind(error),
            Self::FailedPipeline(FilingDayPipelineError::FailedDayRead(
                FilingDayReaderError::ClosedChannel,
            ))
            | Self::UnexpectedInputChange { .. } => FailureKind::Transient,
            Self::InvalidUnitKey { .. }
            | Self::FailedPipeline(FilingDayPipelineError::FailedDayRead(
                FilingDayReaderError::MissingDailyIndex { .. }
                | FilingDayReaderError::InvalidDailyIndex { .. }
                | FilingDayReaderError::InvalidSubmissions { .. },
            )) => FailureKind::BadUnit,
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use storage::{BackendError, ReadError};

    use super::*;

    #[test]
    fn should_return_transient_when_the_inputs_of_the_day_change_between_the_two_reads() {
        let error = FilingDayUnitError::UnexpectedInputChange {
            inputs_before: 3,
            inputs_after: 4,
            key: "sec/submissions/CIK0000320193.json".to_owned(),
        };

        let expected_result = FailureKind::Transient;

        let result = error.failure_kind();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_read_of_the_sic_codes_when_a_part_of_filings_is_gone() {
        let error = FilingDayUnitError::FailedIndustryRead(UnitReadError::MissingPartFile {
            path: "filings/part-0.parquet".to_owned(),
        });

        let expected_result =
            "[FailedIndustryRead] Failed to read the SIC codes of the Notes filings, Caused by: ";

        let result = error.to_string();

        // The text of the inner error has its own test.
        assert!(result.starts_with(expected_result), "Got: {result}");
    }

    #[test]
    fn should_return_transient_when_the_read_of_a_part_of_filings_fails() {
        let error = FilingDayUnitError::FailedIndustryRead(UnitReadError::FailedPartRead {
            path: "filings/part-0.parquet".to_owned(),
            source: ReadError::Backend(BackendError::unreachable_storage("timeout")),
        });

        let expected_result = FailureKind::Transient;

        let result = error.failure_kind();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_transient_when_the_channel_of_the_filings_closes() {
        let error = FilingDayUnitError::FailedPipeline(FilingDayPipelineError::FailedDayRead(
            FilingDayReaderError::ClosedChannel,
        ));

        let expected_result = FailureKind::Transient;

        let result = error.failure_kind();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_bad_unit_when_the_store_holds_no_daily_index() {
        let error = FilingDayUnitError::FailedPipeline(FilingDayPipelineError::FailedDayRead(
            FilingDayReaderError::MissingDailyIndex {
                key: "sec/daily-index/index.20261029.json".to_owned(),
            },
        ));

        let expected_result = FailureKind::BadUnit;

        let result = error.failure_kind();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_filing_day_unit_error() {
        implements_auto_traits::<FilingDayUnitError>();
    }
}
