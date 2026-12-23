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

Measured on 2026-12-23 on the frames of EDGAR for 2023, 2024, and 2025. The sample is each filer and
year with a domestic amount and equity method income other than zero, but with no alias, no wider part,
and no foreign amount other than zero. It holds 37 pairs of filer and year. The check compares the domestic amount less
income tax with net income, once as it is and once with equity method income added.

| Result | Pairs |
| ------ | ----- |
| Only the domestic amount as it is fits, so it holds the income | 30 |
| Only the sum with equity method income fits, so it leaves the income out | 0 |
| Both fit, because the income is small | 5 |
| Neither fits | 1 |
| The filer reports no income tax | 1 |

| Option | Values of the 37 pairs | Wrong values shown by the check |
| ------ | ---------------------- | ------------------------------- |
| **A (chosen): the income does not block the domestic part** | 37 | 0 |
| B: the income blocks both parts | 0 | 0 |

- A keeps the value of filers such as Eversource Energy, KB Home, and PulteGroup.
- B gives up each of these values and prevents no error that the check shows.

The wider part blocks the domestic part because a split by country often leaves equity method income
out. The fixtures hold 57 periods with a domestic amount, a foreign amount, equity method income, and
the alias or the wider part. The sum of the split leaves the income out in 34 and holds it in 23.

## Consequences

- `PretaxIncome` is too low for a filer that reports only a domestic amount and leaves equity method
  income out of it. The sample holds no such filer.
- A filing with a blocked wider part gets no value, also if its domestic amount is right.
- A wider part that a filing reports only on a segment also blocks the domestic part. The filing then
  gets no value.

## Open Questions

- The one pair where neither fits, Altair International for 2023, is not explained.
- A filer that reports only a domestic amount and leaves the income out reopens part 1.

## Sources

- The frames API of EDGAR, `https://data.sec.gov/api/xbrl/frames/us-gaap/<element>/USD/CY<year>.json`,
  for the five elements of "Context", `IncomeTaxExpenseBenefit`, `ProfitLoss`, and `NetIncomeLoss`
  ([EDGAR Application Programming Interfaces](https://www.sec.gov/search-filings/edgar-application-programming-interfaces),
  accessed 2026-12-23).
- The Notes fixtures in `xbrl/src/tests/fixtures/data/notes/` at commit `1e670ee`: the consolidated
  values of four quarters in each `num.tsv.gz`.
