# ADR 0175: Shares Hold Only Balance Sheet Dates

| Field | Value |
| ----- | ----- |
| Date | 2026-12-25 |
| Decided by | The agent of STA-972 |
| Ticket | [STA-972](https://linear.app/state-machine/issue/STA-972), accessed 2026-12-25 |

## Context

`gold.shares` holds one count of shares outstanding per company and date. The company page and the screener read it.
A company also gives counts in notes: right before and after a split, at a merger, or at a stock offering. Each
has a date of its own. Globalstar gives 1,896,635,805 shares for 2025-02-10 and 126,442,583 for
2025-02-11. In a series of balance sheet dates, such a count looks like a jump. This ADR binds `shares` and each reader
that takes its dates as balance sheet dates.

## Assumptions

- A company gives its total assets, or its total liabilities and equity, for each balance sheet date.
- A year end stays on the same calendar day, except for a year of 52 or 53 weeks.
- `share_counts` holds each count of a note as filed.

## Decision

1. **A date stays in `shares` only if a balance sheet date matches it exactly.** The balance sheet dates of a company are
   the dates with `Assets` or `LiabilitiesAndEquity`, the ends of its statement periods, and the periods of its reports.
2. **The same calendar day of an earlier year counts too.** A report can give the counts of older year ends without
   their balance sheets.
3. **The other counts still help to find the basis of a count.** They drop out only from the result.
4. **A company with counts in notes only has no entry.** There is no exception for a month end.

## Options Considered

Measured on 2026-12-25 on the gold build `dc8c6b34`, for the 11,234 companies in `shares`. A jump is a change by
more than 10 times between two dates up to 400 days apart. The first four rows take the present counts and leave out
100 counts that round to 0. The last row is a complete run, which also checks the incomplete totals again. Compare it only with
the complete run without the rule: 245,330 dates and 1,724 jumps.

| Option | Dates left | Jumps |
| ------ | ---------- | ----- |
| No rule | 245,230 | 1,724 |
| **A (chosen)** | 243,198 | 1,502 |
| B: only the statement periods and the periods of reports | 236,384 | 1,405 |
| C: A without the earlier years | 241,838 | 1,490 |
| **A (chosen), complete run** | 243,295 | 1,490 |

A fifth option, D, is A with the dates up to 7 days from a balance sheet date. It keeps 366 more dates than A.

- Option B drops about 7,000 dates with a balance sheet, for example of companies without a report in gold.
- Option C drops 1,360 older quarter and year ends of real balance sheets.
- Option D keeps counts from notes. 276 of these 366 dates lie next to a balance sheet date that has its own count. FuelCell
  Energy gives 611,278,662 shares for 2024-11-07, one week after the balance sheet with 20,375,932.
- The month end does not prove a balance sheet. The rule drops 165 counts at a month end. Each
  company that had an entry before this rule has a balance sheet date, but 70 have no count on one.

## Consequences

- 2,100 dates of 1,231 companies drop out: 2,032 by this rule, and 68 because the check for incomplete totals has new neighbors.
  65 dates come back for the same reason.
- 70 companies have no entry in `shares` until they file a balance sheet with a count. Most of them give one count
  at the date of a stock offering or a merger.
- About 10 older quarter ends of companies with a year of 52 or 53 weeks drop out, because their day changes each year.
- The query reads 1.15 GB instead of 0.30 GB.
- A period of report from the financial statement data sets is the nearest month end. 79 dates rest on it alone. For
  2 of them, another date with a count lies within 7 days, so they can be counts from a note. The other 77 have no
  other count within 7 days. The rule keeps all 79, because it loses these 77 without this source.

## Open Questions

- Does a company put a wrong date on a balance sheet count? The rule drops such a count, and nothing reports it.

## Sources

- `gold.shares`, `gold.mirror_standardized_facts`, `gold.statement_periods`, `gold.mirror_filings`, and
  `gold.mirror_share_totals` in dev, build `dc8c6b34`, read on 2026-12-25.
- Globalstar: the filing `0001366868-26-000012`.
- [ADR 0172](0172-the-counts-decide-which-splits-they-hold.md), for the basis of a count.
