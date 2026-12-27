# ADR 0180: Plausibility Checks Run as Rust Functions in the Export Job

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The agent of STA-290 and STA-984. The project owner chose a crate of its own, and the agent its name |
| Ticket | [STA-290](https://linear.app/state-machine/issue/STA-290) (accessed 2026-12-26) |

## Context

People find the data faults of gold by hand. `gold-export` checks the form of each file, but not if
its values contradict each other. [STA-984](https://linear.app/state-machine/issue/STA-984)
(accessed 2026-12-26) adds the first two checks of values, and later tickets add more. They need one
format, one runner, and one home for the results.

A **plausibility check** is a rule that finds suspect values in one company file. A **hit** is a
date of a company file with such a value. A hit is a suspect, not a proven fault.

Gold facts live in BigQuery and in the static files
([ADR 0106](0106-gold-in-bigquery-served-as-static-files.md)), not in Postgres.

## Assumptions

- `gold-export` reads every company file on each build. If a build exports only changed files, the
  counts no longer cover all companies.
- One company file holds every value that a check needs. A rule between two companies needs another
  runner.

## Decision

1. **A plausibility check is one Rust function over one company file, in the crate `assay`.** It
   returns the latest date with a hit, or nothing. The crate does no I/O, so another job can call
   it.
2. **`gold-export` runs every check on every company file of each build.**
3. **A hit stops no release.** The two checks hit hundreds of companies, so a stop on a hit stops
   every release.
4. **Each release holds the companies with a hit in the object `plausibility.json`,** next to its
   manifest. It names every company, so the next build can name the new ones.
5. **A build warns if a count rises above that of the last release.** It does not compare a check
   whose rule has another version. If the read of the last report fails, the build warns and goes
   on.

## Amendment 1: A Release Can Lack Its Report

Date: 2026-12-26. Decided by the agent of STA-984
([STA-984](https://linear.app/state-machine/issue/STA-984), accessed 2026-12-26).

The job writes `plausibility.json` after the pointer `latest.json`. If that write fails, the job logs a
warning, and the release stays valid. This amends Decision 4.

**Reason:** a hit stops no release (Decision 3), so a failed write of the hits must not stop one either.

**Consequence:** the build after such a release has no counts to compare. It logs that the last report is
missing, but it does not warn if a count rose. The log holds the counts of each release.

## Amendment 2: The Crate Is `data_quality`

Date: 2026-12-27. Decided by the owner. This amends the name in Decision 1.

**Reason:** [STA-1105](https://linear.app/state-machine/issue/STA-1105), accessed 2026-12-27, adds a second tool to the
crate: the benchmark, which compares the figures of a few companies with an answer key. The name `data_quality` covers
both tools, and a reader understands it without an explanation.

**Consequence:** where this ADR says `assay`, read `data_quality`. The option "A crate named `data_quality` says less about
its content" held for a crate with plausibility checks only.

## Amendment 3 (2026-12-27): Checks That Test a Sum of Statement Lines Share One Tolerance

Decided by the agent of [STA-1111](https://linear.app/state-machine/issue/STA-1111), accessed 2026-12-27. The owner
approved the groups of the checks and their IDs.

**Decision.**

1. **A check that tests if statement lines add up gives a hit only if the gap is above 0.5% of its base and above
   1 million.** Each check names its base, such as the revenue. `operating_income_above_revenue` tests no sum, so it
   keeps its own threshold. A check that adds up segments also has its own threshold.
2. **Each check has an ID, such as STM-1.** `data_quality/DESIGN.md` lists the IDs of the checks that run.

**Reason.** `xbrl` tests the same sums on the series of a company, with ±0.1%, and records a finding for each failure. The
report is a list of companies for people, so its wider tolerance keeps only the large gaps. Both limits are a first choice,
not calibrated.

**Consequence.** The two tolerances differ on purpose. On the 15,312 company files of the release
`2026-12-26-c5934f5f-2581-41b3-bfd7-299bd6d83bcc`, measured on 2026-12-27, `balance_mismatch` hits 586 companies and
`gross_profit_mismatch` 840.

## Options Considered

Measured on 2026-12-26, on the 15,312 company files of the release `00219107` of 2026-12-25.

| Option | Bytes billed by BigQuery | Tests on a pull request | New parts |
| ------ | ------------------------ | ----------------------- | --------- |
| **Rust functions in `gold-export` (chosen)** | 0 | Unit tests | One crate |
| A SQL procedure per check | At least the read of its tables, on each build | None, because CI runs no BigQuery query | One procedure and one step per check |
| dbt tests or Soda | As for SQL | None without a query | A new tool next to the procedures of [ADR 0108](0108-gold-build-runs-one-sql-procedure-per-table.md) |

- Both checks take about 1 s for all files on four cores, with the parse of the JSON text. The job
  parses each file anyway.
- A module in the crate `gold` needs no new crate. But a job that is not the export then depends on
  the whole export. A crate named `data_quality` says less about its content.
- The report of both checks takes about 20 KB.
- A table in BigQuery or Postgres for the results needs a new role for the job. The job already
  writes to the bucket.
- The hits stay out of the pointer `latest.json`, because the build of the frontend reads it.

The companies with a hit, with the same rules on two releases:

| Check | Release of 2026-12-23 | Release of 2026-12-25 | Of these, recent |
| ----- | --------------------- | --------------------- | ---------------- |
| `issued_shown_as_outstanding` | 736 | 505 | 99 with a hit since December 2025 |
| `missing_buyback` | 229 | 203 | 35 with a hit since June 2025 |

- No hit is traced to a filing yet. Net income over basic EPS gives the average shares of a year. It
  allows a test for 297 of the 505 companies that the first check hits in the later release. For 142
  of them, such as Toro and Ciena, the average is closer to the count of the file than to the issued
  shares less the treasury shares. So many hits are probably right values.
- If `missing_buyback` also hits a filed buyback of 0, it hits 232 companies and not 203. It does
  not, because the ticket asks for years without a value.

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

- The counts and the times: a run of both checks over the unpacked archives of the releases
  `2026-12-25-00219107-9277-4495-bcb9-eab23a680f8f` and
  `2026-12-23-a500129f-9859-4d42-ac54-3f9497cdeefa`, on 2026-12-26.
- The test with net income over basic EPS: a script over the same hits of the later release, on
  2026-12-26. It takes the latest fiscal year end with a hit and a basic EPS of at least $0.20.
- The findings of STA-290 ([Linear document "Check Format, Runner, and Home
  of the Results"](https://linear.app/state-machine/document/check-format-runner-and-home-of-the-results-findings-9fb4d2153c6a),
  accessed 2026-12-26).
