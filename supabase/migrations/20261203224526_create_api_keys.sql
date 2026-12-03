-- The API keys of the accounts. The API stores only the SHA-256 digest of a key, never the key.
--
-- `digest`: the hex SHA-256 of the full key, as `Sha256Digest` writes it: 64 lowercase hex
-- characters. The check rejects any other text, which no lookup by digest could find.
-- `display_prefix`: the prefix and the first 4 characters of the secret, such as `ak_live_3f9c`.
-- `revoked_at`: the adapter sets it once and never clears it, so a revoked key never becomes valid
-- again. The table does not enforce this. The row stays for audit.
CREATE TABLE access.api_keys (
    key_id         uuid        PRIMARY KEY,
    account_id     uuid        NOT NULL REFERENCES auth.users (id) ON DELETE CASCADE,
    name           text        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
    digest         char(64)    NOT NULL UNIQUE CHECK (digest ~ '^[0-9a-f]{64}$'),
    display_prefix text        NOT NULL,
    environment    text        NOT NULL CHECK (environment IN ('live', 'test')),
    created_at     timestamptz NOT NULL DEFAULT now(),
    last_used_at   timestamptz,
    revoked_at     timestamptz
);

-- The active keys of one account, for the list call and the limit of active keys per account.
CREATE INDEX api_keys_active_by_account
    ON access.api_keys (account_id)
    WHERE revoked_at IS NULL;

REVOKE ALL ON access.api_keys FROM anon, authenticated;
