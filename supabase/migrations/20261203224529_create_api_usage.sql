-- The calls of one account, on one channel, on one UTC day. The same row counts the calls of the
-- current minute. A new day is a new row, so no job resets a count.
CREATE TABLE access.api_usage (
    account_id   uuid        NOT NULL,
    channel      text        NOT NULL CHECK (channel IN ('api_key', 'login')),
    day          date        NOT NULL,
    calls        integer     NOT NULL CHECK (calls >= 0),
    minute_start timestamptz NOT NULL,
    minute_calls integer     NOT NULL CHECK (minute_calls >= 0),
    PRIMARY KEY (account_id, channel, day)
);

REVOKE ALL ON access.api_usage FROM anon, authenticated;
