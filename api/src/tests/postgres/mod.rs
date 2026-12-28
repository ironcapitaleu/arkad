//! # Postgres
//!
//! Provides the setup of the Postgres tests: the lock that runs them one at a time, the pool of
//! the database in `DATABASE_URL`, a pool without a database, and the reset of the test accounts.
//!
//! A Postgres test is `#[ignore]`, so it runs only with `--ignored`. It needs `DATABASE_URL` to
//! name a database with the migrations of `supabase/migrations/`, such as the local stack.

use std::env;
use std::num::NonZeroUsize;

use storage::implementations::repository::postgres::{PgConfig, PgPool, Type};
use tokio::sync::{Mutex, MutexGuard};
use uuid::Uuid;

/// The accounts that the Postgres tests use: the UUIDs 1 to 3.
const TEST_ACCOUNTS: [u128; 3] = [1, 2, 3];

/// The tests share one database, so each test holds this lock while it runs.
static DATABASE_LOCK: Mutex<()> = Mutex::const_new(());

/// The database of one Postgres test. The test runs alone while it holds this value.
pub struct TestDatabase {
    _lock: MutexGuard<'static, ()>,
    /// The pool of the database in `DATABASE_URL`.
    pub pool: PgPool,
}

/// Waits for the other Postgres tests, then gives the test the database with fresh test accounts.
///
/// Each test account exists in `auth.users`, and holds no API key and no count.
///
/// # Panics
///
/// Panics if `DATABASE_URL` is not set, or if the database cannot reset the test accounts.
pub async fn test_database() -> TestDatabase {
    let lock = DATABASE_LOCK.lock().await;
    let url = env::var("DATABASE_URL").expect(
        "Given a Postgres test, which runs only with --ignored, DATABASE_URL should be set",
    );
    let max_size = NonZeroUsize::new(8)
        .expect("Given a hardcoded size above zero, the creation should always succeed");
    let config = PgConfig::new(&url, max_size)
        .expect("Given the URL of a test database, the parse should always succeed");
    let pool = PgPool::new(&config)
        .expect("Given the URL of a test database, building the pool should always succeed");
    reset_test_accounts(&pool).await;
    TestDatabase { _lock: lock, pool }
}

/// Returns a pool whose connections fail at once, because nothing listens on the reserved port 1.
///
/// # Panics
///
/// Panics if the hardcoded URL is not valid.
#[must_use]
pub fn unreachable_pool() -> PgPool {
    let config = PgConfig::new(
        "postgres://postgres:postgres@127.0.0.1:1/postgres?sslmode=disable",
        NonZeroUsize::MIN,
    )
    .expect("Given a valid hardcoded URL, the parse should always succeed");
    PgPool::new(&config)
        .expect("Given a URL with `sslmode=disable`, building the pool should always succeed")
}

/// Deletes the counts and the test accounts, which deletes their keys, and creates the accounts
/// again.
async fn reset_test_accounts(pool: &PgPool) {
    let accounts: Vec<Uuid> = TEST_ACCOUNTS.into_iter().map(Uuid::from_u128).collect();
    let client = pool
        .client()
        .await
        .expect("Given a reachable test database, a connection should always open");
    client
        .execute(
            "DELETE FROM access.api_usage WHERE account_id = ANY($1)",
            &[(&accounts, Type::UUID_ARRAY)],
        )
        .await
        .expect("Given the rights of the postgres role, the delete should always succeed");
    client
        .execute(
            "DELETE FROM access.api_usage_by_source WHERE account_id = ANY($1)",
            &[(&accounts, Type::UUID_ARRAY)],
        )
        .await
        .expect("Given the rights of the postgres role, the delete should always succeed");
    client
        .execute(
            "DELETE FROM auth.users WHERE id = ANY($1)",
            &[(&accounts, Type::UUID_ARRAY)],
        )
        .await
        .expect("Given the rights of the postgres role, the delete should always succeed");
    client
        .execute(
            "INSERT INTO auth.users (id) SELECT unnest($1::uuid[])",
            &[(&accounts, Type::UUID_ARRAY)],
        )
        .await
        .expect("Given no test account after the delete, the insert should always succeed");
}
