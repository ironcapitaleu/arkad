# ADR 0191: The Earnings per Share of Continuing Operations Stand for the Whole

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The agent of STA-1109 |
| Ticket | [STA-1109](https://linear.app/state-machine/issue/STA-1109), accessed 2026-12-27 |

## Context

Some companies without discontinued operations report their earnings per share only as those of the continuing
operations. The elements are `IncomeLossFromContinuingOperationsPerBasicShare` and
`IncomeLossFromContinuingOperationsPerDilutedShare`. Monster Beverage, Airbnb, and Exelon do so. Our lists held only the
`EarningsPerShare` elements, so these companies had no value.

The two figures are equal only if the company has no income outside its continuing operations. Such income comes from
discontinued operations. In older filings, it also comes from extraordinary items and from a change in an accounting
principle. The figure of the continuing operations leaves it out.

## Assumptions

- A filer with such income reports it, in total or per share, in the same filing. A filing that
  only describes it in text would show this to be false.
- The list does not hold each element of a note on extraordinary items. A filing that reports only such an element
  gets the figure of the continuing operations.

## Decision

1. **The figure of the continuing operations is a part of the earnings per share.** It counts only if the filing
   reports no `EarningsPerShare` element for the period.
2. **A figure per share of such income stops it**, if the value is other than zero in the period.
3. **A total of such income stops it in the whole filing**, in any period and with any value, zero
   included. Some filers report only the total, not the figure per share. Each gain or
   loss below the total stops it too, except the element of decision 4. Tax lines do not, because
   a tax line is no gain or loss. The `DisposalGroup` elements do not, because they also cover disposals that are no
   discontinued operation. `GainLossOnDispositionOfRealEstateDiscontinuedOperations` stops it too. 56 filings of
   the 8 files of 2026 report it, and none loses a value. The list also holds the lines that only older
   releases define.
4. **`DiscontinuedOperationGainLossFromDisposalOfDiscontinuedOperationBeforeIncomeTax` does not stop it.** Kimco
   Realty uses this element for its sales of property (0001193125-26-060760).
5. **The part is not a narrow part** ([ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md)). Decision 1 holds inside one
   filing. If a newer filing reports only the figure of the continuing operations, it replaces an `EarningsPerShare` of
   an older filing. A narrow part gives way to a higher old value, which is wrong after a stock split.

## Options Considered

Measured on 2026-12-27 on the Notes files of the SEC for 2026-02 to 2026-08 and 2026-10. The check divides the net
income by the average number of diluted shares. "Checked" counts the periods with
a net income and a number of shares.

| Option | Diluted values without `EarningsPerShareDiluted` | Checked | Agree within 3% or 0.02 |
| ------ | ------------------------------------------------ | ------- | ----------------------- |
| **A (chosen):** all decisions | 426 | 398 | 396 |
| B: an alias without a condition | 709 | not measured | not measured |
| C: no value | 0 | | |

- The 426 values count each filing and each length of a period. The counts in "Consequences" take each year and each
  quarter of a company once, basic and diluted.
- Option B gives a wrong value for a company with discontinued operations. In filings with both elements, the two differ
  in 2,832 of 4,623 periods.
- Without the lines below the total, the rule can take a wrong value. In filings with both figures per share and only
  such a line net of tax, the two differ in 12 of 106 periods, at Planet Image International and HealthLynked. Both
  report `EarningsPerShare` too, so no value of the 8 files changes.
- With the element of decision 4 in the list, only Kimco Realty changes, and it loses its correct values. In the 6
  periods with both figures and only this element, the two are equal.
- A check of the net income and the shares inside the rule would drop the 28 values that cannot be checked. It needs a
  tolerance, because a filer rounds the shares, and convertible debt changes the income. It gains little here.
- The two values that do not agree belong to Gladstone Capital and Seadrill. Both have convertible debt. The diluted
  figure adds the interest back, so the net income alone does not give it.
- The Notes file of 2012 Q1 tests the elements of the older releases. The rule gives
  478 diluted values. 168 can be checked, and all 168 agree. The others lack a net income or a number of shares. If a
  filer reports one figure for basic and diluted, the check can use the basic number of shares. An element of an older
  release stops 7 filings, and 2 of them report no other element that stops the value.

## Consequences

- 56 companies get values that the release of 2026-12-26 lacks: 153 for years and 358 for quarters.
- 15 values of the release change, at four investment companies: Capital Southwest, Gladstone Capital, Gladstone
  Investment, and Palmer Square Capital. The release shows their net investment income per share. The new values equal
  the net income divided by the shares.
- A company that reports an income of discontinued operations only for an old year gets no value from the filing. An empty
  value is safer than a wrong one.
- If a filing reports a discontinued operation only with the element of decision 4, the value can leave out its gain or
  loss.
- A company with several classes of units, such as Restaurant Brands International LP, still has no value. It reports the
  figure per class only.
- `TRANSFORM_VERSION` goes to 50. Stored units get the values only after a full replay.

## Sources

- The files `2012q1_notes.zip`, `2026_02_notes.zip` to `2026_08_notes.zip` and `2026_10_notes.zip` of
  `https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/`, read on 2026-12-27 in our raw copy
- The 10-K of Monster Beverage for 2025, `0001104659-26-020831`: 1.94 USD per diluted share
