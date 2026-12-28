//! # Postgres API Key Repository
//!
//! Provides [`PgApiKeyRepository`], the [`ApiKeyRepository`] that stores the API keys in the
//! Postgres table `access.api_keys`.
//!
//! ## Modules
//!
//! - [`constants`]: The SQL of the repository and the class of its advisory lock.

use std::fmt::Display;
use std::time::SystemTime;

use async_trait::async_trait;
use jiff::Timestamp;
use serde_json::json;
use storage::implementations::repository::postgres::{PgPool, PgRow, Type};
use storage::{ReadError, ReadRepository, Sha256Digest, WriteError, WriteRepository};

use crate::implementations::invalid_column;
use crate::logging::ApiEvent;
use crate::shared::account_id::AccountId;
use crate::shared::api_key_id::ApiKeyId;
use crate::shared::api_key_name::ApiKeyName;
use crate::shared::api_key_record::ApiKeyRecord;
use crate::traits::api_key_repository::{ApiKeyRepository, MAX_ACTIVE_API_KEYS_PER_ACCOUNT};

pub mod constants;

use constants::{
    ACCOUNT_LOCK_CLASS, INSERT_KEY, LOCK_ACCOUNT, REVOKE_KEY, SELECT_KEY_BY_DIGEST,
    SELECT_KEYS_BY_ACCOUNT, SELECT_OTHER_ACTIVE_NAMES, UPDATE_LAST_USED,
};

/// The [`ApiKeyRepository`] that stores the API keys in the Postgres table `access.api_keys`.
///
/// - [`persist`](WriteRepository::persist) takes an advisory lock on the account, inserts the
///   key, and reads the names of the other active keys of the account, in one transaction. If the
///   account already has [`MAX_ACTIVE_API_KEYS_PER_ACCOUNT`] active keys, or one of them has an
///   [equivalent name](ApiKeyName::is_equivalent_to), the transaction rolls back. The lock makes a
///   second call for the account wait until the first one ends, so the read sees the key of the
///   first call.
/// - [`get`](ReadRepository::get) of an active key that no call used in the last hour starts a
///   task that sets `last_used_at`. `get` returns without waiting for the task. If the update
///   fails, the task logs a `warn` event, and the call goes on.
///
/// Each error of the database becomes a [`ReadError`] or a [`WriteError`]. If the `COMMIT` of
/// `persist` passes its time limit, the key can be stored although `persist` returns an error.
#[derive(Debug, Clone)]
pub struct PgApiKeyRepository {
    pool: PgPool,
}

impl PgApiKeyRepository {
    /// Creates a repository on the database of `pool`.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ReadRepository for PgApiKeyRepository {
    type Record = ApiKeyRecord;
    type Key = Sha256Digest;

    async fn get(&self, key: Sha256Digest) -> Result<Option<ApiKeyRecord>, ReadError> {
        let client = self.pool.client().await?;
        let digest = key.to_string();
        let Some(row) = client
            .query_opt(SELECT_KEY_BY_DIGEST, &[(&digest, Type::BPCHAR)])
            .await?
        else {
            return Ok(None);
        };
        let record = record_of(&row)?;
        if row.get("needs_last_used_update")? {
            tokio::spawn(update_last_used_or_warn(self.pool.clone(), record.key_id));
        }
        Ok(Some(record))
    }
}

#[async_trait]
impl WriteRepository for PgApiKeyRepository {
    type Record = ApiKeyRecord;

