# The Postgres Backend: The Client in `storage` and Its Adapters

## Purpose

This note describes how the Postgres backend works: what the Postgres client in `storage` gives an
adapter, how an adapter in another crate uses it, how a database error becomes a storage error, and
how migrations and tests reach a database. The ADRs below hold the decisions and their reasons.

Status: `supabase/migrations/` holds the migrations of the access tables. `storage` holds the
Postgres client, and `api` holds the adapters `PgApiKeyRepository`, `PgQuotaStore`,
`PgSourceUsageStore`, and `PgAccountPlanRepository`.

| Decision | Record |
| -------- | ------ |
| The Postgres client sits in `storage`, behind the feature `postgres`. Only `main` and the adapter modules of a crate name it | [ADR 0096](../../../docs/adr/0096-database-backends-in-storage-behind-a-feature.md) |
| Every storage error is a value type, in `ReadError`, `WriteError`, and `BackendError` | [ADR 0006](../../../docs/adr/0006-storage-error-hierarchy.md) |
| A port with one user lives in that crate, with its Postgres adapter and its SQL | [ADR 0075](../../../docs/adr/0075-ports-with-one-user-live-in-that-crate.md) |
| The client is `tokio-postgres` with unnamed statements, through the transaction pooler | [ADR 0076](../../../docs/adr/0076-tokio-postgres-with-unnamed-statements.md) |
| Migrations live in `supabase/migrations/`, and the Supabase CLI applies them | [ADR 0077](../../../docs/adr/0077-migrations-through-the-supabase-cli.md) |
| The access tables live in the schema `access`, which the Data API does not serve | [ADR 0100](../../../docs/adr/0100-access-tables-in-schema-access.md) |
| `access.api_usage` keeps each row for 400 days after its UTC day | [ADR 0117](../../../docs/adr/0117-usage-rows-stay-400-days.md) |
| The calls per API key live in their own table, `access.api_usage_by_source` | [ADR 0212](../../../docs/adr/0212-calls-per-source-in-their-own-table.md) |
| A daily `pg_cron` job, which a migration schedules, deletes the older rows | [ADR 0118](../../../docs/adr/0118-pg-cron-deletes-expired-usage-rows.md) |

## Reading Guide

