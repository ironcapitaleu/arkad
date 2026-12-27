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
  successor does, the difference mixes two periods. The measurement below includes such cases.

## Decision

1. **The starts of the two values can lie up to 4 days apart.**
2. **A pair with the same start wins over each other pair.** So no value that such a pair gives changes.

## Options Considered

The limit comes from the quarters that silver holds without a period rule, most of them filed directly. For each
one, the table compares that value with the difference of the two year-to-date values. All companies, silver values of 2026-12-27, USD values
other than zero:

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

- **4 days (chosen).** Up to this limit, the difference is about as good as with the same start.
- **7 days.** It fits the other date rules of gold, but at 5 days only 56% of the differences are equal.
- **The same start only.** It leaves 3,957 quarterly values empty.

## Consequences

Measured on 2026-12-27 on the same silver values, with the old and the new SQL:

- 3,957 quarterly values are new, among them 474 of `OperatingCashFlow` at 261 companies. None is lost.
- The screener gains 15 values of `free_cash_flow_ttm`, such as the one of YETI Holdings. None changes.
- Two values change, and both were wrong. `OperatingExpenses` of Exelixis at 2016-12-30 is now 38,698,000 USD, and
  that of Marcus & Millichap at 2017-12-31 is 175,373,000 USD. Each one equals `Revenue` minus `OperatingIncome`.
- 14 of the 402 new `CapitalExpenditures` and one of the 22 new `Revenue` values are negative. With the same start,
  such values exist too.

## Sources

- The tables `mirror_standardized_facts` and `statement_periods` of the gold dataset in dev, read on 2026-12-27.
  No one committed the queries.
- The 10-Q `0001185185-25-002043` of Hooker Furnishings.