    async fn persist(&self, record: ApiKeyRecord) -> Result<(), WriteError> {
        let mut client = self.pool.client().await?;
        let transaction = client.transaction().await?;
        let key_id = record.key_id.as_uuid();
        let account_id = record.account_id.as_uuid();
        let created_at = system_time_of(record.created_at)?;
        let last_used_at = record.last_used_at.map(system_time_of).transpose()?;
        let revoked_at = record.revoked_at.map(system_time_of).transpose()?;
        transaction
            .execute(
                LOCK_ACCOUNT,
                &[(&ACCOUNT_LOCK_CLASS, Type::INT4), (&account_id, Type::UUID)],
            )
            .await?;
        transaction
            .execute(
                INSERT_KEY,
                &[
                    (&key_id, Type::UUID),
                    (&account_id, Type::UUID),
                    (&record.name.as_str(), Type::TEXT),
                    (&record.digest.to_string(), Type::BPCHAR),
                    (&record.display_prefix, Type::TEXT),
                    (&record.environment.as_str(), Type::TEXT),
                    (&created_at, Type::TIMESTAMPTZ),
                    (&last_used_at, Type::TIMESTAMPTZ),
                    (&revoked_at, Type::TIMESTAMPTZ),
                ],
            )
            .await?;
        if record.is_active() {
            let other_active_keys = transaction
                .query(
                    SELECT_OTHER_ACTIVE_NAMES,
                    &[(&account_id, Type::UUID), (&key_id, Type::UUID)],
                )
                .await?;
            if other_active_keys.len() >= MAX_ACTIVE_API_KEYS_PER_ACCOUNT {
                return Err(WriteError::failed_integrity_check(format!(
                    "Account '{}' already has {MAX_ACTIVE_API_KEYS_PER_ACCOUNT} active API keys",
                    record.account_id
                )));
            }
            for row in &other_active_keys {
                let name = ApiKeyName::new(row.get::<String>("name")?).map_err(invalid_column)?;
                if name.is_equivalent_to(&record.name) {
                    return Err(WriteError::duplicate_name(format!(
                        "Account '{}' already has an active API key with the name",
                        record.account_id
                    )));
                }
            }
        }
        transaction.commit().await?;
        Ok(())
    }
}

#[async_trait]
impl ApiKeyRepository for PgApiKeyRepository {
    async fn list_by_account(
        &self,
        account_id: &AccountId,
    ) -> Result<Vec<ApiKeyRecord>, ReadError> {
        let client = self.pool.client().await?;
        client
            .query(
                SELECT_KEYS_BY_ACCOUNT,
                &[(&account_id.as_uuid(), Type::UUID)],
            )
            .await?
            .iter()
            .map(record_of)
            .collect()
    }

    async fn revoke(&self, account_id: &AccountId, key_id: &ApiKeyId) -> Result<(), WriteError> {
        let client = self.pool.client().await?;
        let revoked = client
            .execute(
                REVOKE_KEY,
                &[
                    (&key_id.as_uuid(), Type::UUID),
                    (&account_id.as_uuid(), Type::UUID),
                ],
            )
            .await?;
        if revoked == 0 {
            return Err(WriteError::failed_integrity_check(format!(
                "Account '{account_id}' has no API key '{key_id}'"
            )));
        }
        Ok(())
    }
}

/// Builds the record of a key from a row of `access.api_keys`.
fn record_of(row: &PgRow) -> Result<ApiKeyRecord, ReadError> {
    Ok(ApiKeyRecord {
        key_id: ApiKeyId::from_uuid(row.get("key_id")?),
        account_id: AccountId::from_uuid(row.get("account_id")?),
        name: ApiKeyName::new(row.get::<String>("name")?).map_err(invalid_read)?,
        digest: row.get::<&str>("digest")?.parse().map_err(invalid_read)?,
        display_prefix: row.get("display_prefix")?,
        environment: row
            .get::<&str>("environment")?
            .parse()
            .map_err(invalid_read)?,
        created_at: timestamp_of(row.get("created_at")?)?,
        last_used_at: row
            .get::<Option<SystemTime>>("last_used_at")?
            .map(timestamp_of)
            .transpose()?,
        revoked_at: row
            .get::<Option<SystemTime>>("revoked_at")?
            .map(timestamp_of)
            .transpose()?,
    })
}

/// Converts a [`Timestamp`] into the time that Postgres takes.
fn system_time_of(time: Timestamp) -> Result<SystemTime, WriteError> {
    SystemTime::try_from(time)
        .map_err(|error| WriteError::failed_integrity_check(error.to_string()))
}

/// Converts a time that Postgres returned into a [`Timestamp`].
fn timestamp_of(time: SystemTime) -> Result<Timestamp, ReadError> {
    Timestamp::try_from(time).map_err(invalid_read)
}

/// Returns the read error of a column whose value the record type rejects.
fn invalid_read(error: impl Display) -> ReadError {
    ReadError::from(invalid_column(error))
}

