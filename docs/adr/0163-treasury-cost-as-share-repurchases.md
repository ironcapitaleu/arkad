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

1. **The cost is the last part of `ShareRepurchases`.** It counts only if the filing reports no
   cash in any period, zero included.
2. **Its value carries the new scope `CostOfTreasuryShares`.** The rule of the value has the kind
   `narrow-part`, so no quarter is the difference of a cost and a cash value.
3. **The cost counts only if the statement of equity holds it.** The filing must report the same value
   above zero for one member of the axis `EquityComponents` in the same span. A note can hold the cost since
   the start of a program. Southern Copper reports 2.9 billion USD this way.
4. **The cost also counts only if the filing reports no other buyback element in any period.** These are:
   - `StockRepurchasedDuringPeriodValue` and `StockRepurchasedAndRetiredDuringPeriodValue`. Next to them, the
     cost can hold only the withheld shares. Viant reports a cost of 3 million USD next to 38 million USD of
     repurchased shares.
   - The cash paid for other equity, such as preferred stock and warrants. It says nothing about the cost of
     common shares. One rule for all elements is simpler, and in the measured filings it removes few values.
5. **Gold shows a value with this scope as it shows a value with none.** `shareholder_returns` counts it.
6. **The cost never replaces the cash of an older filing.**
   [ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md) gives this rule for each value with a scope.

## Amendment 1: A Detail of a Related Party Does Not Stop the Cost

