# ADR 0076: `tokio-postgres` With Unnamed Statements Through the Transaction Pooler

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-01 ([STA-565 comment `44a1504b`](https://linear.app/state-machine/issue/STA-565#comment-44a1504b), accessed 2026-12-01) |
| Date | 2026-12-01 |
| Deciders | The project lead |
| Ticket | [STA-565](https://linear.app/state-machine/issue/STA-565) |

## Context

`storage-postgres` ([ADR 0005](0005-storage-ports-crate.md)) needs a Postgres client. The client
binds every Postgres adapter: the access adapters of STA-579 and STA-580, and the load step of
[ADR 0001](0001-mvp-database.md), Amendment 1. A switch later rewrites every statement of every
adapter.

The API runs on Cloud Run. Each instance holds its own pool, and the number of instances follows
the load. Supabase offers three paths to the database:

| Path | Port | Holds a server connection | Prepared statements |
| ---- | ---- | ------------------------- | ------------------- |
| Direct connection | 5432 | For the whole client connection | Yes |
| Shared pooler (Supavisor), session mode | 5432 | For the whole client connection | Yes |
| Shared pooler (Supavisor), transaction mode | 6543 | For one transaction | No |

On Supabase Small, Postgres takes 90 direct connections, and the shared pooler takes 400 clients
(STA-319 findings, from the Supabase page "Compute and disk", read on 2026-10-27). Each instance
holds its pool for as long as it runs. So the transaction mode is the path that lets the
instances grow past the direct connections.

Supabase says: "The shared pooler doesn't support prepared statements in transaction mode"
([Connect to your database](https://supabase.com/docs/guides/database/connecting-to-postgres),
accessed 2026-12-01). The dedicated pooler, a PgBouncer on Pro, supports them, but it is IPv6
unless the project buys the IPv4 add-on (same page).

Terms:

- **Named statement**: a statement that the client parses once under a name, such as `sqlx_s_1`,
  and runs again by that name. It lives on one server connection.
- **Unnamed statement**: a statement without a name. Postgres keeps only the last one per server
  connection.
- **One round trip**: the client sends parse, bind, and execute, then one sync, so the server
  handles the statement before the pooler can switch the server connection.

## Decision

1. **`storage-postgres` uses `tokio-postgres`.** The pool is `deadpool-postgres`. TLS goes through
   `tokio-postgres-rustls`.
2. **Every statement runs as an unnamed statement in one round trip**, through
   `query_typed`, with the type of each parameter. `storage-postgres` gives the adapters no method
   that prepares a named statement.
3. **The services connect through the shared pooler in transaction mode**, port 6543. The
   Postgres tests of CI run through the local Supavisor in transaction mode, so a named statement
   fails in CI as it fails in production.
4. **A statement that needs session state runs inside a transaction,** with `SET LOCAL` in place
   of `SET`. A statement that needs neither session state nor atomicity with another statement
   runs on its own, outside a transaction.

## Options Considered

Measured on 2026-12-01 on the local Supabase stack: Supabase CLI 3.4.0, Postgres 17.12
(`public.ecr.aws/supabase/postgres:17.12.0.002`), and Supavisor 2.10.1
(`public.ecr.aws/supabase/supavisor:2.10.1`). Each run used a pool of 10 connections, 10 tasks,
and 100 iterations per task, on a new pooler and database. The tests:

- **(a)** two queries with one parameter each, `SELECT $1::int8 + 1` and `SELECT $1::text || 'x'`,
  2,000 calls.
- **(b)** one transaction with an `INSERT` and an `UPDATE`, 1,000 calls.
- **(c)** the quota statement of the access control design (`INSERT … ON CONFLICT … DO UPDATE …
  RETURNING`), 1,000 calls for one account.

Errors out of all calls, through the transaction pooler:

| Client and setting | (a) | (b) | (c) | First error |
| ------------------ | --- | --- | --- | ----------- |
| `sqlx` 0.9.1, default (named, cached) | 1,131 of 2,000 | 734 of 1,000 | 494 of 1,000 | `prepared statement "sqlx_s_1" already exists` |
| `sqlx` 0.9.1, `persistent(false)` | 863 of 2,000 | 0 | 0 | `insufficient data left in message` |
| `sqlx` 0.9.1, `statement_cache_capacity(0)` | 824 of 2,000 | 0 | 0 | `insufficient data left in message` |
| `tokio-postgres` 0.7.18, `query` (named) | 1,720 of 2,000 | 0 | 797 of 1,000 | `prepared statement "s6" does not exist` |
| **`tokio-postgres` 0.7.18, `query_typed` (unnamed, one round trip)** | **0** | **0** | **0** | none |

Through the direct port and through the session pooler, every row had 0 errors. Both clients
returned the SQLSTATE of each error on every path: `23505` for a duplicate key, `23514` for a
failed check, and `40001` for a serialization failure.

- The named rows fail because the pooler hands the next statement to another server connection.
  That connection lacks the name, or holds the same name from another client.
- The unnamed rows of `sqlx` fail in (a) only. `sqlx` parses in one exchange and binds in a second
  one. Between the two, the pooler can switch the server connection. The error shows that the
  bind of one query met the unnamed statement of another query. (b) passes because a transaction
  keeps one server connection. (c) passes because every task sent the same statement.

Build facts, measured on 2026-12-01 in two prototype crates with 6 cores:

| Prototype | Packages (`cargo tree -e normal --prefix none \| sort -u \| wc -l`) | Clean debug build | `openssl-sys` or `native-tls` |
| --------- | ----------------------------------------------------------------- | ----------------- | ----------------------------- |
| `sqlx` 0.9.1 with `tls-rustls-ring-webpki` | 130 | 30.4 s | None |
| `tokio-postgres` 0.7.18, `deadpool-postgres` 0.14.2, `tokio-postgres-rustls` 0.14.0 | 88 | 37.7 s | None |

The `tokio-postgres` build includes `aws-lc-sys`. The workspace already builds it for
`jsonwebtoken` (`Cargo.lock` on `main` at `9ae8add0`), so the build of the workspace does not pay
it twice.

| Option | Works through the transaction pooler | Extra round trips per statement | Compile-time checked SQL |
| ------ | ------------------------------------ | ------------------------------- | ------------------------ |
| **A (chosen): `tokio-postgres`, `query_typed`** | Yes, all three tests | None outside a transaction | No |
| B: `sqlx`, each statement in its own transaction | Yes, (b) and (c) | `BEGIN` and `COMMIT` | Yes, with `query!` and a database or offline data at build time |
| C: `sqlx` through the session pooler or a direct connection | Not used | None | Yes |
| D: `sqlx` through the dedicated pooler (PgBouncer) | Not measured | None | Yes |

- A passes every test on every path. A statement outside a transaction takes one round trip.
- B passes only inside a transaction, so it adds `BEGIN` and `COMMIT` to every statement,
  including the quota count of every `/v1` call. A statement that a developer runs outside a
  transaction still fails, and the compiler does not catch it.
- C holds one server connection per client connection, so the instances share 90 connections on
  Small.
- D needs IPv6 from Cloud Run, or the IPv4 add-on. Neither is checked.

## Consequences

- The SQL of an adapter is not checked at compile time. The Postgres tests of each adapter check
  it against the local stack.
- Each statement names the type of each parameter, such as `Type::UUID` or `Type::INT4`.
- Session state does not survive between transactions: no `SET` outside a transaction, no session
  advisory lock, no `LISTEN`.
- The quota count runs as one statement outside a transaction. If the load test of STA-319 turns
  on `synchronous_commit = off` for it, the count needs a transaction for the `SET LOCAL`, and it
  pays `BEGIN` and `COMMIT`, as B does.
- The decision covers the API. The load step of ADR 0001 writes with `COPY` in one transaction.
  Whether `COPY` runs through the transaction pooler is not measured. The load ticket measures it,
  and it can use the session pooler instead.
- The `sec` design of the Load stage names the pool of `storage-postgres`, not `sqlx::PgPool`.

## Open Questions

- The version of Supavisor that hosted Supabase runs. The local stack runs 2.10.1. If a later
  version supports named statements in transaction mode, Decision 2 still works.
- If Cloud Run reaches IPv6, or the project buys the IPv4 add-on, option D opens. The lead decides
  then whether compile-time checked SQL is worth a switch.

## Sources

- The raw output of each run and of the build facts, in
  ([STA-565 comment `03fa7b44`](https://linear.app/state-machine/issue/STA-565#comment-03fa7b44),
  accessed 2026-12-01).
- `docker ps` on the local stack, 2026-12-01: `supabase_pooler_arkad` runs
  `public.ecr.aws/supabase/supavisor:2.10.1`. Host port 54329 maps to 6543 when `pool_mode` is
  `transaction`, and to 5432 when it is `session`.
- ([Connect to your database](https://supabase.com/docs/guides/database/connecting-to-postgres),
  accessed 2026-12-01), the shared pooler, the dedicated pooler, and IPv4.
- ([Disabling prepared statements](https://supabase.com/docs/guides/troubleshooting/disabling-prepared-statements-qL8lEL),
  accessed 2026-12-01).
- [STA-319](https://linear.app/state-machine/issue/STA-319) findings, "Can Supabase Small Hold the
  Quota Writes?", accessed 2026-12-01: the connection limits of Small.
- `Cargo.lock` on `main` at `9ae8add0`: `aws-lc-sys` is in the workspace.