/// Sets `last_used_at` of the key `key_id`, and logs a `warn` event if the update fails.
async fn update_last_used_or_warn(pool: PgPool, key_id: ApiKeyId) {
    if let Err(error) = update_last_used(&pool, key_id).await {
        tracing::warn!(
            event = %ApiEvent::LastUsedUpdateFailed,
            message = %format!(
                "[FailedLastUsedUpdate] Failed to update the last use of the API key, Caused by: {error}"
            ),
            context = %json!({ "key_id": key_id.to_string() }),
        );
    }
}

/// Sets `last_used_at` of the active key `key_id` to now, if no call used it in the last hour.
async fn update_last_used(pool: &PgPool, key_id: ApiKeyId) -> Result<(), WriteError> {
    let client = pool.client().await?;
    client
        .execute(UPDATE_LAST_USED, &[(&key_id.as_uuid(), Type::UUID)])
        .await?;
    Ok(())
}

#[cfg(test)]
// Each test holds the lock of the test database until it ends, so no other test resets the
// accounts while it runs. Clippy cannot see that the lock guards the database.
#[allow(clippy::significant_drop_tightening)]
mod tests {
    use std::io::{self, Write};
    use std::num::NonZeroUsize;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use jiff::SignedDuration;
    use pretty_assertions::assert_eq;
    use serde_json::Value;
    use storage::BackendError;
    use storage::implementations::repository::postgres::PgConfig;
    use tokio::sync::Barrier;
    use tracing_subscriber::fmt::MakeWriter;
    use uuid::Uuid;

    use super::*;
    use crate::logging::json_subscriber;
    use crate::shared::key_environment::KeyEnvironment;
    use crate::tests::contracts::api_key_repository as contract;
    use crate::tests::postgres::{TestDatabase, test_database};

    /// Runs one contract check against the repository of a fresh test database.
    macro_rules! run_check {
        ($check:ident) => {{
            let database = test_database().await;
            contract::$check(PgApiKeyRepository::new(database.pool.clone())).await;
        }};
    }

    const fn implements_api_key_repository<T: ApiKeyRepository>() {}
    #[test]
    const fn should_implement_api_key_repository_for_pg_api_key_repository() {
        implements_api_key_repository::<PgApiKeyRepository>();
    }

    fn account(number: u128) -> AccountId {
        AccountId::from_uuid(Uuid::from_u128(number))
    }

    /// Returns an active key `number` of account 1, created at the Unix epoch.
    fn active_key(number: u128) -> ApiKeyRecord {
        ApiKeyRecord {
            key_id: ApiKeyId::from_uuid(Uuid::from_u128(number)),
            account_id: account(1),
            name: ApiKeyName::new(format!("Key {number}"))
                .expect("Given a short generated name, the creation should always succeed"),
            digest: Sha256Digest::of(format!("ak_test_postgres_{number}")),
            display_prefix: "ak_test_abcd".to_owned(),
            environment: KeyEnvironment::Test,
            created_at: Timestamp::UNIX_EPOCH,
            last_used_at: None,
            revoked_at: None,
        }
    }

    /// Returns the time `ago` before now, rounded down to the microsecond that Postgres keeps.
    fn time_ago(ago: SignedDuration) -> Timestamp {
        let time = Timestamp::now()
            .checked_sub(ago)
            .expect("Given a duration of hours, the subtraction should always stay in range");
        Timestamp::from_microsecond(time.as_microsecond())
            .expect("Given a time near now, the timestamp should always be in range")
    }

    /// Reads `last_used_at` of the key `number` without the update that `get` starts.
    async fn last_used_at(pool: &PgPool, number: u128) -> Option<Timestamp> {
        let client = pool
            .client()
            .await
            .expect("Given a reachable test database, a connection should always open");
        let row = client
            .query_one(
                "SELECT last_used_at FROM access.api_keys WHERE key_id = $1",
                &[(&Uuid::from_u128(number), Type::UUID)],
            )
            .await
            .expect("Given a stored key, the read should always find its row");
        row.get::<Option<SystemTime>>("last_used_at")
            .expect("Given a timestamptz column, the read should always succeed")
            .map(|time| {
                Timestamp::try_from(time)
                    .expect("Given a time that Postgres stored, it should fit a timestamp")
            })
    }

