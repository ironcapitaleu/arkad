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
| `companies/{cik}.json` | One company: statements, metrics, shares outstanding, share counts as filed, large customers, segments, and filings | The company page | [`company.schema.json`](contract/company.schema.json) |
| `layouts.json` | The rows of the three statements for each industry template | The company page | [`layouts.schema.json`](contract/layouts.schema.json) |

`{cik}` is the CIK with ten digits, such as `0000320193` for Apple. The CIK of a company stays the
same when its ticker changes, so the path stays the same too.

The schemas use JSON Schema, draft 2020-12. [`fixtures/`](fixtures/) holds the four kinds of file,
with the company files of six companies.

## Coverage

The files cover two groups of companies
([ADR 0110](../docs/adr/0110-gold-files-cover-every-10-k-and-10-q-filer.md) and its Amendment 2):

- Every company with a 10-K or a 10-Q in silver. A transition report (`10-KT`, `10-QT`) and an amendment
  of one of these forms count too.
- Every foreign company that files only 20-F, 40-F, and their amendments, if it has at least one
  standardized `Revenue` or `NetIncome` for one year or one quarter, in its currency. These values give
  the period ends of the file. A company that always reported in IFRS has none, because silver standardizes US GAAP only.
  For a broker-dealer, "Metrics of Each Template" plans `NetRevenue` in place of `Revenue`.

`companies.json`, `screener.json`, and the company files hold the same companies. On 2026-12-04, silver in
development holds 15,298 companies of the first group.

The **annual reports** are the forms `10-K`, `10-KT`, `20-F`, `40-F`, and their amendments. A foreign
company files no 10-Q, so its `quarterly` block is mostly empty.

### Companies the Screener Shows

A company is **active** if the latest filing in its list `filings` has a
filing date on or after `as_of` minus 15 months
([ADR 0110](../docs/adr/0110-gold-files-cover-every-10-k-and-10-q-filer.md), "Amendment 1"). The
cutoff is `DATE_SUB(as_of, INTERVAL 15 MONTH)`: if the day does not exist in the month, it moves to
the last day of the month. `files.sql` applies the rule and writes `active` and `latest_filed` to
`screener.json`.

## Rules for Every File

