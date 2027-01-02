# ADR 0214: The Revenue Growth Compares Periods of One Length

| Field | Value |
| ----- | ----- |
| Date | 2026-12-28 |
| Decided by | The agent of STA-850 |
| Ticket | [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-28 |

## Context

The metric `revenue_growth` divides the revenue of a period by the revenue of the period that ends 355 to 375 days earlier.
Silver rounds a period to whole quarters, so a period of 47 to 137 days is one quarter. A period of 11 months is four quarters.
A growth from two periods of different lengths is wrong. For example, the third quarter of Skydance in 2025 has 54 days, and the
one in 2026 has 92 days. The growth without a check of the lengths is +70%.

## Assumptions

- A company with whole weeks has quarters of 12, 13, or 14 weeks, or of 16 or 17 weeks. A year has 52 or 53 weeks.
- The fact behind a revenue holds the start of its period.

## Decision

1. **The lengths of the two periods differ by at most 10 days.** Without such an earlier period, the growth is `null`.
2. **If more than one earlier period fits, the one that ends nearest to 365 days earlier counts.** The length decides first.
3. **If a length is not known, the metric does not compare the lengths.**
4. **A quarter that gold derives runs from the previous period end.** It has no fact.

## Amendment 1: The Growth of a Broker-Dealer Reads Its Net Revenue

Date: 2027-01-02. Decided by the agent of
[STA-880](https://linear.app/state-machine/issue/STA-880), accessed 2027-01-02. Reason:
[ADR 0151](0151-statement-lines-per-template.md), Amendment 8, makes `NetRevenue` the revenue of a broker-dealer.

For a broker-dealer, `revenue_growth` compares `NetRevenue`, and the lengths are those of its periods. Each decision of this
ADR holds for it.

## Options Considered

| Option | Result |
| ------ | ------ |
| **A (chosen): at most 10 days** | A week more or less keeps the growth. 14 days or more do not |
| B: the limits of a full quarter from [ADR 0160](0160-fourth-quarter-of-one-basis.md), Amendment 6 | A quarter of 16 weeks against one of 12 weeks still gives a growth |
| C: scale the revenue to one length | It invents a revenue that no filing shows |
| D: a column for the days in `statement_periods` | The same result, but it changes a stored table |

The pairs of a period and an earlier period, in the dev data of 2026-12-28. The revenue of the earlier period is not 0. The
revenue of the later one can be 0:

| Difference of the lengths | Pairs |
| ------------------------- | ----- |
| 0 or 1 day | 263,879 |
| 2 to 6 days | 1,343 |
| 7 days | 3,077 |
| 8 to 10 days | 54 |
| 11 to 29 days | 79 |
| 30 or 31 days | 80 |
| 32 days or more | 84 |

A week of a 53-week year explains the 7 days, and a month explains the 30 days. Few pairs lie between them, so the exact limit
changes few values.

## Consequences

- 243 pairs differ by more than 10 days. One of them had no effect, because another earlier period lies nearer.
- 242 growth values of 160 companies change, 89 of these companies active. 241 values become `null`. Esterline Technologies has
  two earlier periods, and its value goes from +55.8% to -0.1%.
- Two new values appear at one company (CIK 0001632275), both +138.9%. Its nearest earlier period has 340 days and a
  revenue of 0, so the query takes the year of 364 days next to it. The filed revenues of 57,690 and 24,150 USD confirm them
  (0001659173-17-000191).
- A quarter that starts up to 10 days late still has a growth, so its revenue can miss about 11% of a quarter of 92 days.
- A company with a quarter of 12 weeks in one year and of 14 weeks in the next has no growth for it.
- `build_metrics` also reads `mirror_standardized_facts`. It needs no replay.

## Open Questions

- The length of 3 revenues of 334,251 is not known. Decision 3 applies to them.

## Sources

- `gold/sql/statement_lines.sql` on `main` at `09fbcea1`.
- `gold/sql/metrics.sql` on `main` at `09fbcea1`: the rule before this decision.
- The tables of the dataset `gold` in `development`, read on 2026-12-28.
