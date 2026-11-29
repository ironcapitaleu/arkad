//! # Series Compare Error
//!
//! Provides [`SeriesCompareError`], the error of
//! [`compare_series`](crate::datasets::compare_series()).

use std::fmt::Write;

use jiff::Timestamp;
use thiserror::Error;

/// Error of a compare of the new rows and the current rows of one entity.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SeriesCompareError {
    /// Two new rows have the same row key.
    ///
    /// A key has one current row, so the compare cannot tell which of the two rows to write.
    #[error("[DuplicateRowKey] Two new rows have the row key '{row_key}'")]
    DuplicateRowKey {
        /// The byte form of the row key, as lowercase hex characters.
        row_key: String,
    },

    /// A current row has a `computed_at` after the `computed_at` of the run.
    ///
    /// A read of the current values keeps the row with the latest `computed_at`. So the rows of
    /// the run would lose to the current row, and the compare would write rows that no read takes.
    #[error(
        "[UnexpectedLaterRow] The current row of the row key '{row_key}' has the computed_at '{row_computed_at}', after the computed_at '{computed_at}' of the run"
    )]
    UnexpectedLaterRow {
        /// The byte form of the row key, as lowercase hex characters.
        row_key: String,
        /// The `computed_at` of the current row.
        row_computed_at: Timestamp,
        /// The `computed_at` of the run.
        computed_at: Timestamp,
    },
}

impl SeriesCompareError {
    /// Creates a [`SeriesCompareError::DuplicateRowKey`] for the byte form of the row key.
    #[must_use]
    pub fn duplicate_row_key(row_key: &[u8]) -> Self {
        Self::DuplicateRowKey {
            row_key: hex(row_key),
        }
    }

    /// Creates a [`SeriesCompareError::UnexpectedLaterRow`] for the byte form of the row key, the
    /// `computed_at` of the current row, and the `computed_at` of the run.
    #[must_use]
    pub fn unexpected_later_row(
        row_key: &[u8],
        row_computed_at: Timestamp,
        computed_at: Timestamp,
    ) -> Self {
        Self::UnexpectedLaterRow {
            row_key: hex(row_key),
            row_computed_at,
            computed_at,
        }
    }
}

/// Returns the bytes as lowercase hex characters.
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut hex, byte| {
            // Deviation: the result is ignored. Writing to a `String` never fails.
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;
    use std::hash::Hash;

    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_series_compare_error() {
        implements_auto_traits::<SeriesCompareError>();
    }

    const fn implements_value_traits<
        T: Debug + Clone + PartialEq + Eq + PartialOrd + Ord + Hash + std::error::Error,
    >() {
    }
    #[test]
    const fn should_implement_value_traits_for_series_compare_error() {
        implements_value_traits::<SeriesCompareError>();
    }

    #[test]
    fn should_format_display_as_expected_for_a_duplicate_row_key() {
        let row_key = [0x01, 0, 0, 0, 1, b'a'];
        let error = SeriesCompareError::duplicate_row_key(&row_key);

        let expected_result = "[DuplicateRowKey] Two new rows have the row key '010000000161'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_format_display_as_expected_for_an_unexpected_later_row() {
        let time = |second| {
            Timestamp::from_second(second).expect(
                "Given a hardcoded time in the range of jiff, the creation should always succeed",
            )
        };
        let error = SeriesCompareError::unexpected_later_row(
            &[0x01, b'a'],
            time(1_794_031_260),
            time(1_794_031_200),
        );

        let expected_result = "[UnexpectedLaterRow] The current row of the row key '0161' has the computed_at '2026-11-07T06:01:00Z', after the computed_at '2026-11-07T06:00:00Z' of the run";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}
