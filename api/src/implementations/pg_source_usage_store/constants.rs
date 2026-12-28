//! # Postgres Source Usage Store Constants
//!
//! Provides the SQL of the [`PgSourceUsageStore`](super::PgSourceUsageStore), and the limits on the
//! counts that run at the same time.

use std::time::Duration;

use crate::config::DATABASE_POOL_SIZE;

/// The most counts that hold a connection at the same time. The quota store shares the pool, so the
/// other connections stay free for it.
pub const MAX_RUNNING_COUNTS: usize = 4;

// The build fails if the counts can take every connection of the pool.
const _: () = assert!(MAX_RUNNING_COUNTS < DATABASE_POOL_SIZE.get());

/// The longest time that a count waits for its turn.
pub const COUNT_TURN_TIMEOUT: Duration = Duration::from_secs(5);

/// Adds one call to the counts of its account, source, and UTC day.
///
/// The parameters are the account, the ID of the API key or `NULL` for the connected apps, the day,
/// and what to add to the calls, to the rejections of the daily limit, and to those of the
/// per-minute limit. The unique constraint treats two `NULL` keys as equal, so the connected apps
/// of an account have one row per day.
pub const COUNT: &str = "
INSERT INTO access.api_usage_by_source AS u
    (account_id, key_id, day, calls, day_rejected, minute_rejected)
VALUES ($1, $2, $3::date, $4, $5, $6)
ON CONFLICT (account_id, day, key_id) DO UPDATE SET
    calls           = u.calls + excluded.calls,
    day_rejected    = u.day_rejected + excluded.day_rejected,
    minute_rejected = u.minute_rejected + excluded.minute_rejected";

/// Lists the counts of one account per source and UTC day, from a first day on, the oldest first.
pub const SELECT_SINCE: &str = "
SELECT key_id, day::text AS day, calls, day_rejected, minute_rejected
FROM access.api_usage_by_source
WHERE account_id = $1 AND day >= $2::date
ORDER BY api_usage_by_source.day";
