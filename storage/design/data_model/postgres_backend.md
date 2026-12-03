# The Postgres Backend: The Client in `storage` and Its Adapters

## Purpose

This note describes how the Postgres backend works: what the Postgres client in `storage` gives an
adapter, how an adapter in another crate uses it, how a database error becomes a storage error, and
how migrations and tests reach a database. The ADRs below hold the decisions and their reasons.

Status: `supabase/migrations/` holds the migrations of the access tables. `storage` holds no
Postgres client. This note describes the client that the first Postgres adapter adds.

| Decision | Record |
| -------- | ------ |
| The Postgres client sits in `storage`, behind the feature `postgres`. Only `main` and the adapter modules of a crate name it | [ADR 0096](../../../docs/adr/0096-database-backends-in-storage-behind-a-feature.md) |
| Every storage error is a value type, in `ReadError`, `WriteError`, and `BackendError` | [ADR 0006](../../../docs/adr/0006-storage-error-hierarchy.md) |
| A port with one user lives in that crate, with its Postgres adapter and its SQL | [ADR 0075](../../../docs/adr/0075-ports-with-one-user-live-in-that-crate.md) |
| The client is `tokio-postgres` with unnamed statements, through the transaction pooler | [ADR 0076](../../../docs/adr/0076-tokio-postgres-with-unnamed-statements.md) |
| Migrations live in `supabase/migrations/`, and the Supabase CLI applies them | [ADR 0077](../../../docs/adr/0077-migrations-through-the-supabase-cli.md) |
| The access tables live in the schema `access`, which the Data API does not serve | [ADR 0100](../../../docs/adr/0100-access-tables-in-schema-access.md) |

## Reading Guide