    /// Opens `count` connections of `pool` at once and gives them back, so the next calls find
    /// them open and start without the wait for a new connection.
    async fn open_connections(pool: &PgPool, count: usize) {
        let mut clients = Vec::with_capacity(count);
        for _ in 0..count {
            clients.push(
                pool.client()
                    .await
                    .expect("Given a reachable test database, a connection should always open"),
            );
        }
        drop(clients);
    }

    /// Persists `keys` at the same time, and waits until each call ends.
    async fn persist_at_the_same_time(database: &TestDatabase, keys: Vec<ApiKeyRecord>) {
        open_connections(&database.pool, keys.len()).await;
        let barrier = Arc::new(Barrier::new(keys.len()));
        let creates: Vec<_> = keys
            .into_iter()
            .map(|key| {
                let repository = PgApiKeyRepository::new(database.pool.clone());
                let barrier = Arc::clone(&barrier);
                tokio::spawn(async move {
                    barrier.wait().await;
                    repository.persist(key).await
                })
            })
            .collect();
        for create in creates {
            let _created_or_rejected = create
                .await
                .expect("Given a persist that does not panic, the task should always finish");
        }
    }

    /// A pool whose connections fail at once: nothing listens on the reserved port 1.
    fn unreachable_pool() -> PgPool {
        let max_size = NonZeroUsize::new(1)
            .expect("Given a hardcoded size above zero, the creation should always succeed");
        let config = PgConfig::new(
            "postgres://postgres:postgres@127.0.0.1:1/postgres?sslmode=disable",
            max_size,
        )
        .expect("Given a valid hardcoded URL, the parse should always succeed");
        PgPool::new(&config)
            .expect("Given a URL with `sslmode=disable`, building the pool should always succeed")
    }

    const LOCK_EXPECT: &str = "Given a writer that never panics while it holds the lock, the lock should never be poisoned";

    /// A writer that keeps every byte the logger writes in memory.
    #[derive(Clone, Default)]
    struct Buffer(Arc<Mutex<Vec<u8>>>);

    impl Write for Buffer {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().expect(LOCK_EXPECT).extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl MakeWriter<'_> for Buffer {
        type Writer = Self;

        fn make_writer(&self) -> Self::Writer {
            self.clone()
        }
    }

