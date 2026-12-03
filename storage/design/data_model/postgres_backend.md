# The Postgres Backend: The Client in `storage` and Its Adapters

## Purpose

This note describes how the Postgres backend works: what the Postgres client in `storage` gives an
adapter, how an adapter in another crate uses it, how a database error becomes a storage error, and
how migrations and tests reach a database. The ADRs below hold the decisions and their reasons.

Status: no Postgres code exists yet. The first Postgres adapter ticket, STA-579 or STA-580,
adds the client to `storage` by this note.

| Decision | Record |
| -------- | ------ |
| The Postgres client sits in `storage`, behind the feature `postgres`. Only `main` and the adapter modules of a crate name it | [ADR 0096](../../../docs/adr/0096-database-backends-in-storage-behind-a-feature.md) |
| Every storage error is a value type, in `ReadError`, `WriteError`, and `BackendError` | [ADR 0006](../../../docs/adr/0006-storage-error-hierarchy.md) |
| A port with one user lives in that crate, with its Postgres adapter and its SQL | [ADR 0075](../../../docs/adr/0075-ports-with-one-user-live-in-that-crate.md) |
| The client is `tokio-postgres` with unnamed statements, through the transaction pooler | [ADR 0076](../../../docs/adr/0076-tokio-postgres-with-unnamed-statements.md) |
| Migrations live in `supabase/migrations/`, and the Supabase CLI applies them | [ADR 0077](../../../docs/adr/0077-migrations-through-the-supabase-cli.md) |

## Reading Guide

| Section | Content |
| ------- | ------- |
| [Crates](#crates) | Which crate depends on which |
| [The Client](#the-client) | The pool, the statement methods, and the transaction |
| [Error Mapping](#error-mapping) | From a SQLSTATE to a storage error |
| [An Adapter in `api`](#an-adapter-in-api) | How the access adapters use the client |
| [Migrations and Tests](#migrations-and-tests) | How a laptop and CI reach a migrated database |
| [Schema of the Access Tables](#schema-of-the-access-tables) | The proposed name, and the check of the Data API |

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
| Laptop | `supabase start` applies every migration. `supabase migration up --local` applies a new one |
| CI | A job installs the Supabase CLI, starts the database and the pooler, and runs the Postgres tests |
| Hosted project | A CD step runs `supabase db push`. No ticket owns it yet |

The local pooler is Supavisor, the same pooler as the shared pooler of hosted Supabase. The tests
run through it in transaction mode, so a named statement fails in a test as it fails in production.
The local stack needs `[db.pooler] enabled = true` and `pool_mode = "transaction"` in
`supabase/config.toml`. The ticket that adds the client to `storage` turns them on.

| Path | Local URL |
| ---- | --------- |
| Pooler, transaction mode | `postgres://postgres.pooler-dev:postgres@127.0.0.1:54329/postgres` |
| Direct | `postgres://postgres:postgres@127.0.0.1:54322/postgres` |

The local user of the pooler names the tenant `pooler-dev` of the local stack. A hosted project
uses `postgres.<project-ref>` and port 6543.

## Schema of the Access Tables

Proposed name: `access`. It names the domain of the tables: API keys, plans, and quotas. The
data tiers of [ADR 0001](../../../docs/adr/0001-mvp-database.md) get a schema of their own.

The name is open. The other developer shares the database, so both developers decide it.

The Supabase Data API serves only the schemas in `[api] schemas` of `supabase/config.toml`:
`public` and `graphql_public`. A check on the local stack on 2026-12-01 granted `SELECT` on a table
in `access` to `anon`, `authenticated`, and `service_role`. A request with
`Accept-Profile: access` still failed, with the key of `anon` and with the key of `service_role`:

```json
{"code":"PGRST106","details":null,"hint":"Only the following schemas are exposed: public, graphql_public","message":"Invalid schema: access"}
```

A table in `public` answered `200` in the same check. So a schema stays hidden while
`[api] schemas` does not list it.
