# Data Quality

The crate `data_quality` holds two tools for the data of arkad: the plausibility checks, and the
benchmark ("Benchmark"). A plausibility check finds the values of a company file that contradict each
other. A **hit** is a date of the file with such a value. It is a suspect, not a proven fault. A check
stops no release and changes no value
([ADR 0180](../docs/adr/0180-plausibility-checks-in-the-export-job.md)).

A company file follows the contract of
[`gold/DESIGN.md`](../gold/DESIGN.md). The crate reads its JSON value and opens no file. The
caller passes the writer of the CSV file.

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
| STM-2 | `cash_flow_mismatch` | The sum of the operating, the investing, and the financing cash flow differs from `NetChangeInCash` by more than 0.5% of the largest of the four, and by more than 1 million. It does so with `ExchangeRateEffect` and without it |
| STM-3 | `comprehensive_income_mismatch` | The sum of `NetIncome` and `OtherComprehensiveIncome` differs from `ComprehensiveIncome` by more than 0.5% of the largest of the three, and by more than 1 million |
| STM-5 | `gross_profit_mismatch` | `Revenue` less `CostOfRevenue` differs from `GrossProfit` by more than 0.5% of the revenue, and by more than 1 million |
| STM-6 | `operating_income_above_revenue` | `OperatingIncome` of a year or a quarter is above `Revenue`, and at least 1 million |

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
not tested. For the checks whose name ends in `_mismatch`, a gap at a threshold is no hit. The 1 million is in the currency
of the file.

`cash_flow_mismatch` accepts either sum, because the file does not tell if the change in cash holds the exchange rate
effect. Most of its companies have a hit period without `ExchangeRateEffect`, but have one in other periods. An example is
Microsoft at 2019-09-30. The check finds nothing where silver calculates one of the lines from the others, with the rule
`core/roll-up/net-change-in-cash@1`.

`comprehensive_income_mismatch` skips a period with a noncontrolling interest. One line can then hold the share of the
parent and another one the whole group, and the file does not tell which. The check finds nothing where silver calculates
one of the lines from the others, with the rule `core/roll-up/comprehensive-income@1`.

A frequent cause of a hit of `balance_mismatch` is a period with figures from two filings. A later filing changes one
figure, and the file keeps the other one from the first filing. For General Dynamics at 2025-06-29, the assets come from
0000040533-26-000032, and the other total comes from 0000040533-25-000035.

`gross_profit_mismatch` finds nothing where one of its three lines is calculated from the other two, because they then
always add up:

- Gold calculates `GrossProfit`. `derived` in the company file marks such a value. It also marks a quarter from two
  cumulative values, which the check does test.
- Silver calculates `Revenue` or `CostOfRevenue`. Only the rule `core/roll-up/gross-profit@1` in `provenance` shows it.

`operating_income_above_revenue` finds a revenue that holds only a part of the sales, such as a side amount
from a note. A revenue of 0 or below zero can be a hit. An operating income equal to the revenue is no hit. The
threshold of 1 million applies in the currency of the file. It is a first choice, not calibrated.

A revenue below zero can come from a derived quarter, usually the fourth. For example, the year and the nine months
use different concepts, or the year corrects the earlier quarters. `derived` in the company file marks such a value.

## Benchmark

The module `benchmark` compares the company files with an answer key and gives two scores. The benchmark
is a tool of its own: a check finds suspects in all companies, and the benchmark compares a few with
their true figures. The key is not in the repository, because the repository is public
([ADR 0190](../docs/adr/0190-the-benchmark-is-a-module-of-data-quality-and-its-key-stays-private.md)).

The key is a CSV file with one row per company, period, and figure. Its columns are `ticker`, `cik`,
`accession`, `period`, `figure`, `answer`, and `filed_value`. The reader skips other columns. These columns are optional:

- `period_kind` is `annual` or `quarterly`, the name of the block of the company file. A key without this column holds
  only fiscal years. If the column exists, each row needs a value.
- `part` is the name of a part of the benchmark, such as `Quarters`.
- `goal` is the percent that both scores of the part must reach. Each row of a part has the same goal. For
  each part with a goal, the page shows both scores, each as a bar. A goal without a part is for the rows without a part.
  A goal changes only the page. The daily run still needs every counted figure of D1 to be correct.
