# Data Quality

The crate `data_quality` holds two tools for the data of arkad: the plausibility checks, and the reader
of the answer key of the benchmark ("Benchmark"). A plausibility check finds the values of a company file
that contradict each other. A **hit** is a date of the file with such a value. It is a suspect, not a
proven fault. A check stops no release and changes no value
([ADR 0180](../docs/adr/0180-plausibility-checks-in-the-export-job.md)).

A company file follows the contract of
[`gold/DESIGN.md`](../gold/DESIGN.md). The crate reads its JSON value and does no I/O.

`PlausibilityReport` holds the hits of each check over many company files.
[`gold/design/daily_build.md`](../gold/design/daily_build.md), "Plausibility Report", says where the
export job writes it.

## Checks

`issued_shown_as_outstanding` and `missing_buyback` read the counts of the place `company` in `share_counts`. The issued shares are
`CommonSharesIssued`. The treasury shares are the absolute value of `CommonTreasurySharesHeld`, or
of `TreasurySharesHeld` for a date without it, because some companies file them with a minus sign.
A date without one of the counts is not tested.

A split with a later filing date than a count multiplies the count by its ratio. So all counts have
the basis of the latest split.

| ID | Check | Hits a date if |
| -- | ----- | -------------- |
| SHR-1 | `issued_shown_as_outstanding` | `shares_outstanding` is within 0.5% of the issued shares, and the treasury shares are at least 2% of the issued shares |
| FIG-2 | `missing_buyback` | A fiscal year has no `ShareRepurchases`, and since the fiscal year end before it the treasury shares rise by at least 2%, and by at least 1% of the issued shares |
| FIG-1 | `missing_newest_period` | It is the latest `period_of_report` in `filings`, and the figures in `financials` end more than 20 days before it or are absent |
| STM-1 | `balance_mismatch` | `Assets` and `LiabilitiesAndEquity` differ by more than 0.5% of the larger one, and by more than 1 million |
| STM-2 | `cash_flow_mismatch` | The operating, the investing, and the financing cash flow differ from `NetChangeInCash` by more than 0.5% of the largest of the four, and by more than 1 million. They do so with `ExchangeRateEffect` and without it |
| STM-3 | `comprehensive_income_mismatch` | `NetIncome` and `OtherComprehensiveIncome` differ from `ComprehensiveIncome` by more than 0.5% of the largest of the three, and by more than 1 million |
| STM-5 | `gross_profit_mismatch` | `Revenue` less `CostOfRevenue` differs from `GrossProfit` by more than 0.5% of the revenue, and by more than 1 million |

The letters of an ID name the group of the check: figures of a company (`FIG`), share counts (`SHR`), or financial
statements (`STM`). The Linear document
["Data Checks: Categories, Groups, and IDs"](https://linear.app/state-machine/document/bbc740d0-b974-4038-9b27-54c1e33f63ec),
accessed 2026-12-27, lists every group.

A value at a threshold of the two checks of share counts is a hit. Their thresholds are a first choice,
not calibrated, and ADR 0180 gives their counts of companies. For `missing_newest_period`, a gap of
exactly 20 days is no hit.

`missing_buyback` tests a year only if the fiscal year end before it is at most 380 days earlier. So
it skips the year after an absent year. A buyback of 0 is a value, so it gives no hit.

`missing_newest_period` allows 20 days, because `period_of_report` of a filing from the financial statement
data sets is the nearest month end. It compares only the last period end of the annual and the quarterly
figures together. So if quarters stop but the year has figures, the company is a hit only from the next
10-Q on. An absent period before the last one gives no hit.

`missing_newest_period` has no rule on age. The date of a hit is the period end of the newest report, so
it shows if the company still files. It does not show when the figures stopped.

The `STM` checks read the lines of each fiscal year and of each quarter. A period without one of the lines of a check is
not tested. A gap at a threshold is no hit. The 1 million is in the currency of the file.

`cash_flow_mismatch` accepts either sum, because the file does not tell if the change in cash holds the exchange rate
effect. `comprehensive_income_mismatch` skips a period with a noncontrolling interest. One line can then hold the share
of the parent and another one the whole group, and the file does not tell which.

A frequent cause of a hit is a period with figures from two filings. A later filing changes one figure, and the file keeps
the other one from the first filing. For General Dynamics at 2025-06-29, the assets come from 0000040533-26-000032, and
the other total comes from 0000040533-25-000035.

## Benchmark

The module `benchmark` reads the answer key. The benchmark is a tool of its own: a check
finds suspects in all companies, and the benchmark compares a few with their true figures. The key is not in
the repository, because the repository is public
([ADR 0190](../docs/adr/0190-the-benchmark-is-a-module-of-data-quality-and-its-key-stays-private.md)).

The key is a CSV file with one row per company, fiscal year, and figure. Its columns are `ticker`, `cik`,
`accession`, `period`, `figure`, `answer`, and `filed_value`. The reader skips other columns, such as notes.

The read stops at:

- A duplicate row, or a key without a row
- An absent column, or a row with too few or too many cells
- A value of the wrong type, such as an unknown `answer`
- A blank text, or one with outer spaces
- An amount that is not finite
- A value that does not fit its answer

| `answer` | Meaning | `filed_value` |
| -------- | ------- | ------------- |
| `filed` | The report holds the figure | The amount in full units, not in thousands or millions |
| `open` | Nobody has read the figure yet | Empty |
| `no_such_line` | The report has no such line | Empty |
| `no_single_value` | The report allows more than one figure, and none is the right one | Empty |

## Known False Hits

- `issued_shown_as_outstanding`: the count of the file can be right although it equals the issued
  shares. The likely cause is a company that leaves its treasury shares out of its issued shares.
- `missing_buyback`: treasury shares also rise without a buyback for cash, for example if a company
  keeps shares for the tax of its employees.
- `cash_flow_mismatch`: a company with discontinued operations can file their cash flows in lines that gold does not have.
  No such hit is traced to a filing.
- `gross_profit_mismatch`: a company can leave costs, such as an amortization, out of the cost line and still subtract
  them from its gross profit. No such hit is traced to a filing.
- The two checks of share counts: the filing date alone decides which splits a count holds. If a filing after a split
  repeats a count from before it, `missing_buyback` can give a false hit, and
  `issued_shown_as_outstanding` can miss one.
- `missing_buyback`: `TreasurySharesHeld` can include preferred shares. If two years use different
  concepts, the change can look like a rise.
- `missing_newest_period`: a trust or a funding company, such as Duke Energy Florida Project Finance
  (0001669374-26-000009), can file reports without the figures that gold needs.
- `missing_newest_period`: a report can name a wrong period. The 10-Q of PowerSchool in
  0001835681-24-000069 is of May 2024 and names 2024-12-31.
- `missing_newest_period`: a `10-KT` or a `10-QT` can cover a period that is neither a quarter nor a year.
  Gold has no figures for it, so the company can be a hit until its next report.

## Adding a Check

1. Write the rule in a module of its own, with a function `latest_hit`.
2. Add a variant to `PlausibilityCheck`. The compiler names each `match` that needs it.
3. Add the variant to `PlausibilityCheck::ALL`. The compiler does not check this step.
4. Trace a few hits to their filings, and describe the rule and its known false hits here.
