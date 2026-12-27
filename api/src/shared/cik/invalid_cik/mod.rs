//! # Invalid CIK
//!
//! Provides [`InvalidCik`], the error raised when a string is not a CIK.

use thiserror::Error;

/// Error raised when a string is not 1 to 10 digits, so it cannot be a CIK.
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[error("[InvalidCik] CIK '{value}' is not 1 to 10 digits")]
pub struct InvalidCik {
    /// The string that was rejected.
    pub value: String,
}

impl InvalidCik {
    /// Creates a new [`InvalidCik`] for the rejected string.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_invalid_cik() {
        implements_auto_traits::<InvalidCik>();
    }

    #[test]
    fn should_name_the_rejected_string_when_displaying_invalid_cik() {
        let error = InvalidCik::new("AAPL");

        let expected_result = "[InvalidCik] CIK 'AAPL' is not 1 to 10 digits";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}
