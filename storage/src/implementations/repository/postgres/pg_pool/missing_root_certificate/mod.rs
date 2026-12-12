//! # Missing Root Certificate
//!
//! Provides [`MissingRootCertificate`], the error raised when a pool needs TLS but its config
//! trusts no root certificate.

use thiserror::Error;

/// Error raised when the URL of a config sets `sslmode=require`, but the config names no root
/// certificate, so every TLS handshake would fail.
#[derive(Debug, Error, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[error(
    "[MissingRootCertificate] The URL sets `sslmode=require`, but the config names no root certificate"
)]
pub struct MissingRootCertificate;

#[cfg(test)]
mod tests {
    use std::fmt::Debug;
    use std::hash::Hash;

    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_missing_root_certificate() {
        implements_auto_traits::<MissingRootCertificate>();
    }

    const fn implements_value_traits<
        T: Debug + Clone + Copy + PartialEq + Eq + PartialOrd + Ord + Hash,
    >() {
    }
    #[test]
    const fn should_implement_value_traits_for_missing_root_certificate() {
        implements_value_traits::<MissingRootCertificate>();
    }

    #[test]
    fn should_name_the_ssl_mode_when_displaying_the_error() {
        let error = MissingRootCertificate;

        let expected_result = "[MissingRootCertificate] The URL sets `sslmode=require`, but the config names no root certificate";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}
