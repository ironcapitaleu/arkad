# Gold Files

Gold holds the companies and their facts, ready to serve. The screener and the company page of the
frontend read gold as static JSON files. This document defines those files: their paths, their
fields, and how each value comes from silver.
[ADR 0106](../docs/adr/0106-gold-in-bigquery-served-as-static-files.md) records why gold lives in
BigQuery and reaches the frontend as files. [`design/daily_build.md`](design/daily_build.md)
describes the tables, the daily build, and the export.

## The Files

| Path | Holds | Read by | Schema |
| ---- | ----- | ------- | ------ |
| `companies.json` | The CIK, name, and tickers of every company with a company file | The search box | [`companies.schema.json`](contract/companies.schema.json) |
| `screener.json` | One entry per company: the latest fundamentals and the metrics over the trailing twelve months | The screener | [`screener.schema.json`](contract/screener.schema.json) |
| `companies/{cik}.json` | One company: statements, metrics, shares outstanding, segments, and filings | The company page | [`company.schema.json`](contract/company.schema.json) |

`{cik}` is the CIK with ten digits, such as `0000320193` for Apple. The CIK of a company stays the
same when its ticker changes, so the path stays the same too.

The schemas use JSON Schema, draft 2020-12. [`fixtures/`](fixtures/) holds the three kinds of file
for six companies.

## Rules for Every File

- **`schema_version`** names the version of the schema. Each change to a schema raises the
  version. A reader that finds an unknown version shows an error and no data.
- **`as_of`** is the date of the silver data that the file comes from.
- **Columns, not rows.** A table is an object of arrays. Entry `i` of each array belongs to the
  same row. All arrays of one table have the same length. JSON Schema cannot check the lengths, so
  a reader checks them before it uses a table.
- **Dates** are ISO 8601 calendar dates, such as `2026-09-30`.
- **Amounts** are in units of the currency of the company, not in thousands. The currency is the
  `currency` field, such as `USD`.
- **Per-share values**, `EarningsPerShareBasic` and `EarningsPerShareDiluted`, are in the currency
  per share. They are adjusted for stock splits, like `shares_outstanding`: each is the filed
  value over the product of the splits that the company reported after that filing.
- **Ratios** are fractions: `0.25` means 25%.
- **`null`** means that silver has no value. A reader shows "no value" for it, never 0.
- **Periods** run oldest first.

## `companies.json`

| Column | Value |
| ------ | ----- |
| `cik` | The CIK, ten digits |
| `name` | The company name of the latest filing |
| `tickers` | The tickers of the company, the main ticker first. An empty array if none is known |

## `screener.json`

One entry per company. The screener filters and sorts these columns in the browser.

The trailing twelve months (TTM) are the latest four quarters of a company. A TTM value is the sum
of the four quarterly values. It is `null` if one of the four values is missing, or if the first
and the last of the four quarter ends lie less than 260 or more than 290 days apart.

| Column | Value |
| ------ | ----- |
| `cik`, `name`, `currency` | As in the company file |
| `ticker` | The first ticker, or `null` |
| `latest_quarter_end` | The end of the latest quarter of the company file |
| `revenue_ttm` | TTM `Revenue` |
| `revenue_growth_ttm` | `revenue_ttm` against the TTM revenue that ends 355 to 375 days earlier, minus 1 |
| `gross_margin_ttm` | TTM gross profit over `revenue_ttm`. Gross profit is `GrossProfit`, or `Revenue` minus `CostOfRevenue` if the company reports no gross profit |
| `operating_margin_ttm` | TTM `OperatingIncome` over `revenue_ttm` |
| `net_income_ttm` | TTM `NetIncome` |
| `net_margin_ttm` | `net_income_ttm` over `revenue_ttm` |
| `research_development_share_ttm` | TTM `ResearchDevelopment` over `revenue_ttm` |
| `free_cash_flow_ttm` | TTM `OperatingCashFlow` minus TTM `CapitalExpenditures` |
| `free_cash_flow_margin_ttm` | `free_cash_flow_ttm` over `revenue_ttm` |
| `cash_and_investments` | `CashAndEquivalents` plus `ShortTermInvestments` at the latest quarter end |
| `long_term_debt` | `LongTermDebt` at the latest quarter end, without the part due within a year |
| `net_debt` | `long_term_debt` minus `cash_and_investments` |
| `equity` | `Equity` at the latest quarter end |
| `shares_outstanding` | The latest value of `shares_outstanding` in the company file |
| `shares_change_1y` | `shares_outstanding` against the value 320 to 410 days earlier, minus 1 |

