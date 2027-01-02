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

## Amendment 1 (2026-12-29): The Income for Common Shareholders Replaces the Income of All Owners

Decided by the agent of [STA-1185](https://linear.app/state-machine/issue/STA-1185), accessed 2026-12-29. This amendment
replaces decision 4 for one case. The other decisions stay.

**Reason.** Some filers report the net income of all owners as `NetIncomeLoss`, the element for the net income of the parent. They
report the net income of the parent as the income for common shareholders. NextDecade is an example for 2024: 277.4 million USD in
`NetIncomeLoss` and in `ProfitLoss`, and "Net loss attributable to common stockholders" of 61.8 million USD
(0001612720-26-000009). Our value was the profit of all owners, and the shareholders of the parent had a loss.

**Decision.**

1. **The proven income for common shareholders replaces a filed `NetIncomeLoss` that holds the net income of all owners.** The
   proof is the one of decisions 1 to 3. `NetIncomeLoss` holds the net income of all owners in two cases:
   - `ProfitLoss` has exactly the same value.
   - The filing has no value for `ProfitLoss`, and the sum starts from `NetIncomeLoss`.
2. **If `ProfitLoss` has another value, the filed `NetIncomeLoss` stays.** The filer then reports both incomes.
3. **The replaced amount becomes the net income of all owners** if that figure has no candidate. Its rule is
   `us-gaap/proven-part/net-income@1`.
4. **A replacing value has its own rule,** `us-gaap/replaced-total/net-income-attributable-to-parent@1`. It gives no fourth quarter,
   and no other difference, with a filed `NetIncomeLoss`, because that amount can hold the net income of all owners. Near such a
   value, a missing noncontrolling interest does not count as zero, so `core/roll-up` does not give the same quarter again. Near
   means that the two periods end at most 371 days apart, the longest fiscal year. If the period has a net income of the
   parent of another kind, the interest still counts as zero.
5. **A line of temporary equity counts only if a text names a noncontrolling or minority interest.** The redeemable shares of the
   parent are also temporary equity. Metal Sky Star Acquisition adds their accretion as
   `TemporaryEquityInterestInSubsidiaryEarnings` (0001493152-26-023814).

**Options.** Measured on 2026-12-29 on the Notes files `2026_01` to `2026_06`. The release is the one of the gold build `0f79e0e3` of
2026-12-29.

| Option | Result |
| ------ | ------ |
| **A (chosen): replace only the income of all owners** | 58 periods in 28 filings of 22 companies |
| B: option A, and also replace a `NetIncomeLoss` that differs from `ProfitLoss` | Wrong for companies such as Charles River Laboratories, whose `NetIncomeLoss` already is the net income of the parent (0001100682-26-000022) |
| C: subtract the filed noncontrolling interest from `NetIncomeLoss` | Wrong if the filer reports this interest with the opposite sign. Yalla adds it in its calculation (0001193125-26-168267) |

**Comparison for decision 4 of [ADR 0188](0188-names-from-our-rules-sums-from-the-filing.md).** A script models option A, and
compares each of the 58 periods with the release:

| Result | Periods | Companies |
| ------ | ------: | --------: |
| The release shows the net income of all owners | 47 | 21 |
| The release already shows the net income of the parent | 1 | 1 |
| A translation into another currency, which the release does not show | 3 | 3 |
| Neither a quarter nor a year | 7 | 4 |

- Each of the 22 companies names the line as the income for its shareholders in its income statement. Olin is an example, with 460.2 million USD
  for 2023 in place of 452.0 million (0000074303-26-000027).
- **Decision 5 removes no value.** In the six files, only Metal Sky Star Acquisition has a line that it stops, and its filed
  `NetIncomeLoss` stays.
- **Fourth quarters.** The values of the year 2025 and of its nine months were read from the API `companyfacts` of the SEC, and the
  calculations from the six files. Olin, NextDecade, Curbline Properties, and Zhen Ding Resources report the income of the parent the
  same way in both. Hawaiian Electric Industries does not. Its quarterly report names the preferred stock "of subsidiaries"
  (0000354707-26-000037), and its annual report names no subsidiary (0000354707-26-000008). So the annual value stays, and decision 4
  stops the quarter.
- **Values that decision 4 removes.** A count read the annual and quarterly reports of the 22 companies from `companyfacts`, for all
  years. `companyfacts` holds no labels and no calculations, so the count is an estimate. It finds nine periods in which the net
  income of the parent has no value, and none of the nine values is right:
  - Four fourth quarters: Xeriant (fiscal years 2022 and 2024), Hapi Metaverse (2019), and MicroCloud Hologram (2021). Each one
    subtracts an income of all owners from an income of the parent, or the reverse.
  - Five periods with only a `ProfitLoss`: two half years of MicroCloud Hologram, two quarters of Sharing Economy International, and
    nine months of Sparta Commercial Services. The value was the net income of all owners.

  The count does not see a company that names the same line in two ways, such as Hawaiian Electric Industries. Decision 4 takes no value
  of `NetIncome` from a period with a filed, proven, or subtracted net income of the parent. This includes a fourth quarter from
  two replacing values. If `NetIncome` has no value for that quarter, it gets the income of the parent, which is wrong. A filing with a
  replacing value also gives a `NetIncome`, so this case is not expected. No filing with it is known.
- **A guard for every proven value** would also stop right quarters. Freeport-McMoRan, American International Group, and Realty
  Income report the parent under `NetIncomeLoss` in one of the two reports. The other report has only a proven amount. So a proven value that fills a gap still fits a filed one.
- **Benchmark.** The comparison read the net income of the parent of each benchmark company. No score falls, and no correct figure
  changes.

**Consequences.**

- A company can lose a fourth quarter that is right, if it files no noncontrolling interest for one of the two periods. If it files both,
  `core/roll-up` gives the quarter. This quarter is wrong if the interest has the opposite sign or leaves out some owners.
  FingerMotion files both, and its quarter is right. It reports the income of the parent as `NetIncomeLoss` for nine
  months (0001520138-26-000028), and the income of all owners for the year (0001520138-26-000194). A filed value also stays if the proven one is equal, for
  example with a noncontrolling interest of zero. It then gives no quarter with a replacing value.
- A proven value that fills a gap can still meet a filed income of all owners. Equity LifeStyle Properties is an example: its annual
  report subtracts a preferred dividend of the parent, so the filed value stays (0001628280-26-008722). Its fourth quarter is
  then too high, with and without this amendment.
- The provenance of a derived fourth quarter names the rule by the element. For the net income of all owners, it then says that the
  filing reports no noncontrolling interest, also if the year has the rule of decision 3.
- A filer without a calculation, or with a line that no text explains, keeps the income of all owners in this field.
- `TRANSFORM_VERSION` goes to 82. Stored units get the values only after a full replay.

The program of the measurement is not committed.

## Amendment 2 (2027-01-02): The Amount After the Redemption Adjustment of Other Owners

Decided by the owner for decision 1, and by the agent of [STA-1185](https://linear.app/state-machine/issue/STA-1185), accessed
2027-01-02, for the rest. This amendment changes decision 3 for one case. The other decisions stay.

**Reason.** A redeemable noncontrolling interest is a share of a subsidiary that its owner can sell back to the company. Some
filers adjust it to its redemption value each year, and subtract the adjustment from the net income. They print the net income
of the parent after it. FirstService is an example for 2025: net earnings of 190.7 million USD, a share of other owners of 15.9,
a "Non-controlling interest redemption increment" of 29.8, and "Net earnings attributable to Company" of 145.0
(0001171843-26-000985). Our value was the net income of all owners, because the word "redemption" stopped the rule.

**Decision.**

1. **The net income of the parent is the amount after the adjustment of a redeemable noncontrolling interest.** Such a line counts
   if a text names noncontrolling or minority owners and a text says "redeemable" or "redemption". A text with repurchase, deemed,
   participating, dilution, preferred, ordinary, common, class A, or "possible redemption" still stops the rule. So an accretion of the redeemable stock of the
   parent itself stops it.
2. **`NetIncomeLossAttributableToParentDiluted` counts with the same proof.** Full Truck Alliance reports "Net income attributable
   to Full Truck Alliance Co. Ltd." with it (0001193125-26-153778). The name speaks of dilution, so only the proof shows that the
   amount is the net income of the parent. Dilution also joins the stop words of the original decision 3, which
   the equity of the parent uses too.
   A line with a diluted name that is not also basic counts only if its sum adds no line to the net income. For diluted earnings
   per share, a company can add the share of partners who can convert their units. That sum is no net income of the parent.
3. **The only line that the filer named itself counts with the same proof.** Its name starts with `NetIncome`, and names no
   continuing or discontinued operations. No text of it names other owners, and its value differs from the net income of all owners. If
   two such lines pass, neither counts. Uxin is an example, with "Net loss attributable to Uxin Limited" (0001493152-26-020425).
   If the period has no value for `ProfitLoss`, the sum must add no line to `NetIncomeLoss`. That amount can already be the net
   income of the parent, and the line can add the share of the unitholders.
4. **The Notes reader also keeps the sum of each other element whose name starts with `NetIncome`,** if `ProfitLoss` or
   `NetIncomeLoss` is a line of it.

**Options.** Measured on 2027-01-02. The code ran on all reports in the Notes files `2026_01` to `2026_06`, before and after the change.

| Option | Result |
| ------ | ------ |
| **A (chosen): the amount after the adjustment** | 77 values of 25 companies. 30 replace a filed net income of all owners. 39 differ from the derived value, and 8 are equal to it |
| B: the amount before the adjustment | FirstService, Uxin, and Full Truck Alliance print no such line. It needs a sum that the filer does not make |
| C: every line of the filer without a check of its name | In a script model, takes an amount of the cash flow statement as a net income. Sharing Economy International is an example (0001213900-26-051995) |
| D: a diluted line only if its sum starts from `ProfitLoss` | Loses 6 values of one company. Defense Technologies International files the net income of all owners as `NetIncomeLoss` (0001477932-26-000688) |

- No candidate of another concept changes, apart from three values of `NetIncome` by Amendment 1, decision 3.
- Further examples are Colliers, NIO, NetEase, Flutter, and LyondellBasell. LyondellBasell
  subtracts the dividends on redeemable noncontrolling interests (0001489393-26-000012).
- **Benchmark.** The comparison read the net income of the parent of each benchmark company. No score falls, and no correct
  figure changes.

**Consequences.**

- The net income of the parent plus the filed noncontrolling interest differs from `NetIncome` by the adjustment. `check_roll_ups`
  then gives a finding. A finding removes no value.
- A quarterly report can file `NetIncomeLoss` before the adjustment, and the annual report can prove the amount after it. If
  the annual value fills a gap, the fourth quarter holds the adjustment of the whole year. If the annual value replaces a filed amount,
  Amendment 1, decision 4, stops the quarter.
- A filer without the share of other owners in its calculation keeps the net income of all owners. SunCar Technology is an example
  (0001213900-26-048537).
- The equity of the parent does not use this exception
  ([ADR 0194](0194-the-equity-of-the-parent-from-a-line-of-the-filer.md)).
- `TRANSFORM_VERSION` goes to 91. Stored units get the values only after a full replay.

The program of the measurement is not committed.
