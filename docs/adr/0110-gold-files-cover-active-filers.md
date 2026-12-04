# ADR 0110: The Gold Files Cover Each Company With a 10-K or 10-Q in the Last 24 Months

| Field | Value |
| ----- | ----- |
| Status | Proposed. The project lead confirms |
| Date | 2026-12-04 |
| Deciders | The project lead |
| Ticket | [STA-707](https://linear.app/state-machine/issue/STA-707), accessed 2026-12-04 |

## Context

[ADR 0106](0106-gold-in-bigquery-served-as-static-files.md) leaves open which companies the gold
files cover: the S&P 500 or every SEC filer. The answer sets the count of company files, the size
of `screener.json`, and the companies that the search box finds.

A Pages deployment holds at most 20,000 files, the files of the frontend included. Past that
limit, ADR 0106 moves the files to R2.

The choice binds the export job ([STA-714](https://linear.app/state-machine/issue/STA-714),
accessed 2026-12-04) and the column `companies.latest_filed` of the gold build.

**Active filer**: a company with a 10-K or a 10-Q, a transition report, or an amendment of one,
filed in the last 24 months before `as_of`.

## Decision

1. **The files cover each active filer.** `companies.json`, `screener.json`, and the company
   files hold the same companies.
2. **Gold builds every company of silver.** Only the export applies the rule, from
   `companies.latest_filed` and `as_of`. So a change of the rule changes no SQL, and a company
   leaves the files without a build of that company.

## Options Considered

Counted on 2026-12-04 in `silver.filings` in development.

| Option | Companies | Source of the list | Room under 20,000 files |
| ------ | --------- | ------------------ | ----------------------- |
| **A (chosen):** active filers | 6,486 (a 10-K or 10-Q since 2024-12-04) | `filings`, in silver | About 13,500 |
| B: every SEC filer with a 10-K or 10-Q since 2009 | 15,298 | `filings`, in silver | About 4,700, and it grows each year |
| C: the S&P 500 | About 500 | No free machine-readable list | About 19,500 |

- A shows each company that reports today, and leaves room under the limit.
- B adds about 9,000 companies that stopped filing, and comes close to the limit.
- C needs a list that S&P Dow Jones Indices licenses. The page of a list for people is not a
  source (`AGENTS.md`, "No Scraping").

## Consequences

- A company that stops filing leaves the files 24 months after its last 10-K or 10-Q. Its URL
  then answers 404.
- `screener.json` holds about 6,500 entries.
- The silver data in development comes from a rebuild that runs on 2026-12-04. The count of
  option A rests on it, and STA-714 counts again.

## Open Questions

- If the files of option A pass 15,000, this decision reopens before the limit of 20,000.
- If a licensed index list joins silver, an index filter can join the screener.

## Sources

- `bq query` in `arkad-dev-516509` on 2026-12-04: the count of `entity_id` in `silver.filings` for
  the forms of the 10-K and the 10-Q, in total and filed since 2024-12-04.
- ([Cloudflare Pages limits](https://developers.cloudflare.com/pages/platform/limits), accessed
  2026-12-04): files per site.