Date: 2026-12-25. Decided by the agent of
[STA-1051](https://linear.app/state-machine/issue/STA-1051), accessed 2026-12-25. Reason: the 10-Ks of
Fiserv for 2020 to 2022 report `StockRepurchasedAndRetiredDuringPeriodValue` only for single days and only
for its shareholder New Omaha Holdings. Decision 4 then removed the cost of each year.

1. **Decisions 1 and 4 do not count a value on an axis of a related party.** The axes are
   `RelatedPartyTransaction` and `RelatedPartyTransactionsByRelatedParty`. Such a value is a detail of one
   purchase and says nothing about the others. This holds for the cash and for the repurchased shares.
2. **The value still stops the cost in three cases:**
   - It has the member `NonrelatedParty` on any axis, such as the deprecated
     `RelatedAndNonrelatedPartyStatus`. That member holds the ordinary buybacks.
   - It is above the cost, in any period. In the same period, the cost then holds only a part of the
     buybacks. The rule does not compare the periods, so a purchase of another year also stops the cost. An
     empty value is safer than a wrong one.
   - The cost also has a value on such an axis. The cost without dimensions can then leave out a purchase.
     Titan International, `0000899751-26-000007`, reports 16.4 million USD without dimensions for 2024, and
     57.6 million USD more from a related party.
3. **A value on any other axis still stops the cost**, and so does a value without an axis. A class of
   stock can hold all buybacks of the company.

Measured on 2026-12-25 on the Notes files of the SEC, with all filings of the month. No filing loses a
value, because the amendment only removes a condition:

| Filings | With the cost or a buyback element | With the cost as the value, before | Gained |
| ------- | ---------------------------------- | ---------------------------------- | ------ |
| February 2022 | 1,491 | 22 | 1: Fiserv, `0000798354-22-000004` |
| February 2026 | 1,633 | 19 | 0 |
| March 2026 | 1,107 | 13 | 1: Venu, `0001493152-26-014137` |
| August 2026 | 1,836 | 27 | 0 |

Consequences:

- Fiserv gets 1,635 million USD for 2020 and 2,565 million USD for 2021. The 10-K for 2021 gives no value for
  2019, because the purchase of 588 million USD in 2021 is above the cost of 393 million USD.
- Venu gets 1.5 million USD for 2024, as its own element for the payment. It gets 6.4 million USD for 2025, but
  its own element `AcquisitionOfTreasuryStockFromSaleOfPropertyRelatedParty` shows that it took these shares
  for property and paid no cash. This value is wrong as cash, and the amendment adds it. The cost cannot tell
  the two apart in any filing. The scope `CostOfTreasuryShares` marks the value.
- The amendment helps few companies. The other causes of an empty value stay.

## Options Considered

Measured on 2026-12-23 on the Notes files of the SEC. A pair is one filing and one period: a fiscal year in
a 10-K, and each period of the filing in a 10-Q. The columns "Pairs with both" to "Off by more than 25%"
compare the cost with a cash value other than zero of the same period. There the cash wins, so these
columns show only how well the cost fits. "Pairs without the cash" counts the values that the option adds.

10-Ks of February and March 2026:

| The cost counts if | Pairs with both | Within 1% | Within 5% | Off by more than 25% | Pairs without the cash | Their companies |
| ------------------ | --------------- | --------- | --------- | -------------------- | ---------------------- | --------------- |
| It is above zero | 1,527 | 1,215 | 1,383 | 81 | 131 | 62 |
| The statement of equity also holds it | 1,279 | 1,038 | 1,181 | 57 | 97 | 44 |
| No other element holds repurchased shares in the same period | 1,105 | 910 | 1,038 | 28 | 75 | 34 |
| The filing also has no cash in any period | 1,105 | 910 | 1,038 | 28 | 74 | 33 |
| **Nor any other of these elements in any period (chosen)** | 1,105 | 910 | 1,038 | 28 | 66 | 28 |

10-Ks of the first quarter of 2015:

| The cost counts if | Pairs with both | Within 1% | Within 5% | Off by more than 25% | Pairs without the cash | Their companies |
| ------------------ | --------------- | --------- | --------- | -------------------- | ---------------------- | --------------- |
| It is above zero | 1,600 | 1,326 | 1,439 | 81 | 143 | 80 |
| The statement of equity also holds it | 1,422 | 1,196 | 1,290 | 59 | 101 | 52 |
| No other element holds repurchased shares in the same period | 1,257 | 1,065 | 1,144 | 46 | 87 | 47 |
| The filing also has no cash in any period | 1,257 | 1,065 | 1,144 | 46 | 79 | 42 |
| **Nor any other of these elements in any period (chosen)** | 1,257 | 1,065 | 1,144 | 46 | 69 | 33 |

10-Qs of August 2026:

| The cost counts if | Pairs with both | Within 1% | Within 5% | Off by more than 25% | Pairs without the cash | Their companies |
| ------------------ | --------------- | --------- | --------- | -------------------- | ---------------------- | --------------- |
| It is above zero | 448 | 336 | 396 | 30 | 965 | 432 |
| The statement of equity also holds it | 350 | 273 | 315 | 20 | 822 | 375 |
| No other element holds repurchased shares in the same period | 312 | 241 | 280 | 19 | 765 | 355 |
| The filing also has no cash in any period | 312 | 241 | 280 | 19 | 74 | 28 |
| **Nor any other of these elements in any period (chosen)** | 312 | 241 | 280 | 19 | 70 | 25 |

In the 10-Qs of August 2026, the condition on the cash removes 691 values of 327 companies. These filings report
the cash for the year to date, and the cost also for single quarters. A check of only the periods with
the same end removes 456 of them, because the statement of equity also holds earlier quarters.
The last condition removes 4 more values. NI Holdings reports 2.3 million USD of
`PaymentsForRepurchaseOfOtherEquity` for six months, and a cost of 1.4 million for one quarter.

The gap, for all industries. A name search finds the own elements, so a few hits are no buyback:

| Filings | 10-Ks | With the cash | Own buyback element and no cash | Of these, with the cost |
| ------- | ----- | ------------- | ------------------------------- | ----------------------- |
| February 2026 | 1,603 | 1,156 | 36 | 19 |
| March 2026 | 1,361 | 673 | 68 | 22 |
| First quarter of 2015 | 2,823 | 1,659 | 79 | 12 |

- **A map of the own elements, one by one (rejected).** Each company has its own element, and it can
  change the element in each filing. A list of about 100 companies needs a check each year.
- **The cost without a scope (rejected).** A reader of silver cannot tell the cost from the cash.
- **A block if the cost equals the tax payment for withheld shares (rejected).** In 2026 it removes 6 of
  the 66 gained pairs, all below 11 million USD. It needs a second kind of check.
- **No value if the filing reports any tax payment for withheld shares (rejected).** Fiserv reports one, so
  it stays empty.

## Consequences

- Fiserv gets 4,744 million USD for 2023, 5,549 for 2024, and 5,601 for 2025.
- **The cost can be lower than the cash.** For the first nine months of 2025, the cost of Fiserv is 5,399
  million USD, and its own element has 5,695, which also holds the tax payments.
- **Some values hold only withheld shares.** Plug Power, Vaxart, and Advance Auto Parts get one. Gold does
  not show the scope.
- **Some right values stay out.** The cost of Belden is right, but no member of the statement of equity
  holds it.
- Of the 28 gained companies of 2026, 18 have an own buyback element, such as Range Resources, Evercore, and
  APA. The other 10 have no line that the name search finds, such as CNH Industrial.
- Most companies with an own element and no cost stay empty, such as Progressive.
- **A few years stay empty.** The 10-K of BlackRock for 2025 reports 2025 with another element, and
  2023 and 2024 only with the cost. So this 10-K gives no value for the three years. In the same way, WesBanco
  gets no value for 2023 and 2024, because it paid for preferred stock in 2025.
- If a newer filing reports the cash of a period whose older value is the cost, the value gets `restated`,
  although the company restated nothing.
- The cost is one more narrow part. It extends the list of
  [ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md), Decision 3.
- The silver view `cash_flow_statements` shows the scope in `share_repurchases_scope`.
- A stored value changes only after a replay of the filing, which the project lead starts.

## Open Questions

- `StockRepurchasedDuringPeriodValue` and `StockRepurchasedAndRetiredDuringPeriodValue` can also stand for
  the cash. This ADR does not measure them as a source.
- Gold has no column for the scope. A mark on the page of a company needs one.

## Sources

- The Financial Statement and Notes data sets of the SEC for the first quarter of 2015 and for February,
  March, and August 2026: `sec/notes/` in the raw bucket of `arkad-dev-516509`, read 2026-12-23. The scripts
  were not committed.
- The values of Fiserv: filing `0000798354-26-000009`, and its 10-Qs for the first quarters of 2015, 2019, and
  2026 and the second and third quarters of 2026.
- [ADR 0157](0157-debt-with-finance-leases-as-a-scope.md), the earlier scope that gold shows.
