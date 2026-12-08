-- The retention of `access.api_usage`: a daily `pg_cron` job deletes the rows of the days more
-- than 400 days before the current UTC day. The rows of the last 400 days stay.
--
-- `pg_cron` creates the schema `cron` for its tables. Supabase installs the extension in
-- `pg_catalog`.
CREATE EXTENSION IF NOT EXISTS pg_cron WITH SCHEMA pg_catalog;

-- Deletes the rows whose `day` is more than 400 days before `today`. The job passes no argument,
-- so `today` is the current UTC day. A test passes a fixed day.
CREATE FUNCTION access.delete_expired_api_usage(
    today date DEFAULT (now() AT TIME ZONE 'UTC')::date
)
RETURNS void
LANGUAGE sql
SET search_path = ''
AS $$
    DELETE FROM access.api_usage WHERE day < today - 400;
$$;

REVOKE ALL ON FUNCTION access.delete_expired_api_usage(date) FROM PUBLIC, anon, authenticated;

-- Every day at 03:00 UTC. `pg_cron` reads the schedule in UTC.
SELECT cron.schedule(
    'delete-expired-api-usage',
    '0 3 * * *',
    'SELECT access.delete_expired_api_usage()'
);
