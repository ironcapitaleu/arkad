# ADR 0099: One Trigger Starts a Workflow That Runs the Whole Daily Run

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-03 ([STA-675 comment `462e33f7`](https://linear.app/state-machine/issue/STA-675#comment-462e33f7), accessed 2026-12-03) |
| Date | 2026-12-03 |
| Deciders | The owner |
| Ticket | [STA-675](https://linear.app/state-machine/issue/STA-675), accessed 2026-12-03 |

## Context

The daily run has two parts. The Cloud Run job `daily-filings` writes the filings of the last days
to the raw store. Then the workflow `silver-daily` transforms them and runs the series step.
`silver-daily` must start only after `daily-filings` ends. Otherwise the transform reads a day that
the extract has not finished.

`daily-filings` runs at 07:13 UTC with `ARKAD_FROM=yesterday-3`. Its task timeout is 30 minutes,
and it has 2 attempts. So an execution ends within about 60 minutes. The job fails at startup
without `ARKAD_FROM`.

The choice binds the OpenTofu module, the files of `deploy/workflows/`, the account of Cloud
Scheduler, and each later alert on the daily run.

## Decision

1. **One Cloud Scheduler job starts the workflow `daily-run` once a day at 07:13 UTC.** `daily-run`
   runs the job `daily-filings` with `ARKAD_FROM=yesterday-3`, waits for its end, and then starts
   `silver-daily` with its default window.
2. **A failed `daily-filings` fails `daily-run` before `silver-daily` starts.** A person reruns the
   missing dates with the job `daily-filings`, and then a lookback run of `silver-daily`.
3. **The time is a constant of the module, not a variable.** Both environments run at the same
   time, so no value differs between them.

## Options Considered

| Option | Triggers | New workflow | `silver-daily` after a failed or slow `daily-filings` |
| ------ | -------- | ------------ | ----------------------------------------------------- |
| **A (chosen): one trigger, workflow `daily-run`** | 1 | Yes, about 50 lines | Does not start |
| B: two triggers, 07:13 UTC and 08:43 UTC | 2 | No | Starts anyway, on a day that can be partial |

- A orders the two parts by their result, not by the clock. A slow day of the SEC cannot make
  `silver-daily` read a partial day.
- B needs a margin that covers the worst case of `daily-filings`: 2 attempts of 30 minutes, plus
  the start of each attempt. Each change of the job terms changes the margin.
- B starts `silver-daily` after a failed extract. The transform then reads a day with some filings
  missing.

## Consequences

- `deploy/workflows/` holds a fourth workflow, `daily-run`. It runs as the same account as the
  other three.
- The account of Cloud Scheduler needs only `roles/workflows.invoker`. It runs no job.
- The execution of `daily-run` shows both parts of a day in one place.
- An alert on the daily run watches `daily-run`. An alert on `daily-filings` alone still works,
  because the job execution exists as before.

## Open Questions

- A production project with the same `sec_user_agent` runs at the same time as development. If the
  two runs together pass the rate limit of the SEC, the time becomes a variable of the module.

## Sources

- [STA-675](https://linear.app/state-machine/issue/STA-675), Definition of Done, accessed
  2026-12-03: the schedule starts `daily_filings`, then `silver-daily`, at the time of the design of
  the ingestion paths, 07:13 UTC. `git log -S '07:13 UTC' -- sec/design/pipeline/ingestion_paths.md`
  names commit `c2967c7` of 2026-12-01.
- `sec/src/bin/shared/run_dates.rs` on `main` at commit `e5eb7d9`: the scheduled run sets
  `ARKAD_FROM=yesterday-3`.
- `deploy/tofu/locals.tf` on `main` at commit `e5eb7d9`: the task timeout `1800s` and 2 attempts of
  `daily-filings`.
- The choice of the owner in the session of 2026-12-03, through a form: "One trigger".
