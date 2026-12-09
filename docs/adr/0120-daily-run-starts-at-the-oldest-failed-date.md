# ADR 0120: The Daily Run Starts at the Oldest Date With a Failure

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-09 ([STA-818 comment `80de05e5`](https://linear.app/state-machine/issue/STA-818), accessed 2026-12-09). Amendment 1 accepted by the owner on 2026-12-09 ([STA-818 comment `9e50b558`](https://linear.app/state-machine/issue/STA-818), accessed 2026-12-09) |
| Date | 2026-12-09 |
| Deciders | The owner |
| Ticket | [STA-818](https://linear.app/state-machine/issue/STA-818), accessed 2026-12-09 |

## Context

The catch-up of `backfill` runs the dates from 7 days before the cut-over date to yesterday. The
`daily_filings` binary runs once a day from `yesterday-3` to yesterday (`ARKAD_FROM=yesterday-3`
in the workflow `daily-run`).

A failed filing is a filing whose machine still fails after its retry. A failed date is a date
with a failed filing or `submissions` file, or a detection that failed and is not pending. Today
each binary exits with 1 on a failure. Cloud Run then runs the whole task again (`maxRetries: 1`).

In the Cloud Run execution `backfill-lqcn4` of 2026-12-03, 3 filings answered 504 twice. The task
exited with 1, and the second attempt took 17.5 minutes, which also reread all 80 Notes files. The
3 filings were filed on 2026-10-29, 2026-11-12, and 2026-11-13. The catch-up ended on 2026-12-02.
So no daily run reads those dates.

The owner decided on 2026-12-09
([STA-689 comment `1e042ede`](https://linear.app/state-machine/issue/STA-689), accessed
2026-12-09): the catch-up exits cleanly on a failed filing, and the next daily run fetches it. The
daily run starts at the oldest failed date instead of `yesterday-3`, then clears the list.

## Decision

1. **The raw store keeps one list of failed dates** at the key `sec/failed-dates.json`, a JSON
   array of dates in ISO form. A missing list reads as empty.
2. **The `daily_filings` binary starts at the oldest listed date** if that date comes before
   `ARKAD_FROM`. It runs every date from there to `ARKAD_TO`, one after another.
3. **After the run, the list holds the failed dates of the run** and each listed date outside the
   dates of the run. A listed date whose filings all stored leaves the list.
4. **A listed date more than 60 days before `as_of` leaves the list** with an `error` log that
   names the date and the command to fetch it. A failure that repeats every day keeps its date in
   the list. Without the limit, each daily run starts at that date and runs one day longer.
5. **A failed write of the list makes the run exit with 1**, so Cloud Run runs it again. A failed
   read, or a list that is not a JSON array of dates, stops the run at startup.
6. **The list comes before the exit code change.** [STA-819](https://linear.app/state-machine/issue/STA-819)
   makes the catch-up write the list and exit 0. It merges after this decision, so no catch-up
   exits 0 before a daily run reads the list.

## Amendment 1: A Failure on an Extended Date Does Not Fail the Run

Date: 2026-12-09.

**Reason.** The workflow `daily-run` stops when the job `daily-filings` fails. A filing that fails
on every attempt keeps its date in the list. Under item 2 and the exit code rule, every daily run
then reads that date, fails on it again, and exits with 1. The workflow then skips silver, gold,
and the export every day, until the date is 60 days old. The review of
[ironcapitaleu/arkad#901](https://github.com/ironcapitaleu/arkad/pull/901) (accessed 2026-12-09)
found this. The owner chose on 2026-12-09 to fail the run only for its own window.

**Decision.** The window of a run is its dates from `ARKAD_FROM` to `ARKAD_TO`, before the
extension of item 2. A failure on a date before the window enters the list as in item 3. It does
not set the error exit code. A failure in the window sets it, as before.

**Consequences.**

- A filing that fails on every attempt stops the daily workflow for at most 4 runs, as before this
  ADR.
- A failure on an extended date shows only in the `error` log of its machine and in the list. When
  the date leaves the list after 60 days, the `error` log of item 4 names it.

## Options Considered

The owner chose on 2026-12-09 between three options.

| Option | A failed filing on an old date | Cost of a failure |
| ------ | ------------------------------ | ----------------- |
| **Daily run from the oldest failed date (chosen)** | The next daily run fetches it | A longer daily run, once |
| Exit 0 and log only | Stays missing until a person reruns the date | None in the run |
| Exit 1, as before | The Cloud Run retry fetches it, if the SEC answers by then | The whole task again: 17.5 minutes in `backfill-lqcn4` |

- The chosen option fetches the filing without a person and without a second attempt of the task.
- Logging only leaves a gap in the raw store that no run closes.
- Exit 1 repeats the Notes step and every skip check of the catch-up for a few filings.

The daily run starts at the oldest date and does not read only the listed dates. The skip check
makes each stored filing cost a store read and no SEC request. The catch-up of `backfill-lqcn4`
checked 5,045 stored filings in 412 s with 8 machines, on 2 CPU and 8 GiB. The job
`daily-filings` runs on 1 CPU and 1 GiB, and it downloads one daily index per date where the
catch-up reads one full index per quarter. So its rate can be 2 times slower or more. The limit of
60 days keeps the run below the 30-minute timeout of the job by that rate, with this margin
unmeasured.

## Consequences

- The daily run after a failure reads more dates. At about 180 filings per business day in the
  10-Q season, a 60-day gap holds about 7,600 stored filings. By the rate above, their skip checks
  take about 10 minutes with 8 machines and about 5 minutes with 16.
- The `daily_filings` binary now writes the list too. A failure in its own window enters the list,
  so a later run reads it after it leaves the window of 4 days.
- The binary still exits with 1 on a failed filing. This decision does not change its exit code.
- A date more than 60 days old leaves the list. A person must run the date with both `ARKAD_FROM`
  and `ARKAD_TO` set to it.
- The list assumes one run at a time. Each run reads the list at its start and writes it at its
  end. If a manual run and the scheduled run overlap, the run that ends last overwrites the other's
  failed dates.

## Open Questions

- The workflow `silver-daily` reads its default window after the daily run. A filing that the
  daily run fetches for an older date does not reach silver in that run.
  [STA-694](https://linear.app/state-machine/issue/STA-694) covers the days that silver skips.
- The limit of 60 days rests on the skip rate of one run with 8 machines on 2 CPU. No run measured
  the job `daily-filings` on 1 CPU with a long extension. A daily run that hits the timeout reopens
  the limit.
- A lease or a write precondition on the list would remove the assumption of one run at a time.
  An overlap of two runs that loses a date reopens this.

## Sources

- Logs and execution record of the Cloud Run execution `backfill-lqcn4` in project
  `arkad-dev-516509`, read with `gcloud logging read` and `gcloud run jobs executions describe` on
  2026-12-04.
- [STA-689 comment `1e042ede`](https://linear.app/state-machine/issue/STA-689), accessed
  2026-12-09: the questions and the answers of the owner.
- `deploy/workflows/daily-run.yaml` at commit `804a932`: `ARKAD_FROM=yesterday-3`.
- `deploy/tofu/locals.tf` at commit `804a932`: the timeout of 1,800 s of the job `daily-filings`.