- `note` holds a remark for the report.

The read stops at:

- Two rows of one company, figure, and kind of period whose dates are at most 7 days apart
- A key without a row
- An absent column, or a row with too few or too many cells
- A value of the wrong type, such as an unknown `answer`
- A blank text, or one with outer spaces
- An amount that is not finite
- A goal that is not from 0 to 100, or a part whose rows do not all have the same goal
- A value that does not fit its answer

| `answer` | Meaning | `filed_value` |
| -------- | ------- | ------------- |
| `filed` | The report holds the figure, or two filed amounts give it as below | The amount in full units, not in thousands or millions |
| `open` | Nobody has read the figure yet | Empty |
| `no_such_line` | The report has no such line | Empty |
| `no_single_value` | The report allows more than one figure, and none is the right one. Or no two filed amounts of one basis give the quarter | Empty |

A `quarterly` row of a flow, such as `Revenue`, holds the amount of the quarter, never the year to date. A row of a
balance, such as `Assets`, holds the amount at the end of the quarter.

If no report shows the amount of the quarter, subtract two filed amounts, such as the year less the first nine months.
The answer is then `filed`, and `accession` names the later report. Never copy our derived quarter. Two limits apply:

- Both amounts must have the same basis, which is the set of businesses and accounting rules that an amount covers
  ([ADR 0160](../docs/adr/0160-fourth-quarter-of-one-basis.md)). If the later report changes the basis or corrects the earlier months, use the
  two amounts of the newest basis that has both. If no basis has both, the answer is `no_single_value`. A difference below zero
  for a payment, such as `CapitalExpenditures`, is a sign of such a change
  ([ADR 0201](../docs/adr/0201-no-derived-capital-expenditures-below-zero.md)).
- Earnings per share allow no subtraction, because the number of shares changes. If no report shows them for the
  quarter, the answer is `no_such_line`.

`BenchmarkReport` gives each row of the key an outcome:

| Outcome | When | Counts in |
| ------- | ---- | --------- |
| `Correct` | Our figure equals the key | Both scores |
| `Wrong` | Our figure differs from the key | Both scores |
| `Missing` | We show no figure, or the answer is `open` | The complete score |
| `LeftOut` | The answer is `no_such_line` or `no_single_value` | No score |

The scores:

- **Correct:** `Correct` divided by `Correct` and `Wrong`.
- **Complete:** `Correct` divided by `Correct`, `Wrong`, and `Missing`.

Two amounts match only if they are equal, with no tolerance. Our period end can differ from the key by
up to 7 days. A year of 52 or 53 weeks does not always end on a month end. A company file leaves out a line that the
company does not have. So a misspelled `figure` with a filed amount counts as `Missing`, and the example lists
it.

The example also lists each figure that we show although the answer is `no_such_line` or `no_single_value`. It
is in no score, because the company file also holds subtotals that no report shows. A person checks it.

A company file adjusts the earnings per share for each later stock split, and the key holds the amount as filed.
So after a split, a correct figure counts as `Wrong` until a person updates the key. The same can hold if a
later 10-K restates the year, because the company file usually shows the newest amount.

The bucket `<project_id>-benchmarks` is private and holds the files of each benchmark in its own folder. The folder is
`benchmark-<n>`, and `<n>` is the name of the benchmark in lowercase, such as `f1`. [`GLOSSARY.md`](../GLOSSARY.md),
"Benchmark", says how a benchmark gets its name. Two folders have another `<n>`: `benchmark-1` holds D1, and
`benchmark-2` holds D2. The job `gold-export` reads both. A benchmark without files has
no folder.

| Object | Holds |
| ------ | ----- |
| `benchmark-<n>/template.csv` | The questions and the true answers, which is the answer key |
| `benchmark-<n>/runs/<date>-<build>/report.csv` | One row per figure, with our answer in that run |
| `benchmark-<n>/runs/<date>-<build>/report.html` | The same run as a page for a person |

`<date>` is the day of the run, not the `as_of` of the release. `<build>` is the first 8 characters of the
build ID of the release. For a change of the rules without a release, it is the short commit ID.

