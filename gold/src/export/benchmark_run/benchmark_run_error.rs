//! # Benchmark Run Error
//!
//! Provides the [`BenchmarkRunError`] of a failed read of the answer key.

use data_quality::benchmark::AnswerKeyError;
use thiserror::Error;

use crate::release_store::ReleaseStoreError;

/// The error of a failed read of the answer key of a benchmark.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BenchmarkRunError {
    /// The store cannot read the key.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedObjectRead(#[from] ReleaseStoreError),
    /// The store has no key.
    #[error("[MissingAnswerKey] The store has no object '{object}'")]
    MissingAnswerKey {
        /// The name of the object.
        object: String,
    },
    /// The key is not UTF-8.
    #[error("[InvalidText] Failed to read object '{object}' as text, Reason: '{reason}'")]
    InvalidText {
        /// The name of the object.
        object: String,
        /// The text of the UTF-8 check.
        reason: String,
    },
    /// A row of the key is not valid, or the key has no row.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    InvalidAnswerKey(#[from] AnswerKeyError),
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_name_the_object_when_displaying_a_missing_answer_key() {
        let error = BenchmarkRunError::MissingAnswerKey {
            object: "benchmark-1/template.csv".to_owned(),
        };

        let expected_result =
            "[MissingAnswerKey] The store has no object 'benchmark-1/template.csv'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_reason_when_displaying_an_invalid_text() {
        let error = BenchmarkRunError::InvalidText {
            object: "benchmark-1/template.csv".to_owned(),
            reason: "invalid utf-8 sequence of 1 bytes from index 0".to_owned(),
        };

        let expected_result = "[InvalidText] Failed to read object 'benchmark-1/template.csv' as text, Reason: 'invalid utf-8 sequence of 1 bytes from index 0'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_inner_error_when_displaying_an_invalid_answer_key() {
        let error = BenchmarkRunError::InvalidAnswerKey(AnswerKeyError::MissingKeyEntries);

        let expected_result = "[MissingKeyEntries] The answer key has no row";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_benchmark_run_error() {
        implements_auto_traits::<BenchmarkRunError>();
    }
}
