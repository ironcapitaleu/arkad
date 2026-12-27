# ADR 0116: A Segment Gets Its Revenue From a Part Only if the Filing Shows the Part Is the Whole

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-05 ([STA-774 comment `e6915da8`](https://linear.app/state-machine/issue/STA-774#comment-e6915da8), accessed 2026-12-05) |
| Date | 2026-12-05 |
| Deciders | The project lead |
| Ticket | [STA-774](https://linear.app/state-machine/issue/STA-774/feature-part-rule-gives-segment-revenue-from-a-component-only-when-the) (accessed 2026-12-05) |

## Context

The part rule of the `xbrl` crate gives a segment `Revenue` from one part alone, such as
`SalesRevenueGoodsNet`. Before 2019, some filers tag the goods of a segment with
`SalesRevenueGoodsNet` and the rest of its revenue with a concept that no list of the rule holds,
such as `ContractsRevenue`. The rule then shows the goods as the whole revenue of the segment.

A **checked part** is one of the five parts of `Revenue` below `SalesRevenueNet`:
`SalesRevenueGoodsNet`, `SalesRevenueServicesNet`, `UtilityRevenue`, `ElectricUtilityRevenue`, and
`OilAndGasRevenue`. The **consolidated value** is the `Revenue` without dimensions of the same
filing and span.

The SPIKE STA-767 measured the effect on 2026-12-05
([STA-767 findings](https://linear.app/state-machine/document/sta-767-findings-does-a-revenue-component-alone-give-the-revenue-of-a-b844afc5222a),
accessed 2026-12-05):

- 5,467 of 213,808 segment `Revenue` values in the scope of gold (2.6%) come from a checked part.
  Every one has a fiscal year end between 2014 and 2019-02-02.
- In 9 of 11 10-K checks, the part is the whole revenue of the segment. Cerus 2017 and Anadarko
  2017 are only a part.
- If the filing reports the part without dimensions at the consolidated value, the part is the
  whole. This test keeps 5,077 values (92.9%) and drops both partial cases.

The project lead accepted option 4 of the SPIKE on 2026-12-05
([STA-767 comment](https://linear.app/state-machine/issue/STA-767/spike-does-a-revenue-component-alone-give-the-revenue-of-a-segment),
accessed 2026-12-05). The option needs a rounding allowance. The SPIKE ran with an allowance of
0.5% but did not choose it for a check inside one filing. This ADR records the rule and the size of the allowance. Silver
stores the result in `standardized_facts`, so a change of either one needs a new silver run.

## Decision

1. **A checked part gives a segment `Revenue` only if the same filing reports the part without
   dimensions in the same span, and its absolute value lies within the allowance of the
   consolidated value.** Without a consolidated value, the checked part gives no segment value.
   The part rule of `Revenue` is `us-gaap/part/revenue@2`.
2. **The allowance is 50 basis points (0.5%) of the consolidated value.** The constant
   `WHOLE_PART_ALLOWANCE_BASIS_POINTS` in `xbrl/src/core/alias.rs` holds it.
3. **The other parts of `Revenue` and the parts of every other standard concept get no check.**
   The contract revenue parts give segment values in filings after 2018, and the SPIKE measured
   only the checked parts.

## Amendment 1: The Interest on Debt of a Segment

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of [STA-844](https://linear.app/state-machine/issue/STA-844), accessed 2026-12-23 |

Decision 3 gives the check to the parts of `Revenue` only. `InterestExpenseDebt` is now a part of
`InterestExpense`, and in 44 of 68 values with a filed total it is not the whole
([ADR 0153](0153-interest-expense-of-banks-and-insurers.md)). So a segment that reports only its
interest on debt would show it as its whole interest expense.

`InterestExpenseDebt` gets the check of decision 1 too. The other parts still get none.
`InterestExpenseOperating` can show the same pattern, but it is not the whole in only 2 of 21
values.

## Amendment 2: The Lease Income of a Segment

| Field | Value |
| ----- | ----- |
| Date | 2026-12-25 |
| Decided by | The agent of [STA-1020](https://linear.app/state-machine/issue/STA-1020), accessed 2026-12-25 |

`OperatingLeaseLeaseIncome` is a part of `LeaseIncome`. In 57 of 73 periods with a filed total, it is not the
whole ([ADR 0151](0151-statement-lines-per-template.md), Amendment 5). It gets the check of decision 1 too.

`LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense`, a part of `FuturePolicyBenefits`, also
has the check.

## Amendment 3: The Filed Total of a Utility

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The agent of [STA-1112](https://linear.app/state-machine/issue/STA-1112), accessed 2026-12-26 |

`RegulatedAndUnregulatedOperatingRevenue` is an alias of `Revenue`, not a part
([ADR 0056](0056-revenue-of-banks-utilities-and-producers.md), Amendment 4). Oncor reports it for one line of a
product (0001193311-26-000007), so it gets the check of decision 1 too. Filings after 2019-02-02 report it, so the
counts of the SPIKE do not cover it. Amendment 4 of ADR 0056 holds its segment count.

## Options Considered

The allowance, measured on 2026-12-05 with the facts of the SPIKE.

| Option | Largest rounding it covers | Partial cases of the SPIKE it drops |
| ------ | -------------------------- | ----------------------------------- |
| Exact equality | None | 2 of 2 |
| **50 basis points (chosen)** | A value rounded to millions, on a revenue of 100 million | 2 of 2 (the closer, Anadarko, differs by 7.9%) |
| 10 basis points, as the roll-up checks | A value rounded to millions, on a revenue of 500 million | 2 of 2 |
| Half a unit of the coarser `decimals` of the two facts | Each rounding exactly | 2 of 2 |

- 50 basis points is the allowance of the SPIKE run that kept 92.9% of the values. So the measured
  share holds for the rule.
- Exact equality drops a filing that rounds `Revenues` to thousands and the part to millions.
- 10 basis points drops such a filing below a revenue of 500 million.
- An allowance from `decimals` is exact, but a fact can carry `INF` or no `decimals`, and the
  SPIKE measured no run with it.

## Consequences

- Gold reads each segment `Revenue` that silver gives, with no list of concepts and no mark.
- Silver drops at most 390 segment values of 61 companies, all from fiscal years 2014 to 2018.
- A filing whose checked part lies within 0.5% of the consolidated value but leaves out a line
  smaller than 0.5% keeps the part. The SPIKE found no such case.
- A filing that restates its total next to an old value of the part loses the segment value.
- Silver runs again after the merge.

## Open Questions

- If a filing after 2019-02-02 gives a value from a checked part, the measurement is out of date.
  Run the count of the SPIKE again.

## Sources

- [STA-767 findings](https://linear.app/state-machine/document/sta-767-findings-does-a-revenue-component-alone-give-the-revenue-of-a-b844afc5222a),
  accessed 2026-12-05: the counts, the 11 cases, and the 0.5% allowance of the run.
- [STA-767 comment](https://linear.app/state-machine/issue/STA-767/spike-does-a-revenue-component-alone-give-the-revenue-of-a-segment),
  accessed 2026-12-05: the acceptance of option 4 by the project lead.
- `xbrl/src/core/roll_up_check.rs` on `main` at `7557ec79`: the tolerance of 10 basis points of
  the roll-up checks.
