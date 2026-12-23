# ADR 0163: The Cost of Treasury Shares Stands In for the Cash Paid for Buybacks

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-983 |
| Ticket | [STA-983](https://linear.app/state-machine/issue/STA-983), accessed 2026-12-23 |

## Context

`ShareRepurchases` is a line of the financing cash flow. It had one alias, `PaymentsForRepurchaseOfEquity`,
and one part, `PaymentsForRepurchaseOfCommonStock`. Some companies report this line only with an
element of their own. Fiserv does so in the cash flow statement of each checked 10-Q since 2015, and in
its 10-Ks since the one for 2019. The element is
`PaymentsForRepurchaseOfCommonStockAndPaymentsRelatedToTaxWithholdingForShareBasedCompensation`.
So `ShareRepurchases` had no value for Fiserv, and `shareholder_returns` in gold was too low.

This ADR uses two short names:

| Name | Element |
| ---- | ------- |
| Cash | One of the two elements of `ShareRepurchases` above |
| Cost | `TreasuryStockValueAcquiredCostMethod`, the cost of the shares taken into the treasury |

The cost is a line of the statement of equity. It is no cash flow, and it differs from the cash in three
ways: the date of the payment, the excise tax, and the shares withheld for the taxes of employees.

## Assumptions

- A filer without the cash element uses the cost as a filer with both elements does. No filed value can
  check the gained values.
- The 10-Ks of early 2015 and of February and March 2026 represent the years between them.

## Decision

1. **The cost is the last part of `ShareRepurchases`.** The cash wins if a filing reports it.
2. **Its value carries the new scope `CostOfTreasuryShares`.** The rule of the value has the kind
   `narrow-part`, so no quarter is the difference of a cost and a cash value.
3. **The cost counts only if the statement of equity holds it.** The filing must report the same value
   above zero for one member of the axis `EquityComponents` in the same span. A note can hold the cost since
   the start of a program. Southern Copper reports 2.9 billion USD this way.
4. **The cost gives no value next to another element for repurchased shares.** These are
   `StockRepurchasedDuringPeriodValue` and `StockRepurchasedAndRetiredDuringPeriodValue`. Then the cost can
   hold only the withheld shares. Viant reports a cost of 3 million USD next to 38 million USD of
   repurchased shares.
5. **Gold shows a value with this scope as it shows a value with none.** `shareholder_returns` counts it.
6. **The cost never replaces the cash of an older filing.**
   [ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md) gives this rule for each value with a scope.

## Options Considered

Measured on 2026-12-23 on the 10-Ks of the Notes files of the SEC. A pair is one filing and
one fiscal year. The left columns compare the cost with the cash if the filing reports both. "Gained"
counts the pairs with a cost and no cash.

10-Ks of February and March 2026:

| The cost counts if | Pairs with both | Within 1% | Within 5% | Off by more than 25% | Cash is zero | Gained pairs | Gained companies |
| ------------------ | --------------- | --------- | --------- | -------------------- | ------------ | ------------ | ---------------- |
| It is above zero | 1,527 | 1,214 | 1,383 | 81 | 20 | 131 | 62 |
| The statement of equity also holds it | 1,279 | 1,037 | 1,181 | 57 | 17 | 97 | 44 |
| **No other element holds repurchased shares either (chosen)** | 1,105 | 909 | 1,038 | 28 | 16 | 75 | 34 |

10-Ks of the first quarter of 2015:

| The cost counts if | Pairs with both | Within 1% | Within 5% | Off by more than 25% | Cash is zero | Gained pairs | Gained companies |
| ------------------ | --------------- | --------- | --------- | -------------------- | ------------ | ------------ | ---------------- |
| It is above zero | 1,597 | 1,315 | 1,427 | 91 | 25 | 143 | 80 |
| The statement of equity also holds it | 1,419 | 1,186 | 1,279 | 68 | 24 | 101 | 52 |
| **No other element holds repurchased shares either (chosen)** | 1,254 | 1,056 | 1,134 | 53 | 24 | 87 | 47 |

The gap, for all industries. A name search finds the own elements, so a few hits are no buyback:

| Filings | 10-Ks | With the cash | Own buyback element and no cash | Of these, with the cost |
| ------- | ----- | ------------- | ------------------------------- | ----------------------- |
| February 2026 | 1,603 | 1,156 | 36 | 19 |
| March 2026 | 1,361 | 673 | 68 | 22 |
| First quarter of 2015 | 2,823 | 1,659 | 79 | 12 |

- **A map of the own elements, one by one (rejected).** Each company has its own element, and it can
  change the element in each filing. A list of about 100 companies needs a check each year.
- **The cost without a scope (rejected).** A reader of silver cannot tell the cost from the cash.
- **A block if the cost equals the tax payment for withheld shares (rejected).** In 2026 it removes 7 of
  the 75 gained pairs, all below 11 million USD. It needs a second kind of check.
- **No value if the filing reports any tax payment for withheld shares (rejected).** Fiserv reports one, so
  it stays empty.

## Consequences

- Fiserv gets 4,744 million USD for 2023, 5,549 for 2024, and 5,601 for 2025.
- **The cost can be lower than the cash.** For the first nine months of 2025, the cost of Fiserv is 5,399
  million USD, and its own element has 5,695, which also holds the tax payments.
- **Some values hold only withheld shares.** Plug Power, Vaxart, and Advance Auto Parts get one. The
  doc of the scope names this case. Gold does not show the scope.
- **Some right values stay out.** The cost of Belden is right, but no member of the statement of equity
  holds it.
- Of the 34 gained companies of 2026, 22 have an own buyback element, such as Range Resources, Evercore, and
  APA. The other 12 have no line that the name search finds, such as BlackRock and CNH Industrial.
- Most companies with an own element and no cost stay empty, such as Progressive.
- A stored value changes only after a replay of the filing, which the project lead starts.

## Open Questions

- `StockRepurchasedDuringPeriodValue` and `StockRepurchasedAndRetiredDuringPeriodValue` can also stand for
  the cash. This ADR does not measure them as a source.
- Gold has no column for the scope. A mark on the page of a company needs one.

## Sources

- The Financial Statement and Notes data sets of the SEC for the first quarter of 2015 and for February and
  March 2026: `sec/notes/` in the raw bucket of `arkad-dev-516509`, read 2026-12-23. The scripts
  were not committed.
- The values of Fiserv: filing `0000798354-26-000009`, and its 10-Qs for the first quarters of 2015, 2019, and
  2026 and the second and third quarters of 2026.
- [ADR 0157](0157-debt-with-finance-leases-as-a-scope.md), the earlier scope that gold shows.
