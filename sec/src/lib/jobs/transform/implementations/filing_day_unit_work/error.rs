//! # Error
//!
//! Provides [`FilingDayUnitError`], the error of a filing day unit that the [`FilingDayUnitWork`]
//! neither wrote nor skipped.
//!
//! [`FilingDayUnitWork`]: super::FilingDayUnitWork

use thiserror::Error;

use crate::datasets::UnitWriteError;
use crate::jobs::transform::FilingDayPipelineError;

/// Error of a filing day unit that the work neither wrote nor skipped.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum FilingDayUnitError {
    /// The unit key names no filed date.
    #[error("[InvalidUnitKey] The unit key names no filed date, Reason: '{reason}'")]
    InvalidUnitKey {
        /// The text of the parse error.
        reason: String,
    },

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

    /// The writer does not start, finish, or record the units.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedUnitWrite(UnitWriteError),
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_filing_day_unit_error() {
        implements_auto_traits::<FilingDayUnitError>();
    }
}
