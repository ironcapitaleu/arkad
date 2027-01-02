# Daily Build and Export of Gold

This document describes how gold is built in BigQuery and how its files reach the frontend each
day. [`../DESIGN.md`](../DESIGN.md) defines the files and every value in them. This document
defines the tables, the SQL, the steps of the daily run, the tests, and the checks before a deploy.

Four ADRs hold the decisions behind this design:

- [ADR 0106](../../docs/adr/0106-gold-in-bigquery-served-as-static-files.md) and its Amendments 1
  and 2: gold lives in native BigQuery tables and reaches the frontend as static files. Amendment 1
  sets which silver reads use changed units. Amendment 2 sets the source of the segment names.
- [ADR 0108](../../docs/adr/0108-gold-build-runs-one-sql-procedure-per-table.md): the build runs
  one SQL procedure per table.
- [ADR 0109](../../docs/adr/0109-gold-files-fetched-by-the-pages-build.md): the export job
  publishes one archive, and the Pages build of the frontend fetches it.
- [ADR 0110](../../docs/adr/0110-gold-files-cover-every-10-k-and-10-q-filer.md): the files cover
  every company with a 10-K or 10-Q in silver, and each foreign company with a `Revenue` or `NetIncome` in its currency.

## Terms

- **Unit**: one row of the view `silver.unit_manifests`. It names a dataset, a `source`, a
  `unit_key`, and its Parquet files. `sec/design/pipeline/silver_writer_and_jobs.md` defines it.
- **Staging table**: a native table of the dataset `gold` that holds a copy of the silver rows
  that gold reads. Its name starts with `mirror_`.
- **Candidate unit**: a unit of the dataset `candidates`.
- **As-is unit**: a unit of the dataset `as_is_facts`.
- **Ledger**: the table `gold.built_units`. It lists each candidate unit whose rows
  `mirror_share_totals`, `mirror_share_counts`, and `mirror_average_shares` hold, and each as-is unit
  whose rows `mirror_filed_amounts` and `mirror_customer_shares` hold.
- **Output table**: a table that holds values of the files. The SQL of one output table reads only
  tables of `gold`.
- **Release**: one archive of all gold files of one build, with a manifest.

## The Daily Path

Cloud Scheduler starts the workflow `daily-run` at 07:13 UTC. The workflow runs the steps below in
this order. A failed step fails the run, and no later step starts.

```mermaid
flowchart TD
    sched["Cloud Scheduler 07:13 UTC<br/>starts the workflow daily-run"] --> filings_job["job daily-filings<br/>out: gs://#lt;project#gt;-raw/sec/company_tickers/latest.json"]
    filings_job --> silver["workflow silver-daily<br/>out: silver units"]
    silver --> guard

    subgraph golddaily ["workflow gold-daily"]
        guard["Step 0<br/>list the executions of gold-daily and daily-run<br/>fails if another one is ACTIVE"] --> load
        load["Step 1<br/>load job<br/>in: gs://#lt;project#gt;-raw/sec/company_tickers/latest.json<br/>out: mirror_company_tickers"]
        load --> msf["Step 2<br/>build_mirror_standardized_facts<br/>in: silver.unit_manifests, silver.standardized_facts_all_units,<br/>silver.findings_all_units_of_series<br/>out: mirror_standardized_facts"]
        msf --> mfi["Step 3<br/>build_mirror_filings<br/>in: view silver.filings<br/>out: mirror_filings"]
        mfi --> rm["Step 4<br/>refresh_mirror(mode, build_id)<br/>in: silver.unit_manifests, silver.candidates_all_units,<br/>silver.as_is_facts_all_units, built_units, build_lock<br/>out: mirror_share_totals, mirror_share_counts, mirror_average_shares,<br/>mirror_filed_amounts, mirror_customer_shares, built_units, build_lock, build_runs"]
        rm --> mml["Step 5<br/>build_mirror_member_labels<br/>in: silver.unit_manifests, silver.member_labels_all_units, mirror_standardized_facts, mirror_share_totals, mirror_share_counts, mirror_customer_shares<br/>out: mirror_member_labels"]
        mml --> msa["Step 6<br/>build_mirror_segment_axes<br/>in: view silver.segment_axes<br/>out: mirror_segment_axes"]
        msa --> mft["Step 7<br/>build_mirror_filing_templates<br/>in: silver.unit_manifests, silver.filing_templates_all_units<br/>out: mirror_filing_templates"]
        mft --> mnr["Step 8<br/>build_mirror_not_reported<br/>in: silver.unit_manifests, silver.findings_all_units_by_source,<br/>mirror_filings<br/>out: mirror_not_reported"]
        mnr --> tick["Step 9<br/>build_tickers<br/>in: mirror_company_tickers<br/>out: tickers"]
        tick --> comp["Step 10<br/>build_companies<br/>in: mirror_filings, tickers, mirror_standardized_facts,<br/>mirror_filing_templates<br/>out: companies"]
        comp --> fil["Step 11<br/>build_filings<br/>in: mirror_filings<br/>out: filings"]
        fil --> sp["Step 12<br/>build_statement_periods<br/>in: mirror_standardized_facts, mirror_filings<br/>out: statement_periods"]
        sp --> sl["Step 13<br/>build_statement_lines<br/>in: mirror_standardized_facts, mirror_filings, statement_periods<br/>out: statement_lines"]
        sl --> se["Step 14<br/>build_split_events<br/>in: mirror_share_totals, mirror_share_counts, mirror_average_shares, mirror_filings<br/>out: split_events"]
        se --> sh["Step 15<br/>build_shares<br/>in: mirror_share_totals, mirror_average_shares, mirror_filings, mirror_standardized_facts,<br/>statement_periods, split_events<br/>out: shares"]
        sh --> psl["Step 16<br/>build_per_share_lines<br/>in: statement_lines, split_events<br/>out: per_share_lines"]
        psl --> met["Step 17<br/>build_metrics<br/>in: statement_lines, statement_periods, companies,<br/>mirror_standardized_facts<br/>out: metrics"]
        met --> scr["Step 18<br/>build_screener<br/>in: statement_lines, statement_periods, shares, companies,<br/>filings, mirror_standardized_facts<br/>out: screener"]
        scr --> seg["Step 19<br/>build_segments<br/>in: mirror_standardized_facts, mirror_segment_axes,<br/>mirror_filings, statement_periods, mirror_member_labels,<br/>mirror_filing_templates, companies<br/>out: segments"]
        seg --> sc["Step 20<br/>build_share_counts<br/>in: mirror_share_counts, mirror_filings, mirror_member_labels<br/>out: share_counts"]
        sc --> lf["Step 21<br/>build_line_facts<br/>in: statement_lines, mirror_filed_amounts, companies<br/>out: line_facts"]
        lf --> cu["Step 22<br/>build_customers<br/>in: mirror_customer_shares, mirror_filings,<br/>mirror_member_labels, statement_periods, companies<br/>out: customers"]
        cu --> files["Step 23<br/>build_files<br/>in: build_runs, companies, filings, statement_periods,<br/>statement_lines, per_share_lines, metrics, screener,<br/>shares, segments, share_counts, split_events, line_facts,<br/>customers, mirror_not_reported<br/>out: files"]
    end

    files --> export["job gold-export<br/>in: gold.files, ARKAD_FILES_TABLE,<br/>ARKAD_FILES_BUCKET, GOLD_BUILD_ID,<br/>ARKAD_BENCHMARKS_BUCKET<br/>out: releases/#lt;as_of#gt;-#lt;build_id#gt;/, latest.json,<br/>benchmark report"]
    export --> hook["deploy hook of branch dev<br/>secret pages-deploy-hook"]
    hook --> pages["Cloudflare Pages build<br/>in: latest.json and the archive<br/>out: public/data/"]
    pages --> site["arkadic.dev"]
```

### Daily Order

STA-717 builds the workflow `gold-daily` in `deploy/workflows/gold-daily.yaml`. Its argument is an
optional map with two keys:

- `full`: if `true`, `refresh_mirror` runs in the mode `full`. Only a person sets it, after the
  project lead approves the run ([ADR 0108](../../docs/adr/0108-gold-build-runs-one-sql-procedure-per-table.md),
  Amendment 9). If it is unset or `false`, the mode is `daily`. Any other value fails the run before step 0.
- `parent_execution`: the execution ID of the `daily-run` that starts this run. Only `daily-run`
  sets it. Step 0 skips that execution.

The `build_id` is the ID of the workflow execution.

Steps 1 to 23 each run one BigQuery job in the region of the workflow, through the BigQuery
connector of Workflows. Each job has the labels `gold_build_id` and `gold_step`, so a person finds
the jobs of a run in the job history. A GB is 10^9 bytes. Step 1 loads the file as CSV with a tab
as the field delimiter and no quote character, so the whole file is one row of the column `body`.
Step 4 passes `mode` and `build_id` as SQL literals. `mode` is `daily` or `full`, and `build_id`
is a UUID, so neither can hold a quote.

