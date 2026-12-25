# ADR 0176: The Investing Sums Come From the Calculation Linkbase of the Filer

| Field | Value |
| ----- | ----- |
| Date | 2026-12-25 |
| Decided by | The product owner, in the free cash flow session |
| Ticket | [STA-1075](https://linear.app/state-machine/issue/STA-1075), accessed 2026-12-25 |

## Context

Of 6,139 active companies, 3,131 have a trailing free cash flow. Most of the others report their purchases of
property under an element that no rule names, often an element of the filer. A longer list of elements never
ends, because each filer can add its own.

A **calculation linkbase** says which elements add up to which total, with a weight of 1 or -1. Two kinds
exist. The one of US GAAP is the same for every filer, and `xbrl` holds it as the calculation tree. The one of
the filer belongs to one filing, and it also holds the elements of the filer. The **investing sums** are the
part of it that adds up to the investing cash flow.

The choice binds the tickets that follow STA-1075: the fetch of the linkbase in the daily run, the rule for
`CapitalExpenditures`, and the check of its coverage.

## Assumptions

- The linkbase of a filing shows every line of its cash flow statement. A sum that differs from the filed total
  shows a filing where this is false.
- The SEC keeps `cal.tsv` in the Notes files, with the same columns.

## Decision

1. **The rule for `CapitalExpenditures` finds the lines in the investing sums of the filing.** It does not
   guess from a list of elements which lines belong to the investing cash flow.
2. **For a filing of the Notes files, the sums come from `cal.tsv`.** For a filing of the daily run, they come
   from the calculation linkbase in its folder.
3. **The present rules stay for a filing without these sums.** This holds for almost every filing before
   `2013q3`.

A later ADR holds the rule itself: how it sorts the lines, and when the value is 0.

## Options Considered

Measured on 2026-12-25 on the latest annual filing of each company. A **control** company has a value for
`CapitalExpenditures` today. A **gap** company has none.

| Option | Control filings whose sums give the filed total | Gap filings whose sums give the filed total |
| ------ | --- | --- |
| **Linkbase of the filer (chosen)** | 148 of 150 | 413 of 533 with no property line |
| Calculation tree of US GAAP | 65 of 130 | 49 of 128 |
| More elements in the present rules | Not measured: it has no sums | The last such rule reaches at most 92 companies ([ADR 0173](0173-capital-expenditures-from-the-parts-of-property-and-equipment.md)) |

- **The linkbase of the filer** shows if the statement is complete. Of the 533 filings, 101 more have no full
  year, 10 have no investing total, and 9 do not add up.
- **The tree of US GAAP** does not hold the elements of the filer, so half of the statements stay incomplete.
- **More elements** help one group of filers at a time.

Coverage of `cal.tsv` in the filings of the selected forms:

| Notes file | Filings | With `cal` rows |
| ---------- | ------- | --------------- |
| `2013q1` | 6,573 | 94 |
| `2013q2` | 8,808 | 89 |
| `2013q3` | 7,677 | 7,098 |
| `2014q1` | 6,904 | 6,860 |
| `2024q1` | 5,770 | 5,613 |

## Consequences

- The transform keeps only the groups with an investing total. For `2024q1`, this adds 12 MB of memory and
  1.8 s.
- In `2024q1`, 822 filings have `cal` rows and no US GAAP investing total as a parent. 282 report in IFRS. 405
  have a cash flow statement without an investing part. In 83, the total has no lines below it. 51 have no sums
  for the cash flow, and 1 has no investing total among its sums.
- The daily run fetches one more file per filing. In a sample of 240 filings, 47 have no `_cal.xml`, only the
  `.xsd`, which can hold the linkbase.
- Two rules exist for one concept, one for each side of `2013q3`.

## Open Questions

- The 405 filings without an investing part look like filings without a linkbase, because the transform keeps
  no group for them. The ticket of the rule decides if it keeps their cash flow group too.
- IFRS filings need the IFRS totals. No ticket covers them yet.
- The same source can replace other lists of elements, such as those for debt. The measured result of this
  rule decides.

## Sources

- `https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/<period>_notes.zip`, `cal.tsv` and
  `sub.tsv`, read on 2026-12-25. The scripts were not committed.
- The instance and the linkbases of the latest annual filings, read from
  `https://www.sec.gov/Archives/edgar/data/` on 2026-12-25.
- The screener file of the site with `as_of` 2026-12-24, read on 2026-12-25.
- `NotesMaps::read` at `e088434`, on the small tables of `2024q1`.
