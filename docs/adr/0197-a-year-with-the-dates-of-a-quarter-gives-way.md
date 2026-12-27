# ADR 0197: A Year With the Dates of a Quarter Gives Way

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The project lead asked for the fix of the wrong fourth quarters. The agent of the session chose the rule |
| Ticket | None |

## Context

Some annual reports show the year with the dates of its last three months. The 10-K of L3Harris for 2025 repeats the
revenue of 2024, 21,325 million USD, for the quarter from 2024-09-28 to 2025-01-03. The first nine months are 15,802
million USD, so the quarter is 5,523 million USD. Oracle, NiSource, and Tractor Supply have the same error.

`core/period/q4-from-fy@2` derives the fourth quarter as the year less the nine months. It derives nothing if a filing
gives the quarter. So the wrong quarter stayed.

## Assumptions

- A line with nine months other than zero has no fourth quarter that equals the year.
- The nine months of the quarterly report have the correct dates.
- An amount per share does not add exactly, but it adds well enough to tell a quarter from a year.

## Decision

1. **A fourth quarter gives way if it equals the year and the nine months are not zero.** The nine months must be
   larger than the rounding of the three values can explain.
2. **The quarter must lie nearer to each value of the year than to that value less the nine months.** This keeps a correct
   quarter that another filing gives the dates of the year.
3. **The rule runs across filings, before `core/dedup/newest-filing@1`.** The nine months are in another filing than the
   year. If another filing gives the quarter, that value counts again. Otherwise `core/period/q4-from-fy@2` derives it.
4. **A quarter with no other value stays empty**, such as an amount per share or a value of a segment.
5. **The rule never changes a value of a year**, and no company has a rule of its own.

## Options Considered

Measured on 2026-12-27 on the `candidates` dataset of `development`, transform version 53, with 16,349 entities.

| Option | Quarters that change | Companies |
| ------ | -------------------- | --------- |
| **Equal to the year, with nine months other than zero (chosen)** | 1,487 | 311 |
| Every quarter that equals the year | Not measured on this dataset | Not measured on this dataset |

- **Effect.** Of the 1,487 values, 1,014 get another value, 6 fill an empty quarter, and 467 become empty. Of the
  empty ones, 334 are segment values and 126 are amounts per share. No value of a year changes.
- **Check against other filings.** For 53 of the values, another filing of the same company reports the quarter itself. None
  of them equals the year. In 45 cases of 19 companies, it lies within 1% of the year less the nine months.
- **Every quarter that equals the year.** A line can have all of its amount in the fourth quarter, such as an acquisition or
  a new loan. This option drops these correct values too.
- **One filing at a time.** An annual report seldom holds the nine months, so the step that reads one filing cannot see
  the error.

## Consequences

- A quarter whose nine months no filing reports keeps the amount of the year.
- A quarter with the amount of the year also stays if no filing gives the year its own dates. The revenue of L3Harris for
  2025 is such a case.
- If the year itself is wrong, the derived quarter is wrong too. In 16 of the 1,487 cases, a cost, a revenue, or a payment
  gets a negative quarter, because the year is lower than its nine months.
- A loss per share of a few cents stays, because rounding can explain it.

## Sources

- The dataset `candidates` of the project `arkad-dev-516509`, read on 2026-12-27. The script was not committed.
- The filings 0000202058-26-000015 and 0000202058-25-000173 of L3Harris, 0001564590-22-023675 of Oracle,
  0001111711-26-000027 of NiSource, and 0000916365-23-000045 of Tractor Supply, read on 2026-12-27 from that dataset.
