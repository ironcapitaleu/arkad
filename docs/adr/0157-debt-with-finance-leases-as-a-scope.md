# ADR 0157: Debt With Finance Leases Is a Scope of the Total Long-Term Debt

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The project lead chose the last alias and the scope on 2026-12-17. The agent of STA-936 chose the rest |
| Ticket | [STA-936](https://linear.app/state-machine/issue/STA-936), accessed 2026-12-23 |

## Context

`LongTermDebtIncludingCurrentMaturities` had one alias, `LongTermDebt`. It was empty for 720 of 940
banks and 129 of 217 insurers in gold on 2026-12-23. JPMorgan Chase reports only
`LongTermDebtAndCapitalLeaseObligationsIncludingCurrentMaturities`, which also holds the finance
lease obligations. Progressive reports `LongTermDebt` only with members, and the principal,
`DebtInstrumentCarryingAmount`, without one.

A **scope** says how the coverage of a value differs from its standard concept.
[ADR 0049](0049-concepts-before-2018-and-the-cash-scope.md) added the first one,
`ExcludesRestrictedCash`, and says that a second scope reopens its decision 6: a closed group derives
and checks only values of one scope.

## Assumptions

- Finance leases are a small share of the long-term debt of a bank or an insurer. A bank with a large
  share would make the value misleading.

## Decision

1. **`LongTermDebtAndCapitalLeaseObligationsIncludingCurrentMaturities` is the last alias of
   `LongTermDebtIncludingCurrentMaturities`.** `LongTermDebt` wins if a filing reports both.
2. **Its value carries the new scope `IncludesFinanceLeases`.**
3. **Decision 6 of ADR 0049 stays as it is.** The concept is in no closed group, so no group can mix
   the new scope with another one.
4. **The sum check of the maturity ladder skips a total with a scope.** The ladder holds no finance
   leases.
5. **Gold shows a value with this scope as it shows a value with none.** A cash value with
   `ExcludesRestrictedCash` stays out of gold.
6. **`DebtInstrumentCarryingAmount` gives no value.** It is wrong more often than right, and no
   blocking element changes that.

## Amendment 1: A Value With a Scope Gives Way to the Total

- **Date:** 2026-12-23
- **Reason:** [ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md) decides
  which value counts if a newer filing reports only a value with a scope.
- **Decision:** for a value without dimensions, a value with leases never replaces an older
  `LongTermDebt`. The alias stays as it is.
- **Consequence:** the consequence "A newer lease value replaces an older `LongTermDebt`" no longer
  holds. A newer `LongTermDebt` still replaces an older value with leases.

## Options Considered

Measured on 2026-12-23 on the as-is facts of the 10-K and 10-Q filings in the Notes files of
February and March 2026: 4,964 filings, 458 of them of banks and insurers.

| Option | New, banks and insurers | New, others | Meaning |
| ------ | ----------------------- | ----------- | ------- |
| **Last alias with a scope (chosen)** | 10 | 110 | The scope names the difference |
| Last alias without a scope | 10 | 110 | A reader cannot see that the value holds leases |
| No mapping | 0 | 0 | JPMorgan Chase has no long-term debt |

- Of the 120 new balances, 96 also report `FinanceLeaseLiability`. For these, the median share of
  leases is 1.1%, and 10 are above 10%. In 5 of them, such as the one of Graybar
  Electric, the whole value is finance leases. The share of the other 24 is unknown.
- 7 of the 10 new balances of banks and insurers report the liability. Their share is 0.04% to 1.2%.

The principal as a part, against a filed `LongTermDebt` in one filing. A value is right if it differs
by at most 0.5%. Measured on the Notes files of February to October 2026. In each row, a discount or
an issuance cost also blocks the part:

| Elements that also block the part | Right | Wrong | Wrong by more than 10% | New balances |
| --------------------------------- | ----- | ----- | ---------------------- | ------------ |
| None | 117 | 175 | 77 | 523 |
| Any of 12 debt types, such as `SubordinatedDebt` | 67 | 138 | 55 | 367 |
| Any principal with a member | 22 | 56 | 33 | 277 |

- The new balances have no filed total to check them, and a similar share of them can be wrong.
- The cause is the discount that the filer does not tag, or a principal of one instrument only.
- `LongTermDebt` with the member `CarryingReportedAmountFairValueDisclosure` is a better source. It is
  right in 200 of 251 balances. Progressive files 6,897 million USD with it, the value of its balance
  sheet. A total from a member needs a rule of its own (STA-976).

## Consequences

- For fiscal year 2025, JPMorgan Chase gets 435,206 million USD.
- The filing of JPMorgan Chase has no `FinanceLeaseLiability`, so its share of leases is unknown. The
  share of MetLife is 0.04%.
- **Progressive stays empty.** Its principal is 6,950 million USD, 0.8% above its balance sheet.
- **A newer lease value replaces an older `LongTermDebt`.** The order of the list holds inside one
  filing. Across filings, the newest filing wins and reads no scope. In nine months of filings, this
  happens for 28 of 7,866 balances. In 15 of them the value differs, and it carries `restated`
  although the company restated nothing. For Phreesia, 2.7 becomes 100.1 million USD. A newer
  `LongTermDebt` that replaces an older lease value also carries `restated` if the two differ.
- At least 5 new balances, none of a bank, hold only leases. Gold does not show the
  scope, so a reader of gold cannot tell.
- Silver runs again after the merge.

## Open Questions

- Gold has no column for the scope. STA-855 chooses the debt figures of the screener and can add a
  mark.
- [STA-977](https://linear.app/state-machine/issue/STA-977), accessed 2026-12-23, decides whether a
  part, a sum, or a value with a scope of a newer filing can replace a filed total.
- [STA-976](https://linear.app/state-machine/issue/STA-976), accessed 2026-12-23, adds the rule that
  reads the total from the member. Progressive needs it.

## Sources

- The facts of the measurement: `as_is_facts` of `source=notes`, unit keys `2026_02` and `2026_03`,
  and `2026_02` to `2026_10` for the principal and the replaced values,
  transform version 11, in the silver bucket of `arkad-dev-516509`. The script was not committed.
- The values of the companies: the same units, filings `0001628280-26-008131` and
  `0000080661-26-000086`.
- The count of empty values: [STA-844](https://linear.app/state-machine/issue/STA-844), accessed
  2026-12-23.
- `xbrl/src/us_gaap/taxonomy.rs` at `2156181`: the 2026 calculation arcs.
