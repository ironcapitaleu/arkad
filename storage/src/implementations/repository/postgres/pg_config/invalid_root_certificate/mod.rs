//! # Invalid Root Certificate
//!
//! Provides [`InvalidRootCertificate`], the error raised when a text holds no valid root
//! certificate in PEM format.

use thiserror::Error;

/// Error raised when a text holds no root certificate, or a certificate that does not parse.
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[error("[InvalidRootCertificate] Root certificate is not valid, Reason: '{reason}'")]
pub struct InvalidRootCertificate {
    /// Why the parse failed.
    pub reason: String,
}

impl InvalidRootCertificate {
    /// Creates a new [`InvalidRootCertificate`] with the reason of the failed parse.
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
    const fn should_implement_auto_traits_for_invalid_root_certificate() {
        implements_auto_traits::<InvalidRootCertificate>();
    }

    const fn implements_value_traits<
        T: Debug + Clone + PartialEq + Eq + PartialOrd + Ord + Hash,
    >() {
    }
    #[test]
    const fn should_implement_value_traits_for_invalid_root_certificate() {
        implements_value_traits::<InvalidRootCertificate>();
    }

    #[test]
    fn should_name_the_reason_when_displaying_the_error() {
        let error = InvalidRootCertificate::new("The text holds no certificate");

        let expected_result = "[InvalidRootCertificate] Root certificate is not valid, Reason: 'The text holds no certificate'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}
