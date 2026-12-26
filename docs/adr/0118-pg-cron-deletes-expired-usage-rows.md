# ADR 0118: A `pg_cron` Job Deletes the Expired Usage Rows

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner of STA-588 on 2026-12-09 ([STA-588 comment `3e2164d0`](https://linear.app/state-machine/issue/STA-588#comment-3e2164d0), accessed 2026-12-09) |
| Date | 2026-12-08 |
| Deciders | The owner of STA-588 |
| Ticket | [STA-588](https://linear.app/state-machine/issue/STA-588), accessed 2026-12-08 |

## Context

ADR 0117 keeps the rows of `access.api_usage` for 400 days. An **expired usage row** is a row
older than that. Something must delete the expired usage rows each day.

Facts on 2026-12-08:

- The hosted Supabase project lists the extension `pg_cron` 1.6.4, not yet enabled. The owner
  checked it in the dashboard ([STA-588 comment `e53ba8fd`](https://linear.app/state-machine/issue/STA-588#comment-e53ba8fd), accessed 2026-12-08).
- The local stack of the Supabase CLI 3.2.0 has `pg_cron` 1.6.4. A migration created the
  extension in `pg_catalog` and scheduled a job. `SHOW cron.timezone` printed `GMT`.
- Migrations live in `supabase/migrations/`, and the Supabase CLI applies them
  ([ADR 0077](0077-migrations-through-the-supabase-cli.md)).
- No service of the repository runs on a schedule against the database today.

The choice binds each later job that deletes or changes rows of the database on a schedule.

## Decision

1. **A `pg_cron` job inside Postgres deletes the expired usage rows once a day.** A migration
   creates the extension in `pg_catalog` and schedules the job.
2. **The job calls a SQL function, `access.delete_expired_api_usage`.** The function holds the
   delete, so a test calls it and needs no scheduler.

## Amendment 1: CD Creates the Job on the Hosted Project

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The agent of [STA-327](https://linear.app/state-machine/issue/STA-327) (accessed 2026-12-26), within its task |

**Reason.** This ADR says that no CD step runs `supabase db push`, so the hosted project has no job.
[ADR 0077](0077-migrations-through-the-supabase-cli.md), Amendment 1, adds that step.

**Decision.** The migration of this ADR reaches the project of development with the first deploy that
has the job `migrate`. The decision of this ADR stays.

**Consequences.** From that deploy on, the project of development deletes its expired usage rows each
day. Production has no such job until a deploy migrates it.

## Options Considered

| Option | New service or secret | Schedule in a migration | Runs on the local stack |
| ------ | --------------------- | ----------------------- | ----------------------- |
| **A (chosen): `pg_cron` job** | No | Yes | Yes |
| B: Cloud Scheduler and a job on Cloud Run | A job, its image, and the database URL as a secret | No, it lives in OpenTofu | No |
| C: Scheduled GitHub Actions workflow | The database URL of production as a GitHub secret | No | No |
| D: The API deletes old rows when it counts a call | No | No | Yes |

- A runs where the data is, and the migration history holds the schedule.
- B adds a deployment and a secret for one `DELETE`.
- C gives the production database URL to GitHub. GitHub can delay or drop a scheduled run.
- D adds work to the path of each counted call.

## Consequences

- Each environment that applies the migrations runs the job, the local stack included.
- `cron.job_run_details` records each run. No alert fires on a failed run.
- The delete reads every row of `access.api_usage`, because no index leads with `day`. The table
  holds at most 802 rows per account: 401 days on two channels.
- The decision does not cover the retention. ADR 0117 holds that number.

## Open Questions

- No CD step runs `supabase db push` yet (ADR 0077). Until one does, the hosted project has no job.

## Sources

- [STA-588 comment `e53ba8fd`](https://linear.app/state-machine/issue/STA-588#comment-e53ba8fd),
  accessed 2026-12-08.
- `docker exec supabase_db_arkad psql -U postgres -c "SELECT * FROM cron.job"` and
  `SHOW cron.timezone` on the local stack of the Supabase CLI 3.2.0, run on 2026-12-08.
- [ADR 0077](0077-migrations-through-the-supabase-cli.md).
