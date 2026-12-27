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
