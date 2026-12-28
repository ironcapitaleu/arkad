//! # Postgres API Key Repository Constants
//!
//! Provides the SQL of the [`PgApiKeyRepository`](super::PgApiKeyRepository) and the class of its
//! advisory lock.

/// The first key of the advisory lock that `persist` takes on an account. It keeps the lock apart
/// from the other advisory locks of the shared database.
pub const ACCOUNT_LOCK_CLASS: i32 = 0x4150_4B59;

/// Finds a key by its digest. `needs_last_used_update` is true for an active key that no call used
/// in the last hour.
pub const SELECT_KEY_BY_DIGEST: &str = "
SELECT key_id, account_id, name, digest, display_prefix, environment,
       created_at, last_used_at, revoked_at,
       revoked_at IS NULL
           AND (last_used_at IS NULL OR last_used_at < now() - interval '1 hour')
           AS needs_last_used_update
FROM access.api_keys
WHERE digest = $1";

/// Lists the keys of an account, newest `created_at` first.
pub const SELECT_KEYS_BY_ACCOUNT: &str = "
SELECT key_id, account_id, name, digest, display_prefix, environment,
       created_at, last_used_at, revoked_at
FROM access.api_keys
WHERE account_id = $1
ORDER BY created_at DESC";

/// Takes the advisory lock of an account until the transaction ends.
pub const LOCK_ACCOUNT: &str = "SELECT pg_advisory_xact_lock($1, hashtext($2::text))";

/// Stores a new key.
pub const INSERT_KEY: &str = "
INSERT INTO access.api_keys
    (key_id, account_id, name, digest, display_prefix, environment,
     created_at, last_used_at, revoked_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)";

/// Reads the names of the active keys of an account, without the key `$2`.
pub const SELECT_OTHER_ACTIVE_NAMES: &str = "
SELECT name
FROM access.api_keys
WHERE account_id = $1 AND key_id <> $2 AND revoked_at IS NULL";

/// Revokes a key of an account, and keeps the first `revoked_at` of a revoked key.
pub const REVOKE_KEY: &str = "
UPDATE access.api_keys
SET revoked_at = coalesce(revoked_at, now())
WHERE key_id = $1 AND account_id = $2";

/// Sets `last_used_at` of an active key to now, if no call used the key in the last hour.
pub const UPDATE_LAST_USED: &str = "
UPDATE access.api_keys
SET last_used_at = now()
WHERE key_id = $1
  AND revoked_at IS NULL
  AND (last_used_at IS NULL OR last_used_at < now() - interval '1 hour')";
