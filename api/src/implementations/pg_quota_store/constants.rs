//! # Postgres Quota Store Constants
//!
//! Provides the SQL of the [`PgQuotaStore`](super::PgQuotaStore).
//!
//! Each statement takes the time of the count as a parameter. `NULL` takes `now()` of the
//! database, so the database clock sets the UTC day and the clock minute.

/// Counts one call if both limits allow it, in one statement.
///
/// The parameters are the account, the channel, the weight, the daily limit, the per-minute
/// limit, and the time of the count. The statement always returns one row with the time of the
/// count. If a limit rejects the call, it writes nothing, and `day_calls` and `minute_calls` are
/// `NULL`.
///
/// A call that waited on the row lock can start in a minute before the minute of the row. It
/// counts into the minute of the row, so `minute_start` never moves back. The returned
/// `counted_at` is then the start of the minute of the row, so the counts belong to the minute of
/// `counted_at`.
pub const CONSUME: &str = "
WITH clock AS (SELECT coalesce($6::timestamptz, now()) AS counted_at),
counted AS (
    INSERT INTO access.api_usage AS u
        (account_id, channel, day, calls, minute_start, minute_calls)
    SELECT $1, $2, (clock.counted_at AT TIME ZONE 'UTC')::date, $3,
           date_trunc('minute', clock.counted_at), $3
    FROM clock
    ON CONFLICT (account_id, channel, day) DO UPDATE SET
        calls        = u.calls + $3,
        minute_calls = CASE WHEN excluded.minute_start <= u.minute_start
                            THEN u.minute_calls + $3 ELSE $3 END,
        minute_start = greatest(u.minute_start, excluded.minute_start)
    WHERE u.calls + $3 <= $4
      AND (CASE WHEN excluded.minute_start <= u.minute_start
                THEN u.minute_calls + $3 ELSE $3 END) <= $5
    RETURNING calls, minute_calls, minute_start
)
SELECT counted.calls AS day_calls, counted.minute_calls,
       greatest(clock.counted_at, counted.minute_start) AS counted_at
FROM clock
LEFT JOIN counted ON true";

/// Reads the counts of the day and of the minute of a rejected call, without the call.
///
/// The parameters are the account, the channel, and the time of the count. The store binds the
/// time that [`CONSUME`] returned, so both statements read the same day and minute. A day without
/// a row and a minute before the minute of the call give 0. For a late call, as in [`CONSUME`], it
/// reads the minute of the row and returns the start of that minute as `counted_at`.
pub const READ_COUNTS: &str = "
WITH clock AS (SELECT coalesce($3::timestamptz, now()) AS counted_at)
SELECT coalesce(u.calls, 0) AS day_calls,
       CASE WHEN u.minute_start >= date_trunc('minute', clock.counted_at)
            THEN u.minute_calls ELSE 0 END AS minute_calls,
       greatest(clock.counted_at, u.minute_start) AS counted_at
FROM clock
LEFT JOIN access.api_usage AS u
    ON u.account_id = $1
   AND u.channel = $2
   AND u.day = (clock.counted_at AT TIME ZONE 'UTC')::date";

/// Reads the calls of one account, channel, and UTC day.
pub const SELECT_DAILY_USAGE: &str = "
SELECT calls
FROM access.api_usage
WHERE account_id = $1 AND channel = $2 AND day = $3::date";

/// Lists the calls of one account and channel per UTC day, from a first day on, the oldest first.
pub const SELECT_USAGE_SINCE: &str = "
SELECT day::text AS day, calls
FROM access.api_usage
WHERE account_id = $1 AND channel = $2 AND day >= $3::date
ORDER BY api_usage.day";
