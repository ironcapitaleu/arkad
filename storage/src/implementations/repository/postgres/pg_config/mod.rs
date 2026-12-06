//! # Postgres Config
//!
//! Provides [`PgConfig`], the database URL and the size of a [`PgPool`](super::PgPool), and the
//! [`InvalidDatabaseUrl`] error of a URL that does not parse.
//!
//! ## Modules
//!
//! - [`invalid_database_url`]: The [`InvalidDatabaseUrl`] error.

use std::error::Error;
use std::fmt::{self, Debug, Formatter};
use std::num::NonZeroUsize;
use std::str::FromStr;
use std::time::Duration;

use tokio_postgres::config::SslMode;

use super::constants::STATEMENT_TIMEOUT;

pub mod invalid_database_url;

pub use invalid_database_url::InvalidDatabaseUrl;

/// The database URL, the size of a [`PgPool`](super::PgPool), and the time limit of each
/// statement.
///
/// Its `Debug` output leaves the URL out, because the URL holds the password.
#[derive(Clone)]
pub struct PgConfig {
    connection: tokio_postgres::Config,
    max_size: NonZeroUsize,
    statement_timeout: Duration,
}

impl PgConfig {
    /// Parses `url` into a config for a pool of at most `max_size` connections. Each statement
    /// gets [`STATEMENT_TIMEOUT`].
    ///
    /// `url` is a Postgres URL with `sslmode=disable`, such as
    /// `postgres://user:password@host:6543/postgres?sslmode=disable`. The client connects without
    /// TLS, so a URL without `sslmode=disable` fails here and never connects in cleartext by
    /// mistake.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidDatabaseUrl`] if `url` is not a Postgres URL, or if it does not set
    /// `sslmode=disable`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use std::num::NonZeroUsize;
    ///
    /// use storage::implementations::repository::postgres::PgConfig;
    ///
    /// let max_size = NonZeroUsize::new(4)
    ///     .expect("Given a hardcoded size above zero, the creation should always succeed");
    ///
    /// let result = PgConfig::new(
    ///     "postgres://postgres:postgres@127.0.0.1:54322/postgres?sslmode=disable",
    ///     max_size,
    /// );
    ///
    /// assert_eq!(result.map(|config| config.max_size()), Ok(max_size));
    /// ```
    pub fn new(url: &str, max_size: NonZeroUsize) -> Result<Self, InvalidDatabaseUrl> {
        let connection = tokio_postgres::Config::from_str(url)
            .map_err(|error| InvalidDatabaseUrl::new(error_text(&error)))?;
        if connection.get_ssl_mode() != SslMode::Disable {
            return Err(InvalidDatabaseUrl::new(
                "The client connects without TLS, so the URL must set `sslmode=disable`",
            ));
        }
        Ok(Self {
            connection,
            max_size,
            statement_timeout: STATEMENT_TIMEOUT,
        })
    }

    /// Returns the config with `limit` as the time limit of each statement.
    #[must_use]
    pub const fn with_statement_timeout(mut self, limit: Duration) -> Self {
        self.statement_timeout = limit;
        self
    }

    /// Returns the longest time the client waits for one statement.
    #[must_use]
    pub const fn statement_timeout(&self) -> Duration {
        self.statement_timeout
    }

    /// Returns the most connections the pool holds.
    #[must_use]
    pub const fn max_size(&self) -> NonZeroUsize {
        self.max_size
    }

    /// Returns the parsed URL, for the pool.
    pub(super) const fn connection(&self) -> &tokio_postgres::Config {
        &self.connection
    }
}

/// Returns the text of `error` and of each error in its source chain, joined by `: `.
///
/// The text of a parse error alone names no cause, such as the option with a bad value.
fn error_text(error: &tokio_postgres::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

impl Debug for PgConfig {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("PgConfig")
            .field("max_size", &self.max_size)
            .field("statement_timeout", &self.statement_timeout)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_pg_config() {
        implements_auto_traits::<PgConfig>();
    }

    fn max_size() -> NonZeroUsize {
        NonZeroUsize::new(4)
            .expect("Given a hardcoded size above zero, the creation should always succeed")
    }

    #[test]
    fn should_keep_the_max_size_when_the_url_parses() {
        let url = "postgres://postgres:postgres@127.0.0.1:54322/postgres?sslmode=disable";

        let expected_result = Ok(max_size());

        let result = PgConfig::new(url, max_size()).map(|config| config.max_size());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_invalid_database_url_when_the_port_is_not_a_number() {
        let url = "postgres://postgres:postgres@127.0.0.1:port/postgres?sslmode=disable";

        let expected_result = Err(InvalidDatabaseUrl::new(
            "invalid connection string: invalid value for option `port`",
        ));

        let result = PgConfig::new(url, max_size()).map(|config| config.max_size());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_invalid_database_url_when_the_url_does_not_disable_tls() {
        let url = "postgres://postgres:postgres@127.0.0.1:54322/postgres";

        let expected_result = Err(InvalidDatabaseUrl::new(
            "The client connects without TLS, so the URL must set `sslmode=disable`",
        ));

        let result = PgConfig::new(url, max_size()).map(|config| config.max_size());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_invalid_database_url_when_the_url_requires_tls() {
        let url = "postgres://postgres:postgres@127.0.0.1:54322/postgres?sslmode=require";

        let expected_result = Err(InvalidDatabaseUrl::new(
            "The client connects without TLS, so the URL must set `sslmode=disable`",
        ));

        let result = PgConfig::new(url, max_size()).map(|config| config.max_size());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_url_out_when_formatting_for_debug() {
        let config = PgConfig::new(
            "postgres://postgres:secret-password@127.0.0.1:54322/postgres?sslmode=disable",
            max_size(),
        )
        .expect("Given a valid hardcoded URL, the parse should always succeed");

        let expected_result = "PgConfig { max_size: 4, statement_timeout: 5s, .. }";

        let result = format!("{config:?}");

        assert_eq!(result, expected_result);
    }
}
