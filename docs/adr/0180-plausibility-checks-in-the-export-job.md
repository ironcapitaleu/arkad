# ADR 0180: Plausibility Checks Run as Rust Functions in the Export Job

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The agent of STA-290 and STA-984 |
| Ticket | [STA-290](https://linear.app/state-machine/issue/STA-290) (accessed 2026-12-26) |

## Context

People find the data faults of gold by hand. `gold-export` checks the form of each file, but not if
its values contradict each other. [STA-984](https://linear.app/state-machine/issue/STA-984)
(accessed 2026-12-26) adds the first two checks of values, and later tickets add more. They need one
format, one runner, and one home for the results.

A **plausibility check** is a rule that finds suspect values in one company file. A **hit** is a
company with such a value. A hit is a suspect, not a proven fault.

Gold facts live in BigQuery and in the static files
([ADR 0106](0106-gold-in-bigquery-served-as-static-files.md)), not in Postgres.

## Assumptions

- `gold-export` reads every company file on each build. If a build exports only changed files, the
  counts no longer cover all companies.
- One company file holds every value that a check needs. A rule between two companies needs another
  runner.

## Decision

1. **A plausibility check is one Rust function over one company file, in the crate `gold`.** It
   returns the latest period end with a hit, or nothing.
2. **`gold-export` runs every check on every company file of each build.**
3. **A hit stops no release.** The two checks hit hundreds of companies today, so a stop on a hit
   stops every release.
4. **Each release holds the hits in the object `plausibility.json`,** next to its manifest. It names
   every company, so the next build can name the new ones.
5. **A build warns if a count rises above that of the last release.** It does not compare a check whose
   rule has another version. If the read of the last report fails, the build warns and goes on.

## Options Considered

Measured on 2026-12-26, on the 15,312 company files of the release `00219107` of 2026-12-25.

| Option | Bytes billed by BigQuery | Tests on a pull request | New parts |
| ------ | ------------------------ | ----------------------- | --------- |
| **Rust functions in `gold-export` (chosen)** | 0 | Unit tests | One module |
| A SQL procedure per check | At least the read of its tables, on each build | None, because CI runs no BigQuery query | One procedure and one step per check |
| dbt tests or Soda | As for SQL | None without a query | A new tool next to the procedures of [ADR 0108](0108-gold-build-runs-one-sql-procedure-per-table.md) |

- Both checks take about 1.6 s for all files on four cores, with the parse of the JSON text. The job
  parses each file anyway.
- The report of both checks takes about 20 KB.
- A table in BigQuery or Postgres for the results needs a new role for the job. The job already
  writes to the bucket.
- The hits stay out of the pointer `latest.json`, because the build of the frontend reads it.

## Consequences

- A new check is one module and one enum variant.
- A check runs after the build, so it cannot correct or withhold a value.
- Anyone can read the bucket, so the list of the companies with a hit is public.
- The bucket deletes a release after 90 days. A longer history of the counts needs a copy.
- A count can stay the same while one company leaves and another one joins. The build does not warn
  then.

## Open Questions

- Which check becomes strict enough to withhold the file of a company. The findings of STA-290
  propose to keep the last good file of the company.

## Sources

- The counts and the times: a run of both checks over the unpacked archive of the release
  `2026-12-25-00219107-9277-4495-bcb9-eab23a680f8f`, on 2026-12-26.
- The findings of STA-290
  ([Check Format, Runner, and Home of the Results](https://linear.app/state-machine/document/check-format-runner-and-home-of-the-results-findings-9fb4d2153c6a), accessed 2026-12-26).
