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

## Amendment 1: Measurements, and a Total That Covers Only a Part

Date: 2026-12-22. Decided by: the agent of
[STA-904](https://linear.app/state-machine/issue/STA-904), accessed 2026-12-22. Reason: two
measurements in dev answer the open questions on option E and on the splits that the rule misses.
The project lead allowed the BigQuery use before the reset of the free quota.

1. **The comparison stays, and option E stays rejected.** The filed ratio covers too few splits, and
   many filed values are no split ratio.
2. **The class rule stays.** It finds most splits that gold finds from class sums today.
3. **A total decides against the classes only if it covers their time.** This replaces the order of
   decisions 1 and 2 of the section "Decision" for one case. Gold compares two filings by their
   classes, unless a row of totals on one basis covers the time between the two filings. A total on
   another basis breaks the row. A filing without a total does not. Example: the first filing has
   only classes. The second one, after a split, has only a total. The third one has both. The equal
   totals of the second and third filing say nothing about the time before the second one, so the
   classes of the first and third filing decide. If a filing then has a pair of totals and a pair of
   classes, gold takes the pair with the shorter time first, and decision 5 of the section
   "Decision" applies.
4. **The first filing with the total of the later filing gets the split of the classes.** Gold goes
   back from the later filing over the totals of the row, as long as no total changes by 1% or more.
   In the example the second filing gets the split, because its total already counts the new shares.

**The filed ratio.** The sample is every value of the elements
`StockholdersEquityNoteStockSplitConversionRatio1` (13,170 rows) and `StockSplitConversionRatio` (35
rows) in the four Notes files of 2024, from 706 companies. `gold.split_events` holds 352 splits filed
in 2024. A filed ratio is the same if the company files it in 2024, and it lies within 0.5% of the
ratio in gold or of its inverse.

| Totals of the company | Splits in gold | With the same filed ratio |
| --------------------- | -------------- | ------------------------- |
| A filed total | 310 | 131 (42%) |
| Only a class sum | 32 | 17 (53%) |
| Both, or none | 10 | 4 |

A reverse split of 1 for 10 appears as 0.1 and as 10. 294 companies file a ratio and have no split in
gold in any year. 78 companies file a value of 1, 0, or below, and others file ratios such as 0.9141.

**The class rule.** The new `split_events.sql` ran on the tables of `gold` of 2026-12-22, with the
classes that `mirror_share_totals` holds next to its totals. A class without any total is not in that
table, so the run did not cover it.

| Input | Splits kept of 3,946 | Splits gone | New splits |
| ----- | -------------------- | ----------- | ---------- |
| Totals with class sums, as today | 3,946 | 0 | 34 |
| Totals with class sums, and without the class rule | 3,946 | 0 | 17 |
| Totals without class sums, as after STA-896 | 3,897 | 49 | 34 |
| Totals without class sums, and without the class rule | 3,722 | 224 | 4 |

So 224 of the 3,946 splits come from class sums, and the class rule finds 175 of them.

Of the 34 new splits, 17 come from comparing totals without the version of their rule. The other 17 come
from the classes. A review of the 49 by hand gives:

- 36 are no splits. The class sum changed because a company moved shares from one class to another, or
  because a value had another scale. Many are blank-check companies.
- 12 are splits that the rule misses. In 5, one class splits and a small class stays as it is, such as
  Comcast in 2017 and CME in 2012. In 3, the company paid the split in shares of a new class, such as
  Zillow in 2015. In 3, a small class rounds to a ratio outside 0.5%. In 1, the later filing has no
  classes.
- 1 is unclear.

Consequences: the class rule finds 175 splits that need the classes, and misses 12 real ones. For the 12 companies, the shares and the earnings per share before the split stay unadjusted after STA-896.
[STA-912](https://linear.app/state-machine/issue/STA-912), accessed 2026-12-22, holds this case. If one
filing shows two splits of the same ratio, one from the totals and one from the classes, gold counts
them once.

Gold can give a split to a later filing than the first one with the new shares. This happens if a
filing between the two filings of classes has a total, but gold cannot go back to it:

- The later filing has no total on the same basis.
- A total on another basis comes between them.
- A total changes by 1% or more on the way back, such as in a second split.

The split then also adjusts the filing with that total.

Sources, all run on 2026-12-22 in dev:

- The filed ratios: `silver.as_is_facts_all_units` with `source = 'notes'`, the unit keys `2024q1` to
  `2024q4`, and the two concept names, joined with `gold.split_events` on the company.
- The class rule: `gold/sql/split_events.sql` with decisions 3 and 4 of this amendment, in four variants, compared with `gold.split_events` on
  company, filing, and ratio. The variants leave out the rows of `mirror_share_totals` with a rule
  `core/share-total/class-sum`, the classes, both, or none.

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
