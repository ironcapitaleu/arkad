# ADR 0149: Segment Values Fill a Missing Consolidated Value if the Members Cover the Company

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The project lead asked for the rule, and that a filed consolidated value always wins. The agent of STA-878 chose the test, the concepts, and the order |
| Ticket | [STA-878](https://linear.app/state-machine/issue/STA-878), accessed 2026-12-23 |

## Context

Some companies report a balance sheet value only per part of the company. Berkshire Hathaway splits
its balance sheet into `InsuranceAndOther` and `RailroadUtilitiesAndEnergy`. It files cash,
property, and debt only for these two members of `ProductOrServiceAxis`. So the standardized layer
holds none of the three for the company.

[ADR 0029](0029-segment-values-keep-their-dimensions.md) keeps segment values out of every rule
that makes a consolidated value. This ADR adds the one rule that reads them for that purpose.

In this ADR, a **member** is one pair of an axis and a member name, on an axis of business segments,
regions, or products. A value of a member has this pair as its only dimension. The
members of an axis **cover** the company if they hold all of it, each part once.

The choice binds the `xbrl` crate, the series step of `sec`, and each reader of a consolidated
value in gold.

## Assumptions

- If the assets of the members add up exactly to those of the company, the members hold all of each
  kind of asset. A filled value that a later filing contradicts makes this false.
- A company whose members cover its assets assigns all of its debt to them. The assets do not prove
  it. A company that holds debt outside its members makes this false.

## Decision

1. **The members of an axis cover the company if their `Assets` add up exactly to the filed
   consolidated `Assets`.** All values come from one filing, one date, and one unit. The axis has at
   least two members with `Assets`, and none is negative. A member without `Assets` is no part of
   the test or of a sum. If a later filing restates the consolidated `Assets`, the older filing no
   longer covers the company.
2. **The rule never adds an elimination or a corporate item.** These are the values with the role of
   an elimination or of a corporate item on `ConsolidationItemsAxis`. A member on the tested axis
   counts, whatever its name. If the members need one to reach `Assets`, they do not cover the company,
   and the rule gives no value.
3. **Every covering member must report the concept.** If one does not, the rule gives no value. The same
   holds if a later filing restates the value of a covering member.
4. **The rule fills each standard concept below `Assets` in the roll-up tree, and total debt.** It
   fills no other liability, no equity, and no flow.
5. **The rule runs last.** It fills only a value that no filing reports, no conflict blocks, and no
   other rule gives. No other rule derives a value from its result.
6. **If two axes cover the company and give different values, the rule gives no value.**
7. **The newest filing that reports both the concept and `Assets` for members of one axis decides.** If
   that filing gives no sum, the rule gives no value. It does not try an older filing.
8. **The rule ID names the kind of the axis**, such as `core/segment-sum/product@1`, because `core`
   names no axis.

## Options Considered

Measured on 2026-12-23 on the 10-K and 10-Q filings of the five Notes files in "Sources". A group is
one filing, date, and axis with `Assets` of the company and of two or more members. A comparison is
one group and element with a filed consolidated value and a value of every member.
"Differs" means by more than 0.1%. "Elements" below names the elements.

### Test of Coverage

On the three files of 2026, with 19 balance sheet elements per group:

| Option | Comparisons | Differs | Missing values it fills beyond A |
| ------ | ----------- | ------- | -------------------------------- |
| **A (chosen): the members add up exactly** | 213 | 6 (3%) | |
| B: also with eliminations and corporate items, for members with or without a second pair `OperatingSegments` | 532 more | 108 (20%) | 3 |
| C: also within 0.1% | Not split out | Not split out | 0 |
| D: no test of `Assets` | Not measured | Not measured | Ford's debt, and more |

- With A, the assets of the members equal those of the company, so no elimination is missing.
- B gives wrong values. The eliminations of `Assets` say nothing about those of another concept.
  FTAI Infrastructure's members report liabilities of 1,322 million USD. The company reports 1,918
  million USD.
- C fills nothing more in these files. On Berkshire's assets, 0.1% is 1.2 billion USD, which can hide a
  member.
- D fills a value from a set of members that nothing shows to be complete.

### Concepts

On all five files, for groups that pass test A:

| Elements | Comparisons | Equal | Within 0.1% | Differs |
| -------- | ----------- | ----- | ----------- | ------- |
| Assets below the total: 8 elements | 733 | 698 | 16 | 19 (2.6%) |
| Total debt: 2 elements | 4 | 4 | 0 | 0 |
| `Liabilities` | 84 | 80 | 0 | 4 (4.8%) |

- **`Liabilities` stays out.** Berkshire's income taxes sit outside both members. Its members report
  liabilities of 353,611 million USD at 2021-12-31. The assets less the equity give 443,854 million
  USD.
- **Total debt is in, on weaker proof.** The four comparisons come from two filers, Icahn Enterprises
  and New Residential Investment, at the ends of 2017 and 2018. The assets do not prove it. Without it,
  Berkshire has no debt.
- Of the 5 differences in cash, 4 are NVR and M.D.C. Holdings at the ends of 2017 and 2018. At
  2018-12-31, the consolidated value of M.D.C. also holds its restricted cash of 6 million USD.
- Flows stay out. Members trade with each other, so a sum counts that revenue twice.

### Elements

- **Assets below the total, 8 elements:** `AssetsCurrent`, `AssetsNoncurrent`,
  `CashAndCashEquivalentsAtCarryingValue`, `AccountsReceivableNetCurrent`, `InventoryNet`,
  `PropertyPlantAndEquipmentNet`, `Goodwill`, and `IntangibleAssetsNetExcludingGoodwill`.
- **Total debt, 2 elements:** `DebtAndCapitalLeaseObligations` and
  `DebtLongtermAndShorttermCombinedAmount`.
- **The other 9 of the 19 elements:** `Liabilities`, `LiabilitiesCurrent`, `AccountsPayableCurrent`,
  `DebtCurrent`, `LongTermDebt`, `LongTermDebtNoncurrent`, `LongTermDebtAndCapitalLeaseObligations`,
  `StockholdersEquity`, and `RetainedEarningsAccumulatedDeficit`.
- **Parts are left out.** The measurements read only these elements. A concept such as cash or
  intangible assets can also resolve from a part, and no comparison covers such a value.
- **Without a measurement:** the roll-up tree has nine concepts below `Assets`. No covering group has a
  value of `ShortTermInvestments` for every member, so no comparison exists. The rule fills it by the
  same reasoning as cash.

## Consequences

- Berkshire gets three values at 2025-12-31, from its 10-K (`0001193125-26-083899`), in millions of
  USD:

  | Value | `InsuranceAndOther` | `RailroadUtilitiesAndEnergy` | Sum |
  | ----- | ------------------- | ---------------------------- | --- |
  | `Assets`, the test | 976,000 | 246,176 | 1,222,176, equal to the filed value |
  | Cash and equivalents | 47,719 | 4,158 | 51,877 |
  | Property, plant, and equipment | 31,885 | 184,740 | 216,625 |
  | Debt, with finance leases | 45,763 | 83,318 | 129,081 |

- The cash agrees with a filed total. At 2018-12-31, the sum is 30,361 million USD. With the
  restricted cash of 450 million USD, it equals the filed total of 30,811 million USD.
- Berkshire gets no intangible assets. Only `InsuranceAndOther` reports them.
- **Ford gets no debt.** Its 10-K for 2025 (`0000037996-26-000015`) reports debt per member:
  141,417 million USD for Ford Credit, and 21,919 million USD for the rest of the company. No value
  shows that these two members cover the company. `CompanyExcludingFordCredit` reports no `Assets`.
  The members that do report them add up to 235,791 of 289,160 million USD, and only next to a second axis.
- In the five files, the rule fills 61 values of 13 filers. The count tests each filing alone, before the
  other rules run and without the comparison with a later filing. The filers
  include PACCAR, KKR, NVR, KB Home, and Hertz.
- A filled value can be wrong if the filer rounds, or if its total has another scope than the values of
  its members. The confidence `Computed` and the rule ID mark each filled value.
- Not covered: companies that split their balance sheet on another axis. Textron uses
  `ConsolidatedEntitiesAxis`.
- Not covered: members that report `Assets` only next to a second axis, such as
  `ConsolidationItems` = `OperatingSegments`.

## Open Questions

- A consolidated debt value that differs from the sum of covering members reopens the choice to fill
  total debt.
- A company with a wrong filled value and no rounding reopens test A.

## Sources

- Notes files `2019q1_notes.zip`, `2023q1_notes.zip`, `2026_02_notes.zip`, `2026_03_notes.zip`, and
  `2026_10_notes.zip` in the raw bucket of `development`, read on 2026-12-23. The three files of 2026
  hold 6,114 10-K and 10-Q filings.
- The measurement scripts, in a comment of [STA-878](https://linear.app/state-machine/issue/STA-878),
  accessed 2026-12-23.
- 10-K of Berkshire Hathaway for 2018 (`0001193125-19-048926`), 2022 (`0000950170-23-004451`), and
  2025, and of Ford for 2025, from the same files.
