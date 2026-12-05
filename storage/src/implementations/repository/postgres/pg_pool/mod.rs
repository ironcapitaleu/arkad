//! # Postgres Pool
//!
//! Provides [`PgPool`], the pool of Postgres connections, and the [`PgClient`] and
//! [`PgTransaction`] that run statements on one of its connections.

use deadpool_postgres::{Manager, ManagerConfig, Object, Pool, RecyclingMethod, Runtime, Timeouts};
use tokio_postgres::NoTls;

use super::constants::{POOL_CREATE_TIMEOUT, POOL_RECYCLE_TIMEOUT, POOL_WAIT_TIMEOUT};
use super::{PgConfig, PgError, PgParam, PgRow};

/// The pool of Postgres connections, built once from a [`PgConfig`].
///
/// A clone shares the same connections. The pool opens a connection when a caller needs one, so
/// [`PgPool::new`] does not reach the database.
#[derive(Debug, Clone)]
pub struct PgPool(Pool);

/// One connection of a [`PgPool`]. It goes back to the pool when it drops.
pub struct PgClient(Object);

/// A transaction on one [`PgClient`].
///
/// [`commit`](PgTransaction::commit) ends it. A drop without `commit` rolls it back.
pub struct PgTransaction<'client>(deadpool_postgres::Transaction<'client>);

/// Adds the statement methods to a wrapper whose field `0` dereferences to a client or a
/// transaction of `tokio-postgres`. Each method runs its statement through `query_typed`, as an
/// unnamed statement in one round trip.
macro_rules! statement_methods {
    () => {
        /// Runs `sql` with `params`, and returns every row of the result.
        ///
        /// # Errors
        ///
        /// Returns a [`PgError`] if the statement fails.
        pub async fn query(
            &self,
            sql: &str,
            params: &[PgParam<'_>],
        ) -> Result<Vec<PgRow>, PgError> {
            let rows = self
                .0
                .query_typed(sql, params)
                .await
                .map_err(|error| PgError::from_driver(&error))?;
            Ok(rows.into_iter().map(PgRow::from).collect())
        }

        /// Runs `sql` with `params`, and returns the one row of the result.
        ///
        /// # Errors
        ///
        /// Returns a [`PgError`] if the statement fails, or if the result does not have exactly
        /// one row.
        pub async fn query_one(&self, sql: &str, params: &[PgParam<'_>]) -> Result<PgRow, PgError> {
            self.0
                .query_typed_one(sql, params)
                .await
                .map(PgRow::from)
                .map_err(|error| PgError::from_driver(&error))
        }

        /// Runs `sql` with `params`, and returns the row of the result, or `None` for an empty
        /// result.
        ///
        /// # Errors
        ///
        /// Returns a [`PgError`] if the statement fails, or if the result has more than one row.
        pub async fn query_opt(
            &self,
            sql: &str,
            params: &[PgParam<'_>],
        ) -> Result<Option<PgRow>, PgError> {
            self.0
                .query_typed_opt(sql, params)
                .await
                .map(|row| row.map(PgRow::from))
                .map_err(|error| PgError::from_driver(&error))
        }

        /// Runs `sql` with `params`, and returns the number of rows it changed.
        ///
        /// # Errors
        ///
        /// Returns a [`PgError`] if the statement fails.
        pub async fn execute(&self, sql: &str, params: &[PgParam<'_>]) -> Result<u64, PgError> {
            self.0
                .execute_typed(sql, params)
                .await
                .map_err(|error| PgError::from_driver(&error))
        }
    };
}

impl PgPool {
    /// Creates a pool of at most [`PgConfig::max_size`] connections to the database of `config`.
    ///
    /// The pool connects without TLS. A caller waits at most
    /// [`POOL_WAIT_TIMEOUT`] for a free connection.
    ///
    /// # Panics
    ///
    /// Panics only if the pool has time limits but no runtime. This function sets both, so it
    /// does not panic.
    #[must_use]
    pub fn new(config: &PgConfig) -> Self {
        let manager = Manager::from_config(
            config.connection().clone(),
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
        let pool = Pool::builder(manager)
            .max_size(config.max_size().get())
            .runtime(Runtime::Tokio1)
            .timeouts(timeouts)
            .build()
            .expect("Given a runtime for the time limits, building the pool should never fail");
        Self(pool)
    }

    /// Returns a free connection of the pool, and opens one if none is free.
    ///
    /// # Errors
    ///
    /// Returns a [`PgError`] if no connection is free within the wait limit, or if a new
    /// connection fails.
    pub async fn client(&self) -> Result<PgClient, PgError> {
        self.0
            .get()
            .await
            .map(PgClient)
            .map_err(|error| PgError::from_pool(&error))
    }
}

impl PgClient {
    statement_methods!();

    /// Starts a transaction on this connection.
    ///
    /// # Errors
    ///
    /// Returns a [`PgError`] if the `BEGIN` fails.
    pub async fn transaction(&mut self) -> Result<PgTransaction<'_>, PgError> {
        self.0
            .transaction()
            .await
            .map(PgTransaction)
            .map_err(|error| PgError::from_driver(&error))
    }
}

impl PgTransaction<'_> {
    statement_methods!();

    /// Commits the transaction.
    ///
    /// # Errors
    ///
    /// Returns a [`PgError`] if the `COMMIT` fails. The transaction then changed nothing.
    pub async fn commit(self) -> Result<(), PgError> {
        self.0
            .commit()
            .await
            .map_err(|error| PgError::from_driver(&error))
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
    fn backend_kind(result: Result<PgClient, PgError>) -> Option<&'static str> {
        match result.map_err(ReadError::from) {
            Ok(_) => None,
            Err(ReadError::Backend(BackendError::UnreachableStorage { .. })) => {
                Some("UnreachableStorage")
            }
            Err(_) => Some("another error"),
        }
    }

    #[tokio::test]
    async fn should_return_an_unreachable_storage_when_no_database_listens_at_the_url() {
        let max_size = NonZeroUsize::new(1)
            .expect("Given a hardcoded size above zero, the creation should always succeed");
        // Port 1 is reserved, so nothing listens on it, and the connection fails at once.
        let config = PgConfig::new(
            "postgres://postgres:postgres@127.0.0.1:1/postgres",
            max_size,
        )
        .expect("Given a valid hardcoded URL, the parse should always succeed");
        let pool = PgPool::new(&config);

        let expected_result = Some("UnreachableStorage");

        let result = backend_kind(pool.client().await);

        assert_eq!(result, expected_result);
    }
}
