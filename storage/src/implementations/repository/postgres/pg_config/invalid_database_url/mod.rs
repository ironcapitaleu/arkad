//! # Invalid Database URL
//!
//! Provides [`InvalidDatabaseUrl`], the error raised when a string is not a Postgres URL.

use thiserror::Error;

/// Error raised when a string is not a Postgres connection URL.
///
/// The error never holds the URL, because the URL holds the password.
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[error("[InvalidDatabaseUrl] Postgres URL is not valid, Reason: '{reason}'")]
pub struct InvalidDatabaseUrl {
    /// Why the parse failed.
    pub reason: String,
}

impl InvalidDatabaseUrl {
    /// Creates a new [`InvalidDatabaseUrl`] with the reason of the failed parse.
    #[must_use]
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;
    use std::hash::Hash;

    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_invalid_database_url() {
        implements_auto_traits::<InvalidDatabaseUrl>();
    }

    const fn implements_value_traits<
        T: Debug + Clone + PartialEq + Eq + PartialOrd + Ord + Hash,
    >() {
    }
    #[test]
    const fn should_implement_value_traits_for_invalid_database_url() {
        implements_value_traits::<InvalidDatabaseUrl>();
    }

    #[test]
    fn should_name_the_reason_when_displaying_the_error() {
        let error = InvalidDatabaseUrl::new("invalid value for option `port`");

        let expected_result = "[InvalidDatabaseUrl] Postgres URL is not valid, Reason: 'invalid value for option `port`'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}
