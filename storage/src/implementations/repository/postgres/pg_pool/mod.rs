//! # Postgres Pool
//!
//! Provides [`PgPool`], the pool of Postgres connections, the [`PgClient`] and
//! [`PgTransaction`] that run statements on one of its connections, and the
//! [`MissingRootCertificate`] error of a pool that needs TLS without a root.
//!
//! ## Modules
//!
//! - [`missing_root_certificate`]: The [`MissingRootCertificate`] error.

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use deadpool_postgres::{Manager, ManagerConfig, Object, Pool, RecyclingMethod, Runtime, Timeouts};
use rustls::ClientConfig;
use rustls::crypto::aws_lc_rs;
use tokio_postgres_rustls::MakeRustlsConnect;

use super::constants::{POOL_CREATE_TIMEOUT, POOL_RECYCLE_TIMEOUT, POOL_WAIT_TIMEOUT};
use super::{FailedPostgresOperation, PgConfig, PgParam, PgRow};

pub mod missing_root_certificate;

pub use missing_root_certificate::MissingRootCertificate;

/// The message of the `expect` on the connection of a [`PgClient`]. Only its `drop` takes the
/// connection out.
const CONNECTION_EXPECT: &str =
    "Given that only the drop of the client takes its connection, the connection should be there";

/// The pool of Postgres connections, built once from a [`PgConfig`].
///
/// A clone shares the same connections. The pool opens a connection when a caller needs one, so
/// [`PgPool::new`] does not reach the database.
#[derive(Debug, Clone)]
pub struct PgPool {
    inner: Pool,
    statement_timeout: Duration,
}

/// One connection of a [`PgPool`]. It goes back to the pool when it drops.
///
/// If a statement passed its time limit, the server can still run it, and the next statement on
/// the connection waits behind it. So the connection leaves the pool when the client drops, and
/// the pool opens a new one.
pub struct PgClient {
    inner: Option<Object>,
    statement_timeout: Duration,
    timed_out: AtomicBool,
}

/// A transaction on one [`PgClient`].
///
/// [`commit`](PgTransaction::commit) ends it. A drop without `commit` rolls it back.
pub struct PgTransaction<'client> {
    inner: deadpool_postgres::Transaction<'client>,
    statement_timeout: Duration,
    timed_out: &'client AtomicBool,
}

