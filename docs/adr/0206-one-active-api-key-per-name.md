# ADR 0206: An Account Has One Active API Key per Name

| Field | Value |
| ----- | ----- |
| Date | 2026-12-28 |
| Decided by | The owner reported the two keys with one name as a bug and approved the change of the route. The agent of this fix chose the parts below |
| Ticket | None |

## Context

`POST /v1/account/api-keys` stored a second active key with the name of an active key of the
account. The account area lists the keys by name, so the owner of two such keys can revoke the wrong
one. [ADR 0080](0080-key-routes-under-v1-account.md) sets the error codes of the route, and none of
them names this case.

`access.api_keys` in development already holds active keys with one name. CD applies each migration
on a merge to `main`.

The choice binds the website, which reads the error code, and each implementor of
`ApiKeyRepository`.

## Assumptions

- Only `PgApiKeyRepository::persist` adds rows to `access.api_keys`. A second writer without the
  lock of the account breaks the rule.
- An account holds few active keys, so `persist` can read all their names.

## Decision

1. **The route refuses the name of an active key of the account with `409` and the code
   `api_key_name_taken`.** A revoked key and the key of another account do not block a name.
2. **Two names are the same if they are equal without white space at both ends and in lower case.**
   `ApiKeyName::is_equivalent_to` in Rust holds the only rule. No SQL compares names. The store
   keeps each name as the caller sent it.
3. **`persist` checks the names in its transaction, under the lock of the account.** No unique index
   guards the names, and no stored row changes. Keys that share a name stay, and each one still
   works.
4. **At the limit of active keys, a taken name gets `api_key_limit_reached`.** A request at the limit
   keeps the answer that it had before this rule.
5. **`WriteError` of `storage` gets the variant `DuplicateName`.** The handler maps
   `FailedIntegrityCheck` to the limit and `DuplicateName` to the name. It reads no error text.

## Options Considered

For the guard of the names:

| Option | Deploys with the stored duplicates | Place of the comparison rule |
| ------ | ---------------------------------- | ---------------------------- |
| **A (chosen): a check under the lock** | Yes | Rust only |
| B: a unique index on `lower(btrim(name))` | No. Postgres refuses the index | SQL, and Rust for the fake |

For the two causes of the `409`:

| Option | Existing trait changes | Causes differ by type |
| ------ | ---------------------- | --------------------- |
| **A (chosen): a new variant of `WriteError`** | No | Yes |
| B: `ConflictingWrite` for a taken name | No | No. It also means a known digest or key ID |
| C: a new trait in `api` with its own error type | No | Yes. `persist` stays as a second way to store a key, without the rule |

- `WriteError` is `#[non_exhaustive]`, so the new variant breaks no `match` of another crate.
- [ADR 0075](0075-ports-with-one-user-live-in-that-crate.md) keeps the error types in `storage` and
  the access rules in `api`. `DuplicateName` names no account and no API key, and `api` holds the
  rule of when two names are the same.
- `lower` of Postgres follows the locale of the database, and `str::to_lowercase` follows Unicode. So
  a rule in both places can give two answers for one name.

## Consequences

- If the `COMMIT` of `persist` passes its time limit, the caller gets `500`, and the key can be
  stored. A second try with the same name then gets `409`. The caller never saw
  the full key. So it revokes the listed key before it uses the name again.
- The comparison does not normalize Unicode, so a composed and a decomposed `ü` stay two names. It
  uses lower case, not case folding, so `Straße` and `STRASSE` stay two names too.

## Open Questions

- A unique index becomes possible when no account holds two active keys with one name. A second
  writer of `access.api_keys` reopens Decision 3.

## Sources

- `api/src/implementations/pg_api_key_repository/`, `api/src/routes/v1/account/api_keys/mod.rs`, and
  `storage/src/error/write_error/mod.rs` on `main` at `d3542a6`.
- The brief of this fix of 2026-12-28, for the approval of the owner, the stored duplicates in
  development, and the code `api_key_name_taken`.
