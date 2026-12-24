# ADR 0165: Net Income Fills the Gaps Between Revenue Periods

| Field | Value |
| ----- | ----- |
| Date | 2026-12-24 |
| Decided by | The agent of STA-998 |
| Ticket | [STA-998](https://linear.app/state-machine/issue/STA-998), accessed 2026-12-24 |

## Context

`statement_periods` holds the period ends of a company: the columns of its statements. The `Revenue`
values set them. `NetIncome` added a period end only after the latest `Revenue` period end. So a period
with a net income and no revenue, between two periods with revenue, had no column.

A **gap** is such a place between two `Revenue` period ends of one company and one block. The gold build
of 2026-12-24 lost 65 quarter columns of 17 companies this way, because
[ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md) leaves some fourth quarters without a
revenue. Older gaps hid far more columns.

`NetIncome` can also have a wrong period end, such as 2020-12-30 next to 2020-12-31. Such an end must not
become a column.

## Assumptions

- The shortest quarter spans 12 weeks, 84 days. If a company reports shorter quarters, the rule hides
  them in a gap.
- `NetIncome` exists for almost every period. A period without `Revenue` and without `NetIncome` gets no
  column.

## Decision

1. **A `NetIncome` period end in a gap is a period end of the block.** This holds for quarters and for
   years.
2. **It must lie at least 75 days from the nearest `Revenue` period end on both sides.**
3. **If two such ends lie less than 75 days apart, neither counts.** Nothing tells which one is right.
4. **The rule after the latest `Revenue` period end stays**, with its limit of 400 days.

## Options Considered

Measured on 2026-12-24 on the silver values of the full replay (`base-2026-12-24T003538.132Z`), for
quarters:

| Option | Quarters added | Companies |
| ------ | -------------- | --------- |
| **A (chosen)** | 7,734 | 1,532 |
| B: every end in a gap | 8,267 | not counted |
| C: A without decision 3 | 7,817 | 1,534 |
| D: every `NetIncome` period end | 60,185 | 5,868 |

- **The limit of 75 days** separates two groups. The ends of option B lie 0 to 69 days from the nearest
  `Revenue` period end (450 ends), or 80 days and more (7,817 ends). No end lies between 70 and 79 days.
- **Option C** adds pairs such as 2021-12-30 and 2021-12-31, or a calendar quarter next to a fiscal
  quarter that ends one month later.
- **Option D** also adds 42,819 quarters before the first revenue of a company, and it ends the wait for
  a late `Revenue` of the newest quarter.

For years, option A adds 742 columns of 360 companies.

### Effect on the Screener

The old and the new `statement_periods.sql` ran on DuckDB on the same values, followed by
`statement_lines.sql` and `screener.sql`. The old file gave all 375,178 period ends of the release of
build `61d78260-1957-489c-9d75-18238935ef92`.

| Column | Values gained | Lost | Changed |
| ------ | ------------- | ---- | ------- |
| `net_income_ttm` | 531 | 0 | 0 |
| `free_cash_flow_ttm` | 112 | 0 | 0 |
| `revenue_ttm` | 103 | 0 | 0 |
| `revenue_growth_ttm` | 73 | 0 | 0 |

A TTM value needs four quarters in a row. A missing column broke the row, so companies such as Marathon
Petroleum had no TTM net income.

## Consequences

- No period end is lost. All 65 columns of the ticket are back.
- 926 of the added periods also get a `Revenue`: gold derives it from year-to-date values, and needs the
  column to do so. 840 of them are zero, from year-to-date values that do not grow. 26 are negative, which
  is the subject of STA-952.
- One line of one existing column changes: `OperatingExpenses` of FaZe Holdings at 2022-06-30, from
  13,064,000 to 136,250 USD. Gold now subtracts two year-to-date values, and both are from the
  filings of the shell company before the merger.
- Four added quarters of two companies have no line, because their net income there is not in the
  currency of the company.
- A wrong `NetIncome` period end can hide a real one within 75 days. This leaves out 83 quarters.

## Open Questions

- Do the quarters before the first `Revenue` of a company belong on its page? No ticket asks for it.
