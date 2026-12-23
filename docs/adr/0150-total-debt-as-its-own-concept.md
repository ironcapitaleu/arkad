# ADR 0150: Total Debt Is a Standard Concept of Its Own

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-878 |
| Ticket | [STA-878](https://linear.app/state-machine/issue/STA-878), accessed 2026-12-23 |

## Context

Some companies report one debt figure that holds short-term and long-term debt together. Two US GAAP
elements hold it:

- `DebtLongtermAndShorttermCombinedAmount`: long-term debt with its current maturities, and
  short-term debt.
- `DebtAndCapitalLeaseObligations`: short-term and long-term debt, and lease obligations.

No standard concept holds this figure. `LongTermDebt` leaves out the current part, `ShortTermDebt`
holds only the current part, and `LongTermDebtIncludingCurrentMaturities` leaves out short-term
borrowings. Berkshire Hathaway reports its debt only as `DebtAndCapitalLeaseObligations`, and only per
segment member. That debt includes short-term borrowings.

The choice binds the `xbrl` crate, the rows of silver, and gold.

## Assumptions

- A filer uses the two elements for its whole debt, not for one instrument. A value without
  dimensions that is smaller than the long-term debt of the filing makes this false.

## Decision

1. **A new standard concept `TotalDebt` holds short-term and long-term debt.** Its aliases are
   `DebtLongtermAndShorttermCombinedAmount`, then `DebtAndCapitalLeaseObligations`.
2. **A value of the second alias carries a scope that says it includes finance leases.** The same scope
   marks the long-term debt with leases that STA-844 maps.
3. **`TotalDebt` is a disclosure of its own kind, outside the roll-up tree.** It spans current and
   noncurrent liabilities, so it has no parent there.
4. **No rule adds `ShortTermDebt` and `LongTermDebt` into it.**

## Options Considered

| Option | Berkshire's debt | Meaning of the concept |
| ------ | ---------------- | ---------------------- |
| **A (chosen): a new concept** | Filled | One meaning |
| B: aliases of `LongTermDebtIncludingCurrentMaturities` | Filled | Some values also hold short-term borrowings |
| C: aliases of `LongTermDebt` | Filled | Some values also hold every debt due within a year |
| D: no concept | Empty | |

- In the Notes files of February and March 2026, 359 filers of a 10-K report one of the two elements
  without dimensions. 137 of them report neither `LongTermDebt` nor `LongTermDebtNoncurrent`. So A
  also gives a debt figure to companies other than Berkshire.
- B breaks the check of the maturity ladder, which compares that total with the maturities of
  long-term debt.
- C counts current debt twice in a sum with `ShortTermDebt`.

## Consequences

- Silver gets rows of one more standard concept, and `transform_version` increases.
- A reader who compares the debt of two companies must read the scope. One value can hold finance
  leases, and another can leave them out.
- A company that reports only `ShortTermDebt` and `LongTermDebt` has no `TotalDebt`.
- [ADR 0029](0029-segment-values-keep-their-dimensions.md), Amendment 4, lets `TotalDebt` carry
  segment values.

## Open Questions

- STA-855 decides which debt figures the screener shows, and which one `net_debt` uses.
- A later rule can add `ShortTermDebt` and `LongTermDebt` into `TotalDebt`. It must first settle the
  finance leases, which only `ShortTermDebt` holds.

## Sources

- Notes files `2026_02_notes.zip` and `2026_03_notes.zip` in the raw bucket of `development`, read
  on 2026-12-23: the counts, and the definitions of the two elements in `tag.tsv`.
- 10-K of Berkshire Hathaway for 2025 (`0001193125-26-083899`), from the same files.
- [STA-844](https://linear.app/state-machine/issue/STA-844) and
  [STA-855](https://linear.app/state-machine/issue/STA-855), accessed 2026-12-23.
