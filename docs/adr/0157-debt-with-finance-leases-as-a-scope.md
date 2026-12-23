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
lease obligations. Progressive reports only `DebtInstrumentCarryingAmount`, the principal.

A **scope** says how the coverage of a value differs from its standard concept.
[ADR 0049](0049-concepts-before-2018-and-the-cash-scope.md) added the first one,
`ExcludesRestrictedCash`, and says that a second scope reopens its decision 6: a closed group derives
and checks only values of one scope.

## Assumptions

- Finance leases are a small share of the long-term debt of a bank or an insurer. A bank with a large
  share would make the value misleading.
- A filer that tags a discount or an issuance cost does so in the same filing and period as the
  principal.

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
6. **`DebtInstrumentCarryingAmount` is a part.**
   `DebtInstrumentUnamortizedDiscountPremiumAndDebtIssuanceCostsNet`, each element below it, and
   `UnamortizedDebtIssuanceExpense` block it. The last one lies in another branch of the calculation
   tree, but filers also report the issuance costs of their debt with it.

## Options Considered

Measured on 2026-12-23 on the as-is facts of the 10-K and 10-Q filings in the Notes files of
February and March 2026: 4,964 filings, 458 of them of banks and insurers.

| Option | New, banks and insurers | New, others | Meaning |
| ------ | ----------------------- | ----------- | ------- |
| **Last alias with a scope (chosen)** | 10 | 110 | The scope names the difference |
| Last alias without a scope | 10 | 110 | A reader cannot see that the value holds leases |
| No mapping | 0 | 0 | JPMorgan Chase has no long-term debt |

- For the 120 new balances, the share of finance leases has a median of 1.2%. One in ten is above
  10.6%, and the highest is near 100%. For the banks and insurers that report the lease value, the
  share is 0.04% to 1.2%.

The part, against a filed `LongTermDebt`. A value is right if it differs by at most 0.5%:

| Elements that block the part | Right | Wrong | New, banks and insurers | New, others |
| ---------------------------- | ----- | ----- | ----------------------- | ----------- |
| **With `UnamortizedDebtIssuanceExpense` (chosen)** | 32 | 29 | 6 | 41 |
| Without it | 39 | 53 | 6 | 57 |

Of the 29 wrong values, 4 are of banks and insurers. The part stays, because the ticket asks for the
debt of Progressive, and no filed total loses to it. A wrong value is most often 0.5% to 3% too
high, because the principal leaves out the discount. Some are far off, because the filer tags the
principal of one instrument only.

## Consequences

- For fiscal year 2025, JPMorgan Chase gets 435,206 million USD, and Progressive gets 6,950.
- The filing of JPMorgan Chase has no `FinanceLeaseLiability`, so its share of leases is unknown. The
  share of MetLife is 0.04%.
- **The value of Progressive is the principal.** Its balance sheet carries 6,897, which is 0.8% less.
  The filing tags no discount, so no rule can see the difference.
- A few companies that are not banks get a value that holds mostly leases. Gold does not show the
  scope, so a reader of gold cannot tell.
- Silver runs again after the merge.

## Open Questions

- Gold has no column for the scope. STA-855 chooses the debt figures of the screener and can add a
  mark.

## Sources

- The facts of the measurement: `as_is_facts` of `source=notes`, unit keys `2026_02` and `2026_03`,
  transform version 11, in the silver bucket of `arkad-dev-516509`. The script was not committed.
- The values of the companies: the same units, filings `0001628280-26-008131` and
  `0000080661-26-000086`.
- The count of empty values: [STA-844](https://linear.app/state-machine/issue/STA-844), accessed
  2026-12-23.
- `xbrl/src/us_gaap/taxonomy.rs` at `2156181`: the 2026 calculation arcs.