/// Adds the statement methods to a wrapper whose method `statement` returns a client or a
/// transaction of `tokio-postgres`. Each method runs its statement through `query_typed`, as an
/// unnamed statement in one round trip, and waits at most the statement time limit.
macro_rules! statement_methods {
    () => {
        /// Runs `sql` with `params`, and returns every row of the result.
        ///
        /// # Errors
        ///
        /// Returns a [`FailedPostgresOperation`] if the statement fails or passes its time limit.
        ///
        /// # Panics
        ///
        /// Does not panic: the connection stays in place until the client drops.
        pub async fn query(
            &self,
            sql: &str,
            params: &[PgParam<'_>],
        ) -> Result<Vec<PgRow>, FailedPostgresOperation> {
            let rows = self
                .within(self.statement().query_typed(sql, params))
                .await?;
            Ok(rows.into_iter().map(PgRow::from).collect())
        }

        /// Runs `sql` with `params`, and returns the one row of the result.
        ///
        /// # Errors
        ///
        /// Returns a [`FailedPostgresOperation`] if the statement fails or passes its time limit,
        /// or if the result does not have exactly one row.
        ///
        /// # Panics
        ///
        /// Does not panic: the connection stays in place until the client drops.
        pub async fn query_one(
            &self,
            sql: &str,
            params: &[PgParam<'_>],
        ) -> Result<PgRow, FailedPostgresOperation> {
            self.within(self.statement().query_typed_one(sql, params))
                .await
                .map(PgRow::from)
        }

        /// Runs `sql` with `params`, and returns the row of the result, or `None` for an empty
        /// result.
        ///
        /// # Errors
        ///
        /// Returns a [`FailedPostgresOperation`] if the statement fails or passes its time limit,
        /// or if the result has more than one row.
        ///
        /// # Panics
        ///
        /// Does not panic: the connection stays in place until the client drops.
        pub async fn query_opt(
            &self,
            sql: &str,
            params: &[PgParam<'_>],
        ) -> Result<Option<PgRow>, FailedPostgresOperation> {
            self.within(self.statement().query_typed_opt(sql, params))
                .await
                .map(|row| row.map(PgRow::from))
        }

        /// Runs `sql` with `params`, and returns the number of rows it changed.
        ///
        /// # Errors
        ///
        /// Returns a [`FailedPostgresOperation`] if the statement fails or passes its time limit.
        ///
        /// # Panics
        ///
        /// Does not panic: the connection stays in place until the client drops.
        pub async fn execute(
            &self,
            sql: &str,
            params: &[PgParam<'_>],
        ) -> Result<u64, FailedPostgresOperation> {
            self.within(self.statement().execute_typed(sql, params))
                .await
        }
    };
}

/// Waits at most `limit` for `statement`, and turns its error into a
/// [`FailedPostgresOperation`]. If the statement passes the limit, it sets `timed_out`.
async fn within<T>(
    limit: Duration,
    timed_out: &AtomicBool,
    statement: impl Future<Output = Result<T, tokio_postgres::Error>>,
) -> Result<T, FailedPostgresOperation> {
    tokio::time::timeout(limit, statement)
        .await
        .map_err(|_elapsed| {
            timed_out.store(true, Ordering::Relaxed);
            FailedPostgresOperation::statement_timeout(limit)
        })?
        .map_err(|error| FailedPostgresOperation::from_driver(&error))
}

impl PgPool {
    /// Creates a pool of at most [`PgConfig::max_size`] connections to the database of `config`.
    ///
    /// A caller waits at most [`POOL_WAIT_TIMEOUT`] for a free connection. If the URL sets
    /// `sslmode=require`, each connection uses TLS, and trusts only the root certificates of
    /// `config`.
    ///
    /// # Errors
    ///
    /// Returns [`MissingRootCertificate`] if the URL sets `sslmode=require` and `config` names no
    /// root certificate, because every handshake would fail.
    ///
    /// # Panics
    ///
    /// Does not panic: `new` sets both the time limits and the runtime that they need.
    pub fn new(config: &PgConfig) -> Result<Self, MissingRootCertificate> {
        if config.requires_tls_without_root() {
            return Err(MissingRootCertificate);
        }
        let manager = Manager::from_config(
            config.connection().clone(),
            MakeRustlsConnect::new(tls_config(config)),
            ManagerConfig {
                recycling_method: RecyclingMethod::Fast,
            },
        );
        let timeouts = Timeouts {
            wait: Some(POOL_WAIT_TIMEOUT),
            create: Some(POOL_CREATE_TIMEOUT),
            recycle: Some(POOL_RECYCLE_TIMEOUT),
        };
        let inner = Pool::builder(manager)
            .max_size(config.max_size().get())
            .runtime(Runtime::Tokio1)
            .timeouts(timeouts)
            .build()
            .expect("Given a runtime for the time limits, building the pool should never fail");
        Ok(Self {
            inner,
            statement_timeout: config.statement_timeout(),
        })
    }

    /// Returns a free connection of the pool, and opens one if none is free.
    ///
    /// # Errors
    ///
    /// Returns a [`FailedPostgresOperation`] if no connection is free within the wait limit, or if
    /// a new connection fails.
    pub async fn client(&self) -> Result<PgClient, FailedPostgresOperation> {
        let inner = self
            .inner
            .get()
            .await
            .map_err(|error| FailedPostgresOperation::from_pool(&error))?;
        Ok(PgClient {
            inner: Some(inner),
            statement_timeout: self.statement_timeout,
            timed_out: AtomicBool::new(false),
        })
    }
}

impl PgClient {
    statement_methods!();

    /// Starts a transaction on this connection.
    ///
    /// # Errors
    ///
    /// Returns a [`FailedPostgresOperation`] if the `BEGIN` fails or passes its time limit.
    ///
    /// # Panics
    ///
    /// Does not panic: only the drop of the client takes its connection.
    pub async fn transaction(&mut self) -> Result<PgTransaction<'_>, FailedPostgresOperation> {
        let Self {
            inner,
            statement_timeout,
            timed_out,
        } = self;
        let connection = connection_of(inner);
        let inner = within(*statement_timeout, timed_out, connection.transaction()).await?;
        Ok(PgTransaction {
            inner,
            statement_timeout: *statement_timeout,
            timed_out,
        })
    }

    /// Returns the connection that runs the statements.
    const fn statement(&self) -> &Object {
        self.inner.as_ref().expect(CONNECTION_EXPECT)
    }

    /// Waits at most the statement time limit for `statement`.
    async fn within<T>(
        &self,
        statement: impl Future<Output = Result<T, tokio_postgres::Error>>,
    ) -> Result<T, FailedPostgresOperation> {
        within(self.statement_timeout, &self.timed_out, statement).await
    }
}

/// Returns the TLS settings of each connection: TLS 1.2 or 1.3, the root certificates of
/// `config`, and no client certificate.
fn tls_config(config: &PgConfig) -> ClientConfig {
    ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .expect("Given the default provider of `aws-lc-rs`, it should always support the default TLS versions")
        .with_root_certificates(config.root_store())
        .with_no_client_auth()
}

/// Returns the connection of a [`PgClient`], for the transaction it starts.
const fn connection_of(connection: &mut Option<Object>) -> &mut Object {
    connection.as_mut().expect(CONNECTION_EXPECT)
}

impl Drop for PgClient {
    /// Takes the connection out of the pool if a statement passed its time limit.
    fn drop(&mut self) {
        if self.timed_out.load(Ordering::Relaxed)
            && let Some(connection) = self.inner.take()
        {
            drop(Object::take(connection));
        }
    }
}

impl PgTransaction<'_> {
    statement_methods!();

    /// Commits the transaction.
    ///
    /// # Errors
    ///
    /// Returns a [`FailedPostgresOperation`] if the `COMMIT` fails or passes its time limit. If it
    /// passes its time limit, or the connection drops, the transaction can still have committed.
    pub async fn commit(self) -> Result<(), FailedPostgresOperation> {
        within(self.statement_timeout, self.timed_out, self.inner.commit()).await
    }

    /// Returns the transaction that runs the statements.
    const fn statement(&self) -> &deadpool_postgres::Transaction<'_> {
        &self.inner
    }

    /// Waits at most the statement time limit for `statement`.
    async fn within<T>(
        &self,
        statement: impl Future<Output = Result<T, tokio_postgres::Error>>,
    ) -> Result<T, FailedPostgresOperation> {
        within(self.statement_timeout, self.timed_out, statement).await
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::fake_postgres_tls_server::{
        FakePostgresTlsServer, OTHER_ROOT_PEM, TEST_ROOT_PEM,
    };
    use crate::{BackendError, ReadError};

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_pg_pool() {
        implements_auto_traits::<PgPool>();
    }

    #[test]
    const fn should_implement_auto_traits_for_pg_client() {
        implements_auto_traits::<PgClient>();
    }

    const fn implements_send_and_sync<T: Send + Sync>() {}
    #[test]
    const fn should_implement_send_and_sync_for_pg_transaction() {
        implements_send_and_sync::<PgTransaction<'_>>();
    }

    /// Names the kind of a read error, or returns `None` for a success.
    fn backend_kind<T>(result: Result<T, FailedPostgresOperation>) -> Option<&'static str> {
        match result.map_err(ReadError::from) {
            Ok(_) => None,
            Err(ReadError::Backend(BackendError::UnreachableStorage { .. })) => {
                Some("UnreachableStorage")
            }
            Err(ReadError::Backend(BackendError::FailedOperation { .. })) => {
                Some("FailedOperation")
            }
            Err(_) => Some("another error"),
        }
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a Postgres URL with sslmode=disable"]
    async fn should_return_an_unreachable_storage_when_a_statement_passes_its_time_limit() {
        let url = std::env::var("DATABASE_URL").expect(
            "Given a Postgres test, which runs only with --ignored, DATABASE_URL should be set",
        );
        let max_size = NonZeroUsize::new(1)
            .expect("Given a hardcoded size above zero, the creation should always succeed");
        let config = PgConfig::new(&url, max_size)
            .expect("Given the URL of a test database, the parse should always succeed")
            .with_statement_timeout(Duration::from_millis(100));
        let client = PgPool::new(&config)
            .expect("Given a URL with `sslmode=disable`, building the pool should always succeed")
            .client()
            .await
            .expect("Given a reachable test database, a connection should always open");

        let expected_result = Some("UnreachableStorage");

        let result = backend_kind(client.query("SELECT pg_sleep(1)", &[]).await);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a Postgres URL with sslmode=disable"]
    async fn should_give_a_free_connection_when_the_last_statement_passed_its_time_limit() {
        let url = std::env::var("DATABASE_URL").expect(
            "Given a Postgres test, which runs only with --ignored, DATABASE_URL should be set",
        );
        let max_size = NonZeroUsize::new(1)
            .expect("Given a hardcoded size above zero, the creation should always succeed");
        let config = PgConfig::new(&url, max_size)
            .expect("Given the URL of a test database, the parse should always succeed")
            .with_statement_timeout(Duration::from_millis(100));
        let pool = PgPool::new(&config)
            .expect("Given a URL with `sslmode=disable`, building the pool should always succeed");
        let client = pool
            .client()
            .await
            .expect("Given a reachable test database, a connection should always open");
        let _timed_out = client
            .query("SELECT pg_sleep(2)", &[])
            .await
            .expect_err("Given a 100 ms limit, pg_sleep(2) should pass its time limit");
        drop(client);

        let expected_result = None;

        let next_client = pool
            .client()
            .await
            .expect("Given a reachable test database, a connection should always open");
        let result = backend_kind(next_client.query("SELECT 1", &[]).await);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_an_unreachable_storage_when_no_database_listens_at_the_url() {
        let max_size = NonZeroUsize::new(1)
            .expect("Given a hardcoded size above zero, the creation should always succeed");
        // Port 1 is reserved, so nothing listens on it, and the connection fails at once.
        let config = PgConfig::new(
            "postgres://postgres:postgres@127.0.0.1:1/postgres?sslmode=disable",
            max_size,
        )
        .expect("Given a valid hardcoded URL, the parse should always succeed");
        let pool = PgPool::new(&config)
            .expect("Given a URL with `sslmode=disable`, building the pool should always succeed");

        let expected_result = Some("UnreachableStorage");

        let result = backend_kind(pool.client().await);

        assert_eq!(result, expected_result);
    }

    /// Returns a pool of one connection to `server` that trusts the roots of `root_pem`.
    fn pool_trusting(server: &FakePostgresTlsServer, root_pem: &str) -> PgPool {
        let max_size = NonZeroUsize::new(1)
            .expect("Given a hardcoded size above zero, the creation should always succeed");
        let config = PgConfig::new(&server.url(), max_size)
            .expect("Given the URL of the fake server, the parse should always succeed")
            .with_root_certificates(root_pem)
            .expect("Given a fixture root certificate, the parse should always succeed");
        PgPool::new(&config)
            .expect("Given a config with a root certificate, the pool should always build")
    }

    #[tokio::test]
    async fn should_reach_the_login_when_the_server_certificate_chains_to_a_trusted_root() {
        let server = FakePostgresTlsServer::start().await;
        let pool = pool_trusting(&server, TEST_ROOT_PEM);

        let expected_result = Some(
            "[FailedPostgresOperation] Postgres operation failed, Reason: 'SQLSTATE 28P01: password authentication failed for user \"postgres\"'"
                .to_owned(),
        );

        let result = pool.client().await.err().map(|error| error.to_string());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_the_handshake_when_the_server_certificate_chains_to_an_untrusted_root() {
        let server = FakePostgresTlsServer::start().await;
        let pool = pool_trusting(&server, OTHER_ROOT_PEM);

        let expected_result = Some(
            "[FailedPostgresOperation] Postgres operation failed, Reason: 'error performing TLS handshake: invalid peer certificate: UnknownIssuer'"
                .to_owned(),
        );

        let result = pool.client().await.err().map(|error| error.to_string());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_missing_root_certificate_when_the_url_requires_tls_and_no_root_is_named() {
        let max_size = NonZeroUsize::new(1)
            .expect("Given a hardcoded size above zero, the creation should always succeed");
        let config = PgConfig::new(
            "postgres://postgres:postgres@127.0.0.1:6543/postgres?sslmode=require",
            max_size,
        )
        .expect("Given a valid hardcoded URL, the parse should always succeed");

        let expected_result = Some(MissingRootCertificate);

        let result = PgPool::new(&config).err();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_a_failed_operation_when_the_server_certificate_chains_to_an_untrusted_root()
     {
        let server = FakePostgresTlsServer::start().await;
        let pool = pool_trusting(&server, OTHER_ROOT_PEM);

        let expected_result = Some("FailedOperation");

        let result = backend_kind(pool.client().await);

        assert_eq!(result, expected_result);
    }
}
