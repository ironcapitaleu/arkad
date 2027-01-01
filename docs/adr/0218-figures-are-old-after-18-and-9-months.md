# ADR 0218: Figures Are Old 18 Months After a Fiscal Year and 9 Months After a Quarter

| Field | Value |
| ----- | ----- |
| Date | 2027-01-01 |
| Decided by | The owner asked for a note after about 18 months. The agent of STA-1195 chose the limit for quarters, the date to count from, and the text |
| Ticket | [STA-1195](https://linear.app/state-machine/issue/STA-1195), accessed 2027-01-01 |

## Context

The MCP server returned the revenue of Toyota for the year to 2020-03-31 as its latest figure, with
no warning. The company page showed the same year. An AI client or a reader can take it for the
current one. Toyota changed to IFRS, and we read only US GAAP. Most other companies with old figures
stopped filing.

The MCP server and the company page of `ironcapitaleu/frontend` must use the same limits. Otherwise
one of them warns about a company and the other does not.

## Assumptions

- A company that files on time publishes a 10-K at most about 3 months after its year ends, and a
  20-F at most about 4 months after. So its latest year is at most about 16 months old, unless it
  changes its fiscal year.
- Its latest quarter is at most about 7 months old, because the fourth quarter comes with the annual
  report. A company that files on time and gets the note shows one of these to be false.

## Decision

1. **A fiscal year is old if it ends more than 18 months before the date of the data.**
2. **A fiscal quarter is old if it ends more than 9 months before the date of the data.**
3. **The age counts from `as_of` of the company file, not from today.** A stopped pipeline must not
   make each company look old.
4. **The note gives no reason.** The company file does not hold one.

## Options Considered

Measured on 2027-01-01 on 400 random company files of the release in development.

| Latest period | Files with one | Oldest age within the limit | Youngest age past the limit | Files past the limit |
| ------------- | -------------- | --------------------------- | --------------------------- | -------------------- |
| Fiscal year, 18 months | 308 | 17.0 months | 19.1 months | 158 |
| Fiscal quarter, 9 months | 314 | 8.1 months | 9.1 months | 175 |

| Option | Result |
| ------ | ------ |
| **A (chosen): 18 and 9 months** | Each limit leaves time for a late report |
| B: 18 months for both | A company that lacks a year of quarters gets no note |
| C: the key `active` of `screener.json` | Toyota and Sony get no note, because they still file |

## Consequences

- About half of the company files get a note, because gold keeps companies that stopped filing.
- A company that files its annual report more than 2 months late can get the note until it files.
- A company that changes its fiscal year can get the note although it files on time. Ferguson has no
  fiscal year between 2025-07-31 and 2026-12-31
  ([ADR 0213](0213-both-paths-keep-transition-reports.md)).
- The rule reads the periods of the table, not one line. If one line stops and the others go on, the
  answer gets no note. The later figures of the line are empty.
- If the month of the limit lacks the day, the last day of that month counts. 2025-08-31 plus 18
  months is 2027-02-28. Both repositories must add months in this way.
- A change of a limit needs a change in both repositories.

## Sources

- `api/src/routes/mcp/` on `main` at `59a0351`.
- The company files and `screener.json` at `https://arkadic.dev/data/` on 2027-01-01, with the date of
  the data 2027-01-01.
- The filing deadlines, from search results that quote the staff of the SEC. Nobody opened the pages:
  90 days at most for a 10-K
  ([Financial Reporting Manual, Topic 1](https://www.sec.gov/about/divisions-offices/division-corporation-finance/financial-reporting-manual/frm-topic-1),
  accessed 2027-01-01), and four months for a 20-F
  ([Exchange Act Forms](https://sec.gov/rules-regulations/staff-guidance/compliance-disclosure-interpretations/exchange-act-forms#110.10),
  accessed 2027-01-01).
