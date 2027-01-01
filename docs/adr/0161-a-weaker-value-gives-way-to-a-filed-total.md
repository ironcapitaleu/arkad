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
   The line totals of two concepts are exceptions, and the newest filing wins, as before: `Revenue`, and
   `ProvisionForCreditLosses`. The line total of the provision comes before its alias, because the filed
   element can cover another amount.
3. **The narrow parts are five elements.** These are
   `CashAndDueFromBanks`, `Cash`, `PaymentsOfOrdinaryDividends`, `PaymentsOfDividendsCommonStock`, and
   `InterestExpenseDebt`. Every other part replaces a total as before. The domestic pretax income
   ([ADR 0162](0162-domestic-pretax-income-next-to-equity-method-income.md)) is no narrow part. It
   counts only if the filing reports no foreign amount, so it is usually the whole.
4. **The rule ID marks a narrow part, with the kind `narrow-part`.** The stored candidates hold the
   rule ID already, so the schema of `candidates` stays as it is.
5. **The kept total has `restated` only if a filing before it reports another value.**
6. **The rule covers only values without dimensions.** No one measured segment values.
7. **A derived quarter needs two values of one kind:** both filed totals, or both weaker by their rule.
   If the year and the nine months are of two kinds, silver takes the newest nine months of the kind
   of the year, then the newest year of the kind of the nine months. Otherwise it derives nothing.
   Gold derives no quarter from two year-to-date values of two kinds. It does not see the
   candidates, so it cannot replace a value.

## Amendment 1: A Parts Total Is a Third Kind

