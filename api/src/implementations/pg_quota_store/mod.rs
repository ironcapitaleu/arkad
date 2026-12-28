//! # Postgres Quota Store
//!
//! Provides [`PgQuotaStore`], the [`QuotaStore`] that counts the calls in the Postgres table
//! `access.api_usage`, and the [`UsageHistory`] that lists them.
//!
//! ## Modules
//!
//! - [`constants`]: The SQL of the store.

use std::fmt::Display;
use std::time::SystemTime;

use async_trait::async_trait;
use jiff::Timestamp;
use jiff::civil::Date;
use storage::implementations::repository::postgres::{PgPool, PgRow, Type};
use storage::{ReadError, ReadRepository, WriteError};

use crate::implementations::invalid_column;
use crate::shared::account_id::AccountId;
use crate::shared::channel::Channel;
use crate::shared::daily_usage::DailyUsage;
use crate::shared::quota::{QuotaDecision, QuotaRequest, QuotaState};
use crate::shared::usage_key::UsageKey;
use crate::shared::window::Window;
#[cfg(test)]
use crate::tests::fixtures::fake_quota_store::FakeClock;
use crate::traits::quota_store::QuotaStore;
use crate::traits::usage_history::UsageHistory;

pub mod constants;

use constants::{CONSUME, READ_COUNTS, SELECT_DAILY_USAGE, SELECT_USAGE_SINCE};

/// The [`QuotaStore`] that counts the calls in the Postgres table `access.api_usage`.
///
/// - [`consume`](QuotaStore::consume) runs one upsert that counts the day and the minute together,
///   and only if both limits allow the call. The row lock of the upsert makes calls of one account
///   at the same time wait on each other, so the limits hold. A call whose weight alone passes a
///   limit gets no upsert, so the first call of a day obeys the limits too. On a rejection, the
///   store reads the row once for the counts without the call.
/// - `now()` of the database sets the UTC day and the clock minute, so instances with a skewed
///   clock count the same windows.
#[derive(Debug, Clone)]
pub struct PgQuotaStore {
    pool: PgPool,
    clock: Clock,
}

/// The clock that sets the time of a count.
#[derive(Debug, Clone)]
enum Clock {
    /// `now()` of the database.
    Database,
    /// A clock that a test sets, so the contract checks can choose the day and the minute.
    #[cfg(test)]
    Fake(FakeClock),
}

impl PgQuotaStore {
    /// Creates a store on the database of `pool`. The database clock sets the time of each count.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self {
            pool,
            clock: Clock::Database,
        }
    }

    /// Creates a store on the database of `pool` whose counts take their time from `clock`.
    #[cfg(test)]
    const fn with_clock(pool: PgPool, clock: FakeClock) -> Self {
        Self {
            pool,
            clock: Clock::Fake(clock),
        }
    }

    /// Returns the time of a count for the SQL, or `None` for `now()` of the database.
    // Outside the tests, only the database arm exists, and clippy asks for a `const fn`. The
    // arm of the tests calls a function that is not `const`.
    #[cfg_attr(not(test), allow(clippy::missing_const_for_fn))]
    fn time_of_count(&self) -> Option<SystemTime> {
        match &self.clock {
            Clock::Database => None,
            #[cfg(test)]
            Clock::Fake(clock) => Some(SystemTime::try_from(clock.now()).expect(
                "Given a test time within the range of SystemTime, the conversion should always succeed",
            )),
        }
    }
}

#[async_trait]
impl ReadRepository for PgQuotaStore {
    type Record = DailyUsage;
    type Key = UsageKey;

    async fn get(&self, key: UsageKey) -> Result<Option<DailyUsage>, ReadError> {
        let client = self.pool.client().await?;
        let row = client
            .query_opt(
                SELECT_DAILY_USAGE,
                &[
                    (&key.account_id().as_uuid(), Type::UUID),
                    (&key.channel().as_str(), Type::TEXT),
                    (&key.day().to_string(), Type::TEXT),
                ],
            )
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let calls = u32::try_from(row.get::<i32>("calls")?).map_err(invalid_read)?;
        Ok(Some(DailyUsage { key, calls }))
    }
}

