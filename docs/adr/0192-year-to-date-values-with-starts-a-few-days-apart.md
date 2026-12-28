# ADR 0192: Year-to-Date Values With Starts a Few Days Apart Give a Quarter

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The agent of STA-1141 |
| Ticket | [STA-1141](https://linear.app/state-machine/issue/STA-1141), accessed 2026-12-27 |

## Context

Gold derives a quarter that no filing reports from two year-to-date values of one fiscal year. Both had to have
the same start. A filer can give the start of one fiscal year differently in two filings. In its 10-Q
`0001185185-25-002043`, Hooker Furnishings gives nine months from 2024-01-28. Its six months start on 2024-01-29.
So the operating cash flow of the quarter to 2024-10-27, -17,648,000 USD, was missing.

## Assumptions

- Two starts a few days apart are one fiscal year start. If a company changes its business at such a date, as a
  successor does, the difference mixes two periods. If the shares of the table below fall in a later measurement,
  the assumption is false.

## Decision

1. **The starts of the two values can lie up to 4 days apart.**
2. **A pair with the same start wins over each other pair.** So no value that such a pair gives changes.
3. **`GrossProfit` and `OperatingExpenses` still need the same start.** Gold derives both from other lines. Some
   filers tag all their costs as `OperatingExpenses`, with the cost of revenue. A quarter from such totals can
   replace a correct derived value.
4. **The trailing value of a fourth quarter still needs the same start.** This is the year less the nine months in
   the CTE `newest_fourth_quarters`. The rule `core/period/q4-from-fy@2` of silver needs the same start too.

## Amendment 1: The Twelve Months Accept the Same 4 Days

Date: 2026-12-27. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-27.

1. **The twelve months from the year to date accept the limit of decision 1.** The formula is the year, plus the year to
   date, less the same months of that year. The year to date can start up to 4 days before or after the day that follows the year.
   The same months can start up to 4 days before or after the year.
2. **Values with the exact starts win.** So no value that they give changes.

**Reason.** The 10-K of Hooker Furnishings starts the fiscal year 2026 on 2025-02-03. Its 10-Qs start the same year on
2025-02-02. So the company had no trailing free cash flow after a quarter.

**Measured** on 2026-12-28 with the old and the new SQL on the same rows of all companies. The block `trailing` gets 5,967
values. None is lost, and none changes. 8 companies get a trailing free cash flow, among them Hooker Furnishings. The scripts
were not committed.

Where the four quarters also give a sum, the new values were compared with it:

| Line | Values with exact starts, equal to the sum | New values, equal to the sum |
| ---- | ------------------------------------------ | ---------------------------- |
| Operating cash flow | 99.1% of 271,116 | 96.9% of 643 |
| Capital expenditures | 97.6% of 217,016 | 92.4% of 472 |
| Revenue | 83.4% of 221,281 | 77.3% of 546 |
| Net income | 80.4% of 276,147 | 67.3% of 736 |

The screener takes the sum of the four quarters first, so a new value only fills a gap.

## Options Considered

The limit comes from the quarters that silver holds without a period rule, most of them filed directly. The table
compares each one with the difference of the two year-to-date values. It covers all companies and the USD values
other than zero, from silver on 2026-12-27:

| Days between the starts | Pairs | Equal to the quarter of silver | At most 2% away |
| ----------------------- | ----- | -------------------------- | --------------- |
| 0 | 1,959,650 | 86.8% | 95.5% |
| 1 | 3,417 | 82.0% | 93.2% |
| 2 | 839 | 77.7% | 87.4% |
| 3 | 493 | 74.2% | 85.8% |
| 4 | 216 | 80.6% | 91.7% |
| 5 | 145 | 55.9% | 64.8% |
| 6 | 165 | 70.9% | 92.1% |
| 7 | 42 | 50.0% | 73.8% |
| 8 | 32 | 59.4% | 62.5% |
| 9 to 27 | 538 | 23.6% | 36.6% |
| 28 to 62 | 2,354 | 5.3% | 16.7% |
| 63 and more | 1,602 | 2.1% | 7.4% |

- **4 days (chosen).** At 1 to 4 days, 80% of the differences are equal, and 91% lie at most 2% away. With the same
  start, it is 87% and 96%. The new values are not in the table, because silver lacks them. As an estimate, about
  9% of them are more than 2% wrong. The table also counts pairs of two kinds, which gold skips.
- **6 or 7 days.** At 6 days, 92% lie at most 2% away, but at 5 days only 65% do. The limit stops before that drop.
- **The same start only.** It leaves 3,946 quarterly values empty.
- **Without decision 3**, `OperatingExpenses` of two companies changes to a total with the cost of revenue. For
  example, the value of Exelixis at 2016-12-30 changes from 11,181,000 to 38,698,000 USD. Decision 3 leaves 11
  quarterly values empty that such a pair can fill.
- **Without decision 4**, 25 trailing values change. Some become wrong: `CostOfRevenue` of MACOM at 2014-10-03
  changes from 45,075,000 to 6,703,000 USD. The quarters before and after it hold 62,150,000 and 49,137,000 USD.

## Consequences

Measured on 2026-12-27 on the same silver values, with the old and the new SQL:

- 3,946 quarterly values are new, among them 474 of `OperatingCashFlow` at 261 companies. None is lost, and none
  changes.
- With the periods of [ADR 0165](0165-net-income-fills-gaps-of-revenue-periods.md), Amendment 1, 4,093 quarterly
  values are new. None is lost, and none changes.
- With the twelve months from the year to date too, the screener gains 8 values of `free_cash_flow_ttm`, such as the
  one of Rosetta Resources. None is lost, and none changes.
- 14 of the 402 new `CapitalExpenditures` and one of the 22 new `Revenue` values are negative. With the same start,
  such values exist too.

## Sources

- The tables `mirror_standardized_facts` and `statement_periods` of the gold dataset in dev, read on 2026-12-27, from
  the build `0971f019-98d6-4c28-be9b-6398074bd4bd`.
  The query below gives the table.
- The 10-Q `0001185185-25-002043` of Hooker Furnishings.

```sql
WITH
  facts AS (
    SELECT cik, concept, period_start, period_end, quarters, value, rule
    FROM gold.mirror_standardized_facts
    WHERE ARRAY_LENGTH(dimensions) = 0 AND quarters BETWEEN 1 AND 4
      AND period_start IS NOT NULL AND value IS NOT NULL AND unit = 'USD'
  ),
  ends AS (
    SELECT cik, period_end, LAG(period_end) OVER (PARTITION BY cik ORDER BY period_end) AS previous_end
    FROM gold.statement_periods
    WHERE block = 'quarterly'
  )
SELECT
  ABS(DATE_DIFF(later.period_start, earlier.period_start, DAY)) AS days,
  COUNT(*) AS pairs,
  COUNTIF(later.value - earlier.value = quarter.value) / COUNT(*) AS equal,
  COUNTIF(ABS(later.value - earlier.value - quarter.value) <= 0.02 * ABS(quarter.value)) / COUNT(*) AS near
FROM ends
JOIN facts AS later ON later.cik = ends.cik AND later.period_end = ends.period_end AND later.quarters > 1
JOIN facts AS earlier
  ON earlier.cik = later.cik AND earlier.concept = later.concept
  AND earlier.period_end = ends.previous_end AND earlier.quarters = later.quarters - 1
JOIN facts AS quarter
  ON quarter.cik = later.cik AND quarter.concept = later.concept
  AND quarter.period_end = later.period_end AND quarter.quarters = 1
WHERE NOT STARTS_WITH(quarter.rule, 'core/period/') AND quarter.value != 0
GROUP BY days
ORDER BY days
```
