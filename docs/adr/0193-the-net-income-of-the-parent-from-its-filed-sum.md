# ADR 0193: The Net Income of the Parent From Its Filed Sum

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The owner, for the value of WEC Energy. The agent of STA-1109, for the rule |
| Ticket | [STA-1109](https://linear.app/state-machine/issue/STA-1109), accessed 2026-12-27 |

## Context

`NetIncomeAttributableToParent` comes from `NetIncomeLoss`. Some filers report no such total. They report only
`ProfitLoss` and `NetIncomeLossAvailableToCommonStockholdersBasic`, the **income for common shareholders**. Our value is
then `ProfitLoss` less `NetIncomeLossAttributableToNoncontrollingInterest`.

That value is wrong if the filer has other owners with an element of their own. WEC Energy reports 1,557.5 million USD for
2025. Our value is 1,558.7, because it misses the preferred dividends of a subsidiary, 1.2 million
(0000783325-26-000018). Entergy, CubeSmart, and Alarm.com are further examples.

The element cannot be an alias. Many filers have preferred stock of the parent itself. Their income for common
shareholders is lower than the net income of the parent.

## Assumptions

- The name or the label of a line says if the line belongs to the owners of a subsidiary.
- The filings of 2026 stand for the filings of other years.

## Decision

1. **The income for common shareholders counts as the net income of the parent if the calculation linkbase proves it.**
   One sum gives it from the net income with the weight 1, and the lines give the filed value.
2. **Each other line with a value must belong to other owners.** Its name or a label says noncontrolling, minority, or
   subsidiary. If one of these texts names preferred stock, one of them must name a
   subsidiary.
3. **Some words stop the rule:** accretion, redemption, adjustment, repurchase, deemed, and participating. Such an
   amount is no share of the net income, or the owners of the parent also have a part of it.
4. **The rule only fills a gap.** A period with a filed `NetIncomeLoss` keeps it.
5. **It is a third proof of `add_proven_parts`,** with the rule `us-gaap/proven-part/net-income-attributable-to-parent@1`.
6. **The Notes reader also keeps the sums of this element, and the labels of the income statement** and of the statement of
   comprehensive income.

## Options Considered

| Option | Result |
| ------ | ------ |
| **A (chosen): the linkbase and the words of each line** | Right for WEC Energy, and stops for preferred stock of the parent |
| B: the element as an alias or a part | Wrong for each filer with preferred stock of the parent |
| C: a list of elements for the shares of other owners | Misses the elements that a filer names itself, such as the one of Entergy. WEC Energy uses the general element for preferred dividends, so only its label tells the owner |

**Check of option A.** The code ran on the Notes files of 2026-02 to 2026-08 and 2026-10, before and after. It gives 858 values
of 141 companies. For 754 of them, the derived value was the same. The other 104 values belong to 21 companies. No
candidate of another rule changes.

## Consequences

- The net income of the parent, its other owners, and `NetIncome` do not always add up, because
  `NetIncomeAttributableToNoncontrollingInterest` holds only one group of owners. For 21 of the 858 values, the
  difference is more than 0.1%, so `check_roll_ups` gives a finding. TXNM Energy and Acadia Realty are examples. A finding removes no
  value.
- If a filing reports no noncontrolling interest, `core/roll-up` derives it from the two net incomes. For Alarm.com,
  it is then the share of the redeemable interest.
- A filer whose label does not name the subsidiary gets no value from this rule. PG&E is an example of preferred stock
  that belongs to the filer itself (0001004980-26-000009).
- A quarterly report without the element keeps its derived value. The quarters of a year can then differ from the year by
  the share of the other owners.
- Stored units get the values only after a full replay.

## Sources

- The Notes files `2026_02` to `2026_08` and `2026_10` of the SEC, with their files `cal.tsv`, `pre.tsv`, and `num.tsv`, read on
  2026-12-27.
- The filings 0000783325-26-000018 of WEC Energy, 0000065984-26-000174 of Entergy, 0001298675-26-000010 of CubeSmart,
  0001459200-26-000005 of Alarm.com, and 0001108426-26-000006 of TXNM Energy.