Date: 2026-12-25. Decided by the agent of
[STA-1043](https://linear.app/state-machine/issue/STA-1043), accessed 2026-12-25. Reason: a parts total adds
the parts of a line that the filing does not report, so it knows less than a line total.

1. **Decision 2 also covers a parts total.** It gives way to an equal or higher filed total, narrow part, or
   line total.
2. **Decision 7 has three kinds:** a filed total, a narrow part or line total, and a parts total.

Consequence: [ADR 0173](0173-capital-expenditures-from-the-parts-of-property-and-equipment.md) holds the
measurement.

## Amendment 2: Two More Kinds, and One Pair of Kinds That Fits

Date: 2026-12-25. Decided by the agent of
[STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-25. The kinds `filed-sum` and `none-reported` ([ADR 0177](0177-capital-expenditures-from-the-filed-sums.md))
give way like a parts total. Decision 7 needs two values of one kind. Nine months with the kind `none-reported` are the
exception and fit a year of every kind.

## Amendment 3: A Confirmed Value Comes First

Date: 2026-12-26. Decided by the agent of
[STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-26. Amendment 1 of
[ADR 0177](0177-capital-expenditures-from-the-filed-sums.md) holds the reason and the measurement. A confirmed value is a
filed sum, or a value that the filed sum of its filing confirms.

1. **A confirmed value is no weaker value.** Every other value, a filed total included, gives way to an equal or higher confirmed
   value. This replaces the filed sum in Amendment 2.
2. **Two confirmed values fit in decision 7, whatever their kinds.**

## Amendment 4: Two Zeros Fit in Gold

Date: 2026-12-27. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-27.
It limits the last part of decision 7. In gold, two values of 0 fit, whatever their kinds, if each shorter
value with the same start is also 0. This holds for every line except a pretax income of the kinds `alias` and `proven-part`.
[ADR 0173](0173-capital-expenditures-from-the-parts-of-property-and-equipment.md), Amendment 3, holds the reason and the
measurement.

## Amendment 5: The Closing Cash of a Bank Stays

Date: 2026-12-29. Decided by the agent of
[STA-1203](https://linear.app/state-machine/issue/STA-1203), accessed 2026-12-29. It limits decision 2. A line total or a
narrow part always gives way to a value of the kind `closing-balance`, also if it is higher. Such a value can prove that a line
is no part of the total. [ADR 0156](0156-blocking-lines-of-a-line-total.md), Amendment 2, holds the reason and the measurement.

## Options Considered

Measured on 2026-12-23 on the `candidates` of `transform_version` 17, for six concepts: cash,
dividends, intangible assets, interest expense, long-term debt, and revenue. In 5,739 series without
dimensions, a part, a line total, or a value with a scope replaced a value that differs by more than
0.5%.

A random sample of the as-is files gave the older filing of 762 of them. The sample compares the part
that the older filing reported with the part of the newer one. If the part did not change, the total
stands. If the part equaled the total before and then changed, the company restated.

The table holds the 454 cases in which the newer value is lower, or has a scope. In the other 308, the
newer value is higher and has no scope, so no option keeps the total.

| Newer value | Total stands | Restated | Unclear |
| ----------- | ------------ | -------- | ------- |
| `Cash`, lower | 30 | 6 | 13 |
| Common dividends, lower | 6 | 0 | 3 |
| Ordinary dividends, lower | 0 | 0 | 1 |
| `InterestExpenseDebt`, lower | 18 | 1 | 25 |
| Line total of cash, lower | 2 | 0 | 0 |
| Debt with finance leases, lower or higher | 39 | 1 | 10 |
| **Sum of the chosen rule** | **95** | **8** | **52** |
| Line total of `Revenue`, lower | 17 | 3 | 2 |
| `FiniteLivedIntangibleAssetsNet`, lower | 7 | 10 | 10 |
| `InterestExpenseNonoperating` and `InterestExpenseOperating`, lower | 0 | 4 | 44 |
| The two revenues from contracts, lower | 20 | 27 | 126 |
| `SalesRevenueGoodsNet` and `SalesRevenueServicesNet`, lower | 16 | 8 | 4 |
| `OilAndGasRevenue`, lower | 0 | 0 | 1 |
| **Sum of every part, line total, and scope** | **155** | **60** | **239** |

"Lower" compares the absolute values. "Unclear" means that the older filing did not report the part, or that both changed.

| Option | Clear cases where the total stands and stays | Restatements lost |
| ------ | -------------------------------------------- | ----------------- |
| **Narrow parts, line totals except of `Revenue`, and scopes (chosen)** | 95 | 8 |
| Narrow parts, every line total, and scopes | 112 | 11 |
| Every part, line total, and scope | 155 | 60 |
| The newest filing always | 0 | 0 |

- **The chosen rule** changes 1,089 series of 540 companies by more than 0.5%. In the clear cases of the
  sample, it is right in 95 of 103.
- **Every line total**, also of `Revenue`, changes 141 more series of 24 companies. The kept total then
  stands next to a line total of the next year, so the growth of the revenue compares two kinds. The
  last annual growth of a company has this problem for 6 companies, against 2 with the newest filing.
- **Every part, line total, and scope** also drops the restatements of a discontinued
  operation, which companies often file under a new element.
- **Every line total, and no growth for two kinds**, needs a new column in the table `statement_lines`
  and a kind for each derived quarter, which its rule does not show. It keeps 141 more totals. No
  example of STA-977 needs them.
- **The history of the company** does not separate the cases. For `Cash`, the part equals the total in
  another period for all 6 restatements, but also for 13 of the 30 cases in which the total stands.
- **A narrow part in the revenue lines** is left out. Their share of restatements is one third.

The derived fourth quarter, for the interest expense, the dividends, and the revenue. A quarter is
right if it differs by at most 2% from the fourth quarter that a filing gives:

| Year and nine months | Right | Quarters with a filed value |
| -------------------- | ----- | -- |
| Of one kind | 1,576 | 1,682 |
| Of two kinds | 48 | 98 |
| Of two kinds, with the nine months of the kind of the year | 15 | 21 |
| Of two kinds, with the year of the kind of the nine months | 47 | 61 |

The second and third quarters from year-to-date values, for the same concepts:

| Quarter | Of one kind, right | Of two kinds, right | Of two kinds, without a filed quarter |
| ------- | ------------------ | ------------------- | ------------------------------------- |
| Second | 111,391 of 115,496 | 181 of 360 | 117 |
| Third | 111,641 of 115,650 | 93 of 194 | 95 |

## Consequences

- Each of the examples of STA-977 that was wrong gets its filed total again. PepsiCo keeps the newer,
  higher value.
- About 1 in 13 kept totals hides a restatement. The as-is layer still holds both values.
- `FiniteLivedIntangibleAssetsNet` still replaces a higher total. In 7 of 17 clear cases, that is
  wrong.
- The stored candidates need a full replay, because the kind `narrow-part` is new.
  `TRANSFORM_VERSION` goes to 26.
- Of 1,424 fourth quarters with two kinds, 717 get inputs of one kind, and 707 stay empty. Decision
  7 amends [ADR 0160](0160-fourth-quarter-of-one-basis.md).
- A quarter with a replaced input is right in 62 of 82 cases, against 94% for a
  quarter whose newest inputs are of one kind. The
  rule accepts this, because the alternative is no value for 717 quarters. The quarter has the
  confidence `Derived`, and no finding marks it.
- About 212 second and third quarters of the three measured concepts lose their value in gold. Half of
  the measured ones were wrong. No one measured `InvestmentPurchases`, `InvestmentProceeds`,
  and `ProvisionForCreditLosses`, which also have a line total. The count of 1,424 has the same limit.
- The provision gets no derived quarter from its line total and its filed element, although the two
  agree in 165 of 177 filings. The rule accepts the empty quarter, because the filed element can cover
  another amount.
- A lower domestic pretax income of a newer filing still replaces a filed total. No one measured how
  often.
- A lower line total of `Revenue` still replaces a filed total. The growth of the revenue still compares
  two kinds where the newest filing gives them: in 71 of 58,456 pairs of two years, as before.
- If the newest year and nine months of `Revenue` are of two kinds, the TTM of the screener is `null`.
  This holds for 8 companies with a filing for 2026. Gold cannot tell if silver took a year of the
  right kind, so some of them lose a right value.
- The TTM can still add up two kinds. Example: the fourth quarter comes from two line totals, and the
  10-Qs of the next year report a filed total. The newest filing alone gives the same sum.
- A TTM with an empty quarter is `null`.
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
