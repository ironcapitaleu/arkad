-- The retention of `access.api_usage`: a daily `pg_cron` job deletes each row once its day lies
-- more than 400 days before the current UTC day. The row of the day 400 days ago stays.
--
-- `pg_cron` creates the schema `cron` for its tables. On Supabase, the extension must live in
-- `pg_catalog`.
CREATE EXTENSION IF NOT EXISTS pg_cron WITH SCHEMA pg_catalog;

-- Deletes the rows whose `day` lies more than 400 days before the current UTC day.
CREATE FUNCTION access.delete_expired_api_usage()
RETURNS void
LANGUAGE sql
SET search_path = ''
AS $$
    DELETE FROM access.api_usage
    WHERE day < (now() AT TIME ZONE 'UTC')::date - 400;
$$;

REVOKE ALL ON FUNCTION access.delete_expired_api_usage()
    FROM PUBLIC, anon, authenticated, service_role;

-- Every day at 03:00 UTC. `pg_cron` reads the schedule in UTC.
SELECT cron.schedule(
    'delete-expired-api-usage',
    '0 3 * * *',
    'SELECT access.delete_expired_api_usage()'
);
