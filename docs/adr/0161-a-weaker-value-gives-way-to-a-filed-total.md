# ADR 0161: A Weaker Value of a Newer Filing Gives Way to a Filed Total

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-977 |
| Ticket | [STA-977](https://linear.app/state-machine/issue/STA-977), accessed 2026-12-23 |

## Context

Inside one filing, a filed total wins over a part, and a part wins over a line total. Across filings,
`core/dedup/newest-filing@1` took the newest filing and read neither the rule nor the scope. If a
later filing left out the total, its part replaced the total of the older filing, with `restated`.

[ADR 0153](0153-interest-expense-of-banks-and-insurers.md),
[ADR 0156](0156-blocking-lines-of-a-line-total.md), and
[ADR 0157](0157-debt-with-finance-leases-as-a-scope.md) added parts, line totals, and a scope. After
the full replay in `development`, 714 annual values of 352 companies had lost a filed total this
way, and 253 of them differed by more than 10%. The cash of Citizens Financial at the end of 2018
fell from 4,074 to 1,229 million USD.

A **narrow part** is an element that filers also report next to the total. A **weaker value** is a
value with a scope, a line total, or a narrow part. Every other value is a **filed total** in this
ADR, also a part that is not narrow.

## Assumptions

- A part cannot be higher than its total. If a newer part is higher, the older total is wrong or
  restated.
- If a filing reports a part and a total, and a later filing reports the same part for the same
  period, the total did not change.

## Decision

1. **A value with a scope never replaces a value without one.** The two do not measure the same thing.
2. **A line total or a narrow part does not replace a higher filed total.** The absolute values count.
3. **The narrow parts are five elements.** These are
   `CashAndDueFromBanks`, `Cash`, `PaymentsOfOrdinaryDividends`, `PaymentsOfDividendsCommonStock`, and
   `InterestExpenseDebt`. Every other part replaces a total as before.
4. **The rule ID marks a narrow part, with the kind `narrow-part`.** The stored candidates hold the
   rule ID already, so the schema of `candidates` stays as it is.
5. **The kept total has `restated` only if a filing before it reports another value.**
6. **The rule covers only values without dimensions.** No one measured segment values.
7. **The derived fourth quarter needs a year and nine months on one basis:** both filed totals, or both
   weaker by their rule. If the bases differ, the rule takes the newest nine months on the basis of
   the year, then the newest year on the basis of the nine months. Otherwise it derives nothing.

## Options Considered

Measured on 2026-12-23 on the `candidates` of `transform_version` 17, for six concepts: cash,
dividends, intangible assets, interest expense, long-term debt, and revenue. In 5,739 series without
dimensions, a part, a line total, or a value with a scope replaced a value that differs by more than
0.5%.

A random sample of the as-is files gave the older filing of 762 of them. The sample compares the part
that the older filing reported with the part of the newer one. If the part did not change, the total
stands. If the part equaled the total before and then changed, the company restated.

| Newer value | Total stands | Restated | Unclear |
| ----------- | ------------ | -------- | ------- |
| `Cash`, lower | 30 | 6 | 13 |
| Common dividends, lower | 6 | 0 | 3 |
| Ordinary dividends, lower | 0 | 0 | 1 |
| `InterestExpenseDebt`, lower | 18 | 1 | 25 |
| Line total of cash, lower | 2 | 0 | 0 |
| Line total of `Revenue`, lower | 17 | 3 | 2 |
| Debt with finance leases, lower or higher | 39 | 1 | 10 |
| **Sum of the chosen rule** | **112** | **11** | **54** |
| `FiniteLivedIntangibleAssetsNet`, lower | 7 | 10 | 10 |
| `InterestExpenseNonoperating` and `InterestExpenseOperating`, lower | 0 | 4 | 44 |
| The two revenues from contracts, lower | 20 | 27 | 126 |
| `SalesRevenueGoodsNet` and `SalesRevenueServicesNet`, lower | 16 | 8 | 4 |
| `OilAndGasRevenue`, lower | 0 | 0 | 1 |
| **Sum of every part, line total, and scope** | **155** | **60** | **239** |

"Lower" compares the absolute values. "Unclear" means that the older filing did not report the part, or that both changed.

| Option | Clear cases where the total stands and stays | Restatements lost |
| ------ | -------------------------------------------- | ----------------- |
| **Narrow parts, line totals, and scopes (chosen)** | 112 | 11 |
| Every part, line total, and scope | 155 | 60 |
| The newest filing always | 0 | 0 |

- **The chosen rule** changes 1,202 series of 548 companies. In the clear cases of the sample, it is
  right in 112 of 123.
- **Every part, line total, and scope** also drops the restatements of a discontinued operation, which companies
  often file under a new element.
- **The history of the company** does not separate the cases. For `Cash`, the part equals the total in
  another period for all 6 restatements, but also for 13 of the cases in which the total stands.
- **A narrow part in the revenue lines** is left out. Their share of restatements is one third.

The derived fourth quarter, for the interest expense, the dividends, and the revenue. A quarter is
right if it differs by at most 2% from the fourth quarter that a filing gives:

| Year and nine months | Right | Of |
| -------------------- | ----- | -- |
| On one basis | 1,577 | 1,685 |
| On two bases | 48 | 95 |
| On two bases, with the nine months on the basis of the year | 15 | 20 |
| On two bases, with the year on the basis of the nine months | 46 | 59 |

## Consequences

- Each of the examples of STA-977 that was wrong gets its filed total again. PepsiCo keeps the newer,
  higher value.
- About 1 in 11 kept totals hides a restatement. The as-is layer still holds both values.
- `FiniteLivedIntangibleAssetsNet` still replaces a higher total. In 7 of 17 clear cases, that is
  wrong.
- The stored candidates need a full replay, because the kind `narrow-part` is new.
  `TRANSFORM_VERSION` goes to 22.
- Of 1,410 fourth quarters with two bases, 703 get inputs on one basis, and 707 stay empty. Decision
  7 adds this condition to the rule of [ADR 0160](0160-fourth-quarter-of-one-basis.md).
- A new part needs the decision narrow or not.

## Open Questions

- The sample holds no line total of dividends or intangible assets that is lower, and 2 of cash. A
  sample with more of them reopens decision 2.
- `PaymentsOfOrdinaryDividends` also wins over the common dividends inside one filing. For McCormick,
  it gives 0.8 in place of 451 million USD for fiscal year 2024. This decision does not cover it.

## Sources

- `candidates` and `as_is_facts` of `transform_version` 17 in the silver bucket of
  `arkad-dev-516509`, read on 2026-12-23. The scripts were not committed.
- The counts after the replay: the comment on
  [STA-977](https://linear.app/state-machine/issue/STA-977), accessed 2026-12-23.
- `xbrl/src/core/dedup.rs` at `7390f6a`: the rule before this decision.
