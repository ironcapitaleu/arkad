# ADR 0144: One Standard Concept per Filed Share Count

| Field | Value |
| ----- | ----- |
| Date | 2026-12-22 |
| Decided by | The agent of STA-895, within the decision of the project lead in ADR 0143 |
| Ticket | [STA-895](https://linear.app/state-machine/issue/STA-895), accessed 2026-12-22 |

## Context

[ADR 0143](0143-share-counts-as-filed.md) decides that silver and gold hold each share count as
filed, and that the element of a count tells its kind. It does not say where the counts are stored.
It also leaves one question open: how gold finds a stock split of a company without a filed total.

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
- A company that splits its stock splits every class in the same ratio. A split of one class only
  gives no event.

## Decision

1. **Each element of a share count gets its own standard concept** in the disclosure `ShareCount`.
   No alias list of a count holds two elements.
2. **The rows go into `candidates`.** A row keeps the pair of its class or its component as filed.
   Silver gets no new dataset and no new column.
3. **The concept gives the kind and the measure.** Gold holds both as columns.
4. **Redeemable stock is a kind of its own**, next to common, preferred, and treasury.
5. **A share bought back has no kind.** Its elements do not say which stock the company bought.
6. **The company file gets a new list, `share_counts`.** The section `shares` keeps its shape and
   holds only the dates with a filed total. `schema_version` stays 3.
7. **Gold finds a split by place.** The filed total decides if both filings have one. Else every
   class that both filings count must show the same ratio.
8. **The class sum goes last**, so that no page breaks:
   1. Silver adds the new concepts (STA-903). The total stays.
   2. Gold mirrors every count and finds splits by place (STA-904). Then it writes `share_counts`
      (STA-898).
   3. The frontend reads `share_counts`, and `shares.classes` for a file without that key (STA-899).
   4. Silver removes the class sum and the rule for copied classes (STA-896).
   5. On the day of step 4, one full replay and one full refresh of gold bring the history to the
      same rules.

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
bought back and 0 shares bought into treasury for the first quarter of 2025. The definitions of the taxonomy separate these
elements too.

C stores the same fields as `candidates` a second time.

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
- Gold can adjust per-share values of such a company for splits, because `split_events` no longer
  needs a total.
- One share can appear in several rows, such as a class and a component. No layer below the
  frontend adds rows, so no layer counts a share twice.
- `candidates` grows by the rows of 12 more concepts and by the rows of the components. Its daily read in gold stays under the guard of
  2 GB, or `refresh_mirror` fails before it reads a row. STA-903 measures the growth on one unit.
- The stored history needs one full replay and one full refresh of the gold mirror. Both cost
  money, so the project lead starts them.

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
- Linear document
  [Findings: Which Share Counts Companies Report (STA-894)](https://linear.app/state-machine/document/findings-which-share-counts-companies-report-sta-894-db36428fc92d),
  accessed 2026-12-22: 3,141 companies report redeemable shares above zero. In 1,689 filings, these
  shares close the gap between the class sum and the cover page.
- `src/lib/company/parseCompanyFile.ts` of `ironcapitaleu/frontend` on `dev`, read on 2026-12-22:
  `shares_outstanding` takes numbers only.
