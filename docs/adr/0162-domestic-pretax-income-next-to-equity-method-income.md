# ADR 0162: Domestic Pretax Income Next to Equity Method Income

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-950 |
| Ticket | [STA-950](https://linear.app/state-machine/issue/STA-950), accessed 2026-12-23 |

## Context

The standard concept `PretaxIncome` has one alias and two parts. This ADR uses short names:

| Name | Element |
| ---- | ------- |
| Alias | `IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest` |
| Wider part | `IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments` |
| Domestic part | `IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic` |
| Foreign amount | `IncomeLossFromContinuingOperationsBeforeIncomeTaxesForeign` |
| Equity method income | `IncomeLossFromEquityMethodInvestments` |

A part gives the value if the filing reports no concept that blocks it. The wider part leaves out equity
method income, so that income blocks it. The domestic part comes from the tax note. It is the whole if
the filing reports no foreign amount. The taxonomy does not say whether it holds equity method income.
The choice binds the stored values of `PretaxIncome` for filers of every industry.

## Assumptions

- A filer that reports only a domestic amount uses it as its whole pretax income.
- The filers of 2023 to 2025 represent the older filings.

## Decision

1. **Equity method income blocks the wider part, but not the domestic part.** A filing with a domestic
   amount and equity method income, but no other pretax amount, gives the domestic amount.
2. **The wider part blocks the domestic part.** If equity method income blocks the wider part, the
   domestic part does not take its place, and `PretaxIncome` has no value.

## Options Considered

Measured on 2026-12-23 on the frames of EDGAR for 2023, 2024, and 2025. A pair is one filer in one
year with a domestic amount and equity method income other than zero. It has no alias and no foreign
amount other than zero. The 37 pairs of part 1 have no wider part. The 24 pairs of part 2 have one.

The check subtracts income tax from the domestic amount, once as it is and once with equity method
income added. A result fits if it equals `ProfitLoss` or `NetIncomeLoss`. The tolerance is 1% of the
domestic amount plus 1 USD. If the amount is over 100 million USD, it is 0.2%, but at least 1.01 million USD.

| Result | Part 1 | Part 2 |
| ------ | ------ | ------ |
| Only the domestic amount as it is fits, so it holds the income | 30 | 12 |
| Only the sum with equity method income fits, so it leaves the income out | 0 | 1 |
| Both fit, because the income is small | 5 | 5 |
| Neither fits | 1 | 6 |
| The filer reports no income tax | 1 | 0 |

The options for part 1:

| Option | Values of the 37 pairs | Wrong values shown by the check |
| ------ | ---------------------- | ------------------------------- |
| **A (chosen): the income does not block the domestic part** | 37 | 0 |
| B: the income blocks both parts | 0 | 0 |

- A keeps the value of filers such as Eversource Energy, KB Home, and PulteGroup.
- B gives up each of these values and prevents no error that the check shows.

The options for part 2:

| Option | Values of the 24 pairs | Right values given up | Wrong or doubtful values stopped |
| ------ | ---------------------- | --------------------- | -------------------------------- |
| **C (chosen): the wider part blocks the domestic part** | 0 | 12 to 17 | 7 |
| D: the domestic part takes the place of a blocked wider part | 24 | 0 | 0 |

- C won because no value is better than a wrong one. The amount of 7 of the 24 pairs is wrong or
  not explained, such as the one of OUTFRONT Media for 2025. For part 1, that holds for 1 of 37.
- D gives more values, but a part rule cannot tell the right ones from the wrong ones. For a value
  without dimensions, it reads only whether the filing reports another concept. The check above
  compares amounts, and no part rule has that form.
- A split by country often leaves equity method income out. The fixtures hold 57 periods with a
  domestic amount, a foreign amount, equity method income, and the alias or the wider part. The sum
  of the split leaves the income out in 34 and holds it in 23.

## Consequences

- `PretaxIncome` is too low for a filer that reports only a domestic amount and leaves equity method
  income out of it. The sample holds no such filer.
- A filing with a blocked wider part gets no value, also if its domestic amount is right, as for
  Diamond Hill Investment Group.
- A wider part of zero does not block. If equity method income blocks it, the domestic part counts.
- A wider part that a filing reports only on a segment also blocks the domestic part. The filing then
  gets no value.

## Open Questions

- The pairs where neither fits are not explained: Altair International for 2023 in part 1, and Jazz
  Pharmaceuticals, Dole, and Dolphin Entertainment in part 2.
- A part rule that compares amounts reopens part 2. It can accept the domestic amount if the amount
  less income tax equals net income, or if it equals the wider part plus equity method income.
- A filer that reports only a domestic amount and leaves the income out reopens part 1.

## Sources

- The frames API of EDGAR, `https://data.sec.gov/api/xbrl/frames/us-gaap/<element>/USD/CY<year>.json`,
  for the five elements of "Context", `IncomeTaxExpenseBenefit`, `ProfitLoss`, and `NetIncomeLoss`
  ([EDGAR Application Programming Interfaces](https://www.sec.gov/search-filings/edgar-application-programming-interfaces),
  accessed 2026-12-23).
- The Notes fixtures in `xbrl/src/tests/fixtures/data/notes/` at commit `08cfd967`: the consolidated
  values of four quarters in each `num.tsv.gz`.

## Amendment 1 (2026-12-26): A Calculation Can Prove the Wider Part

Decided by the agent of [STA-1107](https://linear.app/state-machine/issue/STA-1107), accessed 2026-12-26.

Equity method income still blocks the wider part. If the calculation linkbase of the filer subtracts the income tax from the
wider part, the part counts ([ADR 0185](0185-the-tax-line-proves-a-pretax-income-part.md)). Decisions 1 and 2 hold for every
filing without this proof.