| Section | Content |
| ------- | ------- |
| [Crates](#crates) | Which crate depends on which |
| [The Client](#the-client) | The pool, the statement methods, and the transaction |
| [Error Mapping](#error-mapping) | From a SQLSTATE to a storage error |
| [An Adapter in `api`](#an-adapter-in-api) | How the access adapters use the client |
| [Migrations and Tests](#migrations-and-tests) | How a laptop and CI reach a migrated database |
| [Schema of the Access Tables](#schema-of-the-access-tables) | The schema `access`, its two tables, and the check of the Data API |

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
of either crate.

| Item | What it does |
| ---- | ------------ |
| `PgConfig` | The URL and the size of the pool. `main` reads the URL from `DATABASE_URL` |
| `PgPool` | The pool, built once in `main` from a `PgConfig`. A clone shares the same connections |
| `PgClient` | One connection from the pool, back in the pool when it drops |
| `PgTransaction` | A transaction on one `PgClient`. `commit` ends it. A drop without `commit` rolls it back |

`PgClient` and `PgTransaction` offer the same statement methods: `query`, `query_one`,
`query_opt`, and `execute`. Each takes the SQL and a list of parameters, each with its Postgres
type, and runs the statement through `query_typed` of `tokio-postgres`. No method prepares a
statement.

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
| Any other error | Any other | `WriteError::Backend(FailedOperation)` | `ReadError::Backend(FailedOperation)` |

- The reason of each error reads `SQLSTATE <code>: <message>`, built from `DbError::code` and
  `DbError::message`. It never uses the `Display` of `tokio_postgres::Error`, because that prints
  the `detail` field. The `detail` field holds the values of the row, such as a key digest or an
  account ID.
- An empty result is no error. A read returns `Ok(None)`, as `ReadRepository::get` defines.
- The adapters run at `READ COMMITTED`, the default of Postgres. At that level Postgres raises no
  `40001`. A deadlock, `40P01`, stays a `FailedOperation`, and no caller retries it.
  The module `postgres` does not retry on its own.
- The SQLSTATE that Supavisor sends when it reaches its client limit is not measured. The first
  adapter ticket measures it and adds its row.

## An Adapter in `api`

The adapters live in `api`, next to their ports
([ADR 0075](../../../docs/adr/0075-ports-with-one-user-live-in-that-crate.md)). Each one holds a
`PgPool` and its SQL as constants.

| Adapter | Port | Statements |
| ------- | ---- | ---------- |
| `PgApiKeyRepository` | `ApiKeyRepository` | `get` by digest. `persist` takes `pg_advisory_xact_lock` on the account, counts the active keys, and inserts, in one `PgTransaction`. `list_by_account`. `revoke` |
| `PgQuotaStore` | `QuotaStore` | `consume` runs the quota statement of the access control design. On a rejection, it reads the row to fill the `RateLimit` headers |
| `PgAccountPlanRepository` | `AccountPlanRepository` | `get` by account. An account without a subscription row is on `Free` |

At `READ COMMITTED`, two transactions do not see each other's uncommitted rows. So without the
lock, two calls of `persist` at once both count one key below the limit, and both insert. The lock
makes the second call wait for the first.

- The lock runs as its own statement, before the count. Postgres takes the snapshot of a statement
  when the statement starts. So a count in the same statement as the lock does not see the row that
  the first call committed during the wait. The count and the insert can share one statement.
- The lock takes two `int4` keys: a constant of `PgApiKeyRepository`, and `hashtext` of the
  account ID, as in `pg_advisory_xact_lock(<constant>, hashtext($1::text))`. The constant keeps the
  lock apart from other advisory locks in the shared database. A hash collision only makes two
  accounts wait on each other.
- The Postgres tests of `PgApiKeyRepository` run two calls at once at the limit.

`main` builds one `PgPool` and passes it to each adapter. The middleware and the handlers hold the
adapters as ports, so their tests keep using the fakes.

The contract checks of each port run against the adapter too. A Postgres test of an adapter
starts from an empty table, calls the shared check with the adapter, and needs `DATABASE_URL`.

## Migrations and Tests

Each table comes from a migration in `supabase/migrations/`
([ADR 0077](../../../docs/adr/0077-migrations-through-the-supabase-cli.md)).

| Where | How the database gets its tables |
| ----- | -------------------------------- |
| Laptop | `supabase start` applies every migration. `supabase migration up` applies a new one |
| CI | The job `migrations` of `.github/workflows/ci.yaml` installs the Supabase CLI and starts the database, Auth, PostgREST, and Kong. The start applies every migration. The job then checks that a rerun applies nothing, and that the Data API refuses the schema `access` |
| Hosted project | A CD step runs `supabase db push`. No ticket owns it yet |

The local pooler is Supavisor, the same pooler as the shared pooler of hosted Supabase. The tests
run through it in transaction mode, so a named statement fails in a test as it fails in production.
The local stack needs `[db.pooler] enabled = true` and `pool_mode = "transaction"` in
`supabase/config.toml`. Both are off while no test needs the pooler.

| Path | Local URL |
| ---- | --------- |
| Pooler, transaction mode | `postgres://postgres.pooler-dev:postgres@127.0.0.1:54329/postgres` |
| Direct | `postgres://postgres:postgres@127.0.0.1:54322/postgres` |

The local user of the pooler names the tenant `pooler-dev` of the local stack. A hosted project
uses `postgres.<project-ref>` and port 6543.

## Schema of the Access Tables

The access tables live in the schema `access`
([ADR 0100](../../../docs/adr/0100-access-tables-in-schema-access.md)). Each object has its own
migration in `supabase/migrations/`:

| Migration | Creates |
| --------- | ------- |
| `20261203224524_create_access_schema.sql` | The schema `access`. It revokes every right on the schema from `anon` and `authenticated` |
| `20261203224526_create_api_keys.sql` | `access.api_keys` and its index. It revokes every right on the table from `anon` and `authenticated` |
| `20261203224529_create_api_usage.sql` | `access.api_usage`. It revokes every right on the table from `anon` and `authenticated` |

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
