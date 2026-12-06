//! # Postgres Pool
//!
//! Provides [`PgPool`], the pool of Postgres connections, and the [`PgClient`] and
//! [`PgTransaction`] that run statements on one of its connections.

use std::future::Future;
use std::time::Duration;

use deadpool_postgres::{Manager, ManagerConfig, Object, Pool, RecyclingMethod, Runtime, Timeouts};
use tokio_postgres::NoTls;

use super::constants::{POOL_CREATE_TIMEOUT, POOL_RECYCLE_TIMEOUT, POOL_WAIT_TIMEOUT};
use super::{FailedPostgresOperation, PgConfig, PgParam, PgRow};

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
pub struct PgClient {
    inner: Object,
    statement_timeout: Duration,
}

/// A transaction on one [`PgClient`].
///
/// [`commit`](PgTransaction::commit) ends it. A drop without `commit` rolls it back.
pub struct PgTransaction<'client> {
    inner: deadpool_postgres::Transaction<'client>,
    statement_timeout: Duration,
}

/// Adds the statement methods to a wrapper whose field `inner` dereferences to a client or a
/// transaction of `tokio-postgres`. Each method runs its statement through `query_typed`, as an
/// unnamed statement in one round trip, and waits at most the statement time limit.
macro_rules! statement_methods {
    () => {
        /// Runs `sql` with `params`, and returns every row of the result.
        ///
        /// # Errors
        ///
        /// Returns a [`FailedPostgresOperation`] if the statement fails or passes its time limit.
        pub async fn query(
            &self,
            sql: &str,
            params: &[PgParam<'_>],
        ) -> Result<Vec<PgRow>, FailedPostgresOperation> {
            let rows = within(self.statement_timeout, self.inner.query_typed(sql, params)).await?;
            Ok(rows.into_iter().map(PgRow::from).collect())
        }

        /// Runs `sql` with `params`, and returns the one row of the result.
        ///
        /// # Errors
        ///
        /// Returns a [`FailedPostgresOperation`] if the statement fails or passes its time limit,
        /// or if the result does not have exactly one row.
        pub async fn query_one(
            &self,
            sql: &str,
            params: &[PgParam<'_>],
        ) -> Result<PgRow, FailedPostgresOperation> {
            within(
                self.statement_timeout,
                self.inner.query_typed_one(sql, params),
            )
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
        pub async fn query_opt(
            &self,
            sql: &str,
            params: &[PgParam<'_>],
        ) -> Result<Option<PgRow>, FailedPostgresOperation> {
            within(
                self.statement_timeout,
                self.inner.query_typed_opt(sql, params),
            )
            .await
            .map(|row| row.map(PgRow::from))
        }

        /// Runs `sql` with `params`, and returns the number of rows it changed.
        ///
        /// # Errors
        ///
        /// Returns a [`FailedPostgresOperation`] if the statement fails or passes its time limit.
        pub async fn execute(
            &self,
            sql: &str,
            params: &[PgParam<'_>],
        ) -> Result<u64, FailedPostgresOperation> {
            within(
                self.statement_timeout,
                self.inner.execute_typed(sql, params),
            )
            .await
        }
    };
}

/// Waits at most `limit` for `statement`, and turns its error into a
/// [`FailedPostgresOperation`].
async fn within<T>(
    limit: Duration,
    statement: impl Future<Output = Result<T, tokio_postgres::Error>>,
) -> Result<T, FailedPostgresOperation> {
    tokio::time::timeout(limit, statement)
        .await
        .map_err(|_elapsed| FailedPostgresOperation::statement_timeout(limit))?
        .map_err(|error| FailedPostgresOperation::from_driver(&error))
}

impl PgPool {
    /// Creates a pool of at most [`PgConfig::max_size`] connections to the database of `config`.
    ///
    /// A caller waits at most [`POOL_WAIT_TIMEOUT`] for a free connection.
    ///
    /// # Panics
    ///
    /// Does not panic: `new` sets both the time limits and the runtime that they need.
    #[must_use]
    pub fn new(config: &PgConfig) -> Self {
        let manager = Manager::from_config(
            config.connection().clone(),
            // Deviation: the client connects without TLS. No `main` builds a pool yet, and a
            // hosted connection needs the CA of Supabase. `PgConfig::new` refuses a URL without
            // `sslmode=disable`, so no URL connects in cleartext by mistake.
            NoTls,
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
        Self {
            inner,
            statement_timeout: config.statement_timeout(),
        }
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
            inner,
            statement_timeout: self.statement_timeout,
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
    pub async fn transaction(&mut self) -> Result<PgTransaction<'_>, FailedPostgresOperation> {
        let statement_timeout = self.statement_timeout;
        let inner = within(statement_timeout, self.inner.transaction()).await?;
        Ok(PgTransaction {
            inner,
            statement_timeout,
        })
    }
}

impl PgTransaction<'_> {
    statement_methods!();

    /// Commits the transaction.
    ///
    /// # Errors
    ///
    /// Returns a [`FailedPostgresOperation`] if the `COMMIT` fails or passes its time limit. The
    /// transaction then changed nothing.
    pub async fn commit(self) -> Result<(), FailedPostgresOperation> {
        within(self.statement_timeout, self.inner.commit()).await
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use pretty_assertions::assert_eq;

    use super::*;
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
            .client()
            .await
            .expect("Given a reachable test database, a connection should always open");

        let expected_result = Some("UnreachableStorage");

        let result = backend_kind(client.query("SELECT pg_sleep(1)", &[]).await);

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
        let pool = PgPool::new(&config);

        let expected_result = Some("UnreachableStorage");

        let result = backend_kind(pool.client().await);

        assert_eq!(result, expected_result);
    }
}