| Step | Call | Reads | Writes | `maximum_bytes_billed` |
| ---- | ---- | ----- | ------ | ---------------------- |
| 0 | List the executions of `gold-daily` and `daily-run` with the state `ACTIVE` | The Workflows API | Nothing | None, the call runs no query |
| 1 | Load job, `WRITE_TRUNCATE` | `gs://<project>-raw/sec/company_tickers/latest.json` | `mirror_company_tickers` | None, a load job bills nothing |
| 2 | `CALL gold.build_mirror_standardized_facts()` | `silver.unit_manifests`, `silver.standardized_facts_all_units`, `silver.findings_all_units_of_series` | `mirror_standardized_facts` | 20 GB |
| 3 | `CALL gold.build_mirror_filings()` | View `silver.filings` | `mirror_filings` | 20 GB |
| 4 | `CALL gold.refresh_mirror(mode, build_id)` | `silver.unit_manifests`, `silver.candidates_all_units`, `silver.as_is_facts_all_units`, `built_units`, `build_lock` | `mirror_share_totals`, `mirror_share_counts`, `mirror_average_shares`, `mirror_filed_amounts`, `mirror_customer_shares`, `built_units`, `build_lock`, `build_runs` | 20 GB in the mode `daily`, 140 GB in the mode `full` |
| 5 | `CALL gold.build_mirror_member_labels()` | `silver.unit_manifests`, `silver.member_labels_all_units`, `mirror_standardized_facts`, `mirror_share_totals`, `mirror_share_counts`, `mirror_customer_shares` | `mirror_member_labels` | 20 GB |
| 6 | `CALL gold.build_mirror_segment_axes()` | View `silver.segment_axes` | `mirror_segment_axes` | 20 GB |
| 7 | `CALL gold.build_mirror_filing_templates()` | `silver.unit_manifests`, `silver.filing_templates_all_units` | `mirror_filing_templates` | 20 GB |
| 8 | `CALL gold.build_mirror_not_reported()` | `silver.unit_manifests`, `silver.findings_all_units_by_source`, `mirror_filings` | `mirror_not_reported` | 20 GB |
| 9 | `CALL gold.build_tickers()` | `mirror_company_tickers` | `tickers` | 10 GB |
| 10 | `CALL gold.build_companies()` | `mirror_filings`, `tickers`, `mirror_standardized_facts`, `mirror_filing_templates` | `companies` | 10 GB |
| 11 | `CALL gold.build_filings()` | `mirror_filings` | `filings` | 10 GB |
| 12 | `CALL gold.build_statement_periods()` | `mirror_standardized_facts`, `mirror_filings` | `statement_periods` | 10 GB |
| 13 | `CALL gold.build_statement_lines()` | `mirror_standardized_facts`, `mirror_filings`, `statement_periods` | `statement_lines` | 10 GB |
| 14 | `CALL gold.build_split_events()` | `mirror_share_totals`, `mirror_share_counts`, `mirror_average_shares`, `mirror_filings` | `split_events` | 10 GB |
| 15 | `CALL gold.build_shares()` | `mirror_share_totals`, `mirror_average_shares`, `mirror_filings`, `mirror_standardized_facts`, `statement_periods`, `split_events` | `shares` | 10 GB |
| 16 | `CALL gold.build_per_share_lines()` | `statement_lines`, `split_events` | `per_share_lines` | 10 GB |
| 17 | `CALL gold.build_metrics()` | `statement_lines`, `statement_periods`, `companies`, `mirror_standardized_facts` | `metrics` | 10 GB |
| 18 | `CALL gold.build_screener()` | `statement_lines`, `statement_periods`, `shares`, `companies`, `filings`, `mirror_standardized_facts` | `screener` | 10 GB |
| 19 | `CALL gold.build_segments()` | `mirror_standardized_facts`, `mirror_segment_axes`, `mirror_filings`, `statement_periods`, `mirror_member_labels`, `mirror_filing_templates`, `companies` | `segments` | 10 GB |
| 20 | `CALL gold.build_share_counts()` | `mirror_share_counts`, `mirror_filings`, `mirror_member_labels` | `share_counts` | 10 GB |
| 21 | `CALL gold.build_line_facts()` | `statement_lines`, `mirror_filed_amounts`, `companies` | `line_facts` | 10 GB |
| 22 | `CALL gold.build_customers()` | `mirror_customer_shares`, `mirror_filings`, `mirror_member_labels`, `statement_periods`, `companies` | `customers` | 10 GB |
| 23 | `CALL gold.build_files()` | `build_runs`, `companies`, `filings`, `statement_periods`, `statement_lines`, `per_share_lines`, `metrics`, `screener`, `shares`, `segments`, `share_counts`, `split_events`, `line_facts`, `customers`, `mirror_not_reported` | `files` | 10 GB |

Step 0 stops two runs that overlap. `daily-run` passes its own execution ID to `gold-daily` as the
argument `parent_execution`. Step 0 lists the executions of `gold-daily` and of `daily-run` with the
state `ACTIVE`. If it finds one other than its own execution and its `parent_execution`, the run
fails and changes nothing. So no run calls the procedures while another run builds or while
`gold-export` of a `daily-run` reads `gold.files`. The body of a `build_<table>` procedure has no
transaction. If two runs overlap, both can run `TRUNCATE TABLE` before either runs `INSERT`, and
the table then holds its rows twice.

A list of the executions holds at most 100 of them. If a list has a next page, more than 100
executions are active, and step 0 fails too.

The workflow checks the `errorResult` of each job and raises an error if the job holds one. No
step catches an error, so a failed step fails the workflow, and no later step runs. A step from
step 9 on reads only tables that an earlier step wrote.

The workflow returns a map with `build_id`, `mode`, and `steps`. `steps` holds one entry per job,
in the order of the run, with `step`, `job_id`, and `bytes_billed`. `bytes_billed` is the
`totalBytesBilled` of the job statistics, and 0 for the load job of step 1.
`deploy/tofu/tests/gold_daily.tftest.hcl` checks the order of the steps, the stop on a failed job,
the mode, and each `maximum_bytes_billed`.
"Cost" checks each `maximum_bytes_billed` against the measured bytes of its step.

After `gold-daily`, the workflow `daily-run` runs the job `gold-export`. It passes the `build_id` of
`gold-daily` to the job as the container environment variable `GOLD_BUILD_ID`, an override of this
run of the job. Then `daily-run` calls the deploy hook of the branch `dev`. If the export fails,
`daily-run` calls no hook.

## Dataset `gold`

The dataset `gold` lives in the region of silver, `europe-west6` in development. OpenTofu creates
the dataset, the tables, and the procedures. The schema of each table
is one file `deploy/tofu/bigquery/gold/<table>.json`. Each file is a JSON object with the keys
`clustering`, `description`, and `schema`. The `description` says what one row is. Each field
object has `name`, `type`, `mode`, and `description`.

No step creates or replaces a table at run time. The procedures write rows with DML only. No table
has a partition, because the largest table holds about 25 million rows.

`cik` is the CIK with ten digits as `STRING`, such as `0000320193`. Every gold table names the
company `cik`, the staging tables too. The SQL of a staging table renames the silver column
`entity_id` to `cik` and left-pads it to ten digits.

### Staging and Control Tables

| Table | Written by | Rows | Clustered by |
| ----- | ---------- | ---- | ------------ |
| `mirror_standardized_facts` | `mirror_standardized_facts.sql` | Current rows of the current units of `standardized_facts` that gold reads, with the one-year segment values of `Revenue` and `OperatingIncome`, less the values that an open `ProductTotal` finding of the current units of `findings` names | `concept`, `cik` |
| `mirror_filings` | `mirror_filings.sql` | One row per annual or quarterly report of the view `silver.filings` | `cik` |
| `mirror_share_totals` | `refresh_mirror.sql` | One total of shares outstanding per filing and date, of the candidate units in the ledger | `cik` |
| `mirror_share_counts` | `refresh_mirror.sql` | One share count per silver unit, filing, concept, place, member, and period, of the candidate units in the ledger. A filing in an instance unit and in a Notes unit has each count twice | `concept`, `cik` |
| `mirror_average_shares` | `refresh_mirror.sql` | One basic weighted average of the shares per silver unit, filing, and period, of the candidate units in the ledger. A filing in an instance unit and in a Notes unit has each period twice | `cik` |
| `mirror_filed_amounts` | `refresh_mirror.sql` | One filed amount per silver unit, filing, element, and period, of the as-is units in the ledger. A filing in an instance unit and in a Notes unit has each amount twice | `cik`, `element` |
| `mirror_customer_shares` | `refresh_mirror.sql` | One share of a customer in the total revenue of the company per silver unit, filing, benchmark, risk type, and year, of the as-is units in the ledger. A filing in an instance unit and in a Notes unit has each share twice | `cik` |
| `mirror_member_labels` | `mirror_member_labels.sql` | One label per filing, member, and role of the current units of `member_labels`, for the members of `mirror_standardized_facts`, `mirror_share_totals`, `mirror_share_counts`, and `mirror_customer_shares` | `cik` |
| `mirror_segment_axes` | `mirror_segment_axes.sql` | One row per segment axis and one row per member with a role, of the view `silver.segment_axes` | None |
| `mirror_filing_templates` | `mirror_filing_templates.sql` | One industry template per filing, and one per segment member of a filing with a template of its own, of the current units of `filing_templates` | `cik` |
| `mirror_not_reported` | `mirror_not_reported.sql` | One row per filing and standard concept that the filing provably does not report, from the `NotReported` rows of the current units of `findings` | `cik` |
| `mirror_company_tickers` | The load job of step 1 | One row: the SEC file `company_tickers.json` as text | None |
| `built_units` | `refresh_mirror.sql` | One row per unit that the ledger lists | None |
| `build_lock` | `refresh_mirror.sql` | One lock row, or more after first builds that overlap | None |
| `build_runs` | `refresh_mirror.sql` | One row per run of `gold-daily` | None |

"Staging" gives the columns and the rules of each staging and control table.

### Output Tables

Each output table has one SQL file of the same name, and each is clustered by `cik`. An amount is
`BIGNUMERIC`, a ratio is `FLOAT64`. A row with a `null` value stays out of `metrics`.
`statement_lines` holds one only for a derived quarter of `CapitalExpenditures` below zero, because its `trailing_value`
can still count.

