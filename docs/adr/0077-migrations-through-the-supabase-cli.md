# ADR 0077: Migrations Live in `supabase/migrations/` and the Supabase CLI Applies Them

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-01 ([STA-565 comment `cbd1e3a9`](https://linear.app/state-machine/issue/STA-565#comment-cbd1e3a9), accessed 2026-12-01) |
| Date | 2026-12-01 |
| Deciders | The project lead |
| Ticket | [STA-565](https://linear.app/state-machine/issue/STA-565) |

## Context

STA-575 adds the first tables, `api_keys` and `api_usage`. The load step of
[ADR 0001](0001-mvp-database.md) adds the tables of the graph tier and the fact tier later. Every
table needs a migration that runs the same way on a laptop, in CI, and on the hosted projects.

Facts on `main` at `9ae8add0`, read on 2026-12-01:

- `supabase/config.toml` configures the local stack of the Supabase CLI. Its `[db.migrations]`
  table is on, with no schema files.
- The repository has no `supabase/migrations/` folder and no migration.
- `.github/workflows/ci.yaml` starts no database. Its integration tests run
  `cargo test --test '*'`.

The choice binds every ticket that adds a table, and the CD step that changes the hosted
databases. A switch later moves every migration and its history to another tool.

## Decision

1. **Migrations live in `supabase/migrations/`,** one SQL file per migration, named
   `<timestamp>_<name>.sql`. `supabase migration new <name>` creates the file.
2. **The Supabase CLI applies them.** On a laptop, `supabase start` applies every migration, and
   `supabase migration up --local` applies the new ones. `supabase db reset` runs all of them again
   on an empty database.
3. **CI applies them the same way.** A CI job installs the Supabase CLI, starts the database and
   the pooler of the local stack, which applies the migrations, and runs the Postgres tests
   against it.
4. **No binary runs a migration.** A service starts against a database that the CLI already
   migrated.

## Amendment 1: CD Runs the Migrations Before the Deploy

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The owner, in the chat: CD reads the password from Secret Manager. The agent of [STA-327](https://linear.app/state-machine/issue/STA-327) (accessed 2026-12-26), within its task: the place of the job and the connection |

**Reason.** "Open Questions" leaves open which ticket adds `supabase db push` to CD, and when it runs.
STA-327 adds it. The service `api` started in development on 2026-12-26 and needs the tables.

**Decision.**

1. **The migrations run before the apply,** as the job `migrate` of `deploy-tofu.yml`, between the plan
   and the apply. A failed migration stops the apply, and the old revision keeps the traffic.
2. **Each migration works with the revision that runs before it.** That revision serves requests until
   the apply ends, and after a rollback.
3. **CD reads the password from the secret `api-database-url`,** as `deployer`. No GitHub secret holds
   it.
4. **The job connects in session mode,** on port 5432 of the shared pooler, and checks the certificate
   against the root certificate of `api`.

**Options.** Compared on 2026-12-26.

| Option | The new revision finds its tables | Two merges in a row | Copies of the password |
| ------ | --------------------------------- | ------------------- | ---------------------- |
| **A (chosen): a job between plan and apply, password from Secret Manager** | Yes | One at a time. The check of the plan job skips an older commit | One |
| B: a job after the apply | No, until the migration ends | As A | One |
| C: a job of `cd.yaml` next to the build | Yes | An older commit can run after a newer one, and its push fails | One |
| D: as A, with the password in a GitHub secret | Yes | As A | Two. A new password must reach both |

**Facts.** Checked on 2026-12-26 with Supabase CLI 3.2.0:

- On an empty `supabase/postgres:17.12.0.000`, the first push applied the 4 migrations of the commit
  `b7dc84bd`. The second push applied none and ended with exit code 0.
- A migration with a `CREATE TABLE` and a failing statement left no table and no row in the history.
  The push ended with exit code 1.
- If the history holds a version that the folder lacks, the push applies nothing and ends with exit
  code 1.
- A new file that sorts before the last applied migration made the push fail with exit code 1. After
  a rename with a newer timestamp, the push applied it.
- With `sslmode=verify-full`, the CLI reached the shared pooler of Zürich with
  `supabase_root_2021_ca.pem`, and failed with another root certificate.
- The pooler serves IPv4 on every plan. The direct connection of the Free plan has IPv6 only
  ([Connect to your database](https://supabase.com/docs/guides/database/connecting-to-postgres),
  accessed 2026-12-26).

**Consequences.**

- A change that breaks the running revision, such as a dropped column, takes two merges. The first
  merge stops the use, and the second one changes the table.
- A migration that ran stays in the folder, also after a revert. Without the file, each later deploy
  fails at the job `migrate`.
- Two pull requests can merge their migrations out of order. The older file then fails each deploy
  until a merge renames it. The flag `--include-all` applies it, but then the order in the database
  differs from the order of the files, which CI and a laptop use.
- If Supabase paused the project, each deploy fails at the job `migrate`, also a deploy that changes no
  table.
- A deploy of an older tag fails if the database holds a newer migration. No deploy of tags exists
  yet. The ticket that adds it, [STA-680](https://linear.app/state-machine/issue/STA-680) (accessed
  2026-12-26), must decide how a rollback passes this job.

## Options Considered

Measured on 2026-12-01 with Supabase CLI 3.4.0 on the local stack:

- `supabase start` printed `Applying migration 20261201000000_migration_check.sql...`. The table of
  the migration existed afterward, and `supabase_migrations.schema_migrations` held its version.
- On the running stack, `supabase migration up --local` printed
  `Applying migration 20261201000001_migration_check_two.sql...`, and the history held both
  versions.

| Option | Same tool on laptop, CI, and hosted | Second migration history in the database | Runs at the start of a service |
| ------ | ----------------------------------- | ---------------------------------------- | ------------------------------ |
| **A (chosen): `supabase/migrations/` through the Supabase CLI** | Yes | No | No |
| B: a Rust migration crate, such as `refinery`, embedded in the binary | Yes, if every binary embeds it | Yes, next to `supabase_migrations` | Yes |
| C: SQL that a person runs in the console of each project | No | No | No |

- A uses the tool that already runs the local stack. STA-586 plans the same tool to push
  `supabase/config.toml` from CD.
- B keeps a second history. A migration then needs the right tool on each path. Two services that
  start at once can race to migrate.
- C leaves no history in the database, so a laptop, CI, and each hosted project can hold other
  tables.

## Consequences

- A developer needs the Supabase CLI and Docker for the Postgres tests, as for the local stack
  today.
- CI gets a job with Docker. It runs the Postgres tests only.
- The hosted projects need a CD step that runs `supabase db push`. No ticket owns that step yet.
- The decision does not fix the schema of a table, or the name of the schema of the access tables.

## Open Questions

- Which ticket adds `supabase db push` to CD, and when it runs: before or after the deploy of the
  service.

## Sources

- `supabase/config.toml` and `.github/workflows/ci.yaml` on `main` at `9ae8add0`, read on
  2026-12-01.
- `npx supabase start`, `npx supabase migration up --local`, and
  `SELECT version FROM supabase_migrations.schema_migrations`, run on 2026-12-01 with the CLI
  3.4.0. ([STA-565 comment `03fa7b44`](https://linear.app/state-machine/issue/STA-565#comment-03fa7b44),
  accessed 2026-12-01) holds the raw output.