- **`schema_version`** names the version of the schema. Each change to a schema raises the
  version, except an optional key, a wider limit, a new name of an industry template
  ([ADR 0151](../docs/adr/0151-statement-lines-per-template.md), Amendment 10), a new `form` of `filings`
  ([ADR 0110](../docs/adr/0110-gold-files-cover-every-10-k-and-10-q-filer.md), Amendment 2), or a new `reason`
  or an entry without a fact in `provenance` that an ADR names. Eight keys are optional: `classes` of
  `shares` ([ADR 0132](../docs/adr/0132-share-classes-in-company-file-version-3.md)), `share_counts`
  ([ADR 0144](../docs/adr/0144-one-concept-per-filed-share-count.md)), `provenance`
  ([ADR 0168](../docs/adr/0168-provenance-in-the-company-file.md)), `full_name` of a segment
  ([ADR 0169](../docs/adr/0169-full-name-of-a-segment-in-the-company-file.md)), `large_customers`,
  `dependent_companies` ([ADR 0184](../docs/adr/0184-large-customers-in-the-company-file.md)), `is_group` of an
  entry of `large_customers` ([ADR 0181](../docs/adr/0181-customer-shares-of-the-total-revenue.md), Amendment 2), and
  `not_reported` ([ADR 0211](../docs/adr/0211-a-filing-proves-that-it-has-no-operating-income.md), Amendment 1). A reader that finds
  an unknown version shows an error and no data. A reader must accept an unknown name of a template.
  The API does not read the field. The frontend reads an unknown name as `null` and then uses the layout `industrial`. Its screener ignores the column. Three files show this on `dev`
  ([`parseCompanyFile.ts`](https://github.com/ironcapitaleu/frontend/blob/7ce942d3a4086061865da0a37bea95f4fe65a7c3/src/lib/company/parseCompanyFile.ts), [`statementTree.ts`](https://github.com/ironcapitaleu/frontend/blob/7ce942d3a4086061865da0a37bea95f4fe65a7c3/src/pages/company/tabs/statementTree.ts), and [`fileScreenerSource.ts`](https://github.com/ironcapitaleu/frontend/blob/7ce942d3a4086061865da0a37bea95f4fe65a7c3/src/lib/screener/fileScreenerSource.ts), accessed 2027-01-02) and on `main`
  ([`parseCompanyFile.ts`](https://github.com/ironcapitaleu/frontend/blob/080ea1e62a88dce0268fb5d4bfd6810d03c22467/src/lib/company/parseCompanyFile.ts), [`statementTree.ts`](https://github.com/ironcapitaleu/frontend/blob/080ea1e62a88dce0268fb5d4bfd6810d03c22467/src/pages/company/tabs/statementTree.ts), and [`fileScreenerSource.ts`](https://github.com/ironcapitaleu/frontend/blob/080ea1e62a88dce0268fb5d4bfd6810d03c22467/src/lib/screener/fileScreenerSource.ts), accessed 2027-01-02). The current version
  is 1 for `layouts.json`, 2 for `companies.json`, and 4 for `screener.json` and the company files.
- **`as_of`** is the date of the silver data that the file comes from. It is the date of the
  latest `written_at` among the current units of `standardized_facts`, `candidates`,
  `as_is_facts`, and `filings` in the view `silver.unit_manifests`. `layouts.json` holds no data, so it
  has no `as_of`.
- **Columns, not rows.** A table is an object of arrays. Entry `i` of each array belongs to the
  same row. All arrays of one table have the same length. JSON Schema cannot check the lengths, so
  a reader checks them before it uses a table.
- **Dates** are ISO 8601 calendar dates, such as `2026-09-30`.
- **Amounts** are in units of the currency of the company, not in thousands. The currency is the
  `currency` field, such as `USD`. It is the `unit` of the `Revenue` value of the company with the
  latest period end. If two units share that end, the unit with the latest value of `Assets` counts
  first, then the first unit in alphabetical order. Without a `Revenue` value, the unit with the latest value
  of `Assets` counts. On a tie, `USD` counts first, then the first unit in alphabetical order. A company with
  neither value has the currency `USD`
  ([ADR 0112](../docs/adr/0112-currency-of-a-company-from-its-latest-revenue.md)).
  For a broker-dealer, "Metrics of Each Template" plans `NetRevenue` in place of `Revenue`. A line holds only
  values in the currency, and a per-share line only values in the currency per share, such as
  `USD/shares`.
- **Per-share values**, `EarningsPerShareBasic` and `EarningsPerShareDiluted`, are in the currency
  per share. Planned with STA-1134: `NetAssetValuePerShare` is one too, at a period end. They are adjusted for stock splits, like `shares_outstanding`: each is the filed
  value over the product of the splits that the company reported after that filing. The filing of
  a value is the filing of the first input of its standardized fact. A split counts if its filing
  date is later than the filing date of the value. An adjusted value is rounded to six decimals.
- **Ratios** are fractions: `0.25` means 25%. Each ratio is rounded to six decimals.
- **Windows of days.** If more than one value lies in a window of days, such as 355 to 375 days
  earlier, the value nearest to 365 days counts. On a tie, the later value counts. The same months of the
  year before in a TTM value follow their own order ("`screener.json`").
- **`null`** means that silver has no value, or that gold shows none, as "Quarters From Year-to-Date Values" says. A reader shows "no value" for it, never 0.
- **Periods** run oldest first.

## Current Rows

Silver keeps every row it writes. The view `silver.standardized_facts` returns all rows of the
current units. So it holds the older rows of a key, and rows with `change` = `removed`. The view
`silver.filings` holds a filing twice if both a filing day of the instance documents and a Notes
file hold it. No silver view picks one row per key or one row per filing. The prototype dashboard
read the views without such a rule and got 150 duplicate keys and duplicate accession numbers.
Gold applies these rules when it copies silver into its staging tables.

The current row of a standardized fact:

1. Take the rows with no `scope`, or with the scope `IncludesFinanceLeases`, `CostOfTreasuryShares`,
   `IncludesUnpaidClaims`, `CanIncludeRestrictedCash`, or `PerShareClass`, with `period_end` on or after 2014-01-01. A row with dimensions counts
   only if it is a `Revenue` or `OperatingIncome` value over 4 quarters.
2. Group the rows by the key: `cik`, `concept`, `period_start`, `period_end`, `unit`, and
   `dimensions`.
3. In each group, the row with the latest `computed_at` is current. On a tie, the row with the
   latest `loaded_at` is current.
4. If the current row has `change` = `removed`, the key has no value. An older row of the key does
   not count.
5. If an open `ProductTotal` finding of `silver.findings` names the key and the filing of the
   current row, the key has no value. The value sums other product values of that filing, so a
   list of products that holds it counts its revenue twice. A finding is open if the latest series row of
   its key is not `resolved`. A current row of another filing keeps its value
   ([ADR 0121](../docs/adr/0121-product-totals-as-findings.md)).

One row per filing:

1. Take the forms `10-K`, `10-Q`, `10-KT`, `10-QT`, `20-F`, `40-F`, and each of them with `/A`.
2. Group the rows by the accession number: the `filing_id` without its prefix `sec:`.
3. A row from the instance document (`source` = `instance`) wins over a row from a Notes file. The
   instance document holds the exact period of report, and a Notes file holds the nearest month
   end.
4. Among rows of one source, the row with the latest `loaded_at` wins.

One label per filing, member, and label role (`label` or `terseLabel`): steps 3 and 4 of one row
per filing pick the row. Gold keeps the labels of the members that a fact of
`mirror_standardized_facts` names.

One industry template per filing, and one per segment member of the filing: steps 3 and 4 of one row
per filing pick the row. A Notes row counts if no instance row exists. This also holds for a filing
whose instance unit lacks its unit of `filing_templates`
([ADR 0142](../docs/adr/0142-industry-template-per-filing.md), Amendment 1).

One row per filing and standard concept that the filing provably does not report: a proof counts
only if it comes from the source of the row that steps 3 and 4 of one row per filing pick. The Notes
reader sees fewer sums than the instance reader. So a Notes proof does not count if the filing has
an instance row, also if the instance gives no proof.

## `companies.json`

| Column | Value |
| ------ | ----- |
| `cik` | The CIK, ten digits |
| `name` | The title of the company in the SEC file `company_tickers.json`. If the file has no entry for the CIK, the company name of the latest filing that holds one |
| `tickers` | The tickers of the CIK in `company_tickers.json`, in the order of the file. The main ticker comes first. An empty array if the file has no entry |

The SEC file `company_tickers.json` lists each CIK with its tickers and titles
([Company tickers](https://www.sec.gov/files/company_tickers.json), accessed 2026-12-04). The
latest filing is the filing with the latest filing date. On a tie, the latest acceptance time wins,
then the highest accession number.

## `screener.json`

One entry per company. The screener filters and sorts these columns in the browser.

The trailing twelve months (TTM) are the four quarters up to the latest quarter, as "Latest Quarter" says. A
TTM value is the sum of the four quarterly values. The first and the last of the four quarter ends lie 250 to 290 days
apart. Three quarters of twelve weeks, as PepsiCo reports them, span 252 days.

A period counts in the sum only if it is a full quarter. Silver gives each period of 47 to 137 days one quarter, also a
transition period of two or four months, or the part of a quarter after a bankruptcy. With both end dates counted, a full quarter
([ADR 0160](../docs/adr/0160-fourth-quarter-of-one-basis.md), Amendment 6):

- has 75 to 100 days, or
- has 101 to 119 days, and one of the three quarters before it, or of the three after it, has 75 to 88 days. Only a
  company with quarters of 12 weeks also has one of 16 or 17 weeks.

A quarter that starts late still counts if it has at least 75 days, so the sum misses the days before its start. That is up to 17 days
for a quarter of 92 days, and up to 44 days for one of 17 weeks.

If the four quarters give no sum, the TTM value comes from the year and the year to date
([ADR 0160](../docs/adr/0160-fourth-quarter-of-one-basis.md), Amendment 3):

- At the end of a fiscal year, it is the value of the year.
- At a later quarter end, it is the latest year, plus the year to date, less the same months of that year. Example: the year
  2025, plus the nine months of 2026, less the nine months of 2025.
- The year has 350 to 380 days, and the year to date starts on the day after it. The two ends of the same
  months lie 355 to 375 days apart. A filer can give the start of one fiscal year differently in two filings. So the year to
  date can start up to 4 days before or after that day. The same months can start up to 4 days before or after the year. The
  values with the nearest starts win, before the rule for the ends below ([ADR 0192](../docs/adr/0192-year-to-date-values-with-starts-a-few-days-apart.md), Amendment 1).
- After a transition period, often no filed year ends right before the year to date. The year is then the fiscal year before
  the transition period, plus the transition period, less the same months one year earlier. All three values come from one
  10-KT and are of one kind, or are confirmed. For capital expenditures, they count the same filed lines. The transition
  period has one to three quarters in silver, so a period of about eleven months gives no such year. One check is stricter
  than for a filed year. No shorter value of another kind that starts within 4 days of such a year exceeds it, unless both are
  confirmed. This also holds if the same months start on the same day as the year. Such a year counts only if no filed
  year is a candidate, also if that candidate does not fit ([ADR 0160](../docs/adr/0160-fourth-quarter-of-one-basis.md), Amendment 9).
- Several values can cover the same months, with ends a few days apart. The value that ends on the same day of the fiscal
  calendar counts: a month end for a month end, or the same weekday 52 weeks earlier. For an end that is no month end, 53
  weeks also fit. If two values fit, or none, the one of the newest filing counts. If both have the same filing date, the
  later end counts ([ADR 0160](../docs/adr/0160-fourth-quarter-of-one-basis.md), Amendment 4).
- The year must fit two values: its longest part, such as its nine months, and the same months that the formula subtracts.
  A shorter value fits if it has the kind of the year, if both are confirmed, or if it is `none-reported`. It also
  fits if both values are 0 and each shorter value with the same start is also 0 ([ADR 0173](../docs/adr/0173-capital-expenditures-from-the-parts-of-property-and-equipment.md), Amendment 3).
  A year of another kind can miss an amount, so it does not count. The list of the kinds follows below.
- No shorter value of another kind exceeds the year, unless both are confirmed.
- If the same months start on another day than the year, the year must also fit the longest part with their start. A second
  condition then holds too: no shorter value of another kind that starts within 4 days of the year exceeds the year, unless
  both are confirmed.
- A quarter that silver derived from a year needs the exact start, both as the same months and as the year to date. With another
  start, it belongs to another fiscal calendar.
- For capital expenditures, a second test applies, also if both values are confirmed. The same months do not fit in these
  cases ([ADR 0160](../docs/adr/0160-fourth-quarter-of-one-basis.md), Amendment 5):
  - They exceed the year and come from other filed lines. Example: the six months of Ventas count purchases of real
    estate, and its year does not.
  - They have exactly the filed lines of the longest part, such as the nine months, and that part exceeds the year in this way.
  - They exceed the longest part and come from other filed lines than that part.

  A derived quarter has no `trailing_value` if its earlier value exceeds the later one with other filed lines. With the same
  filed lines, a refund can explain the difference, so the TTM stays.

If these values do not exist either, the TTM value is `null`. A gross profit that gold derives has no such value.

If only year-to-date values give one of the four quarter ends ("`financials`"), the value from the year and the year to date
comes before the sum. If it does not exist, the sum counts. A filed quarter can differ from the year to date after a
correction. A value across a transition period never comes before the sum.

For a fourth quarter that silver derived with a rule `core/period/` or `core/roll-up/`, the sum takes
the newest year less the newest nine months, not the value of the quarterly block. Silver can derive
that quarter from the year as originally filed. The sum would then keep the old basis, and the growth would compare two bases
([ADR 0160](../docs/adr/0160-fourth-quarter-of-one-basis.md)). If the newest two values are of
two kinds, the four quarters give no sum, because they can be of two kinds. The year does not fit either, so the TTM is `null`. Two values of 0 fit if each shorter
value with the same start is also 0. Two **confirmed values** fit, whatever their kinds: the calculation
linkbase of each filing proves the sum of that filing. The one exception is the second test of the capital expenditures above
([ADR 0177](../docs/adr/0177-capital-expenditures-from-the-filed-sums.md), Amendment 1). A value is confirmed if its rule is of the kind
`filed-sum`, or of a kind that starts with `confirmed-`. The rest of such a kind counts as the kind. The kind follows from the rule of the value:

- `none-reported`
- `filed-sum`
- `parts-total`
- `narrow-part` or `total`, which are one kind
- every other rule, which is one kind

Nine months of the kind `none-reported` fit a year of every kind. The TTM does not compare the kinds of the other
quarters. A pretax income of the kind `alias` can hold the income of equity method investments. One of the kind `proven-part`
leaves it out. The exceptions are a line that the filer names itself and a standard element that a label names. These two kinds never fit
([ADR 0185](../docs/adr/0185-the-tax-line-proves-a-pretax-income-part.md)). A value of the rule
`us-gaap/reversed-sign/pretax-income@1` counts as one of the kind `alias`
([ADR 0217](../docs/adr/0217-two-lines-reverse-the-sign-of-a-pretax-income.md)). A net income of the parent of the kind `alias` can hold the
net income of all owners. One of the kind `replaced-total` does not. These two kinds never fit
([ADR 0193](../docs/adr/0193-the-net-income-of-the-parent-from-its-filed-sum.md), Amendment 1). A gross profit that gold derives follows the revenue and the cost. The column `trailing_value` of `gold.statement_lines` holds what each
quarter adds to the sum.

**Fiscal Year Without a Quarter.** A company that files its annual report on form 20-F or 40-F files no
quarterly report that gold reads. A company that files a 10-K can also have no quarter for the end of its year, for example in
its first report. The latest fiscal year is then the trailing twelve months. The rule applies if all three conditions hold:

- The latest report of the company is a 10-K, a 20-F, a 40-F, or an amendment of one. The latest report is the filing in the list
  `filings` with the latest period of report. Of two such filings, the one filed last counts, and on one day the one with the
  higher accession number.
- The year ends at most 15 days before that period of report. So the old years of a company
  that changed to IFRS do not count.
- No quarter of the company ends after the year. If a quarter ends with the year, the form of the latest report decides. With a
  10-K or a 10-K/A, the quarter counts. In one case the year counts: a `Revenue` value sets the year, but none sets the quarter, and
  "Latest Quarter" gives an earlier quarter. This holds also if gold derives a `Revenue` for the quarter. With another form, the year counts, because it gives the same
  twelve months.

The balances are from the year end. The TTM values are the values of the year, if it has 350 to 380 days, as in the
sum above. For a shorter or a longer year, such as one of 11 or 13 months, they are `null`. The growth compares the year with the
one that ends 355 to 375 days earlier. The lengths of the two years differ by at most 10 days
([ADR 0214](../docs/adr/0214-revenue-growth-of-periods-of-one-length.md)). The length of a year is that of its
`Revenue`, or else of its `NetIncome`.

For a broker-dealer, "Metrics of Each Template" plans `NetRevenue` in place of `Revenue`.
The year counts also without a `Revenue` value. A company whose latest report is a 10-Q, a 10-KT, or a 10-QT never gets this
rule. If it has no quarter, its entry has `null` in the TTM and balance columns.
[ADR 0165](../docs/adr/0165-net-income-fills-gaps-of-revenue-periods.md), Amendments 2 and 4, hold the decision.

**Latest Quarter.** The latest quarter of the screener is the latest quarter of the company file that a
`Revenue` value sets. The TTM values end there, and the balances are from that date. A newer quarter without
`Revenue` is in the company file only, so a late `Revenue` does not empty the TTM values. This also holds for a quarter whose
end only year-to-date values give, even if gold derives its `Revenue`. In two cases, the
latest quarter of the company file counts. No `Revenue` value sets a quarter, or the latest quarter that one sets lies more
than 400 days before the latest quarter. For a broker-dealer, "Metrics of Each Template" plans `NetRevenue` in place of `Revenue`.

| Column | Value |
| ------ | ----- |
| `cik`, `name`, `currency` | As in the company file |
| `ticker` | The first ticker, or `null` |
| `latest_quarter_end` | The end of the TTM and the date of the balances. It is the end of the latest quarter ("Latest Quarter") or of the latest fiscal year ("Fiscal Year Without a Quarter") |
| `active` | `true` if `latest_filed` lies on or after the cutoff of "Companies the Screener Shows" |
| `latest_filed` | The filing date of the latest filing in the list `filings` of the company |
| `template` | The industry template, as in the company file |
| `revenue_ttm` | TTM `Revenue` |
| `revenue_growth_ttm` | `revenue_ttm` against the TTM revenue that ends 355 to 375 days earlier, minus 1 |
| `gross_margin_ttm` | TTM `GrossProfit` over `revenue_ttm`. `GrossProfit` includes the values that gold derives, as "Derived Subtotals" says. `null` for a company with the template `bank`. "Metrics of Each Template" plans more rules |
| `operating_margin_ttm` | TTM `OperatingIncome` over `revenue_ttm`. `null` for a company with the template `bank` |
| `pretax_margin_ttm` | TTM `PretaxIncome` over `revenue_ttm`, for every template |
| `net_income_ttm` | TTM `NetIncome` |
| `net_margin_ttm` | `net_income_ttm` over `revenue_ttm` |
| `research_development_share_ttm` | TTM `ResearchDevelopment` over `revenue_ttm` |
| `free_cash_flow_ttm` | TTM `OperatingCashFlow` minus TTM `CapitalExpenditures` |
| `free_cash_flow_margin_ttm` | `free_cash_flow_ttm` over `revenue_ttm` |
| `cash_and_investments` | The metric `cash_and_investments` at the latest quarter end |
| `long_term_debt` | `LongTermDebt` at the latest quarter end, without the part due within a year |
| `net_debt` | `long_term_debt` minus `cash_and_investments` |
| `equity` | `Equity` at the latest quarter end |
| `shares_outstanding` | The latest value of `shares_outstanding` in the company file, if its date is at most 100 days before the latest quarter end. Empty for an older value, such as the last total of a company that now counts its shares only per class. A company without a quarter and without such a fiscal year keeps its latest value ([ADR 0144](../docs/adr/0144-one-concept-per-filed-share-count.md), Amendment 1) |
| `shares_change_1y` | `shares_outstanding` against the value 320 to 410 days earlier, minus 1 |

The screener holds fundamentals only. Silver has no prices, so the file has no market value and no
ratio that needs a price, such as the price-to-earnings ratio.

## Statement Layouts

> **Status:** decided in [ADR 0154](../docs/adr/0154-gold-publishes-the-lines-of-a-template.md). The job
> `gold-export` writes the file.

`layouts.json` holds the lines of the three statements for each industry template, in their order. A
reader draws the statements of every company from it and from the `lines` of the company file. So a
new line or a new template needs no change in the reader.

| Field | Value |
| ----- | ----- |
| `schema_version` | 1 |
| `layouts` | One entry per template: `industrial`, `bank`, `insurer`, `broker_dealer`, and `real_estate` |

Each entry has the keys `income_statement`, `balance_sheet`, and `cash_flow`. Each key holds an array
of rows:

| Field | Value |
| ----- | ----- |
| `kind` | `concept` or `other` |
| `concept` | The key in `lines`. For an `other` row, the parent whose rest it holds |
| `label` | The label for people, such as "Net interest income" |
| `depth` | The level of the row, from 0 |
| `weight` | 1 or -1: how the row counts in its parent |
| `terms` | Only for an `other` row: the members of the group, each with `concept`, `weight`, `start`, and `children`, a list of terms of the same shape. A concept that the layout leaves out, such as `CurrentAssets` for a bank, is no term |

`start` of a term is `true` for the start of a step, such as `NetIncome` for the other row of
`OperatingCashFlow`.

- **Source.** `gold/src/layouts/` writes the file from the function `statement_layout` of the `xbrl`
  crate, by the rules of
  [`xbrl/DESIGN.md`, "Layout of a Template"](../xbrl/DESIGN.md#layout-of-a-template). No second list of
  lines exists.
- **Labels.** `gold/src/layouts/labels.rs` holds the label of each row. A label can differ for one
  template. `Revenue` reads "Net revenue" for a bank, because its interest expense stands above it. It
  reads "Total revenue" for every other company. A row leaves out what its parent says, such as
  "Attributable to the parent".
- **Company without a template, or with an unknown name.** A reader uses the layout `industrial`.
- **Empty rows.** A reader hides a row with no value in every shown period.
- **Other rows.** The value is the parent minus the sum of the terms, each times its weight. A term
  without a value counts as the sum of its `children`, or as 0 if it has none. The value is `null` if
  the parent has none. A term with `start` that has no value gives `null`.
- **Overlapping lines, not designed.** In some filings of a broker-dealer, a real estate company, or an asset
  manager, one line already holds the amount of another one ([`xbrl/DESIGN.md`](../xbrl/DESIGN.md#shared-lines-and-statement-sums), "Overlapping lines"). For
  example, the net revenue of StoneX is already after its clearing fees of 382.2 million USD. The rule above subtracts
  such a line again. No design says yet how gold and a reader learn of it.
  [STA-1234](https://linear.app/state-machine/issue/STA-1234), accessed 2027-01-02, designs this. `layouts.json` shows
  each group of a template as soon as the crate lists it in `own_groups()`. So STA-1126 and STA-1127 can add the
  concepts and the rule after STA-957, but the groups of real estate and of the broker-dealer only after STA-1234 is built. The third
  condition of `ffo` needs the result too. Lines also overlap in some filings of a lender, a finance company, or an investment fund. For example,
  the operating expenses of Consumer Portfolio Services hold the interest expense of 232.0 million USD that its net interest income already
  subtracts. So STA-1129 and STA-1130 add the concepts after STA-957, but the groups only after STA-1234 is built.
  The same holds for STA-1128 and the groups of the asset manager.
  The same holds for STA-1131, STA-1132, and STA-1133, and the groups of the utility, the oil and gas company, and the health plan.
- **Zero other row.** A reader hides an `other` row whose value is 0 in every shown period.
- **Lines of a template.** The build does not apply these rules yet: the file holds each concept with a value. [STA-957](https://linear.app/state-machine/issue/STA-957), accessed 2027-01-02,
  designs how the build knows the template of a concept, and builds the rules in version 5 of the company file. These results must hold:
  - **Own lines only.** `lines` of a company file holds a concept of a template, such as `Deposits`, only if the company has that template. This
    also covers a main line that is only the parent or the start of a group, such as `NetInterestIncome` of a lender and `NetInvestmentIncome` of a fund. It
    covers a line that several templates share, too.
  - **No template yet.** If the crate does not yet say which companies a new concept belongs to, no company file holds it. This does not apply to a concept that the files hold today.
  - **Correct figures stay.** Every company keeps the concepts of `statement::groups()` and of the disclosures. If a correct figure belongs to a line of every company or of the template of the company, it does not leave the file
    ([ADR 0188](../docs/adr/0188-names-from-our-rules-sums-from-the-filing.md), decision 4). Examples are `LeaseIncome` of Realty Income, `PremiumsEarned` of UnitedHealth,
    `CompensationExpense` of Jefferies, and `CashAndRestrictedCash` of every company that reports it. STA-957 compares the files before and after, and lists each line that leaves.
  - **Exceptions.** Some lines leave the file also if the figure is correct ([ADR 0154](../docs/adr/0154-gold-publishes-the-lines-of-a-template.md), decision 3 and Amendment 2).
    From version 5 on, a bank has no `GrossProfit` and no `OperatingIncome`. From version 6 on, a broker-dealer has neither of the two, no `Revenue`, and no
    `CostOfRevenue`. STA-1134 builds the part of the broker-dealer, when `NetRevenue` exists.
  - **Metrics.** A metric reads the value of the concept, resolved or derived, also if the file leaves the line out.

  The plan for the tickets:
  - **Tests.** The tests of STA-957 cover each result above with its examples, except the broker-dealer under "Exceptions".
  - **Replay.** STA-1123 and STA-1124, and a full replay with their rules, come before STA-957 merges, because the next daily run uses the merge on real data. Until the replay, the
    stored filings of Annaly, Ares Capital, and UnitedHealth have the template `industrial`. The project lead starts the replay.
  - **Names of templates.** STA-1123, STA-1124, and STA-1129 add templates. Each adds the names of its templates to the enums of `template` in `company.schema.json` and
    `screener.schema.json`, in the same PR. Otherwise the export fails for every company at the first filing with the new template. The first of these tickets to merge adds a
    unit test per schema in `gold/src/contract/`: the enum of `template` holds each name of `Template::ALL` and `null`, and nothing else.
  - **Concepts.** STA-1126 to STA-1133 add their concepts only after STA-957, because every filing resolves them, and some of the values are wrong for a company of another template.
- **Large other row.** The row stays visible, so a reader sees how much of a total has no name.
- The layout of a bank has no `GrossProfit` row and no `OperatingIncome` row.

## `companies/{cik}.json`

### `company`

| Field | Value |
| ----- | ----- |
| `cik`, `name`, `tickers` | As in `companies.json` |
| `currency` | The currency of the amounts, as "Rules for Every File" says |
| `fiscal_year_end_month` | The month in which the fiscal year of the company ends, 1 to 12, from the latest filing that holds it |
| `sic` | The SIC code of the latest filing that holds one, four digits |
| `template` | The industry template of the company: `industrial`, `bank`, `insurer`, `broker_dealer`, or `real_estate`. `null` if no filing has one |
| `template_rule` | The rule that chose the template, such as `us-gaap/template/deposits@1`. `null` if `template` is `null` |

The template says which statement layout fits the company. Silver assigns it to each filing
([`xbrl/DESIGN.md`, "Industry Templates"](../xbrl/DESIGN.md#industry-templates)). Gold picks one
filing ([ADR 0142](../docs/adr/0142-industry-template-per-filing.md)):

1. Take the annual reports of the company that have a template ("Coverage"). If none has one, take the quarterly filings that have one.
2. The filing with the latest `period_of_report` counts. On a tie, the filing filed later counts.

**Planned:** the template of a company changes only after two annual filings in a row agree (ADR 0142,
Amendment 4). Of the annual filings with one period of report, only the one filed last counts. In step
2, the newest of them counts whose next older one has the same template. If no two agree, the newest
one counts. The template of a segment keeps the two steps above.

Gold never replaces a missing template with `industrial`. If an annual filing has a template, the
template of a 10-Q changes nothing. For example, Host Hotels & Resorts has `real_estate` from its
10-K, although its 10-Q of 2026-11-06 has `industrial`.

### `financials`

`financials` has two blocks with the same fields: `annual` and `quarterly`.

- **`period_ends`**: the ends of the periods of the block. For a broker-dealer, "Metrics of Each Template" plans
  `NetRevenue` in place of `Revenue`.
  - An annual period end is the end of a fiscal year with a one-year `Revenue` value. It lies
    within 7 days of the period of report of an annual report ("Coverage").
  - A quarterly period end is the end of a quarter with a one-quarter `Revenue` value.
  - `NetIncome` values add period ends by the same rules, before, between, and after the `Revenue` period
    ends of the company in the block
    ([ADR 0165](../docs/adr/0165-net-income-fills-gaps-of-revenue-periods.md)). Three conditions hold:
    - The end lies at least 75 days from the nearest `Revenue` period end on each side that has one.
    - Before the first and after the latest `Revenue` period end, the `NetIncome` value spans at least 75
      days. So the first weeks of a new company are no quarter.
    - If two ends that meet these conditions lie less than 75 days apart, neither counts.

    In two cases, each `NetIncome` period end after the latest `Revenue` period end counts without these
    conditions. The company has no `Revenue` in the block, or its latest `NetIncome` period end lies more
    than 400 days after its latest `Revenue` period end. A distance of more than 400 days means five
    quarters or two years.

    A bank, a fund, or a company without sales reports net income but no revenue. Some companies stop
    tagging revenue, and some fourth quarters have no derived revenue. Their periods then hold their
    net income, cash, debt, and equity. Their revenue, margins, and revenue growth stay `null` in a
    period without `Revenue`.
  - Two year-to-date values of `NetIncome` add a quarterly period end that no value of one quarter gives. An example is the last
    quarter of a transition period, which the 10-KT reports only as a part of that period
    ([ADR 0165](../docs/adr/0165-net-income-fills-gaps-of-revenue-periods.md), Amendment 3). Three conditions hold:
    - Both values start on the same day, and the earlier one is one quarter shorter.
    - The later value ends 75 to 100 days after the earlier one. A last quarter of 16 or 17 weeks adds no end.
    - The end lies at least 75 days from each other quarterly period end. If two such ends lie less than 75 days apart,
      neither counts.

    If an end has a one-quarter `NetIncome` that the other rules drop, the year-to-date values do not add it.
- **`lines`**: one array per standard concept, keyed by its name, such as `Revenue`.
  [`xbrl/DESIGN.md`, "Standard Concept Set"](../xbrl/DESIGN.md#standard-concept-set) lists the
  standard concepts and the statement of each. A line holds the current standardized facts of the
  company, as "Current Rows" says. The periods start in 2014.
  - A flow, such as `Revenue`, covers the period: one fiscal year in `annual`, one quarter in
    `quarterly`.
  - A balance, such as `Assets`, holds the value at the period end.
  - A line holds one value per period. If two values of a line differ only in their period
    start, such as a quarter of 13 and one of 14 weeks, the value that silver computed last wins.
    If silver computed both at the same time, the shorter period wins.
- **`derived`**: for each line with at least one derived value, one boolean per period. `true`
  marks a value that no filing reports:
  - A derived quarter: a quarterly value computed from two cumulative values. For example, a
    fourth quarter is the fiscal year minus the first nine months. Silver derives the fourth
    quarters, with the rule `core/period/q4-from-fy`. Gold derives the other quarters of a flow
    that a company reports only as year-to-date values, as "Quarters From Year-to-Date Values"
    says. Per-share values are never derived, because they do not add up over periods.
  - A derived subtotal, as "Derived Subtotals" says.
- **`metrics`**: values computed from the lines of the same period.

| Metric | Value |
| ------ | ----- |
| `gross_margin` | `GrossProfit` over `Revenue`. `null` for a company with the template `bank`. "Metrics of Each Template" plans more rules |
| `operating_margin` | `OperatingIncome` over `Revenue`. `null` for a company with the template `bank` |
| `net_margin` | `NetIncome` over `Revenue` |
| `research_development_share` | `ResearchDevelopment` over `Revenue` |
| `free_cash_flow` | `OperatingCashFlow` minus `CapitalExpenditures` |
| `free_cash_flow_margin` | `free_cash_flow` over `Revenue` |
| `shareholder_returns` | `ShareRepurchases` plus `DividendsPaid`. `ShareRepurchases` can hold the cost of the shares in place of the cash paid ([ADR 0163](../docs/adr/0163-treasury-cost-as-share-repurchases.md)). A missing value counts as 0. `null` if both are missing |
| `cash_and_investments` | `CashAndEquivalents` plus `ShortTermInvestments`. A missing `ShortTermInvestments` counts as 0. `null` if `CashAndEquivalents` is missing |
| `revenue_growth` | `Revenue` against the `Revenue` of an earlier period, minus 1. The earlier period ends 355 to 375 days earlier, and its length differs by at most 10 days ([ADR 0214](../docs/adr/0214-revenue-growth-of-periods-of-one-length.md)). `null` if no such period exists, as for a year against a transition period of 11 months. If a length is not known, the metric does not compare the lengths |

A metric is `null` if one of its inputs is `null`, or if it divides by a `Revenue` of 0. The table
names the two exceptions: `shareholder_returns` and `cash_and_investments`.

"Metrics of Each Template" designs more metrics, and another revenue for a broker-dealer. The build does not compute them yet.

A bank reports no gross profit and no operating income. If silver or a derived subtotal gives a value
for one of these lines, the line keeps it, but the margin stays `null`. Every other template, and a
company without a template, keeps both margins where the lines have values. An insurer without these
lines has no margin, by the rule for a missing input.

Every balance sheet reports cash, so `cash_and_investments` needs `CashAndEquivalents`. A company
without short-term investments reports no such line, so a missing `ShortTermInvestments` counts as
none. A company that tags its investments with a concept that silver does not map to
`ShortTermInvestments` gets a value that is too low. Alphabet shows this in many periods of the
fixtures.

#### Metrics of Each Template

> **Status:** decided for STA-845, STA-880, STA-1119, STA-1120, and STA-1121. The build does not compute these metrics yet. STA-957
> builds those of every company, the bank, and the insurer. STA-1134 builds those of real estate, the broker-dealer, the lender,
> the finance company, the investment fund, the asset manager, the utility, the oil and gas company, and the health plan. Both raise
> `schema_version` of the company files and of `screener.json`.
>
> STA-957 writes version 5, and STA-1134 writes version 6. Before gold writes a version, the API and the frontend must
> accept it, and both must still accept the older one. If the API does not, each read of a company file fails, for every
> company. If the frontend does not, the Pages build fails, and the site keeps its last good deployment. The branch `main` of the frontend must accept the version
> too, because arkadic.com reads the same files.
> [STA-1233](https://linear.app/state-machine/issue/STA-1233), accessed 2027-01-02, adds version 5 to the API and blocks
> STA-957. [STA-1240](https://linear.app/state-machine/issue/STA-1240), accessed 2027-01-02, adds version 5 of the company file and of `screener.json` to the frontend and blocks STA-957 too. [STA-1235](https://linear.app/state-machine/issue/STA-1235), accessed 2027-01-02, adds version 6 to the API and blocks
> STA-1134. [STA-1236](https://linear.app/state-machine/issue/STA-1236), accessed 2027-01-02, adds version 6 to the frontend and blocks STA-1134 too.

A metric reads the lines of its own period. Four metrics also read an earlier balance: `return_on_equity`,
`net_interest_income_to_assets`, `expense_ratio`, and `net_investment_income_yield`. A
company with another template has `null`. "Every company" includes a company without a template.

| Metric | Value | Templates |
| ------ | ----- | --------- |
| `return_on_equity` | `NetIncome` over the mean of `Equity` at the period end and at the end 355 to 375 days earlier | every company |
| `pretax_margin` | `PretaxIncome` over `Revenue`, and over `NetRevenue` for a `broker_dealer` | every company except `lender` and `investment_fund` |
| `efficiency_ratio` | `NoninterestExpense` over net revenue | `bank` |
| `provision_share` | `ProvisionForCreditLosses` over net revenue | `bank` |
| `loans_to_deposits` | `LoansNet` over `Deposits` | `bank` |
| `loss_ratio` | `PolicyholderBenefitsAndClaims` over `PremiumsEarned` | `insurer`, with the condition below |
| `investment_income_share` | `NetInvestmentIncome` over `Revenue` | `insurer` |
| `debt_to_real_estate` | `Borrowings` over `RealEstateInvestments` | `real_estate` |
| `ffo` | `NetIncome` plus `DepreciationExpense` plus `ImpairmentExpense` less `RealEstateGains`, in the currency of the lines | `real_estate`, with the conditions below |
| `compensation_ratio` | `CompensationExpense` over `NetRevenue`. For an asset manager over `Revenue` | `broker_dealer`, `asset_manager` |
| `management_fee_share` | `ManagementFeeRevenue` over `Revenue` | `asset_manager`, with the condition below |
| `net_interest_income_to_assets` | `NetInterestIncome` over the mean of `Assets` at the period end and at the end 355 to 375 days earlier | `lender` |
| `liabilities_to_equity` | `Liabilities` over `Equity` at the period end | `lender`, `finance_company`, `investment_fund` |
| `book_value_per_share` | `EquityAttributableToParent` minus `PreferredEquity`, over the `shares_outstanding` of the company file, at the period end | `lender`, `finance_company` |
| `net_asset_value_per_share` | `NetAssetValuePerShare` at the period end, adjusted for splits | `investment_fund` |
| `expense_ratio` | `FundExpenses` over the mean of `Equity`, with the two ends of `return_on_equity` | `investment_fund` |
| `net_investment_income_yield` | `NetInvestmentIncome` over the same mean of `Equity` | `investment_fund` |
| `fuel_share` | `FuelAndPurchasedPower` over `Revenue` | `utility` |
| `operations_ratio` | `OperationsAndMaintenance` over `Revenue` | `utility` |
| `depletion_share` | `DepreciationExpense` over `Revenue` | `oil_gas` |
| `reinvestment_rate` | `CapitalExpenditures` over `OperatingCashFlow` | `oil_gas` |
| `medical_cost_ratio` | `MedicalCosts` over `PremiumsEarned` | `health_plan` |
| `administrative_cost_ratio` | `SellingGeneralAdmin` over `Revenue` | `health_plan` |

- **Net revenue** is `NetInterestIncome` plus `NoninterestIncome`. The metrics do not read `Revenue`,
  because 21 of 313 banks report a `Revenues` that is not net revenue. A low value of the
  efficiency ratio means low costs.
- **Missing input.** A metric is `null` if an input is `null`, or if its denominator is 0. No missing line counts as 0, except in `ffo` and
  `book_value_per_share`. For example, a bank without `LoansNet` has no
  `loans_to_deposits`.
- **`return_on_equity`** is a rate of a year, so the `quarterly` block has `null`. The screener gives
  the TTM value. If equity is 0 or negative at one of the two ends, the value is `null`.
- **`loss_ratio`** describes property and casualty insurance. A life insurer pays benefits from
  reserves of earlier years, so the ratio has no such meaning there: Jackson Financial has 6.22. The
  value is `null` unless `UnpaidClaims` is at least 25% of `Liabilities` at the period end. In the
  10-Ks of fiscal year 2025, 52 insurers pass, and 40 with both inputs do not. Of the 52, only
  Presurance Holdings has a ratio above 0.8.
- **`ffo`** is an estimate of funds from operations from the filed lines. No standard element holds
  the figure that a REIT publishes. That figure also adjusts for joint ventures, noncontrolling interests, and depreciation outside real
  estate. So the two can differ, and the page must say "estimate". A missing `ImpairmentExpense` or
  `RealEstateGains` counts as 0, because 114 and 87 of 210 10-Ks report no such line. The value is `null` in three cases:
  - `NetIncome` or `DepreciationExpense` has no value.
  - `RealEstateSales` is not 0, and `RealEstateGains` has no value. The gain can stand under an element of the filer.
  - The other line of `real-estate-net-income` is positive and above 10% of `Revenue`. It can hold a gain without a
    name. A negative other line holds costs, and does not remove the value.

  Of 210 10-Ks, 196 have both inputs. The second case removes 39, and the third one 11, so 146 get a value. The exact
  limit matters little: at 5%, the third case removes 12, and at 20% it removes 8.
- **Revenue of a broker-dealer.** Each metric that reads `Revenue` reads `NetRevenue` instead. These are `pretax_margin`,
  `net_margin`, `free_cash_flow_margin`, `research_development_share`, `revenue_growth`, and the columns `revenue_ttm` and
  `revenue_growth_ttm`. The TTM columns of the margins and of the share follow. So `net_margin_ttm` times
  `revenue_ttm` gives `net_income_ttm`. `gross_margin` and `operating_margin` are `null`, as
  for a bank. `Revenue` of StoneX holds 132,378 million USD, mostly sales of commodities. Its `pretax_margin` is 0.003088 on that base, and 0.199143 on
  `NetRevenue`. Its revenue of fiscal year 2025 grows by 32.5%, and its net revenue by 16.2%.
  - **Version 5.** STA-1134 builds all of this, so it holds from version 6 on. In version 5, `pretax_margin` and
    `pretax_margin_ttm` of a broker-dealer are `null`, and its other metrics of revenue still read `Revenue`.
- **Periods of a broker-dealer.** `NetRevenue` also takes the place of `Revenue` in each rule that finds a period or the
  currency: "Coverage", the `currency` field, `period_ends`, "Latest Quarter", "Fiscal Year Without a Quarter", and
  the period lengths of `revenue_growth`. So a quarter with a `NetRevenue` and no `Revenue` counts.
- **Company file of a broker-dealer.** Schema version 6 leaves `Revenue`, `CostOfRevenue`, `GrossProfit`, and
  `OperatingIncome` out of `lines`, `derived`, and `provenance`. Gold derives no subtotal for it, and
  `provenance` covers `NetRevenue`.
  - The layout has no row for the four lines. `Revenue`, `CostOfRevenue`, and `GrossProfit` have
    another base than the margins. `OperatingIncome` can fit `NetRevenue`, as for MarketAxess. It has no row, because the
    layout leads from `NetRevenue` to `PretaxIncome`.
  - Of 10 10-Ks, four report an operating income. Three of them also have a `PretaxIncome`, which the file keeps. TOP
    Financial has only its `NetIncome`. StoneX alone reports a gross profit, after the cost of its commodities.
  - `CostOfRevenue` of StoneX is 128,251 million USD, its `Revenue` less its gross profit. `NetRevenue` of 2,053 million is
    already after this cost, so a reader who subtracts it counts it twice.
  - Every other concept of `statement::groups()` stays. `OperatingExpenses` fits `NetRevenue`: in 4 of the 5 10-Ks that
    report it, `NetRevenue` less `OperatingExpenses` equals the filed operating or pretax income. Edward Jones reports
    neither of the two. `InterestExpense` stays, because for LPL, Oppenheimer, and Virtu `NetRevenue` is before it. No other concept holds a revenue or a result on `Revenue`.
  - The checks `gross_profit_mismatch` and `operating_income_above_revenue` of `data_quality` find nothing there,
    because their lines are absent.
  - `companies_with_segment_excess` of the manifest skips a broker-dealer, because it compares with the `Revenue` of the
    file. `NetRevenue` is no base for it, because the segments keep `Revenue`.
- **Known limit: segments of a broker-dealer.** `segments` keeps `Revenue`, because silver resolves the revenue of a segment to
  it. Step 6 of "`segments`" also compares with `Revenue`. So the segments can add up to more than `NetRevenue`.
- **`compensation_ratio`** compares two kinds of revenue. Four of 10 broker-dealers report a revenue after interest
  expense. For LPL, Oppenheimer, and Virtu, `NetRevenue` is before it. So their ratio and their margins are too
  low against the first four. `NetRevenue` of StoneX is also after clearing fees and commissions. With the two added back,
  its ratio is 0.418569.
- **`compensation_ratio`** of LPL covers only its employees. Its advisors are in the other line, so the
  value is 0.093354.
- **Margins of a lender and a fund.** `gross_margin`, `operating_margin`, `pretax_margin`, `net_margin`, `free_cash_flow_margin`, and their
  TTM columns are `null`. 21 lenders report both `Revenues` and net interest income. In 8 of them, `Revenues` is below the interest income, so it is after
  interest expense. In 9, it is at least the interest income. The other 4 report no gross interest income. Only 12 of 296 funds report `Revenues`. A `finance_company` keeps the
  margins. In 1 of 27 10-Ks, that of Redwood Mortgage Investors IX, the linkbase shows that `Revenue` is after interest expense.
  - **Version 5.** STA-1134 builds all of this, so it holds from version 6 on. In version 5, `pretax_margin` and
    `pretax_margin_ttm` of a lender or a fund are `null`, and the other margins still have a value.
- **Company file of a lender, a finance company, and a fund.** `lines` keeps `Revenue`, `GrossProfit`, and `OperatingIncome`, filed or
  derived. The layouts of a lender and of a fund have no row for the three, and that of a finance company only for `Revenue`. No other line takes the place of `Revenue`. So
  `revenue_growth`, `research_development_share`, `revenue_ttm`, and `revenue_growth_ttm` still read it, and so do the currency, the periods, and the
  segments. Most funds report no `Revenue`. Then `NetIncome` gives the periods, by the rules of `period_ends` and "Latest Quarter".
- **The six metrics of a lender and of an investment fund** read values with these signs. Interest expense and `FundExpenses` are positive
  costs. `NetInterestIncome` and `NetInvestmentIncome` are negative if the costs are higher than the income. SPDR Gold Trust has
  no income, so its yield is the negative of its expense ratio.
  - STA-1134 builds them, after the lines of STA-1129 and STA-1130. They are on the company page only.
  - A missing `PreferredEquity` counts as 0 in `book_value_per_share` if the company reports no `PreferredSharesOutstanding`
    above 0. Otherwise the value is `null`.
  - Gold never computes `net_asset_value_per_share` from other lines. It only adjusts the filed value for splits, as "Per-share values" says.
  - `book_value_per_share` reads the count of shares at the same date, or `null` without one. That count is adjusted for splits, so the
    metric is too. Both per-share metrics are in the currency per share.
  - The three metrics with a mean are rates of a year, so the `quarterly` block has `null`, as for `return_on_equity`.
  - If `Equity` is 0 or negative at an end that the metric reads, `liabilities_to_equity`, `expense_ratio`, and
    `net_investment_income_yield` are `null`.
- **`liabilities_to_equity`, not debt to equity.** 25 of 113 lenders and finance companies get no
  `Borrowings`, and the debt of a securitization trust often has an extension element. `Liabilities` has a value in every
  10-K of the 113. The ratio is higher than debt to equity, and its definition is the same for each lender.
- **A finance company has no `net_interest_income_to_assets`.** It reports no net interest income. `pretax_margin` and
  `return_on_equity` describe its earnings.
- **`expense_ratio`** holds the interest on borrowings, because `FundExpenses` does. A fund with debt has a high value.
- **Two bases in `expense_ratio`.** `FundExpenses` is after waivers in 108 funds. In 137 others, it can be before a waiver, so their ratio is
  then too high against the first group.
- **`book_value_per_share`** subtracts the book value of the preferred stock. A filer such as AGNC can subtract the
  liquidation preference in its own figure, so the two can differ.
- **No gross or operating margin for a bank.** `gross_margin` and `operating_margin` stay `null`. Schema
  version 5 also leaves the lines `GrossProfit` and `OperatingIncome` out of the file of a bank, in
  place of the rule above that the line keeps its value. The elements mean something else there
  ([ADR 0154](../docs/adr/0154-gold-publishes-the-lines-of-a-template.md)). On 2026-12-23, 23 of 707 banks have an `OperatingIncome` value, and 13 have a
  `GrossProfit` value.
- **Metrics of an asset manager.** They hold from version 6 of the company file on. The lines are in
  [`xbrl/DESIGN.md`, "Lines of the Asset Manager"](../xbrl/DESIGN.md#lines-of-the-asset-manager). Costs and fees are
  positive, so both values are positive. The base is `Revenue`, before interest expense.
  - Both are `null` if an input is `null`, or if `Revenue` is 0 or negative. Losses on investments can make it negative.
  - `management_fee_share` is also `null` if the fees are more than `Revenue`, as for DigitalBridge and Blue Owl.
  - `compensation_ratio` can be above 1. DigitalBridge has 2.027, because negative performance income reduces its revenue.
  - In the latest 10-Ks, 27 of 36 companies have the first metric, and 15 have the second. Blue Owl has no `management_fee_share`, because its
    `Revenue` is wrong. With its total of 2,870 million USD, 16 companies have the metric.
- **Limits of these two metrics.** `Revenue` of Blackstone holds gains on investments, and that of BlackRock does not, so their
  values are not fully comparable. `Revenue` of Blue Owl and Ares is not their total ("Lines of the Asset Manager", "a wrong `Revenues`"). So
  `compensation_ratio` is too high for both, and so is `management_fee_share` of Ares.
- **Revenue of an asset manager.** Each other metric, the periods, the currency, and the segments read `Revenue`, as for
  every company. The file leaves out no line for this template, and the main lines of `get_financials` stay.
  - `operating_margin` is `null` for the 14 of 36 companies without an `OperatingIncome`.
  - No 10-K of the 36 reports a gross profit. BRC Group reports a cost of goods sold, so gold derives a gross profit and a
    `gross_margin` for it. The layout has no row for the gross profit.
- **Fee lines and segments.** A fee line and the segment of its member hold the same filed value. No total adds the two.
- **No metric for managed assets.** 2 of 36 companies report `AssetsUnderManagementCarryingAmount` as one total.
- **Utility, oil and gas, and health plan.** STA-1134 builds the six metrics of these templates, after STA-1131,
  STA-1132, and STA-1133 build their lines ("Lines of the Utility" and the next two sections of
  [`xbrl/DESIGN.md`](../xbrl/DESIGN.md)). They follow the rule for a missing input. `operating_margin` stays.
  - **Gross profit.** Gold derives no `GrossProfit` for these companies, because the cost of revenue is often only one of several
    costs. A filed `GrossProfit` stays in the file with its `gross_margin` and `gross_margin_ttm`, and the layout has no row for it. 7
    of 161 10-Ks report one. Without one, both margins are `null`
    ([ADR 0154](../docs/adr/0154-gold-publishes-the-lines-of-a-template.md), Amendment 4). `OperatingExpenses` gets a derived value only from a
    filed `GrossProfit`. Every other concept stays. Of the 161 10-Ks, 26 lose a derived `GrossProfit`, and 19 of them also a derived
    `OperatingExpenses`.
  - **Comparison first.** ADR 0154, Amendment 4, says what STA-1134 compares, when the change can merge, and what the owner decides before the work starts.
  - **Version 5.** STA-1134 builds all of this, so it holds from version 6 on. In version 5, gold still derives the line.
  - **Segments.** The segments keep their lines. A segment gets no statement sum, and so none of the new cost lines.
  - **`provenance`** does not cover the new lines. A user cannot see there which elements the fuel line adds.
- **Sign and base of the six metrics.** Silver stores each cost and `CapitalExpenditures` as a positive number, so each metric is
  positive, and 1 means 100%. Four divide by the whole `Revenue`, `medical_cost_ratio` by the premiums only, and `reinvestment_rate` by the cash flow.
- **Bases that mix.**
  - `fuel_share` uses an interim rule for the fuel, which also reads elements of the filer ("Lines of the Utility" of `xbrl/DESIGN.md`). The line
    can hold delivery or transmission, as for NorthWestern Energy and Eversource. It leaves out energy cost in `CostOfSales`, so the metric
    is too low if a utility splits its fuel.
  - The fuel line of Oncor holds only wholesale transmission, 1,475 million USD for 2025. So its `fuel_share` is wrong.
    Only the label of the line says so, and the fuel rule never reads a label. Dayton Power and Light, DPL, and Portland General Electric also file
    only the element for purchased power, and there it holds energy. [STA-1231](https://linear.app/state-machine/issue/STA-1231), accessed 2027-01-02, covers the fuel rule.
  - `Revenue` of an oil and gas company can hold derivative gains, as 172 million USD for Ovintiv. They change `depletion_share`.
  - `Revenue` of a health plan can hold sales of a pharmacy business. Cigna has 214,991 million USD of cost of sales, so its
    `administrative_cost_ratio` is low next to a company that only insures.
- **Zero or negative base.** Each of the six metrics is also `null` if its base is 0 or negative. `Revenue` of an oil and gas company can be negative after
  losses on derivatives. In the 161 10-Ks, no `Revenue` is negative, and Sable Offshore reports one of 0. No `PremiumsEarned` is 0 or negative. 11 oil and gas companies have a
  negative `OperatingCashFlow`.
- **How many companies have a value.** In the latest 10-K of each company: `fuel_share` 43 of 80, `operations_ratio` 62 of 80,
  `depletion_share` 65 of 71, `medical_cost_ratio` 6 of 10,
  `administrative_cost_ratio` 9 of 10, and `reinvestment_rate` 59 of 71. 11 of the other 12 have no positive `OperatingCashFlow`,
  and one has no `CapitalExpenditures`.
- **Companies without a `Revenue`.** [STA-1239](https://linear.app/state-machine/issue/STA-1239), accessed 2027-01-02, covers the three cases below. 45 utilities have a fuel value and 64 a value for operations, but the first two companies get neither `fuel_share` nor `operations_ratio`.
  - **Southwestern Public Service** (0000092521-26-000003) files 2,180 million USD under its own element `RegulatedOperatingRevenueElectric`, and no standard revenue.
    [ADR 0056](../docs/adr/0056-revenue-of-banks-utilities-and-producers.md), decision 7, keeps such a revenue open.
  - **California Water Service** (0001628280-26-012444) files 1,000.1 million USD under the standard element `RegulatedOperatingRevenueWater`, which no list of the crate holds.
    Its contract revenue of 963.7 million is only a part, and its other revenue of 36.4 million blocks that part. The proof of
    [ADR 0183](../docs/adr/0183-a-calculation-proves-a-revenue-part.md) can work for the total: the calculation gives the operating income of 170.4 million as 1,000.1 less costs of 829.8, apart from rounding.
    A plain alias is not safe, because the element can be only a part. American States Water files 464.1 million under it, and its `Revenues` are 658.1 (0001628280-26-009114).
  - **APA** (0001841666-26-000015), an oil and gas company, has no `depletion_share`. It files `Revenues` of 8,920 million USD only with the member for oil and gas. Without a
    member, it has only its own elements, such as `RevenuesAndOther` of 9,220, which also holds gains. ADR 0056, decision 7, names it.
- **No production cost metric.** Only 13 of 71 oil and gas companies have `ProductionCosts`.
- **Not in the set.** A combined ratio needs the underwriting expenses, which insurers tag with their
  own concepts. A net interest margin needs the average interest-earning assets, which only a table
  of average balances holds.

Examples from the 10-Ks for 2025:

| Company | Metric | Calculation | Value |
| ------- | ------ | ----------- | ----- |
| JPMorgan Chase | `efficiency_ratio` | 95,640 / (95,443 + 87,004) | 0.524207 |
| JPMorgan Chase | `provision_share` | 14,212 / 182,447 | 0.077897 |
| JPMorgan Chase | `loans_to_deposits` | 1,467,664 / 2,559,320 | 0.573459 |
| Progressive | `loss_ratio` | 53,959 / 81,661 | 0.660768 |
| Chubb | `loss_ratio` | 26,700 / 53,014 | 0.503641 |
| MetLife | `investment_income_share` | 22,559 / 77,084 | 0.292655 |
| Realty Income | `debt_to_real_estate` | 26,771.3 / 53,413.9 | 0.501205 |
| AvalonBay | `debt_to_real_estate` | 8,588.9 / 20,806.2 | 0.412806 |
| Kimco | `debt_to_real_estate` | 8,185.9 / 16,769.3 | 0.488150 |
| Realty Income | `ffo` | 1,069.8 + 2,524.2 + 471.3 − 177.6 | 3,887.7 million USD |
| AvalonBay | `ffo` | 1,056.6 + 913.4 + 1.3 − 335.7 | 1,635.5 million USD |
| BXP | `ffo` | 384.0 + 912.1 + 85.8 − 176.7 | 1,205.2 million USD |
| Jefferies | `compensation_ratio` | 3,860.3 / 7,343.8 | 0.525652 |
| Interactive Brokers | `compensation_ratio` | 626.0 / 6,205.0 | 0.100886 |
| StoneX | `compensation_ratio` | 1,107.7 / 2,052.8 | 0.539604 |
| BlackRock | `compensation_ratio` | 8,446 / 24,216 | 0.348778 |
| BlackRock | `management_fee_share` | 19,179 / 24,216 | 0.791997 |
| Blackstone | `compensation_ratio` | 5,621 / 14,450 | 0.388997 |
| Blackstone | `management_fee_share` | 8,076 / 14,450 | 0.558893 |
| T. Rowe Price | `compensation_ratio` | 2,868 / 7,315 | 0.392071 |
| T. Rowe Price | `management_fee_share` | 6,602 / 7,315 | 0.902529 |
| Annaly | `net_interest_income_to_assets` | 1,135.5 / mean(135,609.8, 103,556.4) | 0.009496 |
| AGNC | `net_interest_income_to_assets` | 675 / mean(115,077, 88,015) | 0.006647 |
| OneMain | `net_interest_income_to_assets` | 4,183 / mean(27,388, 25,910) | 0.156966 |
| Annaly | `liabilities_to_equity` | 119,449.9 / 16,159.9 | 7.391748 |
| AGNC | `liabilities_to_equity` | 102,684 / 12,393 | 8.285645 |
| OneMain | `liabilities_to_equity` | 23,987 / 3,401 | 7.052925 |
| Credit Acceptance | `liabilities_to_equity` | 7,108.1 / 1,523.6 | 4.665332 |
| Caterpillar Financial | `liabilities_to_equity` | 35,086 / 3,227 | 10.872637 |
| Annaly | `book_value_per_share` | (16,090.8 − 1,802.5) / 707.0 | 20.21 |
| AGNC | `book_value_per_share` | (12,393 − 1,968) / 1,107.6 | 9.41 |
| OneMain | `book_value_per_share` | 3,401 / 117.2 | 29.02 |
| Ares Capital | `liabilities_to_equity` | 16,917 / 14,318 | 1.181520 |
| Main Street Capital | `liabilities_to_equity` | 2,687.8 / 2,993.9 | 0.897759 |
| SPDR Gold Trust | `liabilities_to_equity` | 38.3 / 124,532.9 | 0.000308 |
| Ares Capital | `net_asset_value_per_share` | filed | 19.94 |
| Main Street Capital | `net_asset_value_per_share` | filed | 33.33 |
| SPDR Gold Trust | `net_asset_value_per_share` | filed | 352.09 |
| Ares Capital | `expense_ratio` | 1,594 / mean(14,318, 13,355) | 0.115203 |
| Main Street Capital | `expense_ratio` | 199.7 / mean(2,993.9, 2,797.8) | 0.068961 |
| SPDR Gold Trust | `expense_ratio` | 363.1 / mean(124,532.9, 73,704.1) | 0.003663 |
| Ares Capital | `net_investment_income_yield` | 1,458 / mean(14,318, 13,355) | 0.105373 |
| Main Street Capital | `net_investment_income_yield` | 366.7 / mean(2,993.9, 2,797.8) | 0.126629 |
| SPDR Gold Trust | `net_investment_income_yield` | −363.1 / mean(124,532.9, 73,704.1) | −0.003663 |
| Entergy | `fuel_share` | 3,600 / 12,947 | 0.278094 |
| Portland General Electric | `fuel_share` | 1,411 / 3,576 | 0.394575 |
| NextEra Energy | `fuel_share` | 4,944 / 27,412 | 0.180359 |
| Xcel Energy | `fuel_share` | 5,002 / 14,669 | 0.340991 |
| Duke Energy | `operations_ratio` | 6,698 / 32,237 | 0.207774 |
| NextEra Energy | `operations_ratio` | 5,399 / 27,412 | 0.196958 |
| Xcel Energy | `operations_ratio` | 2,732 / 14,669 | 0.186243 |
| Devon Energy | `reinvestment_rate` | 3,914 / 6,711 | 0.583222 |
| EOG Resources | `depletion_share` | 4,461 / 22,632 | 0.197110 |
| Diamondback Energy | `depletion_share` | 5,038 / 15,026 | 0.335286 |
| Coterra Energy | `depletion_share` | 2,370 / 7,645 | 0.310007 |
| UnitedHealth | `medical_cost_ratio` | 313,995 / 352,229 | 0.891451 |
| Elevance Health | `medical_cost_ratio` | 148,223 / 164,639 | 0.900291 |
| Cigna | `administrative_cost_ratio` | 14,617 / 274,900 | 0.053172 |
| Humana | `medical_cost_ratio` | 110,812 / 122,825 | 0.902194 |

`loss_ratio` of MetLife is `null`: its unpaid claims are 2% of its liabilities. `ffo` of Kimco is `null`: it sold real
estate for 108.6 million USD and reports no gain under a standard element.
`fuel_share` of Duke Energy is `null`: it has no fuel value without dimensions. The ratios of Entergy read the
exact filed values, and the table rounds them to a million.

The screener gets these columns. It fills them by the same rules:

| Column | Value |
| ------ | ----- |
| `return_on_equity_ttm` | `net_income_ttm` over the mean of `Equity` at the latest quarter end and at the end 355 to 375 days earlier |
| `efficiency_ratio_ttm` | TTM `NoninterestExpense` over TTM net revenue |
| `loans_to_deposits` | `LoansNet` over `Deposits` at the latest quarter end |
| `loss_ratio_ttm` | TTM `PolicyholderBenefitsAndClaims` over TTM `PremiumsEarned`, with the condition at the latest quarter end |
| `debt_to_real_estate` | `Borrowings` over `RealEstateInvestments` at the latest quarter end |
| `ffo_ttm` | `ffo` of the TTM lines, with its conditions on the TTM values |
| `compensation_ratio_ttm` | TTM `CompensationExpense` over TTM `NetRevenue`, for an asset manager over TTM `Revenue` |
| `medical_cost_ratio_ttm` | TTM `MedicalCosts` over TTM `PremiumsEarned` |

`provision_share`, `investment_income_share`, and `management_fee_share` are on the company page only. So are the other five metrics of the
utility, oil and gas, and health plan templates. The screener keeps
`pretax_margin_ttm` for every template except `lender` and `investment_fund`.

#### Quarters From Year-to-Date Values

A 10-Q often reports a flow, such as `OperatingCashFlow`, only from the start of the fiscal year.
Gold derives the quarter in each quarterly period where the line has no filed value and no fourth
quarter of silver:

1. Take the year-to-date value of two, three, or four quarters that ends at the period end.
2. Take the value one quarter shorter that ends at the previous quarterly period end of the company. Its start
   lies at most 4 days from the start of the first value, because a filer can give the start of one fiscal year
   differently in two filings. For `GrossProfit` and `OperatingExpenses`, only the same start counts, because
   "Derived Subtotals" gives them
   ([ADR 0192](../docs/adr/0192-year-to-date-values-with-starts-a-few-days-apart.md)).
3. Skip the pair if the two values are of two kinds: a filed total, a `narrow-part` or `total`, a
   `parts-total`, a `filed-sum`, or `none-reported`. Two confirmed values always fit. Two values of 0 fit if each shorter value with the same start is also 0. The difference of a filed total and a part is no quarter
   ([ADR 0161](../docs/adr/0161-a-weaker-value-gives-way-to-a-filed-total.md)). An earlier value of the kind
   `none-reported` is 0 and fits every kind. A pretax income of the kind `alias` never fits one of the kind
   `proven-part`. A net income of the parent of the kind `alias` never fits one of the kind `replaced-total`.
4. The quarter is the first value minus the second. If several pairs exist, a pair with the same start wins,
   then the shortest first value, then the pair with the nearest starts.

**Capital expenditures below zero.** A derived quarter of `CapitalExpenditures` below zero has no value. This includes a
fourth quarter that silver derives. The two values are then on two bases, or the filer got a refund, and the filings do not say which. The TTM value still counts the
difference, because the quarters of a year add up to the year. It does not count if its two values come from different
filed lines ("`screener.json`"). A filed quarter below zero keeps its value
([ADR 0201](../docs/adr/0201-no-derived-capital-expenditures-below-zero.md)).

A per-share value gets no derived quarter. A per-share value of a rule `core/period/` stays out
of the lines too. A derived quarter takes the filing of its first value. It covers the days after
the previous period end up to the period end, so a quarter of 14 weeks in a 53-week year needs no
other rule. If the two starts are really different days, the value is off by up to 4 days.

With a first value of four quarters, gold derives a fourth quarter where silver holds none. Gold
does not apply the checks of the rule `core/period/q4-from-fy`, such as the minimum length of the
fiscal year. So the line can hold a fourth quarter that silver did not derive.

#### Derived Subtotals

A company with a single-step income statement reports no gross profit. Silver then holds no
`GrossProfit` and often no `OperatingExpenses` for it
([`xbrl/DESIGN.md`, "Income Statement"](../xbrl/DESIGN.md#income-statement)). Gold derives both
lines in each block and period where the line has no value:

1. `GrossProfit` is `Revenue` minus `CostOfRevenue`.
2. `OperatingExpenses` is `GrossProfit` minus `OperatingIncome`. `GrossProfit` can be a derived
   value of step 1.

A filed value always wins over a derived value. If an input is `null`, the derived value is `null`
too. A derived subtotal takes the filing of the input with the later filing date.
`OperatingExpenses` follows the cascade of `xbrl`, so it never holds the cost of revenue. This also
holds for a company whose own total of costs includes the cost of revenue, such as Amazon.
For a broker-dealer, "Metrics of Each Template" plans no derived subtotal. For a utility, an oil and gas company, and a health plan, it
plans no step 1.

### `not_reported`

The standard concepts that the company provably does not report, by concept. An entry holds the `concept`, such as
`OperatingIncome`, and the `accession_number` of the annual report that proves it. A company without an entry does
not have the key ([ADR 0211](../docs/adr/0211-a-filing-proves-that-it-has-no-operating-income.md), Amendment 1).

- Only the annual reports with the latest `period_of_report` count ("Coverage").
  An amendment often holds no statement, so any filing of that date can give the proof. A Notes file gives the
  nearest month end, so a filing up to 15 days earlier counts too.
- If several of these filings give the proof, the entry names the one filed last.
- A company with a value of the concept at the date of that report or later gets no entry. For the same reason, a
  value up to 15 days earlier counts as one of that date.
- A value of an earlier period stays in `financials` next to the entry.
- A company can lack an entry because it has a value, or because its latest annual report gives no proof. If the
  value is empty and no entry names the concept, gold does not know why. The planned files of a bank and a
  broker-dealer are exceptions, because they leave the line out. For a utility, an oil and gas company, and a health plan, gold derives no `GrossProfit`
  ("Metrics of Each Template"). So an empty value is usual there, but it does not prove that the company files none.

### `shares`

The common shares outstanding at each balance sheet date, adjusted for stock splits.

- **`period_ends`**: the balance sheet dates ("The balance sheet dates").
- **`shares_outstanding`**: the latest filed value for the date, times the product of the stock
  splits that this value does not hold yet, rounded to a whole share. So every value counts shares
  on the basis of the latest split. "The splits that a count holds" says which splits these are.
- **`split_factor`**: the product of the stock splits that the value of the first filing for the date
  does not hold yet. `1` if none. The value of that first filing is `shares_outstanding` over
  `split_factor`. So `split_factor` changes only where a split lies between two dates: it falls
  at a split and rises at a reverse split.
- **`classes`**: one entry per class of stock of the company, sorted by `member`. Each entry
  holds `member`, `name`, and `shares_outstanding`, a count for each entry of `period_ends`. A
  count comes from the latest filing that counts classes at the date. It has the split adjustment
  of the total of that filing. It is `null` where that filing gives no count of the class, and where its total
  differs from the total of the date by 1% or more. A company without classes has an empty
  list. The schema lists `classes` as optional
  ([ADR 0132](../docs/adr/0132-share-classes-in-company-file-version-3.md)).

The ratio of a split is the number of new shares per old share. A split of 4 for 1 has the ratio
4. A reverse split of 1 for 10 has the ratio 0.1. So before a reverse split, `split_factor` is
below 1. For example, a filed value of 50,000,000 shares before a reverse split of 1 for 10 becomes
a `shares_outstanding` of 5,000,000, with a `split_factor` of 0.1.

The values come from `mirror_share_totals`: the total of shares outstanding that silver gives for
each filing and date, a candidate of `SharesOutstanding` without dimensions
([ADR 0128](../docs/adr/0128-share-total-as-a-standardized-fact.md), Amendment 1). Its `rule` says
how silver got it: the value without dimensions, the count on an equity component, or that count less the treasury shares (`xbrl/DESIGN.md`, "Share Total"). A total of a filing can sit in an instance unit and in a Notes
file. It counts once, with the total of the instance unit. A blocked total has no value and does
not count, and the Notes total of the same filing does not fill in for it. The latest filing for a date has the latest filing date, then the latest
acceptance time, then the largest filing ID.

An amendment counts neither for a split nor for a value. An amendment is a filing that
`mirror_filings` marks with `is_amendment`: its form ends with `/A`, or its cover sets the
amendment flag. An amendment filed after a split can refile a date before the split with the value
before the split. That value would show a reverse split, and it would be the latest value of the
date. So each date takes the latest filing that is no amendment. An amendment that corrects a value
does not count either. A form outside `mirror_filings`, such as a `10-K405/A`, counts as no amendment.

A total of 0 or less does not count. Four steps run on the totals, in this order:

1. **Wrong scale.** A filed value at least 500 times smaller or larger than the median of the
   nearby dates is in the wrong scale, such as thousands of shares. It does not count. The median
   runs over the values of all filings for the dates within 365 days before and after the date, the
   date itself included. So a filing in a wrong scale has little weight, even if it is the latest one
   for several dates in a row
   ([ADR 0164](../docs/adr/0164-scale-check-over-all-filings.md)). With an even number of values, the
   median is the mean of the two middle values. One split of the next step gives a gap of at most
   100.5. The check fails in six cases:
   - The filings for the dates within 365 days span splits that multiply to 500 or more. The check can
     drop correct values, such as the values after the splits.
   - The company has a real jump of 500 times or more, such as a new company that had 1,000 shares
     before. The check can drop correct values.
   - Most nearby values are in the wrong scale. The check drops the correct values and keeps the wrong
     ones.
   - No other value lies within 365 days. The check misses a wrong value.
   - Half of the values within 365 days are in the wrong scale. The check can drop the correct values
     and keep the wrong ones.
   - A split cancels a part of the wrong scale. For example, a filing after a split of 1 for 50 gives
     counts 1,000 times too large. The gap is only 20, so the check misses the wrong value. The next
     step then finds a false split of 20 for 1.
2. **Splits.** A split shows as a jump between two neighboring filings for one date: the later
   filing restates the value of the earlier one. Both totals must have the same `rule`, in any
   version, and the same members in `input_members`, so the totals of two components show no split.
   Divide the later value by the earlier value. The ratio is a split if it lies within 0.5% of `n`,
   `1/n`, `3/2`, or `2/3`. Here `n` is a whole number from 2 to 100. The split takes the nearest of
   these values, so a ratio of 19.99 gives 20. If two filings have no such pair of totals, their
   classes can show the split ("`share_counts`", "Splits without a total"). The average shares can
   show it too ("`share_counts`", "Splits from the average shares"). The first filing that shows the
   split counts first. An earlier filing can have the new shares already, and then gets the split
   ("The first filing with the new shares gets the split"). A later filing shows the same split if
   it shows the same ratio and its filing month lies fewer than nine months after the month of the
   counted filing. It counts once. A filing nine or more months later counts as a new split, and the
   next nine months run from it. It does not count if it only shows the older split again ("One
   split that two filings show"). Two dates of one filing can show different ratios ("One filing with
   two ratios"). The table `split_events` holds one row per counted split. A split adjusts the counts
   that do not hold it ("The splits that a count holds"). The rule fails in three cases:
   - An amendment of a form outside `mirror_filings`, such as a `10-K405/A`, refiles a date before a
     split with the value before the split. The amendment counts, so it shows a reverse split.
   - A company files twice on one day, and the later filing shows a split. The split does not
     adjust the earlier filing of that day.
   - A filing gives the average shares after a split and the counts from before it. The split belongs
     to this filing, so gold adjusts only the counts that check 2 of "The splits that a count holds"
     finds.
3. **Other dates.** A count at a date that is no balance sheet date drops out.
4. **Incomplete totals.** After the split adjustment, a value more than 25% below the values at
   the dates before and after it is an incomplete total. It does not count. At the first and the last date, the check compares with the one
   neighboring value.

Steps 1 and 2 use the dates of every year. Steps 3 and 4 and the file use the dates on or after
2014-01-01.

**The balance sheet dates.** A company can give a count in a note, such as the counts right before and
right after a reverse split. Such a count has a date of its own. `shares` keeps a date only if one of
these facts holds ([ADR 0175](../docs/adr/0175-shares-hold-only-balance-sheet-dates.md)):

- The company gives `Assets` or `LiabilitiesAndEquity` for the date.
- The date is a period end of `statement_periods`.
- The date is the `period_of_report` of a filing in `mirror_filings`. For a filing from the financial
  statement data sets, this is the nearest month end. So it can keep a count from a note at that month end.
- The date is the same calendar day as one of these dates, in an earlier year. A report can give the
  counts of older year ends without their balance sheets. The last day of a month matches the last
  day of the same month, so 2020-02-29 matches 2021-02-28.

The dates must match exactly. Example: Globalstar gives 1,896,635,805 shares for 2025-02-10 and
126,442,583 for 2025-02-11, the days around a split. Both drop out. They stay in `share_counts`.
Steps 1 and 2 still read them, because they can show which counts hold a split. Step 4 does not. A company
with counts in notes only has no entry in `shares`.

**The splits that a count holds.** By default, a count holds each split with a filing on or before
its own filing date. The filing date can mislead, so two checks can change this
([ADR 0172](../docs/adr/0172-the-counts-decide-which-splits-they-hold.md)). The checks measure each
change on a log scale, as a part of the split: 1 is the full split, 0 is no change.

1. **A count that holds a later split.** Gold starts at the newest total of the filing that shows the
   split, and goes back date by date. It stops at the first change of 0.25 or more. The counts after
   that change hold the split already, so they get no factor for it. Example: Transit Pro Tech gives
   20,418,500 shares for 2025-06-30, and a later filing shows a split of 20 for 1. These counts do not
   hold the split in two cases:
   - The average shares of one of these dates are restated by the ratio, within 0.2. The first filing
     since the split counts, because a later one can hold a further split too.
   - The filing of the split or a later one restates the total at the change, and the next total
     follows the total from before the split. This case does not count if the first filing
     since the split that gives the average shares of one of these dates repeats them.
2. **A count from before an older split.** A later filing can give the count from before the split
   again. Gold finds this in two ways. An earlier filing from before the split has the same total. Or a
   filing since the split has the total times the ratio. The count then gets the factor, if this brings it
   closer to the last count before it that is no such case. Example: DSS gives 7,066,772
   shares for 2023-12-31 in five filings, and 140,264,240 in the next three.

If one filing shows two splits, a count holds both or none.
The first count of a company has no count before it, so check 2 does not change it. The per-share
values use the filing date alone.

The classes come from the column `classes` of `mirror_share_totals`: the count of each class of
stock that silver gives next to the total
([ADR 0128](../docs/adr/0128-share-total-as-a-standardized-fact.md), Amendment 2). They come with
any `rule` of the total, so a company that files a plain total and counts per class also gets its
classes. A filing often repeats the total of an earlier date without its classes, as Meta does in
each 10-Q. So the classes of a date come from the latest filing that counts them, not from the
filing of the total. They count only if the total of their filing, after splits, is within 1% of
the total of the date. A later filing can restate a total by less than 1%, as Meta does for
2018-09-30 (2873M to 2874M). So a restated total can differ a little from the sum of the classes
([ADR 0136](../docs/adr/0136-share-classes-within-1-percent-of-the-total.md)). A blocked class has no value and does not count. A
negative count stays in, because the company files it. MSA Safety files its treasury stock as a class
with a negative count in its older filings, and with a positive count since 2017
([ADR 0132](../docs/adr/0132-share-classes-in-company-file-version-3.md), Amendment 1). So the classes
do not always add up to the total. The scale check of step 1 covers the totals only. A class that a
filing gives at a wrong scale, such as in thousands, keeps that scale. A member on two axes counts once, with
the axis that sorts first. The `name` of a class is the label of the latest filing that reports
the class and labels its member. In that filing, `terseLabel` wins over `label`, and a final
` [Member]` or ` [Domain]` is dropped. A member without a label gets its own words: a space goes before an
uppercase letter that follows a lowercase letter, and before a word that follows a capital. So
`CommonClassA` gives `Common Class A`, and `SeriesAPreferred` gives `Series A Preferred`.

[`sql/split_events.sql`](sql/split_events.sql) finds the splits, and
[`sql/shares.sql`](sql/shares.sql) computes the values.

### `share_counts`

The share counts of the company as filed, for the 17 elements that
[`xbrl/DESIGN.md`](../xbrl/DESIGN.md), "Share Counts as Filed", lists. Gold adds up no counts, drops no class, and adjusts no
value. The key is optional in the schema
([ADR 0144](../docs/adr/0144-one-concept-per-filed-share-count.md)). Gold writes the key
in each file. The section holds two lists, and both can be empty.

**`counts`** has one entry per concept, place, and member, sorted by concept, then by place (`company`,
`class`, `component`), then by member. The arrays of an entry run by
the last day of the period, then by the first day:

| Field | Value |
| ----- | ----- |
| `concept` | The standard concept, such as `CommonTreasurySharesHeld` |
| `kind` | `common`, `preferred`, `redeemable`, `treasury`, or `null` if the element does not name the stock |
| `measure` | `outstanding`, `issued`, `authorized`, `held`, `bought_into_treasury`, `bought_back`, or `bought_and_retired` |
| `place` | `company`, `class`, or `component` |
| `member`, `name` | The member as filed and its name, by the rules of `shares`. Both are `null` for the place `company` |
| `period_starts` | The first day of each period of shares bought back, or `null` where the source does not give it. The whole field is `null` for any other measure |
| `period_ends` | The date of each balance, or the last day of each period |
| `values` | The count as filed |
| `filed` | The filing date of each value |

**`splits`** has one entry per stock split that gold finds, sorted by `filed`. `filed` is the date of the first
filing with the new shares, as far as gold can tell. `ratio` is the number of new shares per old share. To bring a value to the basis of
the latest split, a reader multiplies it by the ratio of each split with a later `filed` date. The
reader decides for which counts this is correct. A split of common stock often leaves preferred and
authorized shares as they are.

- Each value comes from the latest filing for its period that is no amendment and gives a value. The
  periods end on or after 2014-01-01.
- All counts of one filing, concept, and period come from one unit: the instance unit, else the
  latest unit. So one concept and period of a filing never shows a class under two names. If the
  instance unit has a blocked count, the Notes count of the same filing does not fill in for it.
- A member that a filing gives as a class and as a component has two entries, one per place.
- A value of 0 and a negative value stay in, because the company files them.
- An entry of the place `company` holds counts that the filing gives without a class or component.
  A total of a rule `core/share-total/` stays out, because its component is an entry of its own.
  That entry holds the count as filed, also if the component counts the issued shares.
- A blocked count has no value and stays out. A date without a filed total has its classes and no
  entry of the place `company`.
- `shares` holds only the dates with a filed total. The screener shows no count for a company without
  a recent one ("`screener.json`").
- Shares bought back often have several periods with one last day, such as a quarter and a year. Each
  period keeps its own value.
- Two entries can count the same share, such as a class and a component. A reader that adds entries
  decides which ones to add.

[`sql/share_counts.sql`](sql/share_counts.sql) picks the counts and their names.

**Splits without a total.** `split_events` compares the counts of `SharesOutstanding` in each
filing with the latest earlier filing that is usable for the rule, for the same date:

1. If both filings have a total from the same rule and the same members, the total decides, by the
   rules of `shares`. The version of the rule does not count.
2. Gold compares the classes, if both filings count the same classes above zero. It does not compare
   them if a row of totals on one basis covers the time between the two filings. A total on another
   basis breaks the row. A filing without a total does not. Each ratio first takes the nearest split
   ratio. The filings show a split if every class gives the same split ratio. If a class is missing
   in one of the two filings, gold finds no split. Gold compares only the counts of the place
   `class`. The member names the class. The later filing gets the split. If it has a total, gold
   goes back over the totals of the row, as long as no total changes by 1% or more. The first filing
   of that part gets the split, because its total already counts the new shares.
3. The check for a wrong scale runs on each class on its own. A filing is usable for step 1 if
   it has a total that is not blocked and not in a wrong scale. It is usable for step 2 if it counts
   at least one class above zero, and no class is blocked or in a wrong scale. A class with a count
   of zero does not count, and the scale check does not read it.
4. Steps 1 and 2 count one split once. If a filing between the two filings of a pair already shows a
   split for the same date, by either step, gold first divides the ratio of the pair by the ratio of
   that split. Gold divides only a pair whose own ratio is a split ratio, so a pair with a ratio of 1
   stays without a split. Example: a 10-K gives a total and classes, a 10-Q after a split of 4 for 1 gives only
   classes, and the next 10-K gives both. The 10-Q shows the split. The totals of the two 10-Ks give
   4 / 4 = 1, so the second 10-K shows no split.

These two steps miss a split in these cases, among others
([ADR 0145](../docs/adr/0145-splits-without-a-filed-total.md), Amendment 1):

- One class does not split, such as a small class, or preferred stock on the element of common shares.
- The company pays the split in shares of a new class.
- The ratio of a small class lies outside 0.5% of the split ratio, because its count is rounded.
- The later filing counts no classes.

Gold can give a split to a later filing than the first one with the new shares. This happens if a
filing between the two filings of classes has a total, but gold cannot go back to it:

- The later filing has no total on the same basis.
- A total on another basis comes between them.
- A total changes by 1% or more on the way back, such as in a second split.

The split then also adjusts the filing with that total.

**One filing with two ratios.** Two dates of one filing can show different ratios in steps 1 and 2.
Gold takes one of them ([ADR 0148](../docs/adr/0148-weighted-average-shares-show-a-split.md),
Amendment 6):

1. If one earlier filing gives a ratio and its reverse, such as 7 for 1 and 1 for 7, the values of
   two dates are swapped. The two ratios do not count.
2. The date with the latest earlier filing counts. A longer time can hold an older split too.
3. If the earlier filing is the same, a ratio that holds a split of that filing does not count.
   Example: the earlier filing shows 1 for 5, but not for all dates. The next filing shows 1 for 20
   and 1 for 100. The 1 for 100 holds the 1 for 5.
4. Of the other ratios, the one that more dates show counts, then the smallest change.

Rule 3 reads only the splits of the filing that the ratio compares with. If an older filing shows the
split, and more dates show the ratio that holds it, gold applies that split twice.

If the ratio that does not count holds an older split, and no other filing shows that split, gold
misses it. The filings before it then keep counts that are too large or too small by its ratio.

If one date shows two splits, both count. Example: the totals of a date grow by 3 since the last
filing, and the classes of the same date grow by 12 since the filing before it. So a split of 4 for 1
comes before the split of 3 for 1.

**A split and its reverse.** A filing can give a wrong total for an old date, and the next filing
corrects it. This looks like a split and its reverse. If a company shows a ratio and its reverse within
three years, each of the two counts only if the newest total moves with it
([ADR 0148](../docs/adr/0148-weighted-average-shares-show-a-split.md), Amendment 7):

1. Gold takes the total of the latest date of each filing. It compares the filing that shows the ratio
   with the earlier filing. On a log scale, the change must lie closer to the ratio than to no change.
2. A newest total can be wrong in one filing. Gold skips it and takes the next one if three facts hold.
   The totals before and after it differ by less than 10%. It differs from the total before it by a
   factor of 1.4 or more. The total after the next one does not lie closer to it than to the total
   before it.
3. If there are no two totals to compare, the ratio counts.

This check does not cover the averages. If a company makes a split and its reverse with only one filing
between them, gold drops both.

After a merger, a filing can show the past of the other company. This can look like a split here,
because the totals and the classes have no check of the net income.
Such a check would also drop real splits, because a company can correct its net income in the filing
that shows the split.

**Splits from the average shares.** A company divides its earnings by the weighted average shares of
the period. After a split it restates that average for each past period it shows. So `split_events`
compares the basic average of one period, with the same start and the same end, in each filing and in
the latest earlier filing that has it
([ADR 0148](../docs/adr/0148-weighted-average-shares-show-a-split.md)):

1. The ratio of the two averages must be a split ratio, by the list of `shares`. "A reverse split of a
   ratio that is not on the list" gives the exception. An amendment, a blocked average, and an average
   of zero do not count.
2. The basic earnings per share of the two filings must confirm the ratio. After a split of 2 for 1
   they fall to one half. Gold compares logarithms, because a company rounds its earnings per share.
   The change can differ from the inverse of the ratio by less than half of the logarithm of the
   ratio. For 2 for 1, the later earnings must lie between 0.35 and 0.71 of the earlier ones. The
   sign does not count. If both filings give a value and one of the two is zero, gold finds no
   split. This check stops a value in a wrong scale. If one of the two values is missing, two or more
   periods of the later filing must show the same split ratio. Each of these periods must have the same net income in both filings,
   within the limit of rule 3. Here a missing net income confirms nothing. If the earnings of one
   period of the filing contradict the ratio or are zero, the filing confirms no split of that ratio.
   If only one filing gives a value for a period, the earnings of that period count as missing, even if
   the value is zero.
3. The net income of the period must be the same in the two filings, because a split changes no amount
   of money. A difference of up to 10% of the larger value counts as the same, so a small correction
   stops no split. The sign does not count. Gold compares the net income, and the net income of the
   parent. One of the two is enough. If the filings share neither in one currency, this check does not
   apply. The check stops a merger: the
   later filing can show the past of the other company, with other shares and another income.
4. The totals and the classes can show the split already. If they give a split to a filing after the
   earlier filing of the pair, and not after its later filing, the pair shows no split of its own.
   The same is true for a split of the same ratio in the earlier filing itself. Two ratios are the
   same if they differ by less than 3%, because a company rounds its counts. The
   totals or the classes can also compare a filing from before the later filing of the pair with one
   from after it. If they show a larger ratio in the same direction, the pair shows no split of its
   own. For example, 1 for 50 holds 1 for 10, and 1 for 5 does not.
5. One split shows in several filings, because each one restates another period. A pair counts as a
   new split only if its earlier filing is not older than the last filing that got a split from the
   averages. If two periods of that filing show different ratios, the one with the latest earlier
   filing counts, then the shortest one, then the latest one. Fewer changes of the share count fall
   into a short period, so its average is more exact. Gold measures the length in quarters, so a leap
   day or a 53rd week makes no difference.
6. The averages can show a split before the totals or the classes do. The split of the same ratio
   from the totals or the classes then drops out, and the earlier filing keeps the split. That filing
   can be the latest one that the totals compare with. Some companies restate the averages in one
   filing and the past totals in the next one. The averages can also show the split before the latest
   filing that the totals compare with. If the filing months of the two events are less than nine
   months apart, it is the same split. Otherwise it is an earlier split, and both count.

This rule misses a split in these cases, among others:

- No filing shows a period from before the split again.
- The company files the average only per class.
- Both filings give the earnings per share, and one of the two values rounds to zero.
- The earnings per share are missing for one period, and those of another period contradict the ratio.
- The earnings per share are missing, and fewer than two periods show the split with the same net
  income.
- The company also corrects the net income of the period by more than 10%.
- Only one period shows a ratio that is not on the list, and no total of a shared date shows it.
- The shares grow by a ratio that is not on the list, such as 5 for 2.

If two splits come within about a year, gold can give the second one to a later filing, or miss it.

**A reverse split of a ratio that is not on the list.** A company can split 1 for 2.5 or 1 for 150. It
can also round fractions of shares, so Lipocine shows its split of 1 for 17 as 1 for 16.91. The averages
show such a split if all of these facts hold
([ADR 0148](../docs/adr/0148-weighted-average-shares-show-a-split.md), Amendment 8):

1. The average falls to less than two thirds.
2. The net income and the earnings per share of both filings confirm the ratio, by rules 2 and 3 above.
   Here a missing value confirms nothing.
3. A total confirms the ratio: for one date that both filings show, the total falls by the same ratio,
   within 3%. If the filings share no date, a second period of the same two filings must show the
   ratio within 0.5%.
4. Up to 1 for 100, if only a second period confirms the ratio, the newest total must fall. A missing
   total stops no split here. Above 1 for 100, both filings must give a total. Gold does not compare
   the two, because a company can sell many new shares after such a split. So a filing with a wrong
   scale in the averages and in the earnings of two periods can look like a split.
5. No split from the list, the totals, or the classes overlaps the time between the two filings. Gold
   keeps that split, because its ratio is the more exact one.

Gold takes the ratio that the averages show, and rounds it to a whole number above 1 for 100. It does
not guess the ratio that the company announced. So the counts before the split can differ from the
company's own. For Lipocine the difference is 0.54%. For AquaBounty it is 7.8%: the averages show 1 for
18.55, and the company files 1 for 20.

The totals or the classes can show the same split with a ratio of the list. If that ratio lies within 13%
of the averages, the two are one split. Gold takes the ratio of the list and the date of the earlier
filing.

A ratio can hold two splits, if both come between the two filings. A merger can also look like a split,
if the company restates its past earnings per share and its past net income stays the same. American
Airlines shows 1 for 2.68 after its merger of 2013.

**The first filing with the new shares gets the split.** A filing can use the new shares without a
period from before the split. The first filing that shows an old period again then comes later. So
gold looks at the filings between the two filings that show the split. It takes the first one that
meets both conditions:

1. A later filing repeats one of its averages within 1%. Gold starts at the filing that shows the
   split and takes the first one that gives the period again. An equal average means that no split
   lies between the two filings.
2. Its average of the newest period lies closer to the shares after the split than to the shares
   before it, on a logarithmic scale. This must also hold for each filing between it and the one that
   shows the split. The check stops an old average that a company copies by mistake.

If no filing meets both, the split stays where the comparison finds it. Example: Zillow Group split 3
for 1 in August 2015. Its filing of 2015-11-05 shows the new shares, but no period from before the
split. The filing of 2016-05-04 is the first one that does. The split belongs to 2015-11-05.

A recent split can stay on the later filing for some quarters, until a filing repeats the average.
Until then, gold adjusts the per-share values of the filings between the two once too often. For most
counts, check 1 of "The splits that a count holds" prevents this.

**One split that two filings show counts once.** A company shows a split again for each older date that
it restates. Each split compares two filings. The window of a split starts the day after its
earlier filing and ends on the day of its later filing. Two splits of one ratio are one split if the
date of one lies in the window of the other. Two real splits would show the ratio twice over, such as
4 for 1 instead of 2 for 1. Gold keeps the earlier date.

[ADR 0148](../docs/adr/0148-weighted-average-shares-show-a-split.md), Amendment 5, holds the numbers.

Gold also counts two real splits of one ratio once in two cases. In both, the averages show one split,
and the totals or the classes show the other one:

- The two splits are in neighboring filings.
- The averages show their split first, and the other one follows less than nine months later.

If two filings in a row show one split with ratios that differ by 3% or more, gold counts it twice.
Between a ratio of the averages that is not on the list and a ratio of the totals or the classes, this
limit is 13%.

### `large_customers`

The shares of large customers in the total revenue of the company, from its annual reports. An entry is one
member in one fiscal year, by fiscal year end, then with the largest share first. A company without such a share
does not have the key.

- `member` is the customer as filed. `CustomerA` stays `CustomerA`: gold never guesses who a customer is. `name`
  is the filed label, else the words of the member.
- `share` is a fraction of the total revenue. A share of receivables, of purchases, or of one segment never
  enters.
- `customer_cik` is the listed company that a checked list gives for the name, or `null`.
- A company does not have to name its customers. So a missing entry does not mean that the company has no large
  customer.
- `is_group` is true if the member is a group, such as `TopTenCustomers`. The rule reads the name of the member
  only, so it can miss a group, or mark a company with a plural in its name. The shares of a year can overlap, so
  a reader never adds them up.

### `dependent_companies`

The companies that name this company as a large customer. `count` is the number of the companies that gold finds
by the rules below. `companies` holds the 10 with the largest shares ([ADR 0184](../docs/adr/0184-large-customers-in-the-company-file.md)). If no company
names it, the file does not have the key.

- A company counts only if its latest annual report names the customer, and if the company is active, as "Companies
  the Screener Shows" says. A transition report (10-KT) does not count as an annual report here, because it mostly covers less
  than a year and holds no share. So the 10-K before it decides. If a 10-KT covers a full year, `large_customers`
  of the company holds its share, but this list does not.
- If a company files two members for one customer, the larger share counts.
- `count` holds only companies that tag the share and whose name for the customer is on the checked list. So the
  real number can be higher, and a page must not show `count` as the full number.

[`design/daily_build.md`](design/daily_build.md), "Customers", gives the rules of the table and of the list of
names.

### `segments`

The revenue and the operating income of each segment, product, and part of a segment, one value
per fiscal year. An entry is a member of a segment axis of one of four kinds, and the field `axis`
names the kind. The view `silver.segment_axes` gives the kind of each axis
([ADR 0114](../docs/adr/0114-segment-axis-kinds-in-a-reference-dataset.md)):

| `axis` | Kind in silver | Axes of `us-gaap/2026` |
| ------ | -------------- | ---------------------- |
| `business` | `business_segment` | `StatementBusinessSegmentsAxis`, `SegmentReportingInformationBySegmentAxis` |
| `geographic` | `geography` | `StatementGeographicalAxis` |
| `product` | `product` | `ProductOrServiceAxis` |
| `subsegment` | `subsegment` | `SubsegmentsAxis` |

- **`fiscal_year_ends`**: the ends of the fiscal years.
- **`segments`**: one entry per axis, parent member, and member, with the `axis`, the `member` as
  filed, a `name` to show, the `full_name`, the `parent_member`, and one `revenue` and one `operating_income`
  array. The entries come in the order of the axes `business`, `geographic`, `product`, and
  `subsegment`. One member can sit on two axes, so the axis, the parent member, and the member
  together name an entry.
- **`parent_member`**: the member of the business segment that holds the entry. It is set for each
  `subsegment` entry, and for a `product` entry that the company files inside one business segment,
  as Alphabet files its products inside Google Services. It is `null` for the other entries. No
  value of an entry counts in its parent: a reader never adds a part to its segment
  ([ADR 0122](../docs/adr/0122-company-file-version-3-with-products-and-parts.md)).
- **`template`**: the industry template of the segment, or `null`. Gold takes it from the filings
  that give a member of the segment a template, by the two steps of "`company`". An entry with a
  parent has none, because silver gives a template to a member on one axis only. Silver writes no
  template of a segment member yet, so the field is `null` in every file.

[`sql/segments.sql`](sql/segments.sql) finds the segment values in six steps:

1. **Segment facts.** A segment fact is a `Revenue` or `OperatingIncome` value of
   `standardized_facts` for a one-year period, in the `currency` of the company file. A foreign company can file
   each value in two currencies. Its own pairs are the pairs of its dimensions that
   are not a member with the role `segment` in `silver.segment_axes`, such as `OperatingSegments`
   of the axis `ConsolidationItems`. A value with one own pair of the kind `business_segment`,
   `geography`, or `product` is an entry of that axis with no parent. A value with two own pairs,
   one of the kind `product` or `subsegment` and one of the kind `business_segment`, is an entry of
   the first pair, and the member of the second pair is its parent. Every other value does not
   count, such as a `subsegment` value without a parent. The staged facts hold no product total,
   as "Current Rows" says. Silver picks the value of each key from
   the alias lists of the `xbrl` crate, and the part rule of
   [ADR 0116](../docs/adr/0116-segment-revenue-from-a-part-needs-the-whole.md).
2. **Fiscal year.** The `fiscal_year_end` of a fact is the nearest date of
   `financials.annual.period_ends` within 7 days of the end of its period. A fact with no such
   date does not count. So a segment date that differs by a few days from the annual period end
   still finds its fiscal year. The fiscal years start in 2015.
3. **Latest filing.** For each axis and fiscal year, the members come from one filing: the latest
   filing that reports the axis for that year. Silver keeps one value per key, from the newest
   filing that reports it (`core/dedup/newest-filing@1`). So a value of such a member can come
   from any filing. Step 5 picks one value. A filing with a revenue fact on
   the axis wins over a filing with only operating income facts, even if the second filing is
   later. If the filing reports two axes of one kind for one parent and the year, the axis with a
   revenue fact counts, then the axis whose name sorts first, so no value counts twice. Each parent
   picks its own axis, so the parts of two segments on two axes both count. So if a company
   recasts its segments, the new members replace the old members in each year for which the new
   filing reports revenue on the axis. The rule has two limits:
   - If a filing tags its segment revenue with a second axis, step 1 drops that revenue. If an
     older filing has revenue on the axis for the year, the older filing wins. The year then shows
     the old members with their revenue and operating income, and the operating income of the new
     members drops. If no older filing has revenue, the year shows the new members with no revenue.
   - If a later filing reports the revenue of one member for an old year, such as a sold segment,
     that filing wins. The year then shows only the members of that filing.
4. **Renamed members.** Two members of one axis and one parent are one segment if their names are
   equal after dropping a final `Segment`, `Segments`, or `Member`, a final period, and the case of
   letters. So `ComputeAndNetworking` and `ComputeAndNetworkingSegment` are one segment. The same
   rule makes two parent members one parent. The segment shows the member of its earliest fiscal
   year, so a rename keeps the member of an entry. The `parent_member` of an entry is the member
   that the business entry of its parent shows, so a renamed parent names one member. A parent with
   no business entry keeps its filed member of the earliest fiscal year.
5. **One value.** For each segment, parent, fiscal year, and measure, one value counts. In order: the
   fact of the shown member wins, then the fact of the filing of step 3, then the fact with fewer
   dimensions. So within one filing, a fact without `ConsolidationItems` wins over its copy with
   `OperatingSegments`. Last, the higher value wins.
6. **Entries that contain others.** A company can file a total, a group, or a region next to its
   members, so one revenue counts twice. If the entries of an axis without a parent add up to more
   than 1.01 times the `Revenue` of the company, the year loses each entry that one of these rules finds
   ([ADR 0170](../docs/adr/0170-leave-out-a-segment-that-contains-others.md)):
   - **Totals.** An entry that equals one smaller entry, or the sum of several, is a total, such as
     `TotalSegments` of ConocoPhillips. The only entry that is at least the revenue of the company is
     also a total, if two or more others add up to that revenue within 5 %. A total goes only if the
     entries exceed the revenue by at least half of the total, and the rest covers 95 % of the revenue. A
     total and the smaller totals after it must also add up to half of the excess that the larger totals
     leave. If that excess is 1 % of the revenue or less, the total goes only if the excess is more than
     the rounding unit and the entries without any total equal the revenue. Of two entries with the same
     revenue, the one without an operating income goes. If they differ by the rounding unit, the larger
     one goes.
   - **Nested entries.** If a year loses no total, some inner entries can sit inside one outer entry.
     Without the inner entries, the rest adds up to the revenue. They make up 90 % or more of the outer
     entry, and no other entry is as large as they are. If several sets of inner entries match, the one with
     the fewest entries counts. On the axis `business`, the outer entry goes, because the inner entries are the
     segments. So Berkshire Hathaway keeps its insurance group and loses `InsuranceCorporateAndOther`. On
     another axis, the inner entries go, so Meta Platforms keeps `USCanada` and loses `US`.

   Two values are equal if they differ by at most the rounding unit of the filing: a million, a
   thousand, or one. The limits of the rule:
   - Segments that sell to each other also exceed the revenue. They stay, unless one entry equals others by
     chance and explains half of the excess.
   - An entry that is at least the revenue of the company looks like a total if the others add up to about that
     revenue. So on the axis `business`, a segment that sells all its output to the others goes. If an entry
     equals the revenue, the others need only 90 % of it. With less than 95 %, or with only one other entry,
     the rule for nested entries decides, so on another axis the others go.
   - A small total stays if a larger entry equals a sum by chance and stays.
   - A total that nets the sales between its parts stays, such as `TotalOptum` of UnitedHealth Group.
   - A year with more than 12 entries keeps all of them.
   - An entry with a parent stays, also if its parent goes. It keeps the `parent_member`.

#### Segment Labels

The `full_name` of a segment is the label that the company filed for the member, else a name that a
rule builds from the member. The `name` is the `full_name`, cut to at most 24 characters for the
label of a chart. No file of this repository holds a label
([ADR 0106](../docs/adr/0106-gold-in-bigquery-served-as-static-files.md), Amendment 2).

A segment takes the filed label of one of its members:

1. Take the filings that report a segment fact of a member of the segment and give that member a
   label in `member_labels`. Only the filing that step 3 of "`segments`" picks for a fiscal year
   counts. The latest of these filings counts, by filing date, then by acceptance time. So a
   renamed segment takes the label of its newest member, and it still shows the member of its
   earliest fiscal year.
2. In that filing, the `terseLabel` wins over the `label`.
3. Drop a final ` [Member]`, ` [Domain]`, or ` [Axis]`, so `Amazon Web Services [Member]` becomes
   `Amazon Web Services`. A label that is empty after this step does not count.
4. This is the `full_name`. Cut it by step 5 of the rule below for the `name`.

A member without a filed label gets its name by this rule:

1. Drop a final `Segment`, `Segments`, or `Member`, and a final period.
2. Split the name into words in three places: before each capital letter that follows a lowercase
   letter, after a run of two or more capitals that a capital and a lowercase letter follow, and
   before each digit that follows a letter.
3. Write `and`, `of`, `the`, `for`, and `in` in lowercase, except as the first word.
4. Join `Mc` with the word after it. This is the `full_name`.
5. For the `name`: if the name is longer than 24 characters, keep the leading whole words that fit in 23
   characters, and add `…`. If the first word alone is longer than 23 characters, keep its first
   23 characters, and add `…`.

So `AmazonWebServicesSegment` becomes `Amazon Web Services`, `USAndCanada` becomes
`US and Canada`, `McLaneCompany` becomes `McLane Company`, and `IPhone` stays `IPhone`. The query
`SELECT DISTINCT cik, member, name FROM gold.segments WHERE name_source = 'rule'` lists the members
without a filed label.

### `filings`

The annual reports of the company ("Coverage"), its quarterly reports (`10-Q`, `10-QT`), and the
amendments of both, oldest first. Each filing has one entry, as "Current Rows" says.

| Column | Value |
| ------ | ----- |
| `accession_number` | The accession number, such as `0000320193-26-000026` |
| `form` | `10-K`, `10-Q`, `10-KT`, `10-QT`, `20-F`, `40-F`, or one of them with `/A` |
| `filed` | The filing date |
| `period_of_report` | The end of the period that the filing covers, as silver holds it, or `null`. For a filing from the financial statement data sets, it is the nearest month end. It can differ from a date of `period_ends` by a few days |
| `fiscal_year`, `fiscal_period` | The fiscal year and period as filed, such as `2025` and `Q3`. `fiscal_period` is `FY`, `Q1`, `Q2`, `Q3`, `Q4`, or `null`. A filed value outside this list, such as `CY`, gives `null`. This holds for every form, a 10-K too |

### `provenance`

The filed facts behind each value of 26 lines and behind the values of `segments`, `shares`, and `share_counts`,
so a user can check a value against the filings. For a broker-dealer, "Metrics of Each Template" plans other lines. The
lines are:

- **Income statement:** `Revenue`, `CostOfRevenue`, `GrossProfit`, `ResearchDevelopment`, `OperatingIncome`,
  `InterestExpense`, `PretaxIncome`, and `NetIncome`.
- **Balance sheet:** `CashAndEquivalents`, `ShortTermInvestments`, `Assets`, `Liabilities`, `Equity`, and
  `LongTermDebt`.
- **Cash flow statement:** `OperatingCashFlow`, `CapitalExpenditures`, `ShareBasedCompensation`,
  `ShareRepurchases`, and `DividendsPaid`.
- **Debt note:** `LongTermDebtIncludingCurrentMaturities`, `DebtDueInYearOne` to `DebtDueInYearFive`, and
  `DebtDueAfterYearFive`.

The key is optional in the schema
([ADR 0168](../docs/adr/0168-provenance-in-the-company-file.md)). Gold writes the key in each file. The
section holds the lists `rules` and `values`, the table `facts`, and three optional parts, `segments`, `shares`, and
`share_counts`:

- **`rules`** has one entry per rule that a value of the file uses: `rule`, the `formula`, and the `reason` of the
  rule in one to three sentences.
- **`facts`** has one row per filed fact: the `element`, of US GAAP or of the filer, the `value` as filed, `period_start`,
  `period_end`, and the `accession_number` of the filing. A fact is in the currency of the company.
- **`values`** has one entry per value, sorted by concept, block, and period end:

| Field | Value |
| ----- | ----- |
| `concept`, `block`, `period_end` | The line, the block (`annual` or `quarterly`), and the period end of the value in `financials` |
| `rules` | The rules of the value. A quarter from two year-to-date values also has the rule `gold/period/year-to-date-difference@1`. A fourth quarter that silver derives has `core/period/q4-from-fy@2` and the rule of the year and of the nine months. A value with none reported, or after months with none reported, has `us-gaap/none-reported/capital-expenditures@1`. A gross profit that gold derives has `gold/roll-up/gross-profit@1` and the rules of the revenue and of the cost |
| `add`, `subtract` | The positions in `facts`, from 0, of the facts that count |
| `left_out` | The facts of the same filings and periods that do not count, each with its position in `fact` and a `reason` |

| `reason` | Why the fact does not count |
| -------- | --------------------------- |
| `zero` | Its amount is zero |
| `part_of_counted_fact` | A fact that counts already holds its amount |
| `not_capital_expenditure` | It is a purchase of intangible or crypto assets |
| `part_of_operating_cash_flow` | It covers only a part of the operating cash flow |
| `covers_other_flows` | It also covers investing and financing cash flows |
| `other_element_counts` | Another element counts for this line |

- The sum of `add` minus the sum of `subtract` is the value in `financials`. The export recalculates each
  value and stops the release if one differs.
- A value of a line without an entry in `values` has no provenance. Then its facts do not add up, a fact has
  no amount, one fact appears twice, or gold has no text for its rule. A reader shows that the origin is not known.
- An entry names a fact at most once, and a value has at most one entry.
- An entry can name no fact. Then the filings report no capital expenditures, `rules` has
  `us-gaap/none-reported/capital-expenditures@1`, and the value is 0
  ([ADR 0168](../docs/adr/0168-provenance-in-the-company-file.md), Amendment 3). A reader shows "None reported",
  the `formula` of the rule. If earlier months have none reported, `subtract` is empty and `add` gives the whole value.
  If only the year has none reported, `add` is empty and `subtract` names the facts of the earlier months, whose value is 0.
- `free_cash_flow` is `OperatingCashFlow` minus `CapitalExpenditures`, so its facts are the facts of both
  ("`financials`").

The table **`segments`** is optional. It has one row per value of `segments` that copies one filed fact:

| Column | Value |
| ------ | ----- |
| `axis`, `parent_member`, `member`, `measure`, `fiscal_year_end` | The value in `segments`. `measure` is `revenue` or `operating_income` |
| `rule` | The rule that picks the element |
| `element`, `value`, `period_start`, `period_end`, `accession_number` | The filed fact, as in `facts` |
| `dimensions` | Each axis and member of the fact, as silver writes them: without the namespace, without the suffix `Axis` or `Member`, and without the prefix `Statement` of an axis. A member can differ from `member`, because a company can rename a segment |

Gold writes a row only for a value of an alias rule or a part rule. Under both, silver copies the amount of the one fact,
so the `value` of a row is the value of the segment. The export stops the release if a row names no value of `segments`
or another amount. It does not read the filed amount a second time.

A segment value has no row in three cases:

- Silver adds it from two or more facts, such as the net interest income and the noninterest income of a bank segment.
- Gold has no text for its rule.
- The filing gives the amount of the year only the dates of the fourth quarter, so the fact covers another period.

The table **`shares`** is optional. It has one row per count of `shares` that comes from one filed fact, sorted by
member and period end:

| Column | Value |
| ------ | ----- |
| `period_end`, `member` | The count in `shares`. `member` is null for the total of the date, and names a class of `classes` for the count of a class |
| `rule` | The rule that picks the element |
| `element`, `value`, `accession_number` | The filed fact, as in `facts` |
| `later_splits` | The product of the ratios of the splits that the filed count does not hold yet |
| `dimensions` | Each axis and member of the fact, as in `segments`. Empty for a fact of the whole company |

The `value` times `later_splits`, rounded to a whole share, is the count in `shares`. The export stops the release if
they differ. It does not read the filed count a second time: silver copies it under each rule with a text.

A count has no row in two cases:

- Silver subtracts the treasury shares from the issued shares, so two facts give the total.
- Gold has no text for its rule.

The list **`share_counts`** is optional. It names the filing and the element of each value of `share_counts.counts`
that copies one filed fact. A count without a known element has no entry. The value in `share_counts.counts` is the
count as filed, so an entry repeats no value and names no rule. It has one entry per concept, place, member,
axis, and element, with the arrays `period_starts`, `period_ends`, and `accession_numbers` of equal length. The
`period_starts` hold null for a balance, and for a flow whose start the source does not give.

Example: the capital expenditures of Snowflake add up two facts of its 10-K. The purchased intangible assets
are in `left_out` with the reason `not_capital_expenditure`.

[`sql/files.sql`](sql/files.sql) holds the formulas and the reasons of the rules.

## Plausibility Checks

`FileCheck` tests the form of a file and the provenance of its values. The crate `data_quality` tests if the
values of a company file contradict each other. [`data_quality/DESIGN.md`](../data_quality/DESIGN.md) describes each check, its thresholds,
and its known false hits. [`design/daily_build.md`](design/daily_build.md), "Plausibility Report",
says where the hits go.

## US GAAP Names

Three files of `sql/` name US GAAP elements: `refresh_mirror.sql`, `line_facts.sql`, and `files.sql`. They
need them for the filed facts of "`provenance`", and a test compares each list with the crate `xbrl`. The
other files name no US GAAP element, axis, or member. They name only standard concepts,
such as `Revenue`, `EarningsPerShareBasic`, and `SharesOutstanding`. These names belong to the
contract of the files. [ADR 0113](../docs/adr/0113-gold-reads-standardized-values-from-silver.md)
records why gold reads standardized values from silver.

## Fixtures

[`fixtures/`](fixtures/) holds the files for Apple, Microsoft, Alphabet, Amazon, Meta, and NVIDIA,
with the current `schema_version` of each file. They come from silver in dev on 2026-12-04, from the queries of the
prototype dashboard of [STA-693](https://linear.app/state-machine/issue/STA-693) (accessed
2026-12-04). The frontend builds and tests against them.

The fixtures follow the rules of this document. Seven facts describe their data:

- Each company has the template `industrial` by the rule `us-gaap/template/classified@1`, because
  each has the line `CurrentAssets`. The value is derived from the fixtures, not read from silver.
- The names and the tickers come from the SEC file `company_tickers.json`, read on 2026-12-04.
- A person chose the `name` and the `full_name` of each segment. They are not the filed labels of
  "Segment Labels". A
  member that a company renamed counts as one segment.
- The geographic segments hold the values of the latest 10-K of each company only, so they cover
  the last three fiscal years. The read of an older Notes file of `as_is_facts`, such as `2025q1`,
  bills 2.4 GB, over the limit of 2 GB of the fixture queries.
  No geographic segment has an operating income, because none of the six companies reports one.
- The derived subtotals of "Derived Subtotals" fill `GrossProfit` and `OperatingExpenses` of
  Amazon, Meta, and Alphabet in every period, and `OperatingExpenses` of Microsoft in the periods
  where Microsoft reports none.
- Amazon reports no `ResearchDevelopment` line, so its `research_development_share` is `null`.
- The `classes` of `shares` come from `shares.sql` over the gold tables in dev on 2026-12-21.
  Only Alphabet and Meta have classes. Alphabet files its class C under `CommonClassC` at 2025-12-31, 2026-06-30, and
  2026-09-30, and under `CapitalClassC` at every other date. The file holds one entry for each
  member. No date has a count in both.
