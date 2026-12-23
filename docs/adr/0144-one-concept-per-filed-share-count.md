# ADR 0144: One Standard Concept per Filed Share Count

| Field | Value |
| ----- | ----- |
| Date | 2026-12-22 |
| Decided by | The agent of STA-895, within the decision of the project lead in ADR 0143 |
| Ticket | [STA-895](https://linear.app/state-machine/issue/STA-895), accessed 2026-12-22 |

## Context

[ADR 0143](0143-share-counts-as-filed.md) decides that silver and gold hold each share count as
filed, and that the element of a count tells its kind. It does not say where the counts are stored,
or what the company file holds.

Silver has one standard concept for a count today, `SharesOutstanding`. The alias rule takes the
first element of a list that a filing reports, and it drops the others. So two elements in one
list can lose a filed count.

The choice binds `xbrl`, silver, gold, the company file, and the frontend.

In this ADR, a **place** is what a count refers to in a filing: the whole company, one class of
stock, or one component of equity.

## Assumptions

- A count with no pair, or with one pair on a share-class axis, covers what a page needs. In the
  105 Notes fixtures of `xbrl`, 87 filings report shares bought back. Each of the 87 has such a
  count. If a scan of dev finds more than 5% of these filings without one, the decision is open
  again.

## Decision

1. **Each element of a share count gets its own standard concept** in the disclosure `ShareCount`.
   No alias list of a count holds two elements.
2. **The rows go into `candidates`.** A row keeps the pair of its class or its component as filed.
   Silver gets no new dataset and no new column.
3. **The concept gives the kind and the measure.** Gold holds the concept and both of them.
4. **Redeemable stock is a kind of its own**, next to common, preferred, and treasury.
5. **A count has no kind if its element does not name the stock.** This holds for the buyback
   counts and for `SharesOutstanding` and `SharesIssued` of US GAAP.
6. **The company file gets a new section, `share_counts`.** It holds the counts as filed, the filing
   date of each value, and the stock splits that gold finds. Gold multiplies no count of this
   section by a split. The section `shares` keeps its shape and holds only the dates with a filed
   total. `schema_version` stays 3.
7. **The class sum goes last**, so that no page breaks:
   1. Silver adds the new concepts (STA-903). The total stays.
   2. Gold mirrors every count and finds splits per class (STA-904). Then it writes `share_counts`
      (STA-898).
   3. The frontend is ready to read `share_counts` (STA-899). It is not released yet.
   4. Silver removes the class sum and the rule for copied classes (STA-896).
   5. On the same day, one full replay and one full refresh of gold bring the history to the same
      rules. The frontend is released after the export of the gold files.

## Amendment 1: A Limit of 100 Days in the Screener, and No Gap for a Missing Total

Date: 2026-12-23. Decided by: the agent of [STA-896](https://linear.app/state-machine/issue/STA-896),
accessed 2026-12-23. Reason: a company that now counts its shares only per class keeps its last total
in `gold.shares`, so the screener showed a total of any age.

1. **The screener holds the latest total only if its date is at most 100 days before the latest quarter
   end.** An older total stays out, and so does its change over a year. A company without a quarter
   keeps its latest total.
2. **The limit is about one quarter.** In dev on 2026-12-23, 11,842 companies had a total and a
   quarter. For 511 of them the total was more than 100 days older than the quarter, and for 210 of
   the 511 more than a year. For another 316 it was 8 to 100 days older. A limit of 7 days drops
   these 316 too.
   These counts are from before the replay of STA-896, so the totals still include the class sums. For
   up to 1,732 more companies, only a class sum lies within the 100 days, and up to 1,262 of them
   have no other total at any date. Both are upper limits: a class sum hides a count on the component
   of common stock, and the replay gives that count as the total.
3. **`SharesOutstanding` has the cadence `WhenFiled` too.** A filing that counts its shares only per
   class has no total, so a missing total is no gap. The cost: silver reports no gap in the totals of
   a company that files them.

Consequences:

- A company that changes to counts per class keeps its last total for one more quarter.
- A company with a total only in its 10-K shows a count after its 10-K and after the next 10-Q, and
  no count for the rest of the year.

Source: `gold.shares`, `gold.screener`, and `gold.mirror_share_totals` in dev, on 2026-12-23.

## Options Considered

Where the counts are stored:

| Option | Keeps each filed count | New storage | Work in gold |
| ------ | ---------------------- | ----------- | ------------ |
| **A (chosen): one concept per element, in `candidates`** | Yes | None | Reads more concepts from files that it reads today |
| B: one concept per kind and measure, with alias lists | No | None | The same as A |
| C: a new dataset `share_counts` | Yes | A dataset, its manifests, its view, and its replay | A second ledger |

B loses counts. The fixtures hold filings with two buyback elements for one period and one place,
and the two values differ. Filing `0001104659-26-019419` reports 81,996 shares bought back and
1,246,190 shares bought into treasury for 2025. Filing `0001558370-25-007380` reports 9,606 shares
bought back and 0 shares bought into treasury for the first quarter of 2025. The definitions of the
taxonomy separate these elements too.

C stores the same fields as `candidates` a second time.

How the section `share_counts` handles stock splits:

| Option | Wrong values |
| ------ | ------------ |
| **A (chosen): the filed value, its filing date, and the list of splits** | None. The frontend decides which counts a split changes |
| B: one split factor per value | A split of common stock often leaves preferred and authorized shares as they are. A factor of 10 shows 1,000,000 preferred shares as 10,000,000 |

What the company file holds for a date without a filed total:

| Option | Effect on a reader of version 3 |
| ------ | ------------------------------- |
| **A (chosen): the date is only in `share_counts`** | None. The file already leaves out a date without a total |
| B: the date is in `shares` with an empty total | The frontend rejects the file, because it reads each total as a number |

Which places count, for the 87 fixtures with shares bought back:

| Places | Filings with a count |
| ------ | -------------------- |
| Whole company, class | 67 |
| **Whole company, class, component of equity (chosen)** | 87 |

## Consequences

- A company that files its shares only per class has no value in the screener for the shares
  outstanding and for their change over a year.
- One share can appear in several rows, such as a class and a component. No layer below the
  frontend adds rows, so no layer counts a share twice.
- `candidates` grows by the rows of 16 more concepts and by the rows of the components. STA-903
  measures the growth on one unit. If the daily read of gold passes 2 GB, `refresh_mirror` fails
  before it reads a row, and a person starts the mode `full`.
- The stored history needs one full replay and one full refresh of the gold mirror. Both cost
  money, so the project lead starts them. Before that day, the new concepts have rows only for the
  units written after step 1.
- `standardized_facts` grows too, because the series step reads each candidate. Its mirror in gold
  grows by the counts of the whole company. No line of a statement reads them.
- `Cadence` gets a third variant, `WhenFiled`, for the 16 new concepts. A quarter without a buyback
  is no gap, so `findings` gets no `Gap` for them. The other checks of the series still run.
- The list has 17 elements. Other share elements, such as `TreasuryStockSharesRetired` and the
  shares issued in a period, have no standard concept. They stay in `as_is_facts`.
- The class rule gets version 3. A stored version 2 drops classes by name, and version 1 drops
  copied classes.

## Open Questions

- How many filings of dev have a count only on another axis, or on two axes at once? The free
  BigQuery quota of December is used, so nobody has measured it. The facts stay in `as_is_facts`.

## Sources

- The files `num.tsv.gz` and `dim.tsv.gz` in `xbrl/src/tests/fixtures/data/notes/`, read on
  2026-12-22: the counts of filings and the two example filings.
- [US GAAP taxonomy 2025, documentation labels](https://xbrl.fasb.org/us-gaap/2025/elts/us-gaap-doc-2025.xml),
  accessed 2026-12-22: `TreasuryStockSharesAcquired` counts shares "being held in treasury",
  `StockRepurchasedDuringPeriodShares` counts shares that "have not been retired and are not held
  in treasury", and `StockRepurchasedAndRetiredDuringPeriodShares` counts shares "repurchased and
  retired".
- The same fixtures: 11 of the 105 filings report `SharesOutstanding` of US GAAP and no
  `CommonStockSharesOutstanding`. Most of these facts sit on the component of common stock.
- Linear document
  [Findings: Which Share Counts Companies Report (STA-894)](https://linear.app/state-machine/document/findings-which-share-counts-companies-report-sta-894-db36428fc92d),
  accessed 2026-12-22: 3,141 companies report redeemable shares above zero. In 1,689 filings, these
  shares close the gap between the class sum and the cover page.
- `src/lib/company/parseCompanyFile.ts` of `ironcapitaleu/frontend` on `dev`, read on 2026-12-22:
  `shares_outstanding` takes numbers only.