| Table | One row per | Columns | Feeds |
| ----- | ----------- | ------- | ----- |
| `tickers` | Company in the SEC file | `cik`, `tickers` (`ARRAY<STRING>`, the main ticker first), `name` (the SEC title) | `companies` |
| `companies` | Company of [`../DESIGN.md`, "Coverage"](../DESIGN.md#coverage) | `cik`, `name`, `tickers`, `currency`, `fiscal_year_end_month`, `sic`, `latest_filed`, `template`, `template_rule` | `companies.json`, `company` |
| `filings` | Filing | `cik`, `accession_number`, `form`, `filed`, `period_of_report`, `fiscal_year`, `fiscal_period` | `filings` |
| `statement_periods` | Company, block, and period end | `cik`, `block` (`annual` or `quarterly`), `period_end`, `has_revenue` | `financials.*.period_ends` |
| `statement_lines` | Value of a line | `cik`, `block`, `period_end`, `concept`, `value`, `derived`, `filing_id`, `filed`, `trailing_value`, `sources` | `financials.*.lines`, `financials.*.derived` |
| `split_events` | Split that a company reported | `cik`, `filing_id`, `filed`, `ratio` | `shares`, `per_share_lines`, `share_counts.splits` |
| `shares` | Balance sheet date | `cik`, `period_end`, `shares_outstanding` (`INT64`), `split_factor` (`FLOAT64`), `fact`, `classes` (each class has a `fact` too) | `shares`, `provenance.shares` |
| `per_share_lines` | Split-adjusted per-share value | `cik`, `block`, `period_end`, `concept` (`EarningsPerShareBasic` or `EarningsPerShareDiluted`), `value` | The per-share lines of `financials` |
| `metrics` | Value of a metric | `cik`, `block`, `period_end`, `metric`, `value` (`FLOAT64`), `amount` (`BIGNUMERIC`) | `financials.*.metrics` |
| `screener` | Company | `cik` and each column of `screener.json` except `ticker`, `name`, `currency`, `active`, `latest_filed`, and `template` | `screener.json` |
| `segments` | Segment and fiscal year | `cik`, `axis` (`business`, `geographic`, `product`, or `subsegment`), `parent_member` (null except for a part or a product inside a business segment), `member`, `name`, `full_name`, `name_source` (`filed` or `rule`), `fiscal_year_end`, `revenue`, `operating_income`, `template`, `revenue_fact`, `operating_income_fact` | `segments`, `provenance.segments` |
| `share_counts` | Share count as filed | `cik`, `concept`, `kind`, `measure`, `place`, `member`, `name`, `period_start`, `period_end`, `value` (`BIGNUMERIC`), `filed`, `filing_id`, `axis`, `element` | `share_counts.counts`, `provenance.share_counts` |
| `line_facts` | Value of a line with facts and filed fact | `cik`, `block`, `period_end`, `concept`, `rule`, `year_to_date_difference`, `sign`, `reason`, `element`, `value`, `fact_period_start`, `fact_period_end`, `filing_id` | `provenance` |
| `customers` | Company, fiscal year, and customer | `cik`, `fiscal_year`, `fiscal_year_end`, `member`, `name`, `share` (`BIGNUMERIC`), `customer_cik`, `accession_number`, `filed`, `is_group` (`BOOLEAN`) | `large_customers`, `dependent_companies` |
| `files` | Gold file | `path`, `cik` (null for the two list files), `kind` (`companies`, `screener`, or `company`), `schema_version`, `body` (the JSON text) | The release |

`statement_lines` holds the derived quarters and the derived subtotals with `derived` set to
`true`. The rule of [`../DESIGN.md`, "Derived Subtotals"](../DESIGN.md#derived-subtotals) applies
to every company, in each block and period where `GrossProfit` or `OperatingExpenses` has no
value. It fills both lines of Amazon, Meta, and Alphabet, and `OperatingExpenses` of Microsoft.
`statement_lines.trailing_value` is what a flow of a quarter adds to a sum of four quarters. Only `screener`
reads it. [`../DESIGN.md`, "`screener.json`"](../DESIGN.md#screenerjson) defines it. `statement_lines`
holds it because that step already reads each fact
([ADR 0108](../../docs/adr/0108-gold-build-runs-one-sql-procedure-per-table.md), Amendment 3).

The block `trailing` of `statement_lines` holds the twelve months that end at a quarter end, from the value of a year and
the values of the year to date. `screener` reads it if the four quarters give no sum, or if only year-to-date values give one
of the four quarter ends. `statement_periods`
has no such block, so no other table and no file shows these rows.

`statement_lines.filed` is the filing date of the value. `per_share_lines` uses it to apply each
split filed after the value. A row of `metrics` sets exactly one of `value` and `amount`. An amount
metric, such as `free_cash_flow`, sets `amount`. `files.sql` takes the per-share lines from
`per_share_lines`, not from `statement_lines`.

### Facts of a Line

`line_facts` names the filed facts behind each value of 26 lines. [`../DESIGN.md`,
"`provenance`"](../DESIGN.md#provenance) lists them. A reader can add the facts up and check the value.
The path of a fact has three steps:

1. `mirror_standardized_facts.inputs` holds the inputs that silver names for the fact. Every other concept
   has an empty list.
2. `statement_lines.sources` holds the standardized facts behind the line, each with its `concept`. A filed
   value and a fourth quarter of silver have one. A quarter from two year-to-date values has two, and the
   earlier one has the sign -1. A quarter without a value has none. A gross profit that gold derives has the sources of the revenue, and those of
   the cost with the opposite sign. If one of the two lines has no source, the gross profit has none.
   A zero that stands for no reported line keeps its source without inputs.
3. `line_facts` joins each input with its amount in `mirror_filed_amounts`. `year_to_date_difference` is true
   for a quarter from two year-to-date values.

A fact that counts has no `reason`, and its `sign` is the product of three signs:

| Sign | -1 if |
| ---- | ----- |
| Of the source | The source is the earlier year-to-date value, or a source of the cost in a derived gross profit. If both hold, the sign is 1 |
| Of the period | The input covers 3 quarters and another input of the source covers 4, as in `core/period/q4-from-fy@2` |
| Of the element | The rule subtracts the element. The operating cash flow is the change in cash less the other flows. A cost of revenue from a roll-up is the revenue less the gross profit. Liabilities or equity from a roll-up are the total of the balance sheet less the other lines. A rule of the kind `reversed-sign` counts the filed amount with the other sign. Or the filer files a purchase as a negative amount. Then only the amounts without their signs add up to the capital expenditures |

The facts that count, each times its sign, add up to the value. If they do not, or if a fact has no amount,
the value gets no row. So the counted facts of a value always add up to it.

`mirror_filed_amounts` holds only facts without dimensions. So a value that a combined report gives only under the
member of the filer gets no row, and its `amount` is still in `statement_lines`. The same holds for a value of the rules
`us-gaap/entity-split/cash-and-equivalents@2` and `us-gaap/entity-sum/cash-and-equivalents@1`, because their inputs are members. It
also holds for the rule `us-gaap/net-balance-line/cash-and-equivalents@1`, because the mirror holds no restricted cash.

A value from another roll-up, such as a net income from the comprehensive income or a pretax income from the
lines of a bank, has no provenance. The same holds for a value that silver sums from the segments.
`files.sql` has no text for these rules.

A segment value does not pass through `line_facts`. Silver copies almost every segment value from one filed
fact with the same dimensions, so `segments.sql` takes the fact from the input of the value. It does so only for an
alias rule and a part rule, because no other rule that copies one fact gives a segment value. The columns `revenue_fact` and
`operating_income_fact` hold it. A value with two or more inputs has none, because `mirror_filed_amounts` holds no
amount with dimensions.

The counts of shares do not pass through `line_facts` either. `mirror_share_totals` and `mirror_share_counts` hold the
`element` of each candidate with one input. `shares.sql` and `share_counts.sql` pass it on with the filing. The column
`fact` of `shares` also holds the count as filed and the splits after it.

A fact that the value leaves out comes from the same filing and period as a fact that counts. Its `reason`
says why it does not count:

| `reason` | Meaning |
| -------- | ------- |
| `zero` | The amount is zero, so it does not change the value |
| `part_of_counted_fact` | A fact that counts already holds the amount |
| `not_capital_expenditure` | A purchase of intangible or crypto assets is no capital expenditure |
| `part_of_operating_cash_flow` | The fact covers only a part of the operating cash flow |
| `covers_other_flows` | The fact also covers investing and financing cash flows |
| `other_element_counts` | Another element counts for this line. The rule of the value says why |

A part of property and equipment, such as `PaymentsToAcquireMachineryAndEquipment`, gets no row if it does
not count. A filing can report it inside property and equipment or next to it, and gold cannot tell which.
If the operating cash flow of the continuing operations counts without the discontinued operations, it holds them, so
their reason is `part_of_counted_fact`. If they are zero, the reason is `zero`.
If `PaymentsToAcquireProductiveAssets` counts alone, it is the filed total, and each other purchase is a part of it. Next to
another counted element, it is one line of a filed sum.
Next to a filed sum, a line of the line total or an exchange that does not count has the reason
`other_element_counts`, because the amounts do not prove that a counted fact holds it. The two parts of
`PaymentsForSoftware` have the reason `part_of_counted_fact` if that element counts. An element outside the list
`left_out_elements`, such as `PaymentsToAcquireRealEstate`, gets no row.

The test `gold/tests/it/filed_amount_list.rs` compares the lists of left-out elements with the crate `xbrl`.
A value that is null has no row, so the table does not say why a value is missing.
A zero that stands for no reported line has no row either, because it has no fact. `files.sql` reads its rule from
`statement_lines.sources`.

## Staging

Seven SQL files write the staging tables: `mirror_standardized_facts.sql`, `mirror_filings.sql`,
`refresh_mirror.sql`, `mirror_member_labels.sql`, `mirror_segment_axes.sql`,
`mirror_filing_templates.sql`, and `mirror_not_reported.sql`. All but `refresh_mirror.sql` read every
current unit of their silver dataset each day. `refresh_mirror.sql` reads only the changed candidate units and as-is units, through
the ledger.

### Full Reads of the Current Units

`build_mirror_standardized_facts` reads every current unit of `standardized_facts` each day, and
`build_mirror_filings` reads the view `silver.filings` in full.
`build_mirror_standardized_facts` also reads 11 columns of the current series units of `findings`,
to drop the values that an open `ProductTotal` finding names. Each procedure replaces all rows of its table with `TRUNCATE TABLE` and
`INSERT`, as "The SQL" says.

A view returns the rows of the current units only, but a large query on it can bill the files of
the replaced units too. So `build_mirror_standardized_facts`, `build_mirror_member_labels`,
`build_mirror_filing_templates`, and `build_mirror_not_reported` read the external tables of all units, such as
`member_labels_all_units`. The procedure first reads the unit keys and the files of the current
units from `silver.unit_manifests` into two script variables. The `SELECT` filters `unit_key` on `current_unit_keys` and `_FILE_NAME` on `current_paths`. The local
`gold_current_files_datasets` of `deploy/tofu/locals.tf` names the tables with these variables.

[ADR 0108](../../docs/adr/0108-gold-build-runs-one-sql-procedure-per-table.md), Amendment 1, holds the
measured bills with and without the variables.

`mirror_standardized_facts` has the columns `cik`, `concept`, `period_start`, `period_end`,
`quarters`, `unit`, `dimensions`, `value`, `rule`, `restated`, `filing_id`, and `computed_at`.
`filing_id` is the filing of the first input of the fact. `dimensions` keeps the shape of silver. A row of a current unit enters the table if all of these hold:

- It has no dimension, or it is a `Revenue` or `OperatingIncome` value over 4 quarters. These
  segment values feed `segments`. Every other reader of the table keeps only the rows with an
  empty `dimensions`.
- It has no `scope`, or one of these scopes:
  - `IncludesFinanceLeases`. Some banks report no other debt value. Where the filing reports the
    leases, their median share is 1.1%, but a few values hold only leases
    ([ADR 0157](../../docs/adr/0157-debt-with-finance-leases-as-a-scope.md)).
  - `CostOfTreasuryShares`. Some companies report the cash paid for buybacks only with an element of
    their own. The cost of the shares stands in for it
    ([ADR 0163](../../docs/adr/0163-treasury-cost-as-share-repurchases.md)).
  - `IncludesUnpaidClaims`. Some insurers report one line for the future policy benefits and the unpaid
    claims, and no line for the benefits alone
    ([ADR 0151](../../docs/adr/0151-statement-lines-per-template.md), Amendment 4).
  - `CanIncludeRestrictedCash`. Some companies report the cash line of the balance sheet only with another
    element, such as the one for cash with restricted cash ([ADR 0187](../../docs/adr/0187-the-cash-line-of-the-balance-sheet.md)).
  - `PerShareClass`. Some companies report the earnings per share only per class of shares
    ([ADR 0204](../../docs/adr/0204-earnings-per-share-of-a-share-class.md)).
- Its `change` is not `removed`.
- Its `period_end` is on or after 2014-01-01.
- It is the current row of its key `cik`, `concept`, `period_start`, `period_end`, `unit`, and
  `dimensions`. The current row has the latest `computed_at`, then the latest `loaded_at`.
  [`../DESIGN.md`, "Current Rows"](../DESIGN.md#current-rows) holds the exact rule.

`mirror_filings` has the columns `filing_id`, `cik`, `accession_number`, `form`, `is_amendment`,
`filed`, `accepted`, `period_of_report`, `fiscal_year`, `fiscal_period`, `company_name`, `sic`,
`fiscal_year_end_month`, `tickers`, and `source`. It holds one row per accession number: the
`filing_id` without its prefix `sec:`. If a filing has a row from the instance and a row from a
Notes file, the instance row wins. Among rows of one source, the latest `loaded_at` wins. The forms
are 10-K, 10-Q, 10-KT, 10-QT, 20-F, 40-F, and the amendment `/A` of each. `sic` is the industry code of silver
if its scheme is `sic`. The column `tickers` keeps the symbols of silver in their order, but no
output table reads it. The tickers of the files come from the SEC file,
as "Tickers" says.

### Labels of Members

`build_mirror_member_labels` reads every current unit of `member_labels` each day, after
`refresh_mirror`. It keeps the rows with the role `label` or `terseLabel` whose filing and member a
fact of `mirror_standardized_facts`, a class of `mirror_share_totals`, or a row of
`mirror_share_counts` or `mirror_customer_shares` names. So the table holds the labels of the segment
members, of the classes of stock, of the components of equity, and of the customers.
It picks one row per filing, member, and role, as
[`../DESIGN.md`, "Current Rows"](../DESIGN.md#current-rows) says.

`mirror_member_labels` has the columns `filing_id`, `cik`, `member`, `role`, and `label`. `label`
keeps the text of silver, with a final ` [Member]` if the filing gives one. `segments.sql` drops
that suffix.

Silver can hold no file of `member_labels`, as in development on 2026-12-05. Then BigQuery fails
the read with the error "Failed to expand table …member_labels_all_units with file pattern …:
matched no files". The procedure catches this one error and leaves `mirror_member_labels` empty,
so every segment name comes from the rule. It raises every other error, and the step fails. The
local `gold_optional_silver_tables` of `deploy/tofu/locals.tf` names the tables with this guard.
The runner `gold/tests/run.py` cannot test the guard, because a temp table has no file pattern.
`deploy/tofu/tests/gold.tftest.hcl` checks the body of the procedure.

### Kinds of Segment Axes

`build_mirror_segment_axes` reads the view `silver.segment_axes` in full each day. The view holds
one row per segment axis of a taxonomy release with its kind, such as `business_segment` or
`geography`. It also holds one row per member of a segment axis with its role in the
reconciliation, such as `segment` or `elimination`
([ADR 0114](../../docs/adr/0114-segment-axis-kinds-in-a-reference-dataset.md)). The table keeps
one row per `axis` and `member`: the row of the latest `release_id`, then of the latest
`loaded_at`. So an axis that only an older release lists keeps its kind.

`segments.sql` joins `mirror_segment_axes` to the pairs of `dimensions` of
`mirror_standardized_facts`.

`mirror_segment_axes` has the columns `axis`, `axis_kind`, `member`, and `member_role`. `member`
and `member_role` are null in the row of an axis. Both names have the form of `dimensions`, so a
join to a pair of `dimensions` needs no rule for names.

Silver holds no file of `segment_axes` until the release job runs once. Then the procedure catches
the error "matched no files" and leaves `mirror_segment_axes` empty, as "Labels of Members" says
for `mirror_member_labels`.

### Industry Templates

`build_mirror_filing_templates` reads every current unit of `filing_templates` each day. It picks one
row per filing and segment member, as [`../DESIGN.md`, "Current Rows"](../DESIGN.md#current-rows)
says. If no instance row exists, the Notes row counts
([ADR 0142](../../docs/adr/0142-industry-template-per-filing.md), Amendment 1).

`mirror_filing_templates` has the columns `filing_id`, `cik`, `axis`, `member`, `template`, and
`rule`. `axis` and `member` are null in the row of the consolidated company. Silver writes no row of
a segment member yet. `companies.sql` and `segments.sql` pick the filing whose template counts.

If silver holds no file of `filing_templates`, the procedure leaves the table empty, as "Labels of
Members" says for `mirror_member_labels`. Then no company has a template.

### Concepts Without a Line

`build_mirror_not_reported` reads the `NotReported` rows of the current filing units of `findings` each
day. Such a row says that the filing provably does not report a standard concept
([ADR 0211](../../docs/adr/0211-a-filing-proves-that-it-has-no-operating-income.md)).
`mirror_not_reported` has the columns `filing_id`, `cik`, and `concept`. A filing can stand in a Notes unit
and in an instance unit. The proof counts only if it comes from the source that `mirror_filings` names for the
filing, as `gold/DESIGN.md`, "Current Rows", says. The table holds one row per filing and concept.

`files.sql` writes the concepts of the latest annual report to the company file
([`../DESIGN.md`, "`not_reported`"](../DESIGN.md#not_reported)).

### Repeated Lines

> **Status:** planned for STA-1134.

A new table `mirror_repeated_lines` holds the `RepeatedLine` rows of the current filing units of `findings`. It follows the
rules of `mirror_not_reported`, with the source that `mirror_filings` names for the filing. Its columns are `filing_id`,
`cik`, `concept`, `holder`, `period_end`, `quarters`, and `unit`. `concept` is the first entry of `concepts`, and
`holder` the second. `files.sql` writes `repeated` of the company file from it ([`../DESIGN.md`](../DESIGN.md),
"`financials`").

### The Ledger of the Units

A daily read of the full view `candidates` costs more than the read of the units that changed.
`refresh_mirror` reads only the candidate units that changed since the last run. The same holds for
`as_is_facts`, as "Filed Amounts" says. The ledger `built_units` lists the units of both datasets whose
rows gold holds.

`mirror_share_totals` has the columns `filing_id`, `cik`, `period_end`, `value`, `rule`,
`element`, `input_members`, `filed`, `accepted`, `source`, `unit_key`, and `classes`. A candidate of silver enters the
table if its concept is `SharesOutstanding` at an instant (`quarters` 0 and no `period_start`), with no
dimensions and no scope: the total of shares of a filing and date ([ADR 0128](../../docs/adr/0128-share-total-as-a-standardized-fact.md),
Amendment 1). `value` is null for a blocked total. `element` is the element of the input as filed. It is null for a
candidate with two or more inputs, such as the issued shares less the treasury shares. `input_members` holds the axis and member pairs
of the inputs of the candidate, in the order of the inputs and of their dimensions. It keeps the shape of silver: a repeated record
`item` with `axis` and `member`
([ADR 0102](../../docs/adr/0102-silver-list-columns-keep-the-item-field.md)).

`classes` holds the count of each class of stock that silver gives for the filing and date of the
total: the candidates of `SharesOutstanding` of a class rule `core/share-total/class@<version>`,
with one pair ([ADR 0128](../../docs/adr/0128-share-total-as-a-standardized-fact.md), Amendment
2). A class enters the row of the total with the same filing, entity, date, unit, `source`, and
`unit_key`. Each entry holds `axis`, `member`, `value`, and `element`, sorted by axis and member. `value` is
null for a blocked class. A class without a total of its filing and date does not enter. A total
without a class holds an empty list. The class candidates sit in the same candidate units as the
totals.

`mirror_share_counts` holds one row per candidate of a share-count concept, as filed
([ADR 0144](../../docs/adr/0144-one-concept-per-filed-share-count.md)). It has the columns
`filing_id`, `cik`, `concept`, `kind`, `measure`, `place`, `axis`, `member`, `period_start`,
`period_end`, `value`, `rule`, `element`, `filed`, `accepted`, `source`, and `unit_key`:

- **`kind` and `measure`** come from one list in `refresh_mirror.sql`, which names each standard
  concept of a share count. The test `gold/tests/it/share_count_list.rs` compares the list with
  `ShareCountConcept`. `gold` depends on `xbrl`, so a change to either list runs the test.
- **`place`** is `company` for a candidate without dimensions, if its rule is no
  `core/share-total/` rule. Such a rule gives the count of a component, or that count less the
  treasury shares. The component has a row of its own, so the candidate enters only `mirror_share_totals`. A candidate with one pair is a
  `class` if its rule is `core/share-total/class@<version>`, and a `component` if its rule is
  `core/share-total/component@<version>`. Any other candidate stays out.
- **`value`** is null for a blocked count. A count without a total of its filing and date enters too.
- **`period_start`** is null for a balance. It is also null for the few flows whose start the source
  does not give.

`mirror_average_shares` holds one row per candidate of `WeightedAverageSharesBasic` without
dimensions and with a period ([ADR 0148](../../docs/adr/0148-weighted-average-shares-show-a-split.md)).
It has the columns `filing_id`, `cik`, `period_start`, `period_end`, `shares`, `earnings_per_share`,
`filed`, `accepted`, `source`, `unit_key`, `net_income`, `net_income_to_parent`, and `net_income_unit`. The columns
`earnings_per_share`, `net_income`, and `net_income_to_parent` are the candidates of
`EarningsPerShareBasic`, `NetIncome`, and `NetIncomeAttributableToParent` of the same filing, entity,
period, `source`, and `unit_key`. If a filing gives one of them in two currencies, the first unit in
alphabetical order counts. `net_income_unit` is the one currency of the two net incomes. If a filing
gives an income only in another currency, its column is null. Only `split_events` and `shares` read the
table, so no file of gold holds an average.

These three tables take their rows from one read of the candidate units. `mirror_filed_amounts` and
`mirror_customer_shares` take their rows from one read of the as-is units. One ledger covers both datasets. A
daily run fills the five tables only for
the units that changed. A run in the mode `full` fills them for every unit.

`built_units` has the columns `dataset`, `source`, `unit_kind`, `unit_key`, `execution_id`,
`written_at`, `build_id`, and `built_at`. Its key is all columns but `build_id` and `built_at`.

`refresh_mirror` first copies the ledger into a temporary table, the snapshot. Then it compares the
candidate units and as-is units of `silver.unit_manifests` with the snapshot:

1. **Insert set.** A current unit of the two datasets with no ledger row of the same `dataset`, `source`,
   `unit_kind`, `unit_key`, `execution_id`, and `written_at`. A new filing day, a new Notes file,
   and a retry that replaces a unit land here.
2. **Delete set.** A ledger row with no current unit. A replaced unit lands here.
3. **Guard.** In the mode `daily`, if the Parquet files of the insert set hold more than 2 GB,
   `refresh_mirror` raises an error before it reads a row of the units. It changes nothing. The files
   of a unit list their bytes in `unit_manifests`. A person starts the mode `full` for a larger
   read.
4. **Read.** Read the rows of the insert set into temporary tables, before the transaction.
5. **Delete.** In the transaction, delete the rows of `mirror_share_totals`,
   `mirror_share_counts`, and `mirror_average_shares` whose `source` and `unit_key` belong to a candidate
   unit of the delete set or the insert set. Delete the rows of `mirror_filed_amounts`
   and `mirror_customer_shares` in the same way for the as-is units. A unit of the two datasets can have the same `source` and `unit_key`, so a change of one
   keeps the rows of the other. A
   replaced unit keeps its `unit_key`, so its old version is in the delete set and its new version is
   in the insert set. Each `DELETE` can bill the size of its whole table, as "Cost" says. If both sets
   are empty, the mode `daily` skips the `DELETE` statements and the `INSERT` statements of step 6.
6. **Insert.** Insert the rows of the temporary tables into the five tables.
7. **Ledger.** Delete the ledger rows of the delete set. Insert the rows of the insert set with the
   `build_id`.
8. **Run.** Insert the row of `build_runs`.

In the mode `full`, `refresh_mirror` empties the five staging tables and the ledger. Every current
candidate unit and as-is unit is in the insert set. The guard does not apply. Only a person starts the
mode `full`, after the approval of the project lead, with the argument `full: true` of `gold-daily`.

A run with a ledger that lacks one of the two datasets puts every unit of that dataset in the insert set.
This read needs the mode `full`. For `as_is_facts`, the guard stops the mode `daily`, because the files
hold more than 2 GB. For `candidates`, the guard does not stop it, because the guard counts the bytes of
the files, not the bytes billed. The read then passes the cap of the mode `daily`, as "Cost" says.

`refresh_mirror` raises an error if `mode` is not `daily` or `full`, or if `build_id` is empty.
Each test case of `gold/tests/cases/refresh_mirror/` names the step it checks in its
`description`.

### Customer Shares

US GAAP requires a company to disclose each customer with 10% or more of its revenue (ASC 280-10-50-42).
`mirror_customer_shares` holds these shares as filed
([ADR 0181](../../docs/adr/0181-customer-shares-of-the-total-revenue.md)). It has the columns
`filing_id`, `cik`, `member`, `benchmark`, `risk_type`, `period_start`, `period_end`, `share`, `source`, and
`unit_key`. A row of `as_is_facts` enters the table if all of these hold:

- Its element is `ConcentrationRiskPercentage1` of US GAAP, it covers four quarters, and it is the first copy
  of its fact in the filing.
- Its value is above 0 and at most 1.
- It has exactly three axes: the benchmark, the type of the risk, and the customer. A fourth axis, such as a
  segment, makes the share a share of a part. A company on the list `segment_tag_companies` is the exception.
  NVIDIA, for example, names a segment on a share of its total revenue. For such a company, a share with the
  axis `BusinessSegments` enters too, if its year ends on or after 2023-12-01. It stays out if the filing holds a
  total share of the customer for that year, or a share with another segment
  ([ADR 0181](../../docs/adr/0181-customer-shares-of-the-total-revenue.md), Amendment 2).
- The type is `CustomerConcentrationRisk` or `GovernmentContractsConcentrationRisk`.
- The benchmark is on the list `total_revenue_benchmarks` in `refresh_mirror.sql`. So a share of receivables,
  of purchases, or of the sales of one product stays out.

`member` is the member as filed. `CustomerA` stays `CustomerA`, and a member can be a group, such as
`TopTenCustomers`. The table does not say which company a member is. A filer that names its total revenue with a
member outside the list has no row. If a filer states a share in the text only, it has no row either.

The rows of the old units enter with a run in the mode `full`, because a daily run reads only the changed
units.

### Customers

`customers` holds the large customers of each company and fiscal year. `files.sql` writes it into the company
files ([`../DESIGN.md`, "`large_customers`"](../DESIGN.md#large_customers)).
[`../sql/customers.sql`](../sql/customers.sql) takes the shares from `mirror_customer_shares` by these rules:

- **Report.** A share counts only in the annual report of its own year. Reports repeat the shares of earlier
  years, but `CustomerA` can be another customer in each report. The latest report of a year with a share wins.
- **Year end.** `fiscal_year_end` is the nearest annual period end of the company within 7 days of the date of the
  report. If there is none, it is the date of the report, which a Notes file rounds to the end of a month.
- **Unit.** The instance unit of a report wins over its Notes unit.
- **Two shares.** If a report gives one member two different shares of one year, the member has no row.
- **Two members.** If a report gives two members the same share and their names differ only in the spelling, one row
  stays. A member with a link wins, then the longer member. The case, the punctuation, a final `Member`, and `US` for
  `UnitedStates` count as spelling. If the shares differ, both keep their rows ([ADR 0181](../../docs/adr/0181-customer-shares-of-the-total-revenue.md), Amendment 3).
- **No customer.** Some companies tag the limit of 10% itself, as a share of `NoCustomers` or
  `NoSingleCustomer`. These members name no customer, so they give no row.
- **Group.** A member can be a group of customers, such as `TopTenCustomers`. The table keeps it, so a reader
  must never add up the shares of a year. `is_group` marks it by the name of the member: a count with a rank, or a
  plural, such as `TwoCustomers`. `CustomersOne` is one customer. The rule can miss a group, such as
  `MedicareAndMedicaid`. It can also mark one company with a plural, unless the name ends with a legal form of the
  SQL, such as `Inc`.
- **Name.** `name` is the filed label, without a final ` [Member]`. Without a label, it is the words of `member`.
- **Link.** `customer_cik` names a listed company only if the list `listed_companies` in the SQL holds the name.
  `WalMart` and `WalmartInc` both give the CIK of Walmart. `CustomerA` and each name outside the list give null.
  A company never links to itself. The list `first_fiscal_years` holds companies that get a link only from a
  certain fiscal year on, such as GE HealthCare from 2022
  ([ADR 0181](../../docs/adr/0181-customer-shares-of-the-total-revenue.md), Amendment 1).
- **Store.** Some companies sell through the store of another company, such as Duolingo through the store of
  Apple. The users of the store buy, not Apple. The list `sales_platforms` holds these pairs, and they give no
  link.

To add a company to `segment_tag_companies` in `refresh_mirror.sql`, read its annual report. The text must state
each share with a segment as a share of the total revenue. If the report gives the customer one share per segment,
leave the company out.

To add a name to `listed_companies`, read the report that files it. Make sure that the name stands for the
company, for the group that the company leads, or for a subsidiary. If a name can mean two companies, leave it
out.

A name can stand for something else in older reports: another company, or a part of one. If it does, add a row
with the year of the first annual report under the name to `first_fiscal_years`. If another company filed under
the CIK before, add a row too. If a new parent company takes over the reports of a group, add no row
([ADR 0181](../../docs/adr/0181-customer-shares-of-the-total-revenue.md), Amendment 1, point 5).

### Filed Amounts

`mirror_filed_amounts` holds the filed facts behind the lines with facts, with their amounts
([ADR 0167](../../docs/adr/0167-filed-amounts-from-the-as-is-facts.md)). It has the columns `filing_id`,
`cik`, `element`, `period_start`, `period_end`, `quarters`, `unit`, `value`, `copy_rank`, `source`, and
`unit_key`. A row of `as_is_facts` enters the table if all of these hold:

- Its element is a US GAAP element of the list `amount_elements` in `refresh_mirror.sql`. Or its element, of US
  GAAP or of the filer, has a word of the list `filed_sum_words`, and the fact covers 1 to 4 quarters.
- It has no dimensions, so it covers the whole company.
- It has a number.

The list holds each element that can give or stop a value of the operating cash flow or of the capital
expenditures. Silver can derive the operating cash flow from the other cash flows, so the list also holds
their elements. It also holds each child of `PaymentsToAcquireProductiveAssets` in the calculation tree,
the filed total of the capital expenditures. Some children do not count, such as
`PaymentsToAcquireIntangibleAssets`. For each other line with facts, the list holds only the elements that
can give a value. It also holds the other lines of the roll-ups: the net income of the noncontrolling interest,
the temporary equity, and the total of the liabilities and equity. The test
`gold/tests/it/filed_amount_list.rs` compares the list with the crate `xbrl`. If a list changes, a run in the mode `full` fills the rows of the old units.

`filed_sum_words` holds the words that count a line of a filed sum
([ADR 0177](../../docs/adr/0177-capital-expenditures-from-the-filed-sums.md)). Such a line can be any element, so no list
can name it. Some rows with such a word belong to no value. If an element of the filer has the name of a US GAAP
element, only the US GAAP element has a row. A line that counts only by its label (Amendment 7 of the same ADR) has no such word
in its name, so it has no row.

The table lacks a discontinued cash flow with an element of the filer that silver finds only by its label
([ADR 0182](../../docs/adr/0182-a-cash-flow-total-from-its-two-filed-parts.md), Amendment 3). The company file then shows
the operating cash flow without its filed facts. If the line has the element `NetCashProvidedByUsedInDiscontinuedOperations`,
the table has it. Only a fourth quarter then lacks its filed facts, because `files.sql` gives this element no rule.

A `copy_rank` above 0 is another copy of the fact in the same filing. Only `line_facts` reads
`mirror_filed_amounts`.

### The Lock and the Ledger Check

Three more steps of `refresh_mirror` stop two overlapping runs from inserting a unit twice:

- Before the transaction, `refresh_mirror` inserts a row into `build_lock` if the table holds none.
  A test runs the same file, so each test gets the row too.
- In the transaction, `refresh_mirror` first updates every row of `build_lock` with its
  `build_id`. If the update changes no row (`@@row_count = 0`), it raises an error. If first runs
  overlap, each can insert a row, so the table can hold more than one. Each run updates every row,
  so two transactions still conflict.
- Then `refresh_mirror` compares the ledger with the snapshot, on all columns. If a row is in one
  of them and not in the other, another run committed after the snapshot. Then `refresh_mirror`
  rolls back the transaction and raises an error, and the run changes no table. A first run keeps
  the row it inserted into `build_lock`.

The snapshot comes before the read of the manifests. A run that committed before the snapshot
wrote its ledger rows before this run read the manifests. So this run sees the same versions or
later ones. The ledger check covers a run that committed after the snapshot and before the
transaction started, because a transaction reads the tables as they were when it started. The lock
covers a run that commits while the transaction runs.
BigQuery cancels one of two transactions that update the same rows
([Multi-statement transactions](https://cloud.google.com/bigquery/docs/transactions), accessed
2026-12-04). A failed transaction leaves the five staging tables, the ledger, and `build_runs` as the
last good run wrote them. No test covers the lock. A case needs a pause between the read and the
transaction, and a test with two overlapping runs needs the procedure in development.

### The Read of the Insert Set

The read of step 4 filters on the Hive columns `source` and `unit_key` of
`silver.candidates_all_units`, so BigQuery reads only the folders of those units. The filter
takes its keys from a script variable:

```sql
SET (..., instance_keys, notes_keys, insert_paths) = (SELECT AS STRUCT ... FROM refresh_insert_set);
SELECT * FROM `${silver}.candidates_all_units`
WHERE source = 'instance'
  AND unit_key IN UNNEST(instance_keys)
  AND REGEXP_REPLACE(_FILE_NAME, r'^gs://[^/]+/', '') IN UNNEST(insert_paths)
UNION ALL
SELECT * FROM `${silver}.candidates_all_units`
WHERE source = 'notes' AND ...
```

The read of `silver.as_is_facts_all_units` has the same form and the same variables. The path of a file starts
with its dataset, so each read skips a unit that changed only in the other dataset.

Each `source` has its own variable of keys. The read also filters on `_FILE_NAME`, with the files
that `unit_manifests` lists for the units of the insert set. A folder also holds the files of a
replaced version and of a failed attempt of its unit, and this filter skips them. A manifest lists
the path of a file below the bucket, and `_FILE_NAME` starts with `gs://<bucket>/`. The SQL knows
only `${gold}` and `${silver}`, not the bucket, so the filter drops the bucket from `_FILE_NAME`.

One `SET` statement fills all variables of the script, because each statement bills at least 10 MB
for each table it reads.

A filter on `STRUCT(source, unit_key)` skips no folder: on 2026-12-04, such a read of all current
units of `as_is_facts` billed 136 GB. A filter outside a silver view also scans the whole view. So
`refresh_mirror` reads the external table, never the view `candidates`.

The filter on `_FILE_NAME` skips files. Measured on 2026-12-04 on `as_is_facts`, for the filing day
2026-12-03, whose folder held the file of its current version and the file of an older one:

| Read | Files | Rows | Processed | Billed |
| ---- | ----- | ---- | --------- | ------ |
| With the filter on `_FILE_NAME` | 1 | 45,226 | 9.5 MB | 10 MB |
| Without it | 2 | 90,452 | 19.0 MB | 19.9 MB |

Without the filter, the read returns each row of the unit twice.

### Runs and `as_of`

`build_runs` has the columns `build_id`, `mode` (`daily` or `full`), `started_at`,
`inserted_units`, `deleted_units`, and `as_of`. `as_of` is the date of the latest `written_at`
among the current units of `standardized_facts`, `candidates`, `as_is_facts`, and `filings` in
`silver.unit_manifests`. `files.sql` writes it into each file.

Only `daily-run` starts the job `gold-export`. A run of `gold-daily` that a person starts, such as
one with `full: true`, writes no release. The site shows its tables after the export of the next
`daily-run`.

## The SQL

The SQL lives in `gold/sql/`, one file per table. OpenTofu (STA-708) creates one procedure
`gold.build_<table>()` per file, as a `google_bigquery_routine`, and renders the file with
`templatefile`.

- A file uses only the plain variables `${gold}` and `${silver}`, the full names of the two
  datasets, such as `arkad-dev-516509.gold`.
- Each file but `refresh_mirror.sql` holds one `SELECT` that yields all rows of its table. The
  columns follow the order of the schema.
- Each file but `refresh_mirror.sql` ends with its `SELECT`, with or without a final `;`. A
  comment after the `SELECT` uses `--`, because the template removes the final `;` only before
  such comments.
- The body of each procedure wraps that `SELECT` in two statements, with no transaction:

  ```sql
  TRUNCATE TABLE ${gold}.<table>;
  INSERT INTO ${gold}.<table> (<columns>) <select>;
  ```

  The procedures of `mirror_standardized_facts`, `mirror_member_labels`,
  `mirror_filing_templates`, and `mirror_not_reported` first declare the two variables of "Full Reads
  of the Current Units".
  The procedures of `mirror_member_labels`, `mirror_segment_axes`, and `mirror_filing_templates` wrap
  the `INSERT` in a block that catches one error, as "Labels of Members" says.

- `refresh_mirror.sql` is a script. It is the body of the procedure
  `gold.refresh_mirror(mode STRING, build_id STRING)`.
- Only `mirror_standardized_facts.sql`, `mirror_filings.sql`, `refresh_mirror.sql`,
  `mirror_member_labels.sql`, `mirror_segment_axes.sql`, `mirror_filing_templates.sql`, and
  `mirror_not_reported.sql` read `${silver}`. Every
  other file reads only tables of `${gold}`.
- Each file starts with a header comment: `-- Table: <table>. Inputs: <tables>. Ticket: STA-7xx.`
  The next line says what one row is.

Each `build_<table>` procedure rebuilds its whole table, so a restated value reaches every output
table on the next run. `TRUNCATE TABLE` bills 0 bytes. A `DELETE` of all rows bills the size of the
whole table, so the body uses no `DELETE` and no transaction. If the `INSERT` fails, the table stays
empty, and the step fails the run. The export reads the tables only after every step of
`gold-daily` passed, so no export reads an empty or a half-built table. The next good run fills the
table again.

## Tests

The SQL tests run in BigQuery in development, through the local runner `gold/tests/run.py`. An
agent or a person runs it while working on a SQL file. CI runs no BigQuery query, so CI does not
run these tests.

```sh
python3 gold/tests/run.py [--project arkad-dev-516509] [case_dir ...]
```

Without a case, the runner runs every case under `gold/tests/cases/`. A case is a folder
`gold/tests/cases/<table>/<case_name>/` with three parts:

- `case.json`: `{"sql": "statement_lines.sql", "mode": "select" | "script", "args": {...}}`.
- `input/<dataset>.<table>.json`: a JSON array of the literal input rows of each input table, such
  as `input/gold.mirror_filings.json`.
- `expected/<table>.json`: a JSON array of the expected rows. The order does not matter.

The runner builds one BigQuery script and runs it with `bq query`:

1. For each input table, it creates a temporary table from the literal rows, typed by the schema
   of the table. A silver view uses the subset of columns that the case gives. A silver external
   table gets a column `file_name` for its pseudo column `_FILE_NAME`.
2. It rewrites each reference to `${gold}.<table>` and `${silver}.<table>` to the temporary table,
   and each `_FILE_NAME` to `file_name`.
3. In the mode `select`, it runs the file as `CREATE TEMP TABLE _result AS <sql>`. In the mode
   `script`, it runs the file, with a `DECLARE` for each value of `args`.
4. It ends with one `SELECT` that returns each expected table as JSON rows.
5. It compares the rows after a canonical JSON form: sorted keys, and numbers as normalized
   decimal strings.

The runner reads no real table and writes no table. A temporary table lives only in the session of
the script. Each run sets `--maximum_bytes_billed=1000000000`.

A case checks the rows that the SQL returns or writes for its input rows. A temporary table has no
Hive folders and no Parquet files. So the runner does not test whether the read of step 4 skips
folders by `source` and `unit_key`, or files by `_FILE_NAME`. STA-713 measures the bytes of that
read in development.

Before the cases, the runner checks the filter on the silver units. A file of `gold/sql/` fails the
run if one of its statements reads a table `<dataset>_all_units` and holds no `unit_key IN UNNEST(`. It
also fails if it holds `(source, unit_key)`, `(unit_key, source)`, or a `STRUCT(` with `unit_key`. Only `unit_key IN UNNEST(...)` skips
the folders of the other units, as "The Read of the Insert Set" says.

## The Export Job

The export job is the binary `gold-export` of the workspace crate `gold`, in the directory `gold/`.
It follows `AGENTS.md`, "Deployment": a static build, a distroless image, and the stage
`gold-export` of the root `Dockerfile`. It runs as the Cloud Run job `gold-export`, with the
service account `gold-export`.

The job reads the rows of `gold.files` through the port trait `FileSource`. Its adapter pages
through the table with `tabledata.list`, which runs no query, so the read bills nothing. The job
changes no value of a file. It computes only fields of the manifest, such as `sha256` and
`companies_with_segment_excess`, and the plausibility report. Each row holds the path and the JSON
text of one file. The job adds one file that no table holds, `layouts.json`, from the code of `xbrl` ([`../DESIGN.md`, "Statement Layouts"](../DESIGN.md#statement-layouts)).

The job reads these environment variables:

- `ARKAD_FILES_TABLE`: the table `gold.files`, as `project.dataset.table`.
- `ARKAD_FILES_BUCKET`: the bucket of the releases.
- `GOLD_BUILD_ID`: the build ID, which `daily-run` sets as a run override.
- `ARKAD_BENCHMARKS_BUCKET`: the private bucket of the benchmarks. If it is unset or empty, the job scores no release.
  If it names the bucket of the releases, the job fails at startup, because anyone can read that bucket.

The job names the release `<as_of>-<build_id>`. It reads `as_of` from the body of `companies.json`.

The job runs these checks on each file, in this order. One failed check fails the job, and the
error names the file and the check:

1. `kind`: the kind of the row is `companies`, `screener`, `company`, or `layouts`.
2. `path`: the path fits the kind, with a CIK of 10 digits for a company file.
3. `unique_path`: no other row has the same path.
4. `json`: the body is JSON text.
5. `schema`: the body passes its JSON Schema of `gold/contract/`. The binary compiles the schemas
   in.
6. `table_lengths`: all arrays of each table of the body have the same length.
7. `segment_years`: each date of `segments.fiscal_year_ends` is a date of
   `financials.annual.period_ends`.
8. `provenance`: each fact of `provenance.segments` is the value of its segment, and each fact of
   `provenance.shares` times its later splits is the count, rounded to a whole share. Each period of
   `provenance.share_counts` is a period of the same count in `share_counts`. A value of these three parts has at most
   one fact. The facts of each entry of `provenance.values` give the value of its line, and the file
   holds each fact and each rule that an entry names. An entry names each fact once. It names at least
   one fact, unless it has the rule `us-gaap/none-reported/capital-expenditures@1` and its value is 0. A
   value has at most one entry, and a rule has one text.
9. `schema_version`: the schema version of the row is the `schema_version` of the body.
10. `body_cik`: the body of a company file names the CIK of its path.

After the last page, the check `company_listing` runs: each company of `companies.json` has a
company file, and `companies.json` lists each company file once.

### Plausibility Report

The job runs the checks of [`data_quality/DESIGN.md`](../../data_quality/DESIGN.md) on each company file, after the
ten checks above. After the pointer, it writes the hits to `plausibility.json` in the folder of the
release. If that write fails, the job logs the `warn` event `plausibility_report_write_failed`, and
the release stays valid. For each check, the object holds the `version` of the rule, the `count` of
companies, and `companies`, the latest date with a hit by CIK.

Before the export, the job reads `latest.json` and the report of the release that it names. After the
export, the job logs:

| Event | Level | When |
| ----- | ----- | ---- |
| `plausibility_check_finished` | `info` | Once per check, with its count and its companies |
| `plausibility_count_rose` | `warn` | A count is above the count of the last release. The event names the new companies |
| `last_plausibility_report_missing` | `info` | The bucket has no report of a last release, so the job compares no count |
| `last_plausibility_report_failed` | `warn` | The read of the last report failed, so the job compares no count |

The job does not compare a check whose rule has another version in the last report. The checks run no
query, so BigQuery bills nothing for them. On 2026-12-26, the job read the text of 15,312 company
files, which it needs anyway, and the report of the two checks of share counts took about 20 KB
([ADR 0180](../../docs/adr/0180-plausibility-checks-in-the-export-job.md)).

### Benchmark of a Release

If `ARKAD_BENCHMARKS_BUCKET` is set, the job scores each release against the answer keys of the benchmarks D1 and D2.
[`data_quality/DESIGN.md`](../../data_quality/DESIGN.md), "Benchmark", describes the key and the scores. Before the
export, the job reads `<folder>/template.csv` of each benchmark from that bucket. The folder of D1 is `benchmark-1`, and
the folder of D2 is `benchmark-2`. After the pointer, it writes `report.csv` and `report.html` into the folder
`<folder>/runs/<date>-<build>/`. The job logs these events for each benchmark:

| Event | Level | When |
| ----- | ----- | ---- |
| `benchmark_passed` | `info` | Every figure of the key that counts is correct |
| `benchmark_failed` | `warn` | At least one figure is wrong or missing, or the `answer` of a row is `open`. A key without a figure that counts also gives this event |
| `answer_key_read_failed` | `warn` | The read of the key failed, so the job does not run this benchmark |
| `benchmark_report_write_failed` | `warn` | The write of the report failed. The job still logs the scores |

Each event holds the name of the benchmark. The first two events also hold both scores, the bucket, and the folder of
the report, or `none` if its write failed. They name no company and no figure, because the key is private.

After `benchmark_failed` or `answer_key_read_failed` of D1, the job exits with code 3. The workflow `daily-run` then
deploys the release and ends as failed ([`daily_run.md`](../../deploy/design/daily_run.md), "Failure"). D2 only measures,
so its events leave the exit code unchanged. A score stops no release
([ADR 0190](../../docs/adr/0190-the-benchmark-is-a-module-of-data-quality-and-its-key-stays-private.md), Amendments 3 and 4).

## Bucket and Paths

The job writes the release to the bucket `<project>-gold-files`, `arkad-dev-516509-gold-files` in
development. The bucket grants `roles/storage.objectViewer` to `allUsers`, so anyone can read it.

| Path | Content |
| ---- | ------- |
| `releases/<as_of>-<build_id>/gold.tar.gz` | All files, at the paths that the frontend serves |
| `releases/<as_of>-<build_id>/manifest.json` | `schema_versions`, `as_of`, `build_id`, the path of the archive, its `sha256`, its count of `files`, and `companies_with_segment_excess` |
| `releases/<as_of>-<build_id>/plausibility.json` | For each plausibility check, the companies with a hit ("Plausibility Report") |
| `latest.json` | The pointer to the current release, with the fields of the manifest and `Cache-Control: no-store` |

`companies_with_segment_excess` is a data-quality report. Per segment axis, it counts the companies whose
segments add up to more than 105 % of their revenue. The latest fiscal year with a segment revenue on the
axis decides. Segments that sell to each other also exceed the revenue, so a company in the count is not
always an error. The count stops no release. If it rises from one release to the next, read
`gold/DESIGN.md`, "`segments`", step 6.
[ADR 0170](../../docs/adr/0170-leave-out-a-segment-that-contains-others.md), Amendment 1, holds the reasons.

From schema version 5 of the company file on, which is not built yet, the count skips each broker-dealer. Its file has no
`Revenue` ([`../DESIGN.md`, "Metrics of Each Template"](../DESIGN.md#metrics-of-each-template)). So an excess of such a
company stays hidden.

The job writes `latest.json` after the archive and the manifest. If a check fails, the job writes no pointer, so `latest.json`
keeps naming the last good release. A lifecycle rule deletes each object under `releases/` after
90 days.

## Delivery to Cloudflare Pages

The Pages project `arkad-frontend` builds the frontend from GitHub with `npm run build`
([ADR 0107](../../docs/adr/0107-shared-pages-project-with-a-domain-per-environment.md)). The data
reaches it at build time:

1. After the export, `daily-run` sends a `POST` to the deploy hook of the branch `dev` of
   `arkad-frontend`. The hook URL lives in the Secret Manager secret `pages-deploy-hook`.
2. Before `npm run build`, a script of the frontend reads
   `https://storage.googleapis.com/<bucket>/latest.json`.
3. The script downloads the archive and checks its SHA-256 and each `schema_version`.
4. The script unpacks the files into `public/data/`. The site serves `/data/companies.json`,
   `/data/screener.json`, `/data/layouts.json`, and `/data/companies/<cik>.json`.

The script picks its source by the branch that Pages builds, from `CF_PAGES_BRANCH`:

| Branch | Source | On a failed download or check |
| ------ | ------ | ----------------------------- |
| `main` and `dev` | The bucket of development | The build fails, and Pages keeps the last good deployment |
| A preview branch | The bucket of development | The script copies the fixtures of the frontend |

`main` reads the bucket of development until production has a release
([ADR 0109](../../docs/adr/0109-gold-files-fetched-by-the-pages-build.md), Amendment 2). The daily
run starts no build of `main`. The GitHub workflow `production-data.yaml` of the frontend does, if
`arkadic.dev` serves newer data than `arkadic.com` (Amendment 3).

The bucket name is not secret, so it is a constant of the script. A push to the frontend also
builds with the current release, so the data and the code deploy on their own schedules.

## Tickers

The SEC file `company_tickers.json` lists each company with its tickers and its title
([Company tickers](https://www.sec.gov/files/company_tickers.json), accessed 2026-12-04). It is one
JSON object, and it holds only current values. Each entry has a position, `cik_str`, `ticker`, and
`title`.

1. **Copy.** The job `daily-filings` copies the file byte for byte, with the SEC client of the
   crate `sec`, to `gs://<project>-raw/sec/company_tickers/latest.json`. It also writes a dated
   copy `gs://<project>-raw/sec/company_tickers/<YYYY-MM-DD>.json`. If the copy fails,
   `latest.json` stays in place, and the job logs a warning.
2. **Load.** Step 1 of `gold-daily` loads `latest.json` into `mirror_company_tickers` with a load
   job. The load reads the file as CSV with one column `body`, the tab as the field delimiter, and
   no quote character. So the table holds one row with the whole file as text.
3. **Parse.** `tickers.sql` parses `body` with the JSON functions of BigQuery. It writes one row
   per CIK. If `mirror_company_tickers` holds a number of rows other than 1, `tickers.sql` raises an
   error, and the step fails the run. A file with more than one line loads as more than one row.
4. **Main ticker.** The main ticker of a company is its entry with the lowest position in the file.
   It comes first in `tickers`. `name` is the title of that entry.

`companies.sql` takes `name` and `tickers` from `tickers`, never from `mirror_filings.tickers`. A
company without an entry in the file has an empty `tickers` array in `companies`, and the company
name of its latest filing as `name`
([`../DESIGN.md`, "`companies.json`"](../DESIGN.md#companiesjson)).

## Segment Labels

Gold reads the segment values from `standardized_facts`, through `mirror_standardized_facts`. The
kind of an axis in `mirror_segment_axes` sets the `axis` value: `business_segment` gives
`business`, and `geography` gives `geographic`.

[`../DESIGN.md`, "Segment Labels"](../DESIGN.md#segment-labels) defines the name of a segment:
the label that the company filed, else the rule. A name has at most 24 characters, and the
contract checks this length. `full_name` holds the name before the cut. `segments.sql` joins `mirror_member_labels` on `filing_id` and
`member`.

A member that gets its name from a filed label has `name_source` `filed`. A member that gets its
name by the rule has `name_source` `rule`. The query
`SELECT DISTINCT cik, member, name FROM gold.segments WHERE name_source = 'rule'` lists these
members.

## Coverage

The files cover every company with a 10-K or 10-Q in silver, and each foreign company with a
`Revenue` or `NetIncome` in its currency, as [`../DESIGN.md`, "Coverage"](../DESIGN.md#coverage) says
([ADR 0110](../../docs/adr/0110-gold-files-cover-every-10-k-and-10-q-filer.md)).

- On 2026-12-04, silver in development holds 15,298 companies with a 10-K or 10-Q. Their first filing is
  from 2009-04-15. On 2026-12-28, 952 foreign companies have a standardized
  value of any concept.
- A Pages deployment holds at most 20,000 files. The frontend adds its own files to the company
  files, the two list files, and `layouts.json`.

## Cost

BigQuery bills nothing for the first 1 TiB (1,100 GB) of queries each month
([BigQuery pricing](https://cloud.google.com/bigquery/pricing), accessed 2026-12-04). Above it, a
query in `europe-west6` costs US$8.75 per TiB
([ADR 0106](../../docs/adr/0106-gold-in-bigquery-served-as-static-files.md)). Each statement that
reads a table bills at least 10 MB. `TRUNCATE TABLE` is a metadata operation and bills 0 bytes
([TRUNCATE TABLE statement](https://cloud.google.com/bigquery/docs/reference/standard-sql/dml-syntax#truncate_table_statement),
accessed 2026-12-04). A `DELETE` can bill the size of the whole table.

The sizes of the gold tables in development, from `bq show` on 2026-12-27, after the run `52f3b223`:

| Table | Rows | Size |
| ----- | ---- | ---- |
| `mirror_standardized_facts` | 20,944,653 | 4.04 GB |
| `mirror_filed_amounts` | 24,517,655 | 3.83 GB |
| `statement_lines` | 18,335,511 | 3.46 GB |
| `files` | 15,314 | 2.17 GB |
| `mirror_share_counts` | 6,374,032 | 1.52 GB |
| `line_facts` | 7,173,420 | 1.39 GB |
| `share_counts` | 2,393,734 | 0.46 GB |
| `mirror_average_shares` | 1,158,160 | 0.25 GB |
| `metrics` | 2,346,024 | 0.16 GB |
| `mirror_share_totals` | 782,768 | 0.15 GB |
| `segments` | 290,666 | 0.09 GB |
| `mirror_member_labels` | 882,392 | 0.08 GB |
| `mirror_filings` | 416,924 | 0.06 GB |
| `per_share_lines` | 616,547 | 0.05 GB |
| Each other table | Less than 420,000 | At most 0.04 GB |

Each `build_<table>` step bills the read of its input tables. The table below gives the bytes of
each step, from the workflow result of the run `c378356a` in the mode `daily` on 2026-12-28. That run had no changed
unit, so step 4 is from the run `0971f019` in the mode `daily` on 2026-12-27. Each value is rounded.

| Step | Bytes billed per day | Notes | `maximum_bytes_billed` |
| ---- | -------------------- | ----- | ---------------------- |
| 0. List of the executions | 0 | A call of the Workflows API runs no query | None |
| 1. Load of the tickers | 0 | | None |
| 2. `build_mirror_standardized_facts` | 10.10 GB | The read of 11 columns of `findings`, for all kinds, is part of it. BigQuery bills the columns of every row, so the cost grows with all findings, not with the product totals | 20 GB |
| 3. `build_mirror_filings` | 1.04 GB | | 20 GB |
| 4. `refresh_mirror`, mode `daily` | 3.14 GB | The run inserted 2 units and deleted 2. A run without a changed unit bills 0.15 GB. With more changed units, the estimate is up to 5.9 GB: 3.83 GB for the `DELETE` of `mirror_filed_amounts`, and 2.1 GB for the three tables of the candidates. The run `a500129f` on 2026-12-23 inserted 24 units, deleted 23, and billed 1.85 GB without `mirror_average_shares` and `mirror_filed_amounts` | 20 GB |
| 5. `build_mirror_member_labels` | 3.46 GB | | 20 GB |
| 6. `build_mirror_segment_axes` | 0.03 GB | | 20 GB |
| 7. `build_mirror_filing_templates` | 0.05 GB | | 20 GB |
| 8. `build_mirror_not_reported` | 0.05 GB | The run `7ed574e5` on 2026-12-28 | 20 GB |
| 9. `build_tickers` | 0.02 GB | | 10 GB |
| 10. `build_companies` | 0.18 GB | | 10 GB |
| 11. `build_filings` | 0.05 GB | | 10 GB |
| 12. `build_statement_periods` | 0.19 GB | | 10 GB |
| 13. `build_statement_lines` | 4.05 GB | | 10 GB |
| 14. `build_split_events` | 0.58 GB | The run `0971f019` in the mode `daily` billed 1.38 GB | 10 GB |
| 15. `build_shares` | 0.42 GB | | 10 GB |
| 16. `build_per_share_lines` | 1.64 GB | | 10 GB |
| 17. `build_metrics` | 2.22 GB | The run `7ed574e5` on 2026-12-28 | 10 GB |
| 18. `build_screener` | At most 2.74 GB | The upper bound of a dry run on 2026-12-28. The read of `mirror_standardized_facts` is 0.77 GB of it | 10 GB |
| 19. `build_segments` | 0.55 GB | | 10 GB |
| 20. `build_share_counts` | 1.38 GB | | 10 GB |
| 21. `build_line_facts` | 6.22 GB | | 10 GB |
| 22. `build_customers` | 0.13 GB | | 10 GB |
| 23. `build_files` | 4.63 GB | | 10 GB |
| `gold-export` | 0 | `tabledata.list` runs no query | None |

BigQuery applies `maximum_bytes_billed` to the whole script of a `CALL`, not to each statement
([ADR 0108](../../docs/adr/0108-gold-build-runs-one-sql-procedure-per-table.md), Amendment 8).

Each step stays under its cap. Of the steps with a cap of 10 GB, step 21 has the least room, about 3.8 GB.
If its input tables grow by about 60%, step 21 passes its cap, and the run fails before the export.

In the mode `full`, `refresh_mirror` reads every current candidate unit and as-is unit. The run `15a03502` of
2026-12-28 billed 165.52 GB: 127.30 GB for this step and 38.22 GB for the other steps. A full silver replay
changes every unit, so the guard stops the next run in the mode `daily`. If every
candidate unit changes but no as-is unit, the guard can let the run start. The read then needs more than the
cap of 20 GB of step 4, and the run fails. After a full
silver replay, a person starts a run in the mode `full`, where the cap of step 4 is 140 GB.

A daily run without a changed unit billed 39.41 GB in the run `7ed574e5`, with 1.96 GB for step 18. The estimate for a daily run with
changed units and without a new Notes unit is 43 to 47 GB. Step 4 bills 3.1 to 5.9 GB of it, step 14 bills 0.58 to
1.38 GB, and step 8 bills 0.05 GB. The other steps bill at most 39.42 GB. This is their sum in the run `7ed574e5`,
with 2.74 GB instead of 1.96 GB for step 18. 30 runs of
47 GB bill about 1,410 GB, about 310 GB above the free tier of 1,100 GB. A new Notes unit adds the read of its files to step 4, and the facts grow with each new filing.

[ADR 0108](../../docs/adr/0108-gold-build-runs-one-sql-procedure-per-table.md), Amendment 10, holds the bounds of a
daily build and of a month. Its Amendment 11 holds the reason for the clustering by `concept`. A run in the mode `full` adds to the bill of a month, but the bound of a month does not
count it.

On 2026-12-27, the staging and output tables take 17.8 GB. The free storage is 10 GiB, or 10.7 GB, so the tables take
about 7 GB more. The `DELETE` of step 4 can bill the size of
`mirror_filed_amounts` on a day with a changed as-is unit. The read of the 45,226 facts of one filing day adds
about 0.01 GB ([ADR 0167](../../docs/adr/0167-filed-amounts-from-the-as-is-facts.md)).

## Access

STA-708 creates the service accounts and their roles.

| Principal | Roles | Why |
| --------- | ----- | --- |
| `gold-build` | `roles/bigquery.dataEditor` on `gold`, `roles/bigquery.dataViewer` on `silver`, `roles/bigquery.jobUser` on the project | Runs the workflow `gold-daily` and its procedures |
| `gold-build` | `roles/workflows.viewer` on the project | Lists the executions of `gold-daily` and `daily-run` in step 0 |
| `gold-build` | `roles/storage.objectViewer` on the datasets bucket, and on the raw bucket under `sec/company_tickers/` | Reads the external tables of silver and the tickers file |
| `gold-export` | `roles/bigquery.dataViewer` on `gold`, `roles/storage.objectAdmin` on `<project>-gold-files`, and `roles/storage.objectUser` on `<project>-benchmarks` if it exists | Reads `gold.files`, writes the release, and scores it against the answer key |
| The runtime of `daily-run` | Runs `gold-daily` and the job `gold-export`, reads the secret `pages-deploy-hook` | Starts the steps and calls the deploy hook |
| Each entry of `agent_members` | `roles/bigquery.dataViewer` on `gold` | Reads gold, as it reads silver |

## Open Points

- **SQL tests in CI.** CI runs no BigQuery query, so no CI job runs the SQL tests. How CI tests the
  SQL is a fog item of the project.
- **Alerts.** A failed step fails the run `daily-run`. No alert on a failed run exists, so a person
  sees it only in the list of executions.
- **Prices.** Silver holds no price, so `screener.json` holds no ratio that needs one.
- **Production.** The Google Cloud project of production has no release, and its secret
  `pages-deploy-hook` has no version. `main` reads the release of development.
