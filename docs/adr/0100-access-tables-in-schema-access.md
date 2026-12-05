# ADR 0100: The Access Tables Live in the Schema `access`

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner of STA-575 on 2026-12-04 ([STA-575 comment `a2dad38a`](https://linear.app/state-machine/issue/STA-575#comment-a2dad38a), accessed 2026-12-04). The second developer of the Supabase database can still object |
| Date | 2026-12-03 |
| Deciders | The owner of STA-575, with the second developer of the Supabase database |
| Ticket | [STA-575](https://linear.app/state-machine/issue/STA-575), accessed 2026-12-03 |

## Context

STA-575 adds the first tables of the database: `api_keys` and `api_usage`. They hold the digests
of the API keys and the call counts of each account. Only the `api` binary reads and writes them.
The Postgres adapters of STA-579 and STA-580 name the schema in their SQL.

Facts on `main` at `9db5b9f2`, read on 2026-12-03:

- `[api] schemas` of `supabase/config.toml` lists `public` and `graphql_public`. The Supabase Data
  API serves only these schemas.
- The local stack holds default privileges for the schemas `public` and `storage`. They grant every
  new table to `anon`, `authenticated`, and `service_role`. A new schema gets no such default.
- [ADR 0001](0001-mvp-database.md) puts the graph tier and the fact tier in a schema that the Data
  API does not expose.
- [ADR 0077](0077-migrations-through-the-supabase-cli.md) leaves the name of the schema open.

The choice binds every migration and every adapter that touches the access tables. A rename later
needs a migration and a change to the SQL of each adapter.

## Decision

1. **The access tables live in the schema `access`.** The name covers the domain of the tables:
   API keys, plans, and quotas. A later access table, such as a table of subscriptions for the
   plan of an account, goes into the same schema.
2. **`[api] schemas` does not list `access`.** The Data API refuses a request for the schema.

## Options Considered

Checked on 2026-12-03 on a fresh local stack with Supabase CLI 3.2.0 and the migrations of
STA-575.

| Option | Data API serves the tables | New tables granted to the roles of the Data API | Name says what the tables hold |
| ------ | -------------------------- | ----------------------------------------------- | ------------------------------ |
| **A (chosen): a schema `access`** | No: `PGRST106` for the keys of `anon`, `service_role`, and the publishable key | No | Yes |
| B: the schema `public` | Yes, to every role with a grant | Yes, by the default privileges | No |
| C: a schema per table, such as `api_keys` | No | No | Yes, but each new table adds a schema |

- A keeps the digests away from the Data API, and needs no grant to stay closed.
- B exposes each new table to `anon` at once. Row Level Security would then be the only guard.
- C gives the adapters one schema per table, with no gain over A.

## Consequences

- STA-579 and STA-580 write their SQL against `access.api_keys` and `access.api_usage`.
- A change to `[api] schemas` that adds `access` opens the schema to the Data API. A review of that
  change must check the grants of the schema first.
- The data tiers of ADR 0001 get a schema of their own. This ADR does not name it.
- The decision does not cover the grants of the schema. The migration of the schema sets them.

## Open Questions

- The second developer of the Supabase database has not answered. An objection reopens the
  decision before STA-579 or STA-580 merges.

## Sources

- `supabase/config.toml` on `main` at `9db5b9f2`, read on 2026-12-03.
- `SELECT * FROM pg_default_acl` on the local stack, run on 2026-12-03 with the CLI 3.2.0.
- `curl -H 'Accept-Profile: access' http://127.0.0.1:54321/rest/v1/api_keys` with the keys of
  `anon` and `service_role` and the publishable key, run on 2026-12-03 on a fresh local stack. Each
  answered `406` with the code `PGRST106` and the message `Invalid schema: access`. A request for
  `/rest/v1/` in the schema `public`, with the key of `anon`, answered `200`.
- [STA-575 comment `2c54fba0`](https://linear.app/state-machine/issue/STA-575#comment-2c54fba0),
  accessed 2026-12-03: the owner of STA-575 chose `access` on 2026-12-03.