#[async_trait]
impl QuotaStore for PgQuotaStore {
    async fn consume(&self, request: QuotaRequest) -> Result<QuotaDecision, WriteError> {
        let client = self.pool.client().await?;
        let account_id = request.account_id.as_uuid();
        let channel = request.channel.as_str();
        let weight = request.weight.get();
        let mut counted_at = self.time_of_count();
        if weight <= request.daily_limit && weight <= request.minute_limit {
            let row = client
                .query_one(
                    CONSUME,
                    &[
                        (&account_id, Type::UUID),
                        (&channel, Type::TEXT),
                        (&i64::from(weight), Type::INT8),
                        (&i64::from(request.daily_limit), Type::INT8),
                        (&i64::from(request.minute_limit), Type::INT8),
                        (&counted_at, Type::TIMESTAMPTZ),
                    ],
                )
                .await?;
            if row.get::<Option<i32>>("day_calls")?.is_some() {
                return Ok(QuotaDecision::Allowed(state_of(&row)?));
            }
            counted_at = Some(row.get::<SystemTime>("counted_at")?);
        }
        let row = client
            .query_one(
                READ_COUNTS,
                &[
                    (&account_id, Type::UUID),
                    (&channel, Type::TEXT),
                    (&counted_at, Type::TIMESTAMPTZ),
                ],
            )
            .await?;
        let state = state_of(&row)?;
        let window =
            if u64::from(state.day_calls) + u64::from(weight) > u64::from(request.daily_limit) {
                Window::Day
            } else {
                Window::Minute
            };
        Ok(QuotaDecision::Rejected { window, state })
    }
}

#[async_trait]
impl UsageHistory for PgQuotaStore {
    async fn list_since(
        &self,
        account_id: AccountId,
        channel: Channel,
        first_day: Date,
    ) -> Result<Vec<DailyUsage>, ReadError> {
        let client = self.pool.client().await?;
        let rows = client
            .query(
                SELECT_USAGE_SINCE,
                &[
                    (&account_id.as_uuid(), Type::UUID),
                    (&channel.as_str(), Type::TEXT),
                    (&first_day.to_string(), Type::TEXT),
                ],
            )
            .await?;
        rows.iter()
            .map(|row| {
                let day = row.get::<String>("day")?.parse().map_err(invalid_read)?;
                let calls = u32::try_from(row.get::<i32>("calls")?).map_err(invalid_read)?;
                Ok(DailyUsage {
                    key: UsageKey::new(account_id, channel, day),
                    calls,
                })
            })
            .collect()
    }
}

/// Builds the counts from a row with `day_calls`, `minute_calls`, and `counted_at`.
fn state_of(row: &PgRow) -> Result<QuotaState, WriteError> {
    let day_calls = u32::try_from(row.get::<i32>("day_calls")?).map_err(invalid_write)?;
    let minute_calls = u32::try_from(row.get::<i32>("minute_calls")?).map_err(invalid_write)?;
    let counted_at =
        Timestamp::try_from(row.get::<SystemTime>("counted_at")?).map_err(invalid_write)?;
    Ok(QuotaState {
        day_calls,
        minute_calls,
        counted_at,
    })
}

/// Returns the read error of a column whose value the record type rejects.
fn invalid_read(error: impl Display) -> ReadError {
    ReadError::from(invalid_column(error))
}

/// Returns the write error of a returned column whose value the record type rejects.
fn invalid_write(error: impl Display) -> WriteError {
    WriteError::from(invalid_column(error))
}

#[cfg(test)]
// Each test holds the lock of the test database until it ends, so no other test resets the
// accounts while it runs. Clippy cannot see that the lock guards the database.
#[allow(clippy::significant_drop_tightening)]
mod tests {
    use std::num::NonZeroU32;
    use std::sync::Arc;

    use pretty_assertions::assert_eq;
    use tokio::sync::Barrier;
    use tokio::task::JoinSet;
    use uuid::Uuid;

    use super::*;
    use crate::tests::contracts::quota_store as contract;
    use crate::tests::contracts::usage_history as history_contract;
    use crate::tests::postgres::test_database;

    /// Runs one contract check against the store of a fresh test database, with a clock that the
    /// check sets.
    macro_rules! run_check {
        ($check:ident) => {{
            let database = test_database().await;
            let clock = FakeClock::default();
            let store = PgQuotaStore::with_clock(database.pool.clone(), clock.clone());
            contract::$check(store, |at| clock.set(at)).await;
        }};
    }

    const fn implements_quota_store<T: QuotaStore>() {}
    #[test]
    const fn should_implement_quota_store_for_pg_quota_store() {
        implements_quota_store::<PgQuotaStore>();
    }