| Section | Content |
| ------- | ------- |
| [Crates](#crates) | Which crate depends on which |
| [The Client](#the-client) | The pool, the statement methods, and the transaction |
| [Error Mapping](#error-mapping) | From a SQLSTATE to a storage error |
| [An Adapter in `api`](#an-adapter-in-api) | How the access adapters use the client |
| [Migrations and Tests](#migrations-and-tests) | How a laptop and CI reach a migrated database |
| [Schema of the Access Tables](#schema-of-the-access-tables) | The schema `access`, its three tables, the retention of the usage rows, and the check of the Data API |

## Crates

```mermaid
flowchart LR
    storage["storage<br/>ports, errors, backends<br/>feature postgres: PgPool, PgClient,<br/>PgTransaction, error mapping"]
    api["api<br/>access ports, adapters, SQL"]
    sec["sec"]
    api -- "feature postgres" --> storage
    sec --> storage
```

An arrow points from a crate to a crate it depends on. The client sits in the module
`storage::implementations::repository::postgres`. Only the feature `postgres` compiles it, as the
feature `gcs` compiles the GCS backend. The client holds no table and no SQL of one crate.

`api` depends on `storage` with the feature `postgres`. In `api`, only the adapter modules and
`main` name the module `postgres`. The middleware and the handlers take the ports.

## The Client

The module `postgres` wraps `tokio-postgres` and `deadpool-postgres`, so an adapter names no type
of either crate. It re-exports `Type`, `ToSql`, and `FromSql` of `tokio-postgres`, so an adapter
binds a parameter and reads a column without a dependency on the driver.

| Item | What it does |
| ---- | ------------ |
| `PgConfig` | The URL, the size of the pool, the time limit of each statement, and the root certificates that the pool trusts. Its `Debug` output leaves the URL out, because the URL holds the password |
| `PgPool` | The pool, built once from a `PgConfig`. A clone shares the same connections. It opens a connection when a caller needs one |
| `PgClient` | One connection from the pool, back in the pool when it drops |
| `PgTransaction` | A transaction on one `PgClient`. `commit` ends it. A drop without `commit` rolls it back |
| `PgRow` | One row of a result. `get` reads a column by its name |
| `FailedPostgresOperation` | The error of a statement, of the pool, or of a column read. `?` turns it into a `ReadError` or a `WriteError` |

`PgClient` and `PgTransaction` offer the same statement methods: `query`, `query_one`,
`query_opt`, and `execute`. Each takes the SQL and a list of parameters, each with its Postgres
type, and runs the statement through `query_typed` of `tokio-postgres`. No method prepares a
statement.

A caller waits at most 5 seconds for a free connection, and the pool takes at most 5 seconds to
open one. Each statement, `BEGIN`, and `COMMIT` waits at most 5 seconds by default. The limit runs
on the client, because Supavisor in transaction mode does not pass a `statement_timeout` of the
startup options to the server.

The server can still run a statement past its limit, and the next statement on the connection
waits behind it. So a `PgClient` whose statement passed its limit takes its connection out of the
pool when it drops, and the pool opens a new one. A `COMMIT` past its limit can still have
committed, so the caller does not know the outcome.

The URL of a `PgConfig` sets `sslmode=require`, or `sslmode=disable` for a database without TLS,
such as the local stack. `PgConfig::new` refuses every other mode, the default `prefer` included,
because `prefer` falls back to cleartext. With `sslmode=require`, the pool connects over TLS
through `tokio-postgres-rustls`
([ADR 0076](../../../docs/adr/0076-tokio-postgres-with-unnamed-statements.md)). It trusts only
the root certificates that `PgConfig::with_root_certificates` names, and it checks that the server
certificate names the host of the URL. `PgPool::new` refuses a config with `sslmode=require`
that names no root, because each handshake would fail. A failed handshake maps to a failed
operation, not to an unreachable database, because a retry does not mend it. The `api` names the
root of the shared pooler of Supabase
([ADR 0123](../../../docs/adr/0123-supabase-root-certificate-compiled-into-api.md)).

```rust
let row = client
    .query_opt(QUOTA_SQL, &[
        (&account_id, Type::UUID),
        (&channel, Type::TEXT),
        (&weight, Type::INT4),
        (&daily_limit, Type::INT4),
        (&minute_limit, Type::INT4),
    ])
    .await?;
```

Through the transaction pooler, each statement outside a `PgTransaction` can run on another server
connection. So a statement that needs session state, such as a `SET`, runs inside a
`PgTransaction`. A session advisory lock does not work. A transaction advisory lock,
`pg_advisory_xact_lock`, works inside a `PgTransaction`.

## Error Mapping

The module `postgres` turns each `tokio-postgres` error and each pool error into a storage error, by
its SQLSTATE. `tokio_postgres::Error::code` returns the SQLSTATE of a database error.

| Source | SQLSTATE | Error of a write | Error of a read |
| ------ | -------- | ---------------- | --------------- |
| Unique violation | `23505` | `WriteError::ConflictingWrite` | `ReadError::Backend(FailedOperation)` |
| Check, foreign key, or not-null violation | `23514`, `23503`, `23502` | `WriteError::FailedIntegrityCheck` | `ReadError::Backend(FailedOperation)` |
| Bad data, such as a value out of range | Class `22` | `WriteError::FailedIntegrityCheck` | `ReadError::Backend(FailedOperation)` |
| Serialization failure or deadlock | `40001`, `40P01` | `WriteError::Backend(FailedOperation)` | `ReadError::Backend(FailedOperation)` |
| Too many connections, out of resources | Class `53` | `WriteError::Backend(UnreachableStorage)` | `ReadError::Backend(UnreachableStorage)` |
| Missing privilege or failed login | `42501`, class `28` | `WriteError::Backend(UnauthorizedAccess)` | `ReadError::Backend(UnauthorizedAccess)` |
| Connection lost, server shutting down | Class `08`, `57P01` to `57P03` | `WriteError::Backend(UnreachableStorage)` | `ReadError::Backend(UnreachableStorage)` |
| Pool timeout, closed connection, I/O error | None | `WriteError::Backend(UnreachableStorage)` | `ReadError::Backend(UnreachableStorage)` |
| A statement past its time limit | None | `WriteError::Backend(UnreachableStorage)` | `ReadError::Backend(UnreachableStorage)` |
| Supavisor at its client limit | `XX000` | `WriteError::Backend(FailedOperation)` | `ReadError::Backend(FailedOperation)` |
| A missing column, or a value that does not fit the Rust type | None | `WriteError::Backend(FailedOperation)` | `ReadError::Backend(FailedOperation)` |
| Any other error | Any other | `WriteError::Backend(FailedOperation)` | `ReadError::Backend(FailedOperation)` |

- The reason of each error reads `SQLSTATE <code>: <message>`, built from `DbError::code` and
  `DbError::message`. It never uses the `Display` of `tokio_postgres::Error`, because that prints
  the `detail` field. The `detail` field holds the values of the row, such as a key digest or an
  account ID.
- An empty result is no error. A read returns `Ok(None)`, as `ReadRepository::get` defines.
- The adapters run at `READ COMMITTED`, the default of Postgres. At that level Postgres raises no
  `40001`. A deadlock, `40P01`, stays a `FailedOperation`, and no caller retries it.
  The module `postgres` does not retry on its own.
- Supavisor sends `XX000` with the message `(EMAXCONN) max client connections reached, limit: 200`
  to the client past its limit. `XX000` is the class of internal errors, so the row maps to
  `FailedOperation`. Measured on 2026-12-06 on the local stack: Supavisor 2.10.1,
  `max_client_conn = 200`, with 230 clients of one `PgPool` through the transaction pooler.

## An Adapter in `api`

The adapters live in `api`, next to their ports
([ADR 0075](../../../docs/adr/0075-ports-with-one-user-live-in-that-crate.md)). Each one holds a
`PgPool` and its SQL as constants.

| Adapter | Port | Statements |
| ------- | ---- | ---------- |
| `PgApiKeyRepository` | `ApiKeyRepository` | `get` by digest, and the update of `last_used_at`. `persist` takes `pg_advisory_xact_lock` on the account, inserts, and reads the names of the other active keys, in one `PgTransaction`. `list_by_account`. `revoke` |
| `PgQuotaStore` | `QuotaStore` | `consume` runs the quota statement of the access control design. On a rejection, it reads the row to fill the `RateLimit` headers. `get` reads the calls of one account, channel, and UTC day |
| `PgQuotaStore` | `UsageHistory` | `list_since` reads the calls of one account and channel per UTC day, from a first day on. The route `GET /v1/account/usage` shows them ([ADR 0210](../../../docs/adr/0210-usage-route-under-v1-account.md)) |
| `PgSourceUsageStore` | `SourceUsageStore` | `count` adds one call to the row of its account, call source, and UTC day. `list_since` reads the rows of one account from a first day on. The route `GET /v1/account/usage` shows them ([ADR 0212](../../../docs/adr/0212-calls-per-source-in-their-own-table.md)) |
| `PgAccountPlanRepository` | `AccountPlanRepository` | None yet. `get` returns `Free` for every account, until the epic "MVP Payments and Account Area" stores the subscriptions |

At `READ COMMITTED`, two transactions do not see each other's uncommitted rows. So without the
lock, two calls of `persist` at once both count one key below the limit, or both find a name free,
and both insert. The lock makes the second call wait for the first.

- The lock runs as its own statement, before the insert and the read of the names. Postgres takes
  the snapshot of a statement when the statement starts. So a read in the same statement as the lock
  does not see the row that the first call committed during the wait.
- The insert runs before the read. So a key with a known digest or key ID fails with
  `ConflictingWrite`, also at the limit, as the contract of `ApiKeyRepository` says. If the
  account already has 10 active keys, `persist` returns `FailedIntegrityCheck`. Otherwise, if one
  of them has an equivalent name, it returns `DuplicateName`. Both roll the transaction back.
- `ApiKeyName::is_equivalent_to` compares the names in Rust, not in SQL. No unique index guards the
  names ([ADR 0206](../../../docs/adr/0206-one-active-api-key-per-name.md)).
- The lock takes two `int4` keys: a constant of `PgApiKeyRepository`, and `hashtext` of the
  account ID, as in `pg_advisory_xact_lock(<constant>, hashtext($2::text))`. The constant keeps the
  lock apart from other advisory locks in the shared database. A hash collision only makes two
  accounts wait on each other.
- The Postgres tests of `PgApiKeyRepository` run five calls at once for an account with 9 active
  keys, and five calls at once with one name. Exactly one call stores its key in each test.

`get` of an active key that no call used in the last hour starts a tokio task, and returns without
waiting for it. The task sets `last_used_at` to `now()`. Its `UPDATE` checks the hour again, so
two instances that read one key at once write it once. If the update fails, the task logs the
`warn` event `api_last_used_update_failed`, and the call goes on. The access check reads a key
through a cache, so `get` runs at most once per minute per key and instance.

`PgQuotaStore` counts a call in one statement, outside a transaction. The upsert locks the row of
the account, channel, and day, so calls at the same time wait on each other, and the limits hold.

- A call whose weight alone passes a limit gets no upsert. The upsert checks the limits on its
  update path only, so without this check the first call of a day would count past a limit.
- If the upsert returns no counts, a limit rejected the call, and the upsert wrote nothing. The
  store then reads the row once, for the counts without the call, at the time that the upsert
  used. The day window wins if the daily limit rejects the call.
- A call that waited on the row lock can start in a minute before the minute of the row. It
  counts into the minute of the row, so `minute_start` never moves back, and a late call cannot
  reset the count of the newer minute. Its `counted_at` is the start of that minute, also on a
  rejection, so the counts always belong to the minute of `counted_at`.
- Each statement takes the time of the count as a parameter, `coalesce($n::timestamptz, now())`.
  The adapter binds `NULL`, so `now()` of the database sets the UTC day and the clock minute. Only
  the Postgres tests bind a time, so the contract checks can choose the day and the minute.

`PgSourceUsageStore` counts the same call for its call source with a second upsert, at the same time
as the handler. It also counts a rejected call. The count runs in its own tokio task, and the response
waits for it for 250 ms at most. At most 4 counts per instance hold a connection of the shared pool
at the same time, so slow counts leave the other connections to the other adapters. A count that waits
more than 5 s for its turn fails. If a count fails, the quota step logs the `warn` event
`api_source_count_failed`, and the call goes on.

`main` builds one `PgPool` from `DATABASE_URL` and passes `PgApiKeyRepository`,
`PgAccountPlanRepository`, `PgQuotaStore`, and `PgSourceUsageStore` on it to `AppState`. The
middleware and the handlers hold the adapters as ports, so their tests keep using the fakes.

The contract checks of each port run against the adapter too. A Postgres test of an adapter
starts from test accounts without rows, calls the shared check with the adapter, and needs
`DATABASE_URL`.

## Migrations and Tests

Each table comes from a migration in `supabase/migrations/`
([ADR 0077](../../../docs/adr/0077-migrations-through-the-supabase-cli.md)).

| Where | How the database gets its tables |
| ----- | -------------------------------- |
| Laptop | `supabase start` applies every migration. `supabase migration up` applies a new one |
| CI | The job `migrations` of `.github/workflows/ci.yaml` runs in the end-to-end lane: nightly, on a PR with the label `full-ci`, and on a PR that changes `supabase/` or the Postgres code ([ADR 0133](../../../docs/adr/0133-test-tiers-and-a-nightly-end-to-end-run.md)). It installs the Supabase CLI and starts the database, Auth, PostgREST, Kong, and Supavisor. The start applies every migration. The job then checks that a rerun applies nothing, that the Data API refuses the schema `access`, and that the retention job holds its schedule and its rights. Last, it runs the Postgres tests of `storage` and `api` through the pooler |
| Hosted project | On a merge to `main`, the job `migrate` of `.github/workflows/deploy-tofu.yml` runs `supabase db push` against the project of development, before the deploy of `api` ([`deploy/README.md`](../../../deploy/README.md), "Database Migrations"). Production has no such run yet |

The local pooler is Supavisor, the same pooler as the shared pooler of hosted Supabase. The tests
run through it in transaction mode, so a named statement fails in a test as it fails in production.
`supabase/config.toml` sets `[db.pooler] enabled = true` and `pool_mode = "transaction"`.

| Path | Local URL |
| ---- | --------- |
| Pooler, transaction mode | `postgres://postgres.pooler-dev:postgres@127.0.0.1:54329/postgres?sslmode=disable` |
| Direct | `postgres://postgres:postgres@127.0.0.1:54322/postgres?sslmode=disable` |

The local user of the pooler names the tenant `pooler-dev` of the local stack. A hosted project
uses `postgres.<project-ref>` and port 6543.

A Postgres test is `#[ignore]`, so `cargo test` skips it. To run the tests on a laptop, start the
local stack and run:

```sh
export DATABASE_URL='postgres://postgres.pooler-dev:postgres@127.0.0.1:54329/postgres?sslmode=disable'
cargo test -p storage --features postgres --lib -- --ignored repository::postgres::
cargo test -p api --lib -- --ignored implementations::pg_
```

The tests share one database, so a lock in `api::tests::postgres` runs them one at a time. Each
test deletes the counts of the test accounts `00000000-0000-0000-0000-000000000001` to `…0003`,
deletes the accounts from `auth.users`, which deletes their keys, and creates them again.

## Schema of the Access Tables

The access tables live in the schema `access`
([ADR 0100](../../../docs/adr/0100-access-tables-in-schema-access.md)). Each object has its own
migration in `supabase/migrations/`:

| Migration | Creates |
| --------- | ------- |
| `20261203224524_create_access_schema.sql` | The schema `access`. It revokes every right on the schema from `anon` and `authenticated` |
| `20261203224526_create_api_keys.sql` | `access.api_keys` and its index. It revokes every right on the table from `anon` and `authenticated` |
| `20261203224529_create_api_usage.sql` | `access.api_usage`. It revokes every right on the table from `anon` and `authenticated` |
| `20261208225401_schedule_api_usage_retention.sql` | The extension `pg_cron`, the function `access.delete_expired_api_usage`, and its daily job. It revokes the right to run the function from `PUBLIC`, `anon`, `authenticated`, and `service_role` |
| `20261228120000_create_api_usage_by_source.sql` | `access.api_usage_by_source`. It revokes every right on the table from `anon` and `authenticated`. It extends `access.delete_expired_api_usage` to the table |

```mermaid
erDiagram
    "auth.users" ||--o{ "access.api_keys" : "owns"
    "access.api_keys" {
        uuid key_id PK
        uuid account_id FK "ON DELETE CASCADE"
        text name "1 to 100 characters"
        char64 digest UK "64 lowercase hex characters"
        text display_prefix
        text environment "live or test"
        timestamptz created_at "DEFAULT now()"
        timestamptz last_used_at "nullable"
        timestamptz revoked_at "nullable"
    }
    "access.api_usage" {
        uuid account_id PK
        text channel PK "api_key or login"
        date day PK "UTC day"
        integer calls ">= 0"
        timestamptz minute_start
        integer minute_calls ">= 0"
    }
    "access.api_usage_by_source" {
        uuid account_id UK
        date day UK "UTC day"
        uuid key_id UK "null for the connected apps"
        integer calls ">= 0"
        integer day_rejected ">= 0"
        integer minute_rejected ">= 0"
    }
```

### `access.api_keys`

One row per API key. The table holds the digest of a key, never the key.

| Column | Rule |
| ------ | ---- |
| `account_id` | The Supabase user that owns the key. Deleting the user deletes its keys |
| `name` | 1 to 100 characters |
| `digest` | The hex SHA-256 of the full key, as `Sha256Digest` writes it. Unique. A check rejects any text other than 64 lowercase hex characters |
| `display_prefix` | The prefix and the first 4 characters of the secret, such as `ak_live_3f9c` |
| `environment` | `live` or `test` |
| `revoked_at` | The adapter sets it once and never clears it, so a revoked key never becomes valid again. The table does not enforce this. The row stays |

The partial index `api_keys_active_by_account` on `account_id` holds the rows where `revoked_at` is
null. It finds the active keys of one account.

### `access.api_usage`

One row per account, channel, and UTC day. `calls` counts the calls of the day. `minute_start` and
`minute_calls` count the calls of the current minute. Neither count can be negative. A new day is
a new row, so no job resets a count. The primary key is `(account_id, channel, day)`. The table has
no foreign key.

#### Retention

The table keeps each row for 400 days after its UTC day
([ADR 0117](../../../docs/adr/0117-usage-rows-stay-400-days.md)). The migration
`20261208225401_schedule_api_usage_retention.sql` enables `pg_cron` and schedules the job
`delete-expired-api-usage` at 03:00 UTC each day
([ADR 0118](../../../docs/adr/0118-pg-cron-deletes-expired-usage-rows.md)).

The job calls `access.delete_expired_api_usage()`. The function deletes the rows of both
usage tables whose `day` lies more than 400 days before the current UTC day. The row of 400 days ago
stays. Only `postgres` can run the function. The Postgres tests of `PgQuotaStore` and
`PgSourceUsageStore` call it inside one transaction, so `now()` gives the same day to the insert and
to the delete.

### `access.api_usage_by_source`

One row per account, call source, and UTC day, for the account area. No limit reads the table. A call
source is an API key, or all connected apps of the account together. `key_id` is null for the connected
apps. The unique constraint on `(account_id, day, key_id)` treats two nulls as equal, so the
connected apps have one row per day. The table has no foreign key.

- `calls` is the sum of the weights of the allowed calls.
- `day_rejected` is the number of calls that the daily limit rejected.
- `minute_rejected` is the number of calls that the per-minute limit rejected.

The table holds no calls of the website. It keeps each row as long as `access.api_usage` does, and
the same daily job deletes the older rows.

### The Data API

The Supabase Data API serves only the schemas in `[api] schemas` of `supabase/config.toml`:
`public` and `graphql_public`. A request for the schema `access` fails with every key:

```json
{"code":"PGRST106","details":null,"hint":"Only the following schemas are exposed: public, graphql_public","message":"Invalid schema: access"}
```

The job `migrations` sends this request with the key of `anon` on every pull request. It also
checks that `anon` and `authenticated` have no `USAGE` on the schema. The
revokes of the migrations keep the tables closed to both roles even if `[api] schemas` lists
`access`.
