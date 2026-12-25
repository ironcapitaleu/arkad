# ADR 0179: A Total That Its Parts and the Income Contradict Gives Way

| Field | Value |
| ----- | ----- |
| Date | 2026-12-25 |
| Decided by | The project lead asked for the fix of the wrong cost totals. The agent of the session chose the rule |
| Ticket | None |

## Context

Some filers put the element of a total on one line of it. State Auto Financial files its line "Other expenses", 7.3
million USD for 2014, as `BenefitsLossesAndExpenses`. Its total, 1,145.9 million USD, is `OperatingExpenses`. James
River files its losses as `BenefitsLossesAndExpenses` for 2015. The 10-K of Peoples Bancorp of North Carolina for 2022
repeats the year 2020 with `NoninterestExpense` on the line "Other". So 8.5 million USD replaced the correct 48.9.

A correct total can also be lower than its parts. Brighthouse Financial reports a gain on market risk benefits inside
its total. For 2022, the total is 2,141 million USD and the parts are 4,421.

In this ADR, the **proven costs** are the revenue less the pretax income and less the other costs between them.

## Assumptions

- The revenue and the pretax income of a filer have the correct elements.
- A correct total leaves out at most 10% of the proven costs.
- If a filing reports no pretax income, the net income plus the income tax takes its place. A discontinued operation can
  break this sum, so `OperatingExpenses` must equal the proven costs that follow.

## Decision

1. **A total of costs gives way if three tests hold.** Its parts add up to more than the total, the proven costs are at
   least as high as the parts, and the total leaves out more than 10% of the proven costs.
2. **The rule runs across filings, before `core/dedup/newest-filing@1`.** The older filing then gives the total again.
3. **The total of a filing meets the values of that filing first.** For each value that the filing lacks,
   the newest value of all filings counts. Otherwise a restated year contradicts the correct total of the original
   year.
4. **`OperatingExpenses` gives the total only if it equals the proven costs** and no filing gives another total. The
   tolerance is 0.1%. It stays no alias, because in most filings it leaves out the claims.
5. **No company has a mapping of its own.** The rule reads only standard concepts and the roll-up tree.

## Options Considered

Measured on 2026-12-25 on the gold release `00219107-9277-4495-bcb9-eab23a680f8f`, on the totals of banks and insurers
that are lower than their parts.

| Option | Wrong totals of a year it finds | Correct totals of a year it drops |
| ------ | ------------------------------- | --------------------------------- |
| **Parts and proven costs (chosen)** | 8 of 8 | 0 of 20 |
| Parts only | 8 of 8 | 20 of 20 |

- **One value per period.** The measurement read the values of the gold release. So it does not test decision 3, and the
  final code did not run on the candidates of each filing.
- **The 8 wrong totals** are six years of State Auto Financial, 2015 of James River, and 2020 of Peoples Bancorp. The
  rule also finds 17 quarters of Donegal Group, which files its losses as the total.
- **The 10% limit.** The totals that the rule drops leave out 30% or more. The total of Fidelity & Guaranty Life for the
  quarter to 2015-09-30 leaves out 6%, and it is not proven wrong.
- **One filing at a time.** The rule could run in the step that reads one filing. The 10-K of Peoples Bancorp for 2022
  also files its net interest income under another element. So it gives no revenue, and the rule finds nothing there.
- **An alias `OperatingExpenses`.** In 22 of 27 filings of insurers, it leaves out the claims.

## Consequences

- A total without a replacement has no value for that period, as for the quarters of Donegal Group. For a bank,
  `core/roll-up/bank-pretax-income@1` can derive the total from the income.
- The parts of State Auto Financial stay too low. It files its claims without those of its affiliates as
  `PolicyholderBenefitsAndClaimsIncurredNet`.
- A fourth quarter from a subtraction runs after the rule. The rule does not test it.

## Sources

- The gold release `00219107-9277-4495-bcb9-eab23a680f8f`, read on 2026-12-25. The script was not committed.
- The Notes files `2015q1`, `2016q1`, `2021q1`, and `2023q1` of the SEC, read on 2026-12-25 from the raw store. The filings
  are 0000874977-15-000012, 0001571049-16-012907, 0001654954-21-003012, and 0001654954-23-003112.
