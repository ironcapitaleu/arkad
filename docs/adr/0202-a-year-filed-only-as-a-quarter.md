# ADR 0202: A Year Filed Only as a Quarter Gets the Dates of the Year

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The project lead asked for the missing year 2025 of L3Harris. The agent of the session chose the rule |
| Ticket | None |

## Context

The 10-K of L3Harris for 2025 gives the revenue of the year, 21,865 million USD, only the dates of the last quarter. The
cost of revenue has the same error. No fact has the dates of the year. So the year has no revenue, and the quarter shows
the revenue of the year. The first nine months are 16,217 million USD, so the quarter is 5,648 million USD.

[ADR 0197](0197-a-year-with-the-dates-of-a-quarter-gives-way.md) drops a quarter that equals a filed value of the year.
Here no filing gives the value of the year, so that rule cannot see the error.

The same 10-K gives the operating income and the pretax income twice: once with the dates of the year, and once with the
dates of the quarter. Both amounts are the same, and the nine months are not zero. So the filing itself shows that it gives
amounts of the year the dates of the quarter.

## Assumptions

- A filing gives one line of the year the dates of the quarter, and no line shows the true quarter. Then its other
  amounts of money with these dates are also amounts of the year. A report with such a line and a correct quarter of a
  revenue shows that this is false.
- A revenue or a cost of three months seldom exceeds the nine months before it. A company that earns most of its revenue
  in the last quarter shows the opposite, so this assumption alone proves nothing.

## Decision

1. **Another amount of money of the same filing is the proof.** That line has the same amount with the dates of the
   quarter and with the dates of the year, and ADR 0197 proves the quarter wrong. It also gives the dates of the year.
   An amount per share is no proof, because it does not add over the year.
2. **A line with the true quarter stops the rule.** If the filing gives an amount of money or an amount per share a
   quarter that differs from its year, the filing also reports quarters, and nothing proves the other lines wrong.
3. **Only lines with one direction change**, such as a revenue or a cost. The amount must be larger than every value of
   the nine months. A net income can have any quarter, so the nine months prove nothing about it.
4. **A filed value of the year always wins.** The rule changes no line that has one, from any filing. A year that a
   conflict blocks also stops the rule.
5. **The amount keeps its rule and its inputs.** The inputs name the filed fact with the dates that the filer gave it.

## Options Considered

Measured on 2026-12-27 on the `candidates` dataset of `development`, transform version 53, with 16,349 entities. The
build has a later version, so the counts after a series run can differ.

| Option | Companies |
| ------ | --------- |
| **Proof from another line of the filing (chosen)** | 16 |
| No proof from another line, only an amount larger than the nine months | 813, without segment values |

- **No proof from another line.** This option also changes a company that earns most of its revenue in the last quarter.
- **The sum of the income statement as the proof.** For L3Harris, the revenue less the cost of revenue and the general
  expenses is 2,195 million USD, and the operating income is 2,110 million USD. The sum does not close, so it proves
  nothing.
- **Effect.** 96 values of a year appear, and 96 quarters lose the amount of the year. 19 of the years at 7 companies are
  values of the company, and 77 are segment values. No filed value of a year changes.
- **An amount per share as a proof.** This option also corrects the entity 0001385849 for 2016. An amount per share does
  not add over the year, so a wrong year of it looks like a proof.
- **A proof with two amounts.** SunTrust gives its pretax income for 2011 one amount with the dates of the quarter and
  another with the dates of the year. The rule stops there, although the segments with the dates of the quarter add up
  to the filed year. This stop costs 13 segment values of the year, all of SunTrust.
- **Check against the same filing.** The restored segment values add up to the filed total of the year. The products
  of HF Sinclair for 2024 give 28,580 million USD, and the segments of L3Harris for 2025 give 21,865 million USD.

## Consequences

- `TRANSFORM_VERSION` goes up. The next series run computes every company again.
- `gold.line_facts` names no facts for a fourth quarter that the pipeline derives from such a year, because it expects an
  input with the length of a year. The company file also names no fact for a restored segment revenue.
- The rule skips a line that can be a gain or a loss, such as a net income or the operating cash flow. If a filing gives
  such a line only the dates of the quarter, its year stays empty.

## Sources

- The dataset `candidates` of the project `arkad-dev-516509`, read on 2026-12-27. The script was not committed.
- The filings 0000202058-26-000015 and 0000202058-25-000173 of L3Harris, 0000750556-12-000053 of SunTrust, and
  0001915657-26-000016 of HF Sinclair, read on 2026-12-27 from that dataset.
