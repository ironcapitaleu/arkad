//! # Postgres Source Usage Store
//!
//! Provides [`PgSourceUsageStore`], the [`SourceUsageStore`] that counts the calls in the Postgres
//! table `access.api_usage_by_source`.
//!
//! ## Modules
//!
//! - [`constants`]: The SQL of the store, and the limits on the counts that run at the same time.

use std::fmt::Display;
use std::sync::Arc;

use async_trait::async_trait;
use jiff::civil::Date;
use storage::implementations::repository::postgres::{PgPool, PgRow, Type};
use storage::{BackendError, ReadError, WriteError};
use tokio::sync::{Semaphore, SemaphorePermit};
use tokio::time::timeout;
use uuid::Uuid;

use crate::implementations::invalid_column;
use crate::shared::account_id::AccountId;
use crate::shared::api_key_id::ApiKeyId;
use crate::shared::call_source::CallSource;
use crate::shared::counted_call::CountedCall;
use crate::shared::source_usage::SourceUsage;
use crate::shared::window::Window;
use crate::traits::source_usage_store::SourceUsageStore;

pub mod constants;

use constants::{COUNT, COUNT_TURN_TIMEOUT, MAX_RUNNING_COUNTS, SELECT_SINCE};

/// The [`SourceUsageStore`] that counts the calls in the Postgres table
/// `access.api_usage_by_source`.
///
/// Each count is one upsert, so no count is lost when calls run at the same time.
///
/// At most [`MAX_RUNNING_COUNTS`] counts of a store and its clones hold a connection at the same
/// time. So slow counts never take every connection of the pool. A count that waits longer than
/// [`COUNT_TURN_TIMEOUT`] for its turn fails.
#[derive(Debug, Clone)]
pub struct PgSourceUsageStore {
    pool: PgPool,
    turns: Arc<Semaphore>,
}

impl PgSourceUsageStore {
    /// Creates a store on the database of `pool`.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            turns: Arc::new(Semaphore::new(MAX_RUNNING_COUNTS)),
        }
    }

    /// Waits until fewer than [`MAX_RUNNING_COUNTS`] counts run.
    async fn turn(&self) -> Result<SemaphorePermit<'_>, WriteError> {
        timeout(COUNT_TURN_TIMEOUT, self.turns.acquire())
            .await
            .map_err(|_elapsed| no_turn("too many counts run at the same time"))?
            .map_err(no_turn)
    }
}

#[async_trait]
impl SourceUsageStore for PgSourceUsageStore {
    async fn count(&self, call: CountedCall) -> Result<(), WriteError> {
        let account_id = call.account_id.as_uuid();
        let key_id: Option<Uuid> = match call.source {
            CallSource::ApiKey(key_id) => Some(key_id.as_uuid()),
            CallSource::ConnectedApp => None,
        };
        let day = call.day.to_string();
        let weight = i32::try_from(call.weight).map_err(invalid_write)?;
        let (calls, day_rejected, minute_rejected) = match call.rejected_by {
            None => (weight, 0, 0),
            Some(Window::Day) => (0, 1, 0),
            Some(Window::Minute) => (0, 0, 1),
        };
        let _turn = self.turn().await?;
        let client = self.pool.client().await?;
        client
            .execute(
                COUNT,
                &[
                    (&account_id, Type::UUID),
                    (&key_id, Type::UUID),
                    (&day, Type::TEXT),
                    (&calls, Type::INT4),
                    (&day_rejected, Type::INT4),
                    (&minute_rejected, Type::INT4),
                ],
            )
            .await?;
        Ok(())
    }

    async fn list_since(
        &self,
        account_id: AccountId,
        first_day: Date,
    ) -> Result<Vec<SourceUsage>, ReadError> {
        let account_id = account_id.as_uuid();
        let first_day = first_day.to_string();
        let client = self.pool.client().await?;
        let rows = client
            .query(
                SELECT_SINCE,
                &[(&account_id, Type::UUID), (&first_day, Type::TEXT)],
            )
            .await?;
        rows.iter().map(source_usage).collect()
    }
}

