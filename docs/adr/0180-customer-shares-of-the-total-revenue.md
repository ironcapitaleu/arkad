# ADR 0180: Only a Share of the Total Revenue Counts as a Customer Share

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The agent of STA-1093 |
| Ticket | [STA-1093](https://linear.app/state-machine/issue/STA-1093) (accessed 2026-12-26) |

## Context

A company tags the share of a large customer as `ConcentrationRiskPercentage1`. The same element holds shares of
receivables, of purchases, of one segment, and of one product. Three axes tell them apart: the benchmark, the
type of the risk, and the customer. A **benchmark** is the total that the share refers to. Filers can define
benchmarks of their own, such as `Revenues`. Each later file or page with customers reads the shares that this
decision lets in.

## Assumptions

- A benchmark on the list stands for the total revenue of the company. A report that uses one of them for a part
  of the revenue shows this to be false.
- Silver sorts the dimensions of a fact by axis. A change of this order leaves the table empty.

## Decision

1. **A checked list names each benchmark of the total revenue.** `total_revenue_benchmarks` in
   `gold/sql/refresh_mirror.sql` holds three US GAAP members and the members of filers that state the total
   revenue without a qualifier. A benchmark outside the list gives no row.
2. **A share has exactly the three axes.** A fourth axis, such as a segment, stops the row.
3. **The type is the risk of customers or of government contracts.** A share with the type of a supplier, a
   place, or a product gives no row.
4. **The member stays as filed.** `CustomerA` stays `CustomerA`.

## Options Considered

Measured on 2026-12-26 on the SEC Notes file of February 2026, with the shares of four quarters above 0 and at
most 1. The numbers cover all forms.

| Option | Shares | Companies |
| ------ | ------ | --------- |
| **A (chosen): the checked list** | 2,726 | 508 |
| B: only the three US GAAP members | 2,656 | 497 |
| C: every benchmark but receivables | Not counted | Not counted |

- A keeps 11 companies that B loses. One is Church & Dwight, whose own member `SalesRevenuesGoodsNet` stands for
  its consolidated net sales.
- C lets in shares of one product line, of one segment, of payables, and of premiums. A new member of a filer
  enters without a check.

## Consequences

- 351 shares of 72 companies have the right type and benchmark, but other axes. They give no row.
- A filer that tags a customer with the type of a place gives no row, such as Fresh Del Monte for Walmart.
- A share that a report states in the text only gives no row. Kraft Heinz states about 21% for Walmart in 2025,
  but the Notes file holds only its shares of 2023 and 2024.
- So a count of the companies that name a customer is a count of tagged shares, not of all reports.
- The list does not grow by itself. A new member of a filer needs a check against its report.

## Open Questions

- Which listed company a member stands for. The next part of STA-1093 answers it with a checked list of names.

## Sources

- [SEC Notes file of February 2026](https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/2026_02_notes.zip)
  (accessed 2026-12-26), files `num.tsv`, `dim.tsv`, and `sub.tsv`.
- The annual reports for 2025 of Church & Dwight, Fresh Del Monte, and Kraft Heinz on SEC EDGAR, read on
  2026-12-26.