    /// Runs one check of the [`UsageHistory`] contract, as `run_check` does.
    macro_rules! run_history_check {
        ($check:ident) => {{
            let database = test_database().await;
            let clock = FakeClock::default();
            let store = PgQuotaStore::with_clock(database.pool.clone(), clock.clone());
            history_contract::$check(store, |at| clock.set(at)).await;
        }};
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_list_the_days_from_the_first_day_on_when_older_days_have_calls() {
        run_history_check!(should_list_the_days_from_the_first_day_on_when_older_days_have_calls);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_list_only_the_channel_of_the_account_when_others_have_calls() {
        run_history_check!(should_list_only_the_channel_of_the_account_when_others_have_calls);
    }

    /// Returns a request of account 1 on the API key channel with weight 1.
    fn request(daily_limit: u32, minute_limit: u32) -> QuotaRequest {
        QuotaRequest {
            account_id: AccountId::from_uuid(Uuid::from_u128(1)),
            channel: Channel::ApiKey,
            weight: NonZeroU32::MIN,
            daily_limit,
            minute_limit,
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_count_exactly_the_daily_limit_when_50_calls_run_at_the_same_time() {
        let database = test_database().await;
        let clock = FakeClock::default();
        clock.set(
            "2026-11-26T12:00:10Z"
                .parse()
                .expect("Given a hardcoded RFC 3339 time, the parse should always succeed"),
        );
        let store = Arc::new(PgQuotaStore::with_clock(database.pool.clone(), clock));
        let start = Arc::new(Barrier::new(50));
        let mut calls = JoinSet::new();
        for _ in 0..50 {
            let store = Arc::clone(&store);
            let start = Arc::clone(&start);
            calls.spawn(async move {
                start.wait().await;
                store.consume(request(20, 100)).await
            });
        }
        let decisions = calls.join_all().await;
        let day = Date::new(2026, 11, 26)
            .expect("Given a real calendar date, the creation of a date should always succeed");
        let key = UsageKey::new(
            AccountId::from_uuid(Uuid::from_u128(1)),
            Channel::ApiKey,
            day,
        );

        let expected_result = (20, Ok(Some(DailyUsage { key, calls: 20 })));

        let allowed = decisions
            .iter()
            .filter(|decision| matches!(decision, Ok(QuotaDecision::Allowed(_))))
            .count();
        let result = (allowed, store.get(key).await);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_count_at_the_time_of_the_database_clock_when_no_test_sets_a_clock() {
        let database = test_database().await;
        let store = PgQuotaStore::new(database.pool.clone());
        let before = Timestamp::from_microsecond(Timestamp::now().as_microsecond())
            .expect("Given a time near now, the timestamp should always be in range");

        let expected_result = (true, true);

        let decision = store
            .consume(request(10, 10))
            .await
            .expect("Given a reachable test database, the count should always succeed");
        let after = Timestamp::now();
        let counted_at = match decision {
            QuotaDecision::Allowed(state) | QuotaDecision::Rejected { state, .. } => {
                state.counted_at
            }
        };
        let result = (before <= counted_at, counted_at <= after);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_count_into_the_newer_minute_when_a_call_starts_in_an_earlier_minute() {
        let database = test_database().await;
        let clock = FakeClock::default();
        let store = PgQuotaStore::with_clock(database.pool.clone(), clock.clone());
        // The call at 12:00:59 comes after the call at 12:01:00, as a call that waited on the row
        // lock does.
        for time in ["2026-11-26T12:01:00Z", "2026-11-26T12:00:59Z"] {
            clock.set(
                time.parse()
                    .expect("Given a hardcoded RFC 3339 time, the parse should always succeed"),
            );
            store
                .consume(request(10, 10))
                .await
                .expect("Given a reachable test database, the count should always succeed");
        }
        let counted_at: Timestamp = "2026-11-26T12:01:10Z"
            .parse()
            .expect("Given a hardcoded RFC 3339 time, the parse should always succeed");
        clock.set(counted_at);

        let expected_result = Ok(QuotaDecision::Allowed(QuotaState {
            day_calls: 3,
            minute_calls: 3,
            counted_at,
        }));

        let result = store.consume(request(10, 10)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_return_the_start_of_the_newer_minute_when_a_late_call_counts() {
        let database = test_database().await;
        let clock = FakeClock::default();
        let store = PgQuotaStore::with_clock(database.pool.clone(), clock.clone());
        let minute_of_the_row: Timestamp = "2026-11-26T12:01:00Z"
            .parse()
            .expect("Given a hardcoded RFC 3339 time, the parse should always succeed");
        clock.set(minute_of_the_row);
        store
            .consume(request(10, 10))
            .await
            .expect("Given a reachable test database, the count should always succeed");
        // The call at 12:00:59 comes after the call at 12:01:00, as a call that waited on the row
        // lock does.
        clock.set(
            "2026-11-26T12:00:59Z"
                .parse()
                .expect("Given a hardcoded RFC 3339 time, the parse should always succeed"),
        );

        let expected_result = Ok(QuotaDecision::Allowed(QuotaState {
            day_calls: 2,
            minute_calls: 2,
            counted_at: minute_of_the_row,
        }));

        let result = store.consume(request(10, 10)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_report_the_counts_of_the_newer_minute_when_the_minute_limit_rejects_a_late_call()
     {
        let database = test_database().await;
        let clock = FakeClock::default();
        let store = PgQuotaStore::with_clock(database.pool.clone(), clock.clone());
        let minute_of_the_row: Timestamp = "2026-11-26T12:01:00Z"
            .parse()
            .expect("Given a hardcoded RFC 3339 time, the parse should always succeed");
        clock.set(minute_of_the_row);
        store
            .consume(request(10, 1))
            .await
            .expect("Given a reachable test database, the count should always succeed");
        // The call at 12:00:59 comes after the call at 12:01:00, as a call that waited on the row
        // lock does.
        clock.set(
            "2026-11-26T12:00:59Z"
                .parse()
                .expect("Given a hardcoded RFC 3339 time, the parse should always succeed"),
        );

        let expected_result = Ok(QuotaDecision::Rejected {
            window: Window::Minute,
            state: QuotaState {
                day_calls: 1,
                minute_calls: 1,
                counted_at: minute_of_the_row,
            },
        });

        let result = store.consume(request(10, 1)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_allow_the_first_call_with_its_weight_when_no_call_counted_yet() {
        run_check!(should_allow_the_first_call_with_its_weight_when_no_call_counted_yet);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_add_the_weights_when_calls_fall_in_one_minute() {
        run_check!(should_add_the_weights_when_calls_fall_in_one_minute);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_allow_the_call_when_the_weight_reaches_both_limits_exactly() {
        run_check!(should_allow_the_call_when_the_weight_reaches_both_limits_exactly);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_reject_with_the_day_window_when_the_daily_limit_does_not_allow_the_call() {
        run_check!(should_reject_with_the_day_window_when_the_daily_limit_does_not_allow_the_call);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_reject_with_the_minute_window_when_the_minute_limit_does_not_allow_the_call() {
        run_check!(
            should_reject_with_the_minute_window_when_the_minute_limit_does_not_allow_the_call
        );
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_reject_with_the_day_window_when_both_limits_do_not_allow_the_call() {
        run_check!(should_reject_with_the_day_window_when_both_limits_do_not_allow_the_call);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_reject_the_first_call_of_a_day_when_its_weight_passes_a_limit() {
        run_check!(should_reject_the_first_call_of_a_day_when_its_weight_passes_a_limit);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_return_none_when_the_only_call_of_the_day_was_rejected() {
        run_check!(should_return_none_when_the_only_call_of_the_day_was_rejected);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_report_a_minute_count_of_zero_when_a_call_in_a_new_minute_is_rejected() {
        run_check!(should_report_a_minute_count_of_zero_when_a_call_in_a_new_minute_is_rejected);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_count_at_most_the_daily_limit_when_calls_run_at_the_same_time() {
        run_check!(should_count_at_most_the_daily_limit_when_calls_run_at_the_same_time);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_not_count_a_rejected_call_when_a_later_call_fits() {
        run_check!(should_not_count_a_rejected_call_when_a_later_call_fits);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_start_the_minute_count_from_the_weight_when_a_new_minute_starts() {
        run_check!(should_start_the_minute_count_from_the_weight_when_a_new_minute_starts);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_start_both_counts_from_the_weight_when_a_new_utc_day_starts() {
        run_check!(should_start_both_counts_from_the_weight_when_a_new_utc_day_starts);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_count_each_channel_apart_when_one_account_uses_both() {
        run_check!(should_count_each_channel_apart_when_one_account_uses_both);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_count_each_account_apart_when_two_accounts_use_one_channel() {
        run_check!(should_count_each_account_apart_when_two_accounts_use_one_channel);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_return_the_calls_of_the_day_when_getting_a_counted_key() {
        run_check!(should_return_the_calls_of_the_day_when_getting_a_counted_key);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_return_none_when_getting_a_key_without_calls() {
        run_check!(should_return_none_when_getting_a_key_without_calls);
    }

    // The retention job of `supabase/migrations` deletes the rows of this store, so its test runs
    // with the Postgres tests of the store.
    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_delete_only_the_row_of_401_days_ago_when_rows_of_399_400_and_401_days_ago_exist()
     {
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
                "INSERT INTO access.api_usage
                     (account_id, channel, day, calls, minute_start, minute_calls)
                 SELECT $1, 'api_key', (now() AT TIME ZONE 'UTC')::date - n, 1, now(), 1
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
                 FROM access.api_usage WHERE account_id = $1",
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
