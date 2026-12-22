# ADR 0145: Every Class Must Show a Split if the Filing Has No Total

| Field | Value |
| ----- | ----- |
| Date | 2026-12-22 |
| Decided by | The agent of STA-895, within the decision of the project lead in ADR 0143 |
| Ticket | [STA-895](https://linear.app/state-machine/issue/STA-895), accessed 2026-12-22 |

## Context

Gold finds a stock split by comparing the total shares of two filings for one date. The factor
adjusts the shares and the earnings per share of the whole company.
[ADR 0143](0143-share-counts-as-filed.md) removes the sum over the classes. So a company that files
its shares only per class has no total to compare. ADR 0143 leaves the answer to STA-895.

## Assumptions

- A company with several classes splits all of them in the same ratio in most cases. If a review of
  the companies without events finds common splits that this rule misses, the decision is open
  again.

## Decision

1. **If both filings have a total from the same rule and the same members, the total decides.**
2. **Else gold compares each class that both filings count above zero.** Gold rounds each ratio to
   the nearest split ratio first, by the rule for totals. The filing shows a split only if every
   class gives the same split ratio.
3. **The version of a rule does not count** in the comparison, because two versions can hold the
   same filed value.

## Options Considered

| Option | Finds | Misses or gets wrong |
| ------ | ----- | -------------------- |
| **A (chosen): every class shows the same split ratio** | A split of the whole company | A split next to a class that does not split. Earnings per share then stay unadjusted |
| B: any class shows a split ratio | Every split | A split of one class. If only class B splits 50 for 1, this option also divides the earnings per class A share by 50 |
| C: the largest class decides | Most splits | The same case as B, if the class that splits is the largest one |
| D: no split without a total | Nothing | Each split of these companies |

A misses a split, and the page then shows a jump that a reader can see. B and C change values that
are correct.

## Consequences

- A class that the company files on the element of common shares, but that does not split, hides the
  split. ADR 0143 measured that 0.6% of these class facts name preferred stock and 0.2% name
  treasury stock.
- Until STA-896 and the full refresh, a class sum in the mirror still counts as a total.

## Open Questions

- How many splits does the rule miss? No one has counted them. The free BigQuery quota of December
  2026 is used.

## Sources

- `gold/sql/split_events.sql` at commit `6b5a71c`, read on 2026-12-22: the comparison of totals.
- The table shows cases by reasoning, not by a count in dev.
