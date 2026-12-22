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
2. **Else gold compares the classes, if both filings count the same classes above zero.** Gold
   rounds each ratio to the nearest split ratio first, by the rule for totals. The filing shows a
   split only if every class gives the same split ratio. If a class is missing in one of the two
   filings, gold finds no split. Gold compares only the counts of the place `class`. The member
   names the class.
3. **The version of a rule does not count** in the comparison, because two versions can hold the
   same filed value.
4. **Each rule compares a filing with the latest earlier filing that is usable for that rule**, for
   the same date. For the rule for totals, a filing is usable if it has a total that is not blocked
   and not in a wrong scale. For the class rule, a filing is usable if it counts at least one class
   above zero, and no class is blocked or in a wrong scale. A class with a count of zero does not
   count, and the scale check does not read it.
5. **The two rules count one split once.** Gold takes the filings of a date in the order of filing.
   If a filing between the two filings of a pair already shows a split for that date, by either
   rule, gold first divides the ratio of the pair by the ratio of that split. Gold divides only a
   pair whose own ratio is a split ratio, so a pair with a ratio of 1 stays without a split. This
   holds for the same date only. A company often leaves an older date as it was, and a division there gives a
   false reverse split.

## Options Considered

| Option | Finds | Misses or gets wrong |
| ------ | ----- | -------------------- |
| **A (chosen): every class shows the same split ratio** | A split of the whole company | A split next to a class that does not split. Earnings per share then stay unadjusted |
| B: any class shows a split ratio | Every split | A split of one class. If only class B splits 50 for 1, this option also divides the earnings per class A share by 50 |
| C: the largest class decides | Most splits | The same case as B, if the class that splits is the largest one |
| D: no split without a total | Nothing | Each split of these companies |
| E: the ratio that the company files, `StockholdersEquityNoteStockSplitConversionRatio1` | The splits that a company files with this element | Not measured, see "Open Questions" |

A misses a split, and the page then shows a jump that a reader can see. B and C change values that
are correct.

## Consequences

- A class that the company files on the element of common shares, but that does not split, hides the
  split. ADR 0143 measured that 0.6% of these class facts name preferred stock and 0.2% name
  treasury stock.
- A filing that counts only some of the classes stays usable, so it can hide a split.
- A split that a filing shows for another date nine or more months later counts twice, as for totals
  today. STA-907 holds this case.
- Two splits that filings show for one date can give a wrong ratio, if the filings alternate between
  a total and classes. If the ratio of both splits together is no split ratio, gold misses the
  second split.
- The rule reads only `CommonStockSharesOutstanding`. A company that files only the element
  `SharesOutstanding` of US GAAP gets no split. 11 of the 105 Notes fixtures file it without a
  count of common shares outstanding.
- Until STA-896 and the full refresh, a class sum in the mirror still counts as a total.

## Open Questions

- Can the filed ratio of option E replace the comparison? It is a value as filed, so it fits
  ADR 0143 better. 8 of the 105 Notes fixtures hold it, from 3 companies. The filed ratios are 3
  (CIK 104169), 6 (CIK 910521), and 10 (CIK 1375365). No one has counted the splits that have no
  filed ratio. A query on `as_is_facts` answers this, after the free BigQuery quota resets on
  2027-01-01. It must count the companies without a filed total apart, because the class rule serves
  mainly those. If the ratio
  covers most splits, a new ADR supersedes this one.
- How many splits does the rule miss? No one has counted them. The free BigQuery quota of December
  2026 is used.

## Sources

- `gold/sql/split_events.sql` at commit `6b5a71c`, read on 2026-12-22: the comparison of totals.
- The 105 fixtures in `xbrl/src/tests/fixtures/data/notes/`, read on 2026-12-22: the filed ratios.
- The table shows cases by reasoning, not by a count in dev.
