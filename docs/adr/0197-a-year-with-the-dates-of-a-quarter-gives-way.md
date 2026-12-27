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

- For an amount of money, a line with nine months other than zero has no fourth quarter that equals the year. A report
  with such a line and a correct quarter shows that this is false.
- The nine months of the quarterly report have the correct dates. A quarterly report that gives another period the dates
  of the nine months shows that this is false.
- An amount per share does not add exactly, but it adds well enough to tell a quarter from a year. A report with an
  unchanged count of shares and another sum shows that this is false.

## Decision

1. **A fourth quarter gives way if it equals the year and the nine months are not zero.** The nine months must be
   larger than the rounding of the three values can explain.
2. **The quarter must lie nearer to each value of the year than to that value less the nine months.** A filing can
   give a correct quarter the dates of the year. The quarter then stays if another filing gives the year its correct amount.
3. **A line with one direction needs a year that is not lower than its nine months**, such as a revenue or a cost.
   Otherwise the year can be the wrong value, and nothing proves the quarter wrong.
4. **An amount per share needs nine months of more than a third of the quarter, and of more than 1.5 cents.** The
   count of shares changes in a year, so a correct quarter can equal the year if the nine months are small.
5. **The rule runs across filings, before `core/dedup/newest-filing@1`.** The nine months are in another filing than the
   year. If another filing gives the quarter, that value counts again. Otherwise `core/period/q4-from-fy@2` can derive it.
6. **A quarter with no other value stays empty**, such as an amount per share or a value of a segment.
7. **The rule never changes a value of a year**, and no company has a rule of its own.

## Options Considered

Measured on 2026-12-27 on the `candidates` dataset of `development`, transform version 53, with 16,349 entities. The
table counts values without dimensions, so both rows compare the same lines. The build has a later version, so the
counts after a series run can differ.

| Option | Quarters that change | Companies |
| ------ | -------------------- | --------- |
| **Equal to the year, with nine months that prove the error (chosen)** | 1,087 | 272 |
| Every quarter that equals a value of the year | 2,576 | 959 |

- **Effect.** With the segment values, 1,422 quarters of 290 companies change. 990 get another value, 6 fill an empty
  quarter, and 426 become empty. Of the empty ones, 331 are segment values and 88 are amounts per share. The other 7 have
  no nine months that `core/period/q4-from-fy@2` can subtract. No value of a year changes. One line with one
  direction gets a negative quarter: the investment purchases of the entity 0001396814 for 2014, because its first report
  of the year is lower than its nine months.
- **Check against other filings.** For 53 of the values, another filing of the same company reports the quarter itself. In 43
  cases of 18 companies, it lies within 1% of the year less the nine months. In the other 10, the filings give the year
  or the nine months different values. For example, a later filing restates one of them.
- **Check of the amounts per share.** The net income and the count of shares give an estimate for 104 of the 110 quarters
  that change. In 1 case, the dropped quarter is correct (see "Consequences").
- **Every quarter that equals the year.** A line can have all of its amount in the fourth quarter, such as an acquisition or
  a new loan. This option drops these correct values too.
- **One filing at a time.** An annual report seldom holds the nine months, so the step that reads one filing cannot see
  the error.

## Consequences

- A quarter whose nine months no filing reports keeps the amount of the year.
- A quarter with the amount of the year also stays if no filing gives the year its own dates. The revenue of L3Harris for
  2025 is such a case.
- If the year is wrong, the derived quarter can be wrong too.
- `TRANSFORM_VERSION` goes to 61, so the next series run computes every company again.
- One correct amount becomes empty: the earnings per share of the entity 0001672754 for the fourth quarter of 2016, 0.08
  USD. Its report 0001144204-17-036865 gives each quarter of 2016 an amount, and the fourth quarter has 0.08 USD. The
  report also gives the year 0.079 USD per share next to a net loss, so the year is wrong. The answer key holds only values of a year, so decision 4 of
  [ADR 0188](0188-names-from-our-rules-sums-from-the-filing.md) does not stop the change.
- If the nine months are at most 1.5 cents per share, the quarter stays, because the rounding can explain them.

## Sources

- The dataset `candidates` of the project `arkad-dev-516509`, read on 2026-12-27. The script was not committed.
- The filings 0000202058-26-000015 and 0000202058-25-000173 of L3Harris, 0001564590-22-023675 of Oracle,
  0001111711-26-000027 of NiSource, 0000916365-23-000045 of Tractor Supply, and 0001144204-17-036865 of the entity
  0001672754, read on 2026-12-27 from that dataset.
