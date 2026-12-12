//! # Database URL
//!
//! Provides [`DatabaseUrl`], the URL of the database that the API reads from
//! [`DATABASE_URL_ENV_VAR`](super::DATABASE_URL_ENV_VAR).

use std::fmt::{self, Debug, Formatter};

/// The URL of the Postgres database, as the environment holds it.
///
/// Its `Debug` output leaves the URL out, because the URL holds the password.
#[derive(Clone, PartialEq, Eq)]
pub struct DatabaseUrl(String);

impl DatabaseUrl {
    /// Creates a [`DatabaseUrl`] that holds `url`.
    #[must_use]
    pub const fn new(url: String) -> Self {
        Self(url)
    }

    /// Returns the URL.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Debug for DatabaseUrl {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("DatabaseUrl(..)")
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_database_url() {
        implements_auto_traits::<DatabaseUrl>();
    }

    const fn implements_value_traits<T: Debug + Clone + PartialEq + Eq>() {}
    #[test]
    const fn should_implement_value_traits_for_database_url() {
        implements_value_traits::<DatabaseUrl>();
    }

    #[test]
    fn should_leave_the_url_out_when_formatting_for_debug() {
        let url = DatabaseUrl::new(
            "postgres://postgres:secret-password@127.0.0.1:54329/postgres?sslmode=disable"
                .to_owned(),
        );

        let expected_result = "DatabaseUrl(..)";

        let result = format!("{url:?}");

        assert_eq!(result, expected_result);
    }
}
