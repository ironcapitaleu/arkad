# ADR 0204: The Earnings per Share of the Main Share Class Stand for the Company

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The project owner, who chose option A in the chat. The agent of STA-1108 set the tests of decisions 2 to 4 |
| Ticket | [STA-1108](https://linear.app/state-machine/issue/STA-1108), accessed 2026-12-27 |

## Context

Some companies report their earnings per share only per class of shares. Every value then has a dimension on the axis
`ClassOfStock`, and none covers the whole company. Our rules read only values without dimensions, so these companies had no
earnings per share. Hershey, Erie Indemnity, and Hamilton Lane are examples.

In the 10-K and 20-F filings of 2026-02 to 2026-05, 258 companies report the figure of their fiscal year this way. 196 of them
report the same figure for every class with a value.

## Assumptions

- The common stock without a class, or class A, is the main class of a company with two classes.
- A class with the right to give the shares back marks a blank check company. Its classes share the income by a method of
  their own, so none is the main one.

## Decision

1. **The value of the main class stands for the company.** It counts only if the filing gives no value for the whole company in the
   period.
2. **If two or more classes have a value and all are equal, this is the value.**
3. **If they differ, the common stock counts.** Without it, class A counts if the filing reports only one other class, and the
   name of that class does not hold class A. A class with redeemable shares, or a main class with a value of zero, gives no
   value.
4. **If the filing reports one class, it must be the common stock or class A.** A depositary share can stand for several shares.
5. **Preferred stock and warrants are no class** of the common stock.
6. **The value has the scope `PerShareClass`.** So it gives way to a value for the whole company from an older filing.

## Amendment 1 (2026-12-29): Units, Joined Classes, and Three or More Classes

Decided by the agent of STA-1142.

**Context.** Some companies still had no earnings per share, because the rules above did not know their classes. Plains All American reports
the amount per unit on an axis for partners (0001070423-26-000014). Ares has one class whose name joins class A and the nonvoting stock
(0001628280-26-011413). Coca-Cola Consolidated names its common stock `CommonClassUndefined` (0001628280-26-009057). Visa has five classes that differ
(0001403161-26-000134).

**Decision.**

1. **The axes `LimitedPartnersCapitalAccountByClass` and `PartnerCapitalComponents` count next to `ClassOfStock`.** If a filing uses two of
   them, the first one with a class counts, in the order `ClassOfStock`, then these two.
2. **`CommonClassUndefined`, `CommonUnits`, and `LimitedPartner` are the common stock too.** They count only if no class is a class A
   and no second one of them has a value. So a company with class A and partnership units keeps the value of class A.
3. **If the filing reports one class, a name with class A or `UnitsCommon` is enough.** This replaces the test for class A in
   decision 4 above. A partnership names its units `LimitedPartnershipUnitsCommon`, for example. A class with redeemable shares gives no value here either. A depositary share gives none, even if its name holds class A.
4. **If no other test gives a class, class A counts if its shares divide the whole income.** Its value times its average number of
   shares gives the net income of the company in the same currency, within the rounding. The number of shares then counts every other class as shares of
   class A, so its value covers the whole company. A depositary share does not count here either.
5. **Decision 4 of this amendment gives no value in three cases:** two classes A pass, a class lacks its number of shares, or the products of all
   classes add up to the income. In the last case the classes split the income.
6. **The rule IDs go to `@2`**, because the tests change.

**Options.** The pipeline ran on 2026-12-29 on the Notes files `2026_02` and `2026_08`, before and after the change. The program was not
committed.

| Option | Result |
| ------ | ------ |
| **A (chosen):** all decisions | 13 companies get 165 values for years and quarters. No value changes and none goes away |
| B: without the last case of decision 5 | Procaccianti Hotel REIT also gets a value, 0.01 USD for its class A (0001104659-26-094721). Its three classes differ, and the rounding of such a small amount hides it |
| C: class A of any filing with three or more classes | U-Haul shows why not: class A has 0.24 USD and the nonvoting stock 0.44, and most shares are nonvoting (0001193125-26-241850) |

**Consequences.**

- If class A passes decision 4 of this amendment, a company with three or more classes that differ now has a value.
- Visa gets only its diluted amount. Its basic number of class A shares leaves the other classes out.
- Berkshire Hathaway gets the basic amount of its class A, 24,889 USD for the first half of 2026 (0001193125-26-341032). It files no
  diluted one.
- A fund whose classes differ, and a company with tracking stocks, still have no value.
- Decision 1 of this amendment closes the gap for the partner axes that
  [ADR 0216](0216-a-partnership-unit-stands-for-a-share.md) names, as for Plains All American. A partnership that reports the
  amount only on `CapitalUnitsByClass` still has no value.
- `TRANSFORM_VERSION` goes to 83. Stored units get the values only after a full replay.

## Options Considered

Measured on 2026-12-27 on the Notes files of the SEC for 2026-02 to 2026-08 and 2026-10, with the code of this decision, against
the release of the same day. The program was not committed.

| Option | Result |
| ------ | ------ |
| **A (chosen):** all decisions | 385 companies get 654 values for years and 2,055 for quarters. No value of the release changes |
| B: without the scope | The same new values. It also replaces 16 values of the release with another value |
| C: only equal classes | Leaves out Hershey, Erie Indemnity, and each other company whose classes differ |
| D: any single class | In most filings that report a total and one of these classes, the value of a depositary share or of class B differs from the total. Futu reports 1.29 USD per share and 10.31 per depositary share for 2025 (0001104659-26-043451) |
| E: no value | The gap stays |

A check divides the net income by the average number of shares, for the company or for one class. It can test 2,639 of the 2,709
new values, and 2,580 agree within 3% or 0.02. Of the other 59, 19 belong to three filers whose shares or income have the wrong scale.
The rest belongs to 11 companies. Greif is an example: its two classes get unequal parts of the income.

## Consequences

- A company with several classes shows one figure. The figures of the other classes stay in the as-is facts.
- Companies with three or more classes that differ, such as some funds, still have no value.
- A fourth quarter has no value, because earnings per share do not add up over the quarters.
- A company can move from one figure to another between two years, if it changes how it reports its classes.
- Gold can miss a stock split of a company that files its average shares only per class. Its older values then stay on the
  basis from before the split.
- Stored filings get the values only after a full replay. The Notes files before 2026 were not measured.

## Sources

- The files `2026_02_notes.zip` to `2026_08_notes.zip` and `2026_10_notes.zip` of
  `https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/`, read on 2026-12-27 in our raw copy
- The 10-K of Hershey for 2025, 4.34 USD per diluted share of the common stock and 4.05 per share of class B (0001628280-26-008586)
