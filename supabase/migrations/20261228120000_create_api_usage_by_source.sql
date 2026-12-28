-- The calls of one account per source and UTC day, for the account area. A source is an API key, or
-- the connected apps together if `key_id` is null. No limit reads these counts.
CREATE TABLE access.api_usage_by_source (
    account_id      uuid    NOT NULL,
    key_id          uuid,
    day             date    NOT NULL,
    calls           integer NOT NULL CHECK (calls >= 0),
    day_rejected    integer NOT NULL CHECK (day_rejected >= 0),
    minute_rejected integer NOT NULL CHECK (minute_rejected >= 0),
    UNIQUE NULLS NOT DISTINCT (account_id, day, key_id)
);

REVOKE ALL ON access.api_usage_by_source FROM anon, authenticated;

-- Deletes the rows of both usage tables whose `day` lies more than 400 days before the current UTC
-- day. The daily job `delete-expired-api-usage` calls it. The function keeps its privileges.
CREATE OR REPLACE FUNCTION access.delete_expired_api_usage()
RETURNS void
LANGUAGE sql
SET search_path = ''
AS $$
    DELETE FROM access.api_usage
    WHERE day < (now() AT TIME ZONE 'UTC')::date - 400;
    DELETE FROM access.api_usage_by_source
    WHERE day < (now() AT TIME ZONE 'UTC')::date - 400;
$$;
