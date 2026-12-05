# ADR 0110: The Gold Files Cover Every Company With a 10-K or 10-Q

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-04 ([STA-707 comment `39026701`](https://linear.app/state-machine/issue/STA-707#comment-39026701), accessed 2026-12-04) |
| Date | 2026-12-04 |
| Deciders | The project lead |
| Ticket | [STA-707](https://linear.app/state-machine/issue/STA-707), accessed 2026-12-04 |

## Context

[ADR 0106](0106-gold-in-bigquery-served-as-static-files.md) leaves open which companies the gold
files cover: the S&P 500 or every SEC filer. The answer sets the count of company files, the size
of `screener.json`, and the companies that the search box finds. On 2026-12-04 the project lead
chose every company with a 10-K or 10-Q in silver.

A Pages deployment holds at most 20,000 files, the files of the frontend included. Past that
limit, ADR 0106 moves the files to R2.

The choice binds the table `companies` of the gold build
([STA-718](https://linear.app/state-machine/issue/STA-718), accessed 2026-12-04), the table
`files` (STA-719), and the export job (STA-714).

**Filer**: a company with at least one 10-K, 10-Q, 10-KT, or 10-QT, or an amendment of one, in
`silver.filings`.

## Decision

1. **The files cover every filer.** The table `companies` holds one row per filer.
   `companies.json`, `screener.json`, and the company files hold the same companies.
2. **No rule drops a company that stopped filing.** A company keeps its file with the data of its
   last filing.

## Options Considered

Counted on 2026-12-04 in `silver.filings` in dev.

| Option | Companies | Source of the list | Room under 20,000 files |
| ------ | --------- | ------------------ | ----------------------- |
| **A (chosen):** every filer | 15,298 | `filings`, in silver | About 4,700, less the files of the frontend |
| B: each filer with a 10-K or 10-Q in the last 24 months | 6,486 (since 2024-12-04) | `filings`, in silver | About 13,500 |
| C: the S&P 500 | About 500 | No free machine-readable list | About 19,500 |

Facts behind the table:

- The first filing in `silver.filings` dates from 2009-04-15.
- New filers per year, by the year of their first filing: 444 in 2022, 324 in 2023, 278 in 2024,
  402 in 2025, and 502 in 2026.
- The list of the S&P 500 belongs to S&P Dow Jones Indices. A page of a list for people is not a
  source (`AGENTS.md`, "No Scraping").

Why A won:

- The project lead chose A on 2026-12-04. A covers each company that filed a 10-K or 10-Q since
  2009, not only the companies that file today.
- At about 500 new filers a year, A reaches about 18,000 files in more than five years.
- B hides about 8,800 companies that stopped filing.
- C needs a list that no free machine-readable source holds.

## Consequences

- The files cover about 15,300 companies, and `screener.json` holds an entry for each.
- The screener lists companies that stopped filing, with the data of their last filing.
- A company without an entry in the SEC file `company_tickers.json` has no ticker in the files.
- The count grows with each new filer, and the room under 20,000 files shrinks.

## Open Questions

- If the count of company files passes about 18,000, this decision reopens before the limit of
  20,000.
- If a licensed index list joins silver, an index filter can join the screener.
- The count of the files of the frontend under the limit. STA-720 counts them.

## Sources

- The decision of the lead on 2026-12-04: [STA-707 comment `c8cca06b`](https://linear.app/state-machine/issue/STA-707#comment-c8cca06b-8b7b-4707-9da7-61d9fb7a4cdf)
  (accessed 2026-12-04).
- `bq query` in `arkad-dev-516509` on 2026-12-04: the count of `entity_id` in `silver.filings` for
  the forms of the 10-K and the 10-Q, in total and filed since 2024-12-04
  (`gold_measure_coverage_1796405516`), and by the year of the first filing
  (`gold_adr_first_filing_1796406220`).
- ([Cloudflare Pages limits](https://developers.cloudflare.com/pages/platform/limits), accessed
  2026-12-04): files per site.
