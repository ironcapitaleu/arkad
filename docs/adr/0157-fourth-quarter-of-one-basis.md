# ADR 0157: The Fourth Quarter Comes From a Year and Nine Months of One Basis

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-944 |
| Ticket | [STA-944](https://linear.app/state-machine/issue/STA-944), accessed 2026-12-23: wrong fourth quarters after a restated year |

## Context

No filing reports the fourth quarter. The rule `core/period/q4-from-fy` subtracts the first nine
months from the fiscal year. Until version 1, it took the newest value of each.

A later 10-K can restate the year alone, for example after the company sells a business. The nine
months then keep the old basis. A **basis** is the set of businesses and accounting rules that a
value covers. Example: the revenue of Dollar Tree for the year to 2023-01-28.

| Value | Filing | Amount |
| ----- | ------ | ------ |
| Nine months | `0000935703-22-000073`, `0000935703-23-000063` | 20,611.0M |
| Year, first filed | `0000935703-23-000016` | 28,331.7M |
| Year, restated | `0000935703-25-000015` | 15,411.5M |

Version 1 gives a fourth quarter of −5,199.5M. The first filed pair gives 7,720.7M.

## Assumptions

- The nine months that a company never restates have the basis of the first 10-K of that year. A
  company that restates its nine months only in a press release or an 8-K shows this to be false.
- The random sample of 500 active companies stands for all companies that the screener shows.

## Decision

1. **If the year changed after its first filing and the nine months did not, the rule takes the year
   as first filed.** In every other case it takes the newest year. Version 2 of the rule does this.
2. **The nine months changed if their newest value disagrees with the newest value known at the first
   filing of the year.** A change before that filing is part of the first basis.
3. **A TTM value that ends at a fiscal year end is the value of the year.** Gold takes the annual
   line instead of the sum of the four quarters.

## Options Considered

Measured on 2026-12-23 on the SEC company facts of a random sample of 500 active companies. The
table counts the derived quarters where only the year changed. "Near" means at most 1.6 times away
from the median of the neighbouring quarters.

| Concept | Quarters | Near with the newest year | Near with decision 1 |
| ------- | -------- | ------------------------- | -------------------- |
| Revenue | 90 | 30 | 73 |
| Cost of revenue | 202 | 118 | 178 |
| Selling, general, and administrative | 218 | 156 | 196 |
| Depreciation and amortization | 241 | 142 | 206 |
| Operating income | 138 | 59 | 80 |
| Share-based compensation | 144 | 88 | 108 |
| Operating cash flow | 212 | 96 | 97 |

- **Newest year and newest nine months** (version 1): the table shows its result.
- **Always the first filed pair:** it breaks quarters that are right today. If only the nine months
  changed, 21 of 46 revenue quarters are near, against 37 with the newest pair.
- **No fourth quarter if the two bases differ:** it gives a gap where a right value exists.

Decision 3 follows from decision 1. The sum of the four quarters keeps the old basis, so it no
longer equals the restated year. The table counts the sampled companies whose revenue growth
changes by more than 1 point if decision 1 runs alone, with a TTM that ends at a year end. The
reference is the growth between the two annual values.

| Filings known on | Companies | Right with version 1 | Right with decision 1 alone | Right with decisions 1 and 3 |
| ---------------- | --------- | -------------------- | --------------------------- | ---------------------------- |
| 2025-03-31 | 7 | 7 | 0 | 7 |
| 2026-03-31 | 4 | 4 | 0 | 4 |

Decision 3 also corrects companies whose filed quarters do not add up to the year: 6 more on
2025-03-31, and 6 more on 2026-03-31.

## Consequences

- The four quarters of a restated year can differ in total from the year.
- A quarter that comes from a first filed year does not carry `restated`, unless the nine months do.
  The year still carries it, and chronology still reports it.
- A TTM that does not end at a year end can still mix two bases, because the first three quarters
  after a restatement and the quarters before it differ. This decision does not cover it.
- A year and nine months that both changed, but in two different ways, still give a wrong quarter.
- `TRANSFORM_VERSION` goes up by 1, so the next series run computes every company again. It reads the
  stored candidates, so the fix needs no replay of the filings.

## Open Questions

- A page that adds up four quarters itself, such as a chart, shows the old total for a restated
  year. If a reader reports it, the page needs the annual line too.

## Sources

- The amounts and the sample: the company facts of `https://data.sec.gov/api/xbrl/companyfacts/`,
  read by 2026-12-23.
- [STA-944](https://linear.app/state-machine/issue/STA-944), accessed 2026-12-23: the measurement of
  the revenue.
