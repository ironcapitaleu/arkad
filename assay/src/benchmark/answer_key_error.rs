//! # Answer Key Error
//!
//! Provides the [`AnswerKeyError`] of an answer key that cannot be read.

use thiserror::Error;

/// The text is no valid answer key.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Error)]
pub enum AnswerKeyError {
    /// A row is no CSV, lacks a column, or holds a value of the wrong type.
    #[error("[InvalidKeyRow] Failed to read a row of the answer key, Reason: '{reason}'")]
    InvalidKeyRow {
        /// What the CSV reader reports, with the line.
        reason: String,
    },
    /// The answer of a row does not fit its value: `filed` needs one, and the others allow none.
    #[error("[UnexpectedKeyValue] The value of '{figure}' for CIK {cik} does not fit its answer")]
    UnexpectedKeyValue {
        /// The CIK of the company, without leading zeros.
        cik: u64,
        /// The line of the company file.
        figure: String,
    },
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_name_the_company_and_the_figure_when_displaying_an_unexpected_value() {
        let error = AnswerKeyError::UnexpectedKeyValue {
            cik: 1,
            figure: "Revenue".to_owned(),
        };

        let expected_result =
            "[UnexpectedKeyValue] The value of 'Revenue' for CIK 1 does not fit its answer";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_answer_key_error() {
        implements_auto_traits::<AnswerKeyError>();
    }
}
