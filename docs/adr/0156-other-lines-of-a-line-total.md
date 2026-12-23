# ADR 0156: An Other Line Stops a Line Total

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The project lead chose the lines in the ticket. The agent of STA-844 chose the other lines |
| Ticket | [STA-844](https://linear.app/state-machine/issue/STA-844), accessed 2026-12-23 |

## Context

Many filers report the lines of a total and no total. Bank of America reports
`CashAndDueFromBanks` and `InterestBearingDepositsInBanks`. So gold had no `CashAndEquivalents` for
504 of 940 banks and 53 of 217 insurers on 2026-12-23.

A **line total** adds such lines. [ADR 0056](0056-revenue-of-banks-utilities-and-producers.md) added
the first one, for `Revenue`. It has no check for a third line. An **other line** is an element that
belongs to the total but is not in the sum. If a filing reports one, the sum is too low.

## Assumptions

- A filer that reports `FederalFundsSold` next to its cash counts them as cash. The table below holds
  30 filings where this is false.
- A filer reports a third line with a US GAAP element. No rule sees a line under an element of the
  filer.

## Decision

1. **A line total can name other lines. If the filing reports one of them in the period, the total
   gets no value.** An other line blocks as an other part blocks a part, so a value of zero does not
   block.
2. **`CashAndEquivalents`** is `CashAndDueFromBanks` plus `InterestBearingDepositsInBanks`. The other
   lines are `CashEquivalentsAtCarryingValue` with each element below it, and `FederalFundsSold`.
   `CashAndDueFromBanks` alone is a part, with the same other lines and the deposits.
3. **`Revenue` keeps its line total without other lines.**

## Options Considered

Measured on 2026-12-23 on the as-is facts of the 10-K and 10-Q filings in the Notes files of
February and March 2026: 4,964 filings, 458 of them of banks and insurers. "Right" is within 0.5% of
the filed total. "New" is a value where the filing reports no total.

| Option | Right | Wrong | New, banks and insurers | New, others |
| ------ | ----- | ----- | ----------------------- | ----------- |
| **Cash sum, with `FederalFundsSold` as an other line (chosen)** | 97 | 6 | 62 | 0 |
| Cash sum, cash equivalents only | 102 | 13 | 124 | 11 |

`FederalFundsSold` is not below cash in the 2026 calculation tree, so a second check decides it. Of
the new cash values, each with the cash of the statement of cash flows in the same filing gives:

| Other lines | Equal | Different |
| ----------- | ----- | --------- |
| **With `FederalFundsSold` (chosen)** | 40 | 22 |
| Cash equivalents only | 70 | 65 |

- `FederalFundsSold` stops 43 sums that differ and 30 that agree. A total that is too low is worse
  than no value, so it blocks.
- A tree rule that adds every child of a total (Tier 4) would need a value for each child. A bank
  reports no `CashEquivalentsAtCarryingValue`, so that rule gives no value here.

## Consequences

- For fiscal year 2025, Bank of America gets cash of 231,845 million USD, and JPMorgan Chase gets
  343,338.
- **`CashAndEquivalents` can be larger than `CashAndRestrictedCash`.** Some banks, such as State
  Street and Northern Trust, leave interest-bearing deposits out of the cash of their statement of
  cash flows. The balance sheet line then follows the US GAAP tree, and the cash flow line follows
  the filer.
- `CashAndDueFromBanks` alone is a weak part: it meets a filed total in 2 of 15 filings. Of its 20 new
  values, 14 agree with the cash of the statement of cash flows. Some banks report their deposits
  under an element of their own, which no rule sees.
- The part rule changes, so its ID is `us-gaap/part/cash-and-equivalents@2`.
- A bank before 2018 gets a balance for the check of the change in cash
  ([ADR 0052](0052-change-in-cash-against-two-balances.md), Amendment 1).

## Open Questions

- A check of `CashAndEquivalents` against `CashAndRestrictedCash` would find the sums that are too
  low or too high. No rule compares the two.

## Sources

- The facts of the tables: `as_is_facts` of `source=notes`, unit keys `2026_02` and `2026_03`,
  transform version 11, in the silver bucket of `arkad-dev-516509`. The template of each filing:
  `filing_templates` of the same units. The script was not committed.
- The values of the two companies: the same units, filings `0001628280-26-008131` and
  `0000070858-26-000157`.
- The count of empty values: STA-844, "Context".
- `xbrl/src/us_gaap/taxonomy.rs` at `2156181`: the 2026 calculation arcs.
