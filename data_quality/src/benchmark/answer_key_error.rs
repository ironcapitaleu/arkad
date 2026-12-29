//! # Answer Key Error
//!
//! Provides the [`AnswerKeyError`] of an answer key that cannot be read.

use jiff::civil::Date;
use thiserror::Error;

use super::answer_key::PeriodKind;

/// Error representing a text that is no valid answer key.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Error)]
pub enum AnswerKeyError {
    /// A row is no CSV, lacks a column, has a blank text or one with outer spaces, or
    /// holds a value of the wrong type.
    #[error("[InvalidKeyRow] Failed to read a row of the answer key, Reason: '{reason}'")]
    InvalidKeyRow {
        /// What the CSV reader reports, with the line.
        reason: String,
    },
    /// The answer of a row does not fit its value: `filed` needs one, and the others allow none.
    #[error(
        "[UnexpectedKeyValue] The value of '{figure}' for CIK {cik} and the {period_kind} period to {period} does not fit its answer"
    )]
    UnexpectedKeyValue {
        /// The CIK of the company.
        cik: u64,
        /// Whether the period is a fiscal year or a quarter.
        period_kind: PeriodKind,
        /// The end of the period.
        period: Date,
        /// The line of the company file.
        figure: String,
    },
    /// Two rows have the same company, period, and figure.
    #[error(
        "[DuplicateKeyEntry] The answer key has two rows of '{figure}' for CIK {cik} and the {period_kind} period to {period}"
    )]
    DuplicateKeyEntry {
        /// The CIK of the company.
        cik: u64,
        /// Whether the period is a fiscal year or a quarter.
        period_kind: PeriodKind,
        /// The end of the period.
        period: Date,
        /// The line of the company file.
        figure: String,
    },
    /// The rows of one part do not all have the same goal, or only some of them have one.
    #[error("[ConflictingGoal] The rows of the part '{part}' do not all have the same goal")]
    ConflictingGoal {
        /// The part of the benchmark, or a blank text for the rows without a part.
        part: String,
    },
    /// The text has no row below the header.
    #[error("[MissingKeyEntries] The answer key has no row")]
    MissingKeyEntries,
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_name_the_row_when_displaying_an_unexpected_value() {
        let error = AnswerKeyError::UnexpectedKeyValue {
            cik: 1,
            period_kind: PeriodKind::Quarterly,
            period: date(2025, 12, 31),
            figure: "Revenue".to_owned(),
        };

        let expected_result = "[UnexpectedKeyValue] The value of 'Revenue' for CIK 1 and the quarterly period to 2025-12-31 does not fit its answer";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_part_when_displaying_a_conflicting_goal() {
        let error = AnswerKeyError::ConflictingGoal {
            part: "Quarters".to_owned(),
        };

        let expected_result =
            "[ConflictingGoal] The rows of the part 'Quarters' do not all have the same goal";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_row_when_displaying_a_duplicate_entry() {
        let error = AnswerKeyError::DuplicateKeyEntry {
            cik: 1,
            period_kind: PeriodKind::Quarterly,
            period: date(2025, 12, 31),
            figure: "Revenue".to_owned(),
        };

        let expected_result = "[DuplicateKeyEntry] The answer key has two rows of 'Revenue' for CIK 1 and the quarterly period to 2025-12-31";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_answer_key_error() {
        implements_auto_traits::<AnswerKeyError>();
    }
}