The screener holds fundamentals only. Silver has no prices, so the file has no market value and no
ratio that needs a price, such as the price-to-earnings ratio.

## `companies/{cik}.json`

### `company`

| Field | Value |
| ----- | ----- |
| `cik`, `name`, `tickers` | As in `companies.json` |
| `currency` | The currency of the amounts |
| `fiscal_year_end_month` | The month in which the fiscal year of the company ends, 1 to 12 |
| `sic` | The SIC code of the latest filing, four digits |

### `financials`

`financials` has two blocks with the same fields: `annual` and `quarterly`.

- **`period_ends`**: the ends of the periods of the block.
  - An annual period end is the end of a fiscal year with a one-year `Revenue` value. It lies
    within 7 days of the period of report of a 10-K.
  - A quarterly period end is the end of a quarter with a one-quarter `Revenue` value.
- **`lines`**: one array per standard concept, keyed by its name, such as `Revenue`.
  [`xbrl/DESIGN.md`, "Standard Concept Set"](../xbrl/DESIGN.md#standard-concept-set) lists the
  standard concepts and the statement of each. A line holds the standardized facts of the company
  that have no dimensions and no scope. The periods start in 2014.
  - A flow, such as `Revenue`, covers the period: one fiscal year in `annual`, one quarter in
    `quarterly`.
  - A balance, such as `Assets`, holds the value at the period end.
- **`derived`**: for each line with at least one derived quarter, one boolean per period. `true`
  marks a derived quarter: a quarterly value that no filing reports, computed from two cumulative
  values. For example, a fourth quarter is the fiscal year minus the first nine months. Silver
  derives the fourth quarters, with the rule `core/period/q4-from-fy`. Gold derives the other
  quarters of a flow that a company reports only as year-to-date values. Per-share values are
  never derived, because they do not add up over periods.
- **`metrics`**: values computed from the lines of the same period.

| Metric | Value |
| ------ | ----- |
| `gross_margin` | Gross profit over `Revenue`, with gross profit as in `gross_margin_ttm` |
| `operating_margin` | `OperatingIncome` over `Revenue` |
| `net_margin` | `NetIncome` over `Revenue` |
| `research_development_share` | `ResearchDevelopment` over `Revenue` |
| `free_cash_flow` | `OperatingCashFlow` minus `CapitalExpenditures` |
| `free_cash_flow_margin` | `free_cash_flow` over `Revenue` |
| `shareholder_returns` | `ShareRepurchases` plus `DividendsPaid`. `null` if both are missing |
| `cash_and_investments` | `CashAndEquivalents` plus `ShortTermInvestments` |
| `revenue_growth` | `Revenue` against the `Revenue` of the period that ends 355 to 375 days earlier, minus 1 |

A metric is `null` if one of its inputs is `null`, or if it divides by a `Revenue` of 0.

### `shares`

The common shares outstanding at each balance sheet date, adjusted for stock splits.

- **`period_ends`**: the balance sheet dates.
- **`shares_outstanding`**: the latest filed value for the date, times the product of the stock
  splits that the company reported after that filing, rounded to a whole share. So every value
  counts shares on the basis of the latest split.
- **`split_factor`**: the product of the stock splits that the company reported after the first
  filing for the date. `1` if none. The value of that first filing is `shares_outstanding` over
  `split_factor`. So `split_factor` changes only where a split lies between two dates: it falls
  at a split and rises at a reverse split.

The values come from `CommonStockSharesOutstanding`, the latest filed value for each date:

1. If the company reports a value without dimensions, that value counts.
2. Otherwise the sum over the members of the axis `ClassOfStock` counts. If both `CommonClassC`
   and `CapitalClassC` are members, only `CommonClassC` counts.
3. Otherwise the value of the member `CommonStock` of the axis `EquityComponents` counts.

Three steps run on these values, in this order:

1. **Wrong scale.** A filed value at least 500 times smaller or larger than the median of the
   nearby dates is in the wrong scale, such as thousands of shares. It does not count. The median
   runs over the latest filing for each date within one year before and after the date, the date
   itself included. With an even count, the median is the mean of the two middle values. One
   split of the next step gives a gap of at most 100.5. The check fails in four cases:
   - Two splits within one year multiply to 500 or more. The check drops correct values.
   - Most nearby values are in the wrong scale. The check drops correct values.
   - No other date lies within one year. The check misses a wrong value.
   - Exactly two dates lie within one year, and one is in the wrong scale. The check can drop the
     correct value.
2. **Splits.** A split shows as a jump between two neighboring filings for one date: the later
   filing restates the value of the earlier one. Both values must come from the same rule of the
   list above, and a sum from the same members. Divide the later value by the earlier value. The
   ratio is a split if it lies within 0.5% of `n`, `1/n`, `3/2`, or `2/3`. Here `n` is a whole
   number from 2 to 100. The split takes the nearest of these values, so a ratio of 19.99 gives
   20. The company reports the split in the first filing that shows it. A later filing that shows
   a split of the same ratio within nine months of the first one shows the same split. It counts
   once.
3. **Incomplete totals.** After the split adjustment, a value more than 25% below the values at
   the dates before and after it is an incomplete total, such as a sum that misses a class of
   stock. It does not count. At the first and the last date, the check compares with the one
   neighboring value.

### `segments`

The revenue and the operating income of each business segment, one value per fiscal year.

- **`fiscal_year_ends`**: the ends of the fiscal years.
- **`segments`**: one entry per segment, with the `member` as filed, a `name` to show, and one
  `revenue` and one `operating_income` array.

A segment value is the latest filed as-is fact of a one-year period with a member of the axis
`BusinessSegments` and no other dimension. The member `OperatingSegments` of the axis
`ConsolidationItems` can sit next to it. The fiscal years start in 2015. The revenue comes from
`RevenueFromContractWithCustomerExcludingAssessedTax`, `Revenues`, or `SalesRevenueNet`. The
operating income comes from `OperatingIncomeLoss`.

### `filings`

The 10-K and 10-Q filings of the company, their transition reports (`10-KT`, `10-QT`), and the
amendments of both, oldest first.

| Column | Value |
| ------ | ----- |
| `accession_number` | The accession number, such as `0000320193-26-000026` |
| `form` | `10-K`, `10-Q`, `10-KT`, `10-QT`, or one of them with `/A` |
| `filed` | The filing date |
| `period_of_report` | The end of the period that the filing covers, as silver holds it, or `null`. For a filing from the financial statement data sets, it is the nearest month end. It can differ from a date of `period_ends` by a few days |
| `fiscal_year`, `fiscal_period` | The fiscal year and period as filed, such as `2025` and `Q3`. `fiscal_period` is `FY` for a 10-K |

## Fixtures

[`fixtures/`](fixtures/) holds the files for Apple, Microsoft, Alphabet, Amazon, Meta, and NVIDIA.
They come from silver in dev on 2026-12-04, from the queries of the prototype dashboard of
[STA-693](https://linear.app/state-machine/issue/STA-693) (accessed 2026-12-04). The frontend
builds and tests against them.

The fixtures show the data as silver holds it on that date:

- Company names are as filed, such as `MICROSOFT CORP`.
- The segment names are written by hand, because silver holds no label for a member. The
  geographic members of NVIDIA are left out, and a member that a company renamed counts as one
  segment.
- The tickers come from the EDGAR submissions JSON of each company. Silver holds tickers for few
  filings.
- Amazon reports no `ResearchDevelopment` line, so its `research_development_share` is `null`.