/// Reads one row of [`SELECT_SINCE`].
fn source_usage(row: &PgRow) -> Result<SourceUsage, ReadError> {
    let key_id: Option<Uuid> = row.get("key_id")?;
    let day: String = row.get("day")?;
    Ok(SourceUsage {
        source: key_id.map_or(CallSource::ConnectedApp, |key_id| {
            CallSource::ApiKey(ApiKeyId::from_uuid(key_id))
        }),
        day: day.parse().map_err(invalid_read)?,
        calls: count_column(row, "calls")?,
        day_rejected: count_column(row, "day_rejected")?,
        minute_rejected: count_column(row, "minute_rejected")?,
    })
}

/// Reads the count in the column `name`.
fn count_column(row: &PgRow, name: &str) -> Result<u32, ReadError> {
    let count: i32 = row.get(name)?;
    u32::try_from(count).map_err(invalid_read)
}

/// Returns the write error of a count that got no turn.
fn no_turn(reason: impl Display) -> WriteError {
    WriteError::from(BackendError::failed_operation(format!(
        "The count got no turn, {reason}"
    )))
}

/// Returns the read error of a column whose value the record type rejects.
fn invalid_read(error: impl Display) -> ReadError {
    ReadError::from(invalid_column(error))
}

/// Returns the write error of a value that its column cannot hold.
fn invalid_write(error: impl Display) -> WriteError {
    WriteError::from(invalid_column(error))
}

#[cfg(test)]
// Each test holds the lock of the test database until it ends, so no other test resets the
// accounts while it runs. Clippy cannot see that the lock guards the database.
#[allow(clippy::significant_drop_tightening)]
mod tests {
    use std::num::NonZeroUsize;
    use std::time::Duration;

    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::postgres::PgConfig;
    use tokio::task::JoinSet;
    use tokio::time::sleep;

    use super::*;
    use crate::tests::contracts::source_usage_store as contract;
    use crate::tests::postgres::test_database;

    /// Runs one contract check against the store of a fresh test database.
    macro_rules! run_check {
        ($check:ident) => {{
            let database = test_database().await;
            contract::$check(PgSourceUsageStore::new(database.pool.clone())).await;
        }};
    }

    /// Returns an allowed call of account 1 from the connected apps.
    const fn allowed_call() -> CountedCall {
        CountedCall {
            account_id: AccountId::from_uuid(Uuid::from_u128(1)),
            source: CallSource::ConnectedApp,
            day: date(2026, 11, 2),
            weight: 1,
            rejected_by: None,
        }
    }

    const fn implements_source_usage_store<T: SourceUsageStore>() {}
    #[test]
    const fn should_implement_source_usage_store_for_pg_source_usage_store() {
        implements_source_usage_store::<PgSourceUsageStore>();
    }

