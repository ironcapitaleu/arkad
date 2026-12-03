//! # Failed Series Input Read Error
//!
//! Provides the [`FailedSeriesInputRead`] error: a series task failed to read the rows of a unit
//! of its plan.

use thiserror::Error;

use super::State as StateError;
use crate::datasets::UnitReadError;

/// Error for a unit of the plan whose rows a series task failed to read, tagged with the state it
/// occurred in.
#[derive(Error, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[error(
    "[FailedSeriesInputRead] Failed to read the unit '{unit_key}' of the plan, Caused by: {source}"
)]
pub struct FailedSeriesInputRead {
    /// The name of the state where the error occurred.
    pub state_name: String,
    /// The key of the unit, for example `2024q1`.
    pub unit_key: String,
    /// The error of the read.
    #[source]
    pub source: UnitReadError,
}

impl From<FailedSeriesInputRead> for StateError {
    /// Wraps the error in the [`StateError::FailedSeriesInputRead`] variant.
    fn from(error: FailedSeriesInputRead) -> Self {
        Self::FailedSeriesInputRead(Box::new(error))
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_name_the_unit_and_chain_the_read_error_when_displayed() {
        let error = FailedSeriesInputRead {
            state_name: "Read Series Inputs".to_owned(),
            unit_key: "2024q1".to_owned(),
            source: UnitReadError::MissingPartFile {
                path: "candidates/part-0.parquet".to_owned(),
            },
        };

        let expected_result = "[FailedSeriesInputRead] Failed to read the unit '2024q1' of the plan, Caused by: [MissingPartFile] Part 'candidates/part-0.parquet' of a unit manifest was not found";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_failed_series_input_read() {
        implements_auto_traits::<FailedSeriesInputRead>();
    }
}
