//! # Postgres Config
//!
//! Provides [`PgConfig`], the database URL, the size, and the trusted root certificates of a
//! [`PgPool`](super::PgPool), and the errors of a URL or a certificate that does not parse.
//!
//! ## Modules
//!
//! - [`invalid_database_url`]: The [`InvalidDatabaseUrl`] error.
//! - [`invalid_root_certificate`]: The [`InvalidRootCertificate`] error.

use std::fmt::{self, Debug, Formatter};
use std::num::NonZeroUsize;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use rustls::RootCertStore;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use tokio_postgres::config::SslMode;

use super::constants::STATEMENT_TIMEOUT;
use super::error_text;

pub mod invalid_database_url;
pub mod invalid_root_certificate;

pub use invalid_database_url::InvalidDatabaseUrl;
pub use invalid_root_certificate::InvalidRootCertificate;

/// The reason of an [`InvalidDatabaseUrl`] for a URL whose `sslmode` is neither `require` nor
/// `disable`.
const SSL_MODE_REASON: &str =
    "The URL must set `sslmode=require`, or `sslmode=disable` for a database without TLS";

/// The database URL, the size of a [`PgPool`](super::PgPool), the time limit of each statement,
/// and the root certificates that the pool trusts.
///
/// Its `Debug` output leaves the URL out, because the URL holds the password.
#[derive(Clone)]
pub struct PgConfig {
    connection: tokio_postgres::Config,
    max_size: NonZeroUsize,
    statement_timeout: Duration,
    root_store: Arc<RootCertStore>,
}

impl PgConfig {
    /// Parses `url` into a config for a pool of at most `max_size` connections. Each statement
    /// gets [`STATEMENT_TIMEOUT`]. The config trusts no root certificate until
    /// [`with_root_certificates`](Self::with_root_certificates) names one.
    ///
    /// `url` is a Postgres URL with `sslmode=require`, such as
    /// `postgres://user:password@host:6543/postgres?sslmode=require`, or with `sslmode=disable`
    /// for a database without TLS, such as the local stack. Every other mode, the default `prefer`
    /// included, fails here, so no URL falls back to cleartext.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidDatabaseUrl`] if `url` is not a Postgres URL, or if its `sslmode` is
    /// neither `require` nor `disable`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use std::num::NonZeroUsize;
    ///
    /// use storage::implementations::repository::postgres::PgConfig;
    ///
    /// let url = "postgres://postgres:postgres@127.0.0.1:54322/postgres?sslmode=disable";
    /// let max_size = NonZeroUsize::new(4)
    ///     .expect("Given a hardcoded size above zero, the creation should always succeed");
    ///
    /// let result = PgConfig::new(url, max_size);
    ///
    /// assert_eq!(result.map(|config| config.max_size()), Ok(max_size));
    /// ```
    pub fn new(url: &str, max_size: NonZeroUsize) -> Result<Self, InvalidDatabaseUrl> {
        let connection = tokio_postgres::Config::from_str(url)
            .map_err(|error| InvalidDatabaseUrl::new(error_text(&error)))?;
        if !matches!(
            connection.get_ssl_mode(),
            SslMode::Require | SslMode::Disable
        ) {
            return Err(InvalidDatabaseUrl::new(SSL_MODE_REASON));
        }
        Ok(Self {
            connection,
            max_size,
            statement_timeout: STATEMENT_TIMEOUT,
            root_store: Arc::new(RootCertStore::empty()),
        })
    }

    /// Returns the config that trusts only the root certificates of `pem`, a text of one or more
    /// certificates in PEM format.
    ///
    /// A connection with `sslmode=require` checks that the server certificate chains to one of
    /// these roots and names the host of the URL.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidRootCertificate`] if `pem` holds no certificate, or a certificate that does
    /// not parse.
    pub fn with_root_certificates(self, pem: &str) -> Result<Self, InvalidRootCertificate> {
        let certificates = CertificateDer::pem_slice_iter(pem.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| InvalidRootCertificate::new(error.to_string()))?;
        if certificates.is_empty() {
            return Err(InvalidRootCertificate::new("The text holds no certificate"));
        }
        let mut root_store = RootCertStore::empty();
        for certificate in certificates {
            root_store
                .add(certificate)
                .map_err(|error| InvalidRootCertificate::new(error.to_string()))?;
        }
        Ok(Self {
            root_store: Arc::new(root_store),
            ..self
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

    /// Returns the store of the trusted root certificates, for the pool.
    pub(super) fn root_store(&self) -> Arc<RootCertStore> {
        Arc::clone(&self.root_store)
    }

    /// Returns whether a connection needs TLS but the config trusts no root, so that every
    /// connection would fail its handshake.
    pub(super) fn requires_tls_without_root(&self) -> bool {
        self.connection.get_ssl_mode() == SslMode::Require && self.root_store.is_empty()
    }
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
    use crate::tests::fixtures::fake_postgres_tls_server::TEST_ROOT_PEM;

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
    fn should_return_an_invalid_database_url_when_the_url_sets_no_sslmode() {
        let url = "postgres://postgres:postgres@127.0.0.1:54322/postgres";

        let expected_result = Err(InvalidDatabaseUrl::new(
            "The URL must set `sslmode=require`, or `sslmode=disable` for a database without TLS",
        ));

        let result = PgConfig::new(url, max_size()).map(|config| config.max_size());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_invalid_database_url_when_the_url_prefers_tls() {
        let url = "postgres://postgres:postgres@127.0.0.1:54322/postgres?sslmode=prefer";

        let expected_result = Err(InvalidDatabaseUrl::new(
            "The URL must set `sslmode=require`, or `sslmode=disable` for a database without TLS",
        ));

        let result = PgConfig::new(url, max_size()).map(|config| config.max_size());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_max_size_when_the_url_requires_tls() {
        let url = "postgres://postgres:postgres@127.0.0.1:6543/postgres?sslmode=require";

        let expected_result = Ok(max_size());

        let result = PgConfig::new(url, max_size()).map(|config| config.max_size());

        assert_eq!(result, expected_result);
    }

    fn require_tls_config() -> PgConfig {
        PgConfig::new(
            "postgres://postgres:postgres@127.0.0.1:6543/postgres?sslmode=require",
            max_size(),
        )
        .expect("Given a valid hardcoded URL, the parse should always succeed")
    }

    #[test]
    fn should_trust_one_root_when_the_pem_holds_one_certificate() {
        let config = require_tls_config();

        let expected_result = Ok(1);

        let result = config
            .with_root_certificates(TEST_ROOT_PEM)
            .map(|config| config.root_store().len());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_trust_no_root_when_no_pem_is_named() {
        let config = require_tls_config();

        let expected_result = 0;

        let result = config.root_store().len();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_invalid_root_certificate_when_the_pem_holds_no_certificate() {
        let config = require_tls_config();
        let pem = "no certificate here";

        let expected_result = Err(InvalidRootCertificate::new("The text holds no certificate"));

        let result = config
            .with_root_certificates(pem)
            .map(|config| config.root_store().len());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_invalid_root_certificate_when_the_certificate_does_not_parse() {
        let config = require_tls_config();
        let pem = "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n";

        let expected_result = Err(InvalidRootCertificate::new(
            "invalid peer certificate: BadEncoding",
        ));

        let result = config
            .with_root_certificates(pem)
            .map(|config| config.root_store().len());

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