The job `gold-export` scores each release and writes both reports of the run
([`daily_build.md`](../gold/design/daily_build.md), "Benchmark of a Release"). If a figure is wrong or missing, it logs a
warning. If the figure is in the key of D1, the daily run also ends as failed. To clear the warning, fix the rule. After a stock split or a restated year,
update the key. If the `answer` of a row is `open`, read the report of the company. Then set `answer` to `filed` and
`filed_value` to the amount. If the report has no single figure, set the `answer` that fits, and leave `filed_value` empty.

To score company files without a release, such as those of a change of the rules, run the example. It also scores the
unpacked archive of a release. Keep the key and the output outside the repository:

```sh
cargo run -p data_quality --example benchmark -- <answer key>.csv <release>/companies [<figures>.csv [<page>.html [<name>]]]
```

The answer key is the `template.csv` of the bucket:

```sh
gcloud storage cp gs://<project_id>-benchmarks/benchmark-<n>/template.csv <answer key>.csv
```

After the run, store both reports:

```sh
gcloud storage cp <figures>.csv gs://<project_id>-benchmarks/benchmark-<n>/runs/<date>-<build>/report.csv
gcloud storage cp <page>.html gs://<project_id>-benchmarks/benchmark-<n>/runs/<date>-<build>/report.html
```

With a third path, the example also writes a CSV file with one row per figure. Next to the entry of the key,
a row holds:

- The outcome and both amounts
- The rules behind our figure
- The filed facts that the rules add or subtract
- The facts that the rules leave out, each with the reason

The company file names these sources in `provenance`. If it names none, or
lacks one of the facts or rules, the cells are blank.

With a fourth path, the example also writes an HTML page for people. The page shows the scores, the goal of each part,
the score of each figure, the figures that fail with their `note`, and the source of every figure. The fifth argument is
the name of the benchmark in the heading of the page. Without it, the heading says `of a local run`. If you store the
page, pass the name, such as `D2`. `page.html` holds its layout and its
script. The page needs no network.

## Known False Hits

- `issued_shown_as_outstanding`: the count of the file can be right although it equals the issued
  shares. The likely cause is a company that leaves its treasury shares out of its issued shares.
- `missing_buyback`: treasury shares also rise without a buyback for cash, for example if a company
  keeps shares for the tax of its employees.
- `cash_flow_mismatch`: a period can lack `ExchangeRateEffect` although the company has one. The other lines can then be
  right, and only the effect is missing. For Microsoft, the gaps of the first three quarters of the fiscal year 2020 and
  the effect of the fourth quarter add up to the effect of the year.
- `cash_flow_mismatch`: a company with discontinued operations can file their cash flows in lines that gold does not have.
  No such hit is traced to a filing.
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
- `missing_newest_period`: a foreign company can change from US GAAP to IFRS. Its 20-F filings continue, but silver
  standardizes no IFRS value, so the company stays a hit. No such hit is traced to a filing.
- `comprehensive_income_mismatch`: a redeemable noncontrolling interest is in `TemporaryEquity`, which the check does not
  read. No such hit is traced to a filing.
- `gross_profit_mismatch`: a company can leave costs, such as an amortization, out of the cost line and still subtract
  them from its gross profit. No such hit is traced to a filing.
- `operating_income_above_revenue`: a gain can be larger than the revenue. The usual case is a company that holds
  digital assets. Strategy Inc. has a gain of 14,048 million USD in the operating income of the second quarter of 2025
  (0001050446-26-000044, which repeats the quarter for comparison). A real estate company that sells a property is another case, such as Centerspace with a gain
  of 80 million USD in the third quarter of 2025 (0000798359-25-000111).

## Adding a Check

1. Write the rule in a module of its own, with a function `latest_hit`.
2. Add a variant to `PlausibilityCheck`. The compiler names each `match` that needs it.
3. Add the variant to `PlausibilityCheck::ALL`. The compiler does not check this step.
4. Take the ID of the check from the Linear document that this file names below its table of checks, and add it to that
   table. An ID that the table skips belongs to a check that is planned.
5. Trace a few hits to their filings, and describe the rule and its known false hits here.