    #[tokio::test]
    async fn should_return_an_unreachable_storage_when_the_database_is_unreachable() {
        let repository = PgApiKeyRepository::new(unreachable_pool());
        let digest = Sha256Digest::of("ak_test_unreachable");

        let expected_result = Some("UnreachableStorage");

        let result = match repository.get(digest).await {
            Err(ReadError::Backend(BackendError::UnreachableStorage { .. })) => {
                Some("UnreachableStorage")
            }
            Err(_) => Some("another error"),
            Ok(_) => None,
        };

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_log_a_warn_event_when_the_last_used_update_fails() {
        let buffer = Buffer::default();
        let subscriber = json_subscriber(buffer.clone()).finish();
        let key_id = ApiKeyId::from_uuid(Uuid::from_u128(1));
        let _default = tracing::subscriber::set_default(subscriber);

        let expected_result = (
            Value::from("warn"),
            Value::from("api_last_used_update_failed"),
        );

        update_last_used_or_warn(unreachable_pool(), key_id).await;
        let bytes = buffer.0.lock().expect(LOCK_EXPECT).clone();
        let line: Value = serde_json::from_slice(
            bytes
                .split(|byte| *byte == b'\n')
                .next()
                .expect("Given a split of bytes, the first part should always exist"),
        )
        .expect("Given a logger that writes JSON lines, the line should always parse");
        let result = (line["level"].clone(), line["event"].clone());

        assert_eq!(result, expected_result);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_keep_ten_active_keys_when_creates_run_at_the_same_time() {
        let database = test_database().await;
        let repository = PgApiKeyRepository::new(database.pool.clone());
        for number in 1..=9 {
            repository
                .persist(active_key(number))
                .await
                .expect("Given fewer than 10 active keys, the persist should always succeed");
        }
        let keys = (10..=14).map(active_key).collect();
        persist_at_the_same_time(&database, keys).await;

        let expected_result = 10;

        let result = repository
            .list_by_account(&account(1))
            .await
            .expect("Given a reachable test database, the list should always succeed")
            .len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_keep_one_active_key_when_creates_with_one_name_run_at_the_same_time() {
        let database = test_database().await;
        let repository = PgApiKeyRepository::new(database.pool.clone());
        let keys = (1..=5)
            .map(|number| ApiKeyRecord {
                name: active_key(1).name,
                ..active_key(number)
            })
            .collect();
        persist_at_the_same_time(&database, keys).await;

        let expected_result = 1;

        let result = repository
            .list_by_account(&account(1))
            .await
            .expect("Given a reachable test database, the list should always succeed")
            .len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_set_last_used_at_when_a_key_has_no_use() {
        let database = test_database().await;
        let repository = PgApiKeyRepository::new(database.pool.clone());
        repository
            .persist(active_key(1))
            .await
            .expect("Given an empty account, the persist should always succeed");
        let before = time_ago(SignedDuration::ZERO);

        let expected_result = true;

        update_last_used(&database.pool, active_key(1).key_id)
            .await
            .expect("Given a reachable test database, the update should always succeed");
        let result = last_used_at(&database.pool, 1)
            .await
            .is_some_and(|time| before <= time);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_keep_last_used_at_when_the_last_use_is_within_the_hour() {
        let database = test_database().await;
        let repository = PgApiKeyRepository::new(database.pool.clone());
        let used_ten_minutes_ago = time_ago(SignedDuration::from_mins(10));
        let key = ApiKeyRecord {
            last_used_at: Some(used_ten_minutes_ago),
            ..active_key(1)
        };
        repository
            .persist(key)
            .await
            .expect("Given an empty account, the persist should always succeed");

        let expected_result = Some(used_ten_minutes_ago);

        update_last_used(&database.pool, active_key(1).key_id)
            .await
            .expect("Given a reachable test database, the update should always succeed");
        let result = last_used_at(&database.pool, 1).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_set_last_used_at_when_the_last_use_is_over_an_hour_ago() {
        let database = test_database().await;
        let repository = PgApiKeyRepository::new(database.pool.clone());
        let used_two_hours_ago = time_ago(SignedDuration::from_hours(2));
        let key = ApiKeyRecord {
            last_used_at: Some(used_two_hours_ago),
            ..active_key(1)
        };
        repository
            .persist(key)
            .await
            .expect("Given an empty account, the persist should always succeed");
        let before = time_ago(SignedDuration::ZERO);

        let expected_result = true;

        update_last_used(&database.pool, active_key(1).key_id)
            .await
            .expect("Given a reachable test database, the update should always succeed");
        let result = last_used_at(&database.pool, 1)
            .await
            .is_some_and(|time| before <= time);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_keep_last_used_at_empty_when_the_key_is_revoked() {
        let database = test_database().await;
        let repository = PgApiKeyRepository::new(database.pool.clone());
        let key = ApiKeyRecord {
            revoked_at: Some(Timestamp::UNIX_EPOCH),
            ..active_key(1)
        };
        repository
            .persist(key)
            .await
            .expect("Given an empty account, the persist should always succeed");

        let expected_result = None;

        update_last_used(&database.pool, active_key(1).key_id)
            .await
            .expect("Given a reachable test database, the update should always succeed");
        let result = last_used_at(&database.pool, 1).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_set_last_used_at_in_the_background_when_getting_an_unused_key() {
        let database = test_database().await;
        let repository = PgApiKeyRepository::new(database.pool.clone());
        repository
            .persist(active_key(1))
            .await
            .expect("Given an empty account, the persist should always succeed");
        let before = time_ago(SignedDuration::ZERO);

        let expected_result = true;

        repository
            .get(active_key(1).digest)
            .await
            .expect("Given a reachable test database, the read should always succeed");
        let mut last_used = None;
        for _ in 0..100 {
            last_used = last_used_at(&database.pool, 1).await;
            if last_used.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let result = last_used.is_some_and(|time| before <= time);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_return_the_stored_record_when_getting_a_known_digest() {
        run_check!(should_return_the_stored_record_when_getting_a_known_digest);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_return_none_when_getting_an_unknown_digest() {
        run_check!(should_return_none_when_getting_an_unknown_digest);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_fail_the_integrity_check_when_persisting_an_eleventh_active_key() {
        run_check!(should_fail_the_integrity_check_when_persisting_an_eleventh_active_key);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_persist_a_key_when_a_revoked_key_frees_a_place_of_the_ten() {
        run_check!(should_persist_a_key_when_a_revoked_key_frees_a_place_of_the_ten);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_persist_a_key_when_another_account_holds_ten_active_keys() {
        run_check!(should_persist_a_key_when_another_account_holds_ten_active_keys);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_persist_a_revoked_key_when_the_account_holds_ten_active_keys() {
        run_check!(should_persist_a_revoked_key_when_the_account_holds_ten_active_keys);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_return_a_duplicate_name_when_an_active_key_has_the_name_in_another_case() {
        run_check!(should_return_a_duplicate_name_when_an_active_key_has_the_name_in_another_case);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_persist_a_key_when_only_a_revoked_key_has_the_name() {
        run_check!(should_persist_a_key_when_only_a_revoked_key_has_the_name);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_persist_a_key_when_only_a_key_of_another_account_has_the_name() {
        run_check!(should_persist_a_key_when_only_a_key_of_another_account_has_the_name);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_persist_a_revoked_key_when_an_active_key_has_the_name() {
        run_check!(should_persist_a_revoked_key_when_an_active_key_has_the_name);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_store_nothing_when_persisting_a_taken_name() {
        run_check!(should_store_nothing_when_persisting_a_taken_name);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_fail_the_integrity_check_when_persisting_a_taken_name_at_the_limit() {
        run_check!(should_fail_the_integrity_check_when_persisting_a_taken_name_at_the_limit);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_return_a_conflicting_write_when_persisting_a_known_digest_at_the_limit() {
        run_check!(should_return_a_conflicting_write_when_persisting_a_known_digest_at_the_limit);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_store_nothing_when_persisting_an_eleventh_active_key() {
        run_check!(should_store_nothing_when_persisting_an_eleventh_active_key);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_return_a_conflicting_write_when_persisting_a_known_key_id_at_the_limit() {
        run_check!(should_return_a_conflicting_write_when_persisting_a_known_key_id_at_the_limit);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_return_a_conflicting_write_when_persisting_a_known_digest() {
        run_check!(should_return_a_conflicting_write_when_persisting_a_known_digest);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_keep_the_stored_record_when_persisting_a_known_digest() {
        run_check!(should_keep_the_stored_record_when_persisting_a_known_digest);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_return_a_conflicting_write_when_persisting_a_known_key_id() {
        run_check!(should_return_a_conflicting_write_when_persisting_a_known_key_id);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_list_active_and_revoked_keys_newest_first_when_listing_an_account() {
        run_check!(should_list_active_and_revoked_keys_newest_first_when_listing_an_account);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_return_an_empty_list_when_the_account_has_no_keys() {
        run_check!(should_return_an_empty_list_when_the_account_has_no_keys);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_set_revoked_at_to_the_time_of_the_call_when_revoking_an_active_key() {
        run_check!(should_set_revoked_at_to_the_time_of_the_call_when_revoking_an_active_key);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_keep_the_first_revoked_at_when_revoking_a_revoked_key() {
        run_check!(should_keep_the_first_revoked_at_when_revoking_a_revoked_key);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_fail_the_integrity_check_when_revoking_the_key_of_another_account() {
        run_check!(should_fail_the_integrity_check_when_revoking_the_key_of_another_account);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_keep_the_key_active_when_another_account_revokes_it() {
        run_check!(should_keep_the_key_active_when_another_account_revokes_it);
    }

    #[tokio::test]
    #[ignore = "needs DATABASE_URL: a database with the migrations of supabase/migrations"]
    async fn should_fail_the_integrity_check_when_revoking_an_unknown_key_id() {
        run_check!(should_fail_the_integrity_check_when_revoking_an_unknown_key_id);
    }
}