    // Paused time jumps to the next timer, so the test does not wait. The count never asks the pool
    // for a connection, so it needs no database.
    #[tokio::test(start_paused = true)]
    async fn should_fail_the_count_when_no_turn_is_free_in_time() {
        let max_size = NonZeroUsize::MIN;
        let config = PgConfig::new(
            "postgres://postgres:postgres@127.0.0.1:1/postgres?sslmode=disable",
            max_size,
        )
        .expect("Given a valid hardcoded URL, the parse should always succeed");
        let pool = PgPool::new(&config)
            .expect("Given a URL with `sslmode=disable`, building the pool should always succeed");
        let store = PgSourceUsageStore::new(pool);
        let _turns = store
            .turns
            .acquire_many(4)
            .await
            .expect("Given a new store, all 4 turns should be free");

        let expected_result = Err(WriteError::from(BackendError::failed_operation(
            "The count got no turn, too many counts run at the same time",
        )));

        let result = store.count(allowed_call()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_count_allowed_and_rejected_calls_apart_when_a_source_has_both() {
        run_check!(should_count_allowed_and_rejected_calls_apart_when_a_source_has_both);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_count_each_source_apart_when_an_account_has_more_than_one() {
        run_check!(should_count_each_source_apart_when_an_account_has_more_than_one);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_list_only_the_account_from_the_first_day_on_when_others_have_calls() {
        run_check!(should_list_only_the_account_from_the_first_day_on_when_others_have_calls);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_count_every_call_when_calls_run_at_the_same_time() {
        run_check!(should_count_every_call_when_calls_run_at_the_same_time);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_leave_a_connection_free_when_a_lock_holds_every_count() {
        let database = test_database().await;
        let store = PgSourceUsageStore::new(database.pool.clone());
        let mut client = database
            .pool
            .client()
            .await
            .expect("Given a reachable test database, a connection should always open");
        let transaction = client
            .transaction()
            .await
            .expect("Given an open connection, the BEGIN should always succeed");
        transaction
            .execute("LOCK TABLE access.api_usage_by_source", &[])
            .await
            .expect("Given the rights of the postgres role, the lock should always succeed");
        let call = allowed_call();
        // More counts than the 8 connections of the test pool.
        let mut counts = JoinSet::new();
        for _ in 0..20 {
            let store = store.clone();
            counts.spawn(async move { store.count(call).await });
        }
        sleep(Duration::from_millis(500)).await;

        let expected_result = (true, vec![Ok(()); 20]);

        let has_free_connection = timeout(Duration::from_secs(1), database.pool.client())
            .await
            .is_ok_and(|client| client.is_ok());
        // The drop rolls the transaction back, so the counts end before the next test starts.
        drop(transaction);
        drop(client);
        let result = (has_free_connection, counts.join_all().await);

        assert_eq!(result, expected_result);
    }

    // The retention job of `supabase/migrations` deletes the rows of this store, so its test runs
    // with the Postgres tests of the store.
    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_delete_only_the_row_of_401_days_ago_when_the_retention_job_runs() {
        let database = test_database().await;
        let mut client = database
            .pool
            .client()
            .await
            .expect("Given a reachable test database, a connection should always open");
        // `now()` stays the same in one transaction, so no UTC midnight falls between the insert
        // and the delete. The drop rolls the transaction back.
        let transaction = client
            .transaction()
            .await
            .expect("Given an open connection, the BEGIN should always succeed");
        let account_id = Uuid::from_u128(1);
        let days_ago = vec![399, 400, 401];
        transaction
            .execute(
                "INSERT INTO access.api_usage_by_source
                     (account_id, key_id, day, calls, day_rejected, minute_rejected)
                 SELECT $1, NULL, (now() AT TIME ZONE 'UTC')::date - n, 1, 0, 0
                 FROM unnest($2::int4[]) AS n",
                &[(&account_id, Type::UUID), (&days_ago, Type::INT4_ARRAY)],
            )
            .await
            .expect("Given test accounts without counts after the reset, the insert should always succeed");

        let expected_result = vec![400, 399];

        transaction
            .execute("SELECT access.delete_expired_api_usage()", &[])
            .await
            .expect("Given the rights of the postgres role, the delete should always succeed");
        let row = transaction
            .query_one(
                "SELECT coalesce(array_agg((now() AT TIME ZONE 'UTC')::date - day ORDER BY day),
                                 '{}') AS days_ago
                 FROM access.api_usage_by_source WHERE account_id = $1",
                &[(&account_id, Type::UUID)],
            )
            .await
            .expect("Given an aggregate without GROUP BY, the query should always return one row");
        let result: Vec<i32> = row
            .get("days_ago")
            .expect("Given an integer array column, the read as i32 values should always succeed");

        assert_eq!(result, expected_result);
    }
}
