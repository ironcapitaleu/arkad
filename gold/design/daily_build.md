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
  every company with a 10-K or 10-Q in silver.

## Terms

- **Unit**: one row of the view `silver.unit_manifests`. It names a dataset, a `source`, a
  `unit_key`, and its Parquet files. `sec/design/pipeline/silver_writer_and_jobs.md` defines it.
- **Staging table**: a native table of the dataset `gold` that holds a copy of the silver rows
  that gold reads. Its name starts with `mirror_`.
- **Candidate unit**: a unit of the dataset `candidates`.
- **Ledger**: the table `gold.built_units`. It lists each candidate unit whose rows
  `mirror_share_totals` and `mirror_share_counts` hold.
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
        mfi --> rm["Step 4<br/>refresh_mirror(mode, build_id)<br/>in: silver.unit_manifests, silver.candidates_all_units, built_units, build_lock<br/>out: mirror_share_totals, mirror_share_counts, built_units, build_lock, build_runs"]
        rm --> mml["Step 5<br/>build_mirror_member_labels<br/>in: silver.unit_manifests, silver.member_labels_all_units, mirror_standardized_facts, mirror_share_totals, mirror_share_counts<br/>out: mirror_member_labels"]
        mml --> msa["Step 6<br/>build_mirror_segment_axes<br/>in: view silver.segment_axes<br/>out: mirror_segment_axes"]
        msa --> mft["Step 7<br/>build_mirror_filing_templates<br/>in: silver.unit_manifests, silver.filing_templates_all_units<br/>out: mirror_filing_templates"]
        mft --> tick["Step 8<br/>build_tickers<br/>in: mirror_company_tickers<br/>out: tickers"]
        tick --> comp["Step 9<br/>build_companies<br/>in: mirror_filings, tickers, mirror_standardized_facts,<br/>mirror_filing_templates<br/>out: companies"]
        comp --> fil["Step 10<br/>build_filings<br/>in: mirror_filings<br/>out: filings"]
        fil --> sp["Step 11<br/>build_statement_periods<br/>in: mirror_standardized_facts, mirror_filings<br/>out: statement_periods"]
        sp --> sl["Step 12<br/>build_statement_lines<br/>in: mirror_standardized_facts, mirror_filings, statement_periods<br/>out: statement_lines"]
        sl --> se["Step 13<br/>build_split_events<br/>in: mirror_share_totals, mirror_share_counts, mirror_filings<br/>out: split_events"]
        se --> sh["Step 14<br/>build_shares<br/>in: mirror_share_totals, mirror_filings, split_events<br/>out: shares"]
        sh --> psl["Step 15<br/>build_per_share_lines<br/>in: statement_lines, split_events<br/>out: per_share_lines"]
        psl --> met["Step 16<br/>build_metrics<br/>in: statement_lines, statement_periods, companies<br/>out: metrics"]
        met --> scr["Step 17<br/>build_screener<br/>in: statement_lines, statement_periods, shares, companies<br/>out: screener"]
        scr --> seg["Step 18<br/>build_segments<br/>in: mirror_standardized_facts, mirror_segment_axes,<br/>mirror_filings, statement_periods, mirror_member_labels,<br/>mirror_filing_templates<br/>out: segments"]
        seg --> sc["Step 19<br/>build_share_counts<br/>in: mirror_share_counts, mirror_filings, mirror_member_labels<br/>out: share_counts"]
        sc --> files["Step 20<br/>build_files<br/>in: build_runs, companies, filings, statement_periods,<br/>statement_lines, per_share_lines, metrics, screener,<br/>shares, segments, share_counts, split_events<br/>out: files"]
    end

    files --> export["job gold-export<br/>in: gold.files, ARKAD_FILES_TABLE,<br/>ARKAD_FILES_BUCKET, GOLD_BUILD_ID<br/>out: releases/#lt;as_of#gt;-#lt;build_id#gt;/, latest.json"]
    export --> hook["deploy hook of branch dev<br/>secret pages-deploy-hook"]
    hook --> pages["Cloudflare Pages build<br/>in: latest.json and the archive<br/>out: public/data/"]
    pages --> site["arkadic.dev"]
```

### Daily Order

STA-717 builds the workflow `gold-daily` in `deploy/workflows/gold-daily.yaml`. Its argument is an
optional map with two keys:

- `full`: if `true`, `refresh_mirror` runs in the mode `full`. Only a person sets it. If it is
  unset or `false`, the mode is `daily`. Any other value fails the run before step 0.
- `parent_execution`: the execution ID of the `daily-run` that starts this run. Only `daily-run`
  sets it. Step 0 skips that execution.

The `build_id` is the ID of the workflow execution.

Steps 1 to 20 each run one BigQuery job in the region of the workflow, through the BigQuery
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
| 4 | `CALL gold.refresh_mirror(mode, build_id)` | `silver.unit_manifests`, `silver.candidates_all_units`, `built_units`, `build_lock` | `mirror_share_totals`, `mirror_share_counts`, `built_units`, `build_lock`, `build_runs` | 20 GB in the mode `daily`, 120 GB in the mode `full` |
| 5 | `CALL gold.build_mirror_member_labels()` | `silver.unit_manifests`, `silver.member_labels_all_units`, `mirror_standardized_facts`, `mirror_share_totals`, `mirror_share_counts` | `mirror_member_labels` | 20 GB |
| 6 | `CALL gold.build_mirror_segment_axes()` | View `silver.segment_axes` | `mirror_segment_axes` | 20 GB |
| 7 | `CALL gold.build_mirror_filing_templates()` | `silver.unit_manifests`, `silver.filing_templates_all_units` | `mirror_filing_templates` | 20 GB |
| 8 | `CALL gold.build_tickers()` | `mirror_company_tickers` | `tickers` | 5 GB |
| 9 | `CALL gold.build_companies()` | `mirror_filings`, `tickers`, `mirror_standardized_facts`, `mirror_filing_templates` | `companies` | 5 GB |
| 10 | `CALL gold.build_filings()` | `mirror_filings` | `filings` | 5 GB |
| 11 | `CALL gold.build_statement_periods()` | `mirror_standardized_facts`, `mirror_filings` | `statement_periods` | 5 GB |
| 12 | `CALL gold.build_statement_lines()` | `mirror_standardized_facts`, `mirror_filings`, `statement_periods` | `statement_lines` | 5 GB |
| 13 | `CALL gold.build_split_events()` | `mirror_share_totals`, `mirror_share_counts`, `mirror_filings` | `split_events` | 5 GB |
| 14 | `CALL gold.build_shares()` | `mirror_share_totals`, `mirror_filings`, `split_events` | `shares` | 5 GB |
| 15 | `CALL gold.build_per_share_lines()` | `statement_lines`, `split_events` | `per_share_lines` | 5 GB |
| 16 | `CALL gold.build_metrics()` | `statement_lines`, `statement_periods`, `companies` | `metrics` | 5 GB |
| 17 | `CALL gold.build_screener()` | `statement_lines`, `statement_periods`, `shares`, `companies` | `screener` | 5 GB |
| 18 | `CALL gold.build_segments()` | `mirror_standardized_facts`, `mirror_segment_axes`, `mirror_filings`, `statement_periods`, `mirror_member_labels`, `mirror_filing_templates` | `segments` | 5 GB |
| 19 | `CALL gold.build_share_counts()` | `mirror_share_counts`, `mirror_filings`, `mirror_member_labels` | `share_counts` | 5 GB |
| 20 | `CALL gold.build_files()` | `build_runs`, `companies`, `filings`, `statement_periods`, `statement_lines`, `per_share_lines`, `metrics`, `screener`, `shares`, `segments`, `share_counts`, `split_events` | `files` | 5 GB |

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
step 8 on reads only tables that an earlier step wrote.

The workflow returns a map with `build_id`, `mode`, and `steps`. `steps` holds one entry per job,
in the order of the run, with `step`, `job_id`, and `bytes_billed`. `bytes_billed` is the
`totalBytesBilled` of the job statistics, and 0 for the load job of step 1.
`deploy/tofu/tests/gold_daily.tftest.hcl` checks the order of the steps, the stop on a failed job,
the mode, and each `maximum_bytes_billed`.
"Cost" checks each `maximum_bytes_billed` against the estimate of its step.

After `gold-daily`, the workflow `daily-run` runs the job `gold-export`. It passes the `build_id` of
`gold-daily` to the job as the container environment variable `GOLD_BUILD_ID`, an override of this
run of the job. Then `daily-run` calls the deploy hook of the Pages project. If the export fails,
`daily-run` calls no hook.

## Dataset `gold`

The dataset `gold` lives in the region of silver, `europe-west6` in development. OpenTofu creates
the dataset, the tables, and the procedures. The schema of each table
is one file `deploy/tofu/bigquery/gold/<table>.json`. Each file is a JSON object with the keys
`clustering`, `description`, and `schema`. The `description` says what one row is. Each field
object has `name`, `type`, `mode`, and `description`.

No step creates or replaces a table at run time. The procedures write rows with DML only. No table
has a partition, because the largest table holds about 15 million rows.

`cik` is the CIK with ten digits as `STRING`, such as `0000320193`. Every gold table names the
company `cik`, the staging tables too. The SQL of a staging table renames the silver column
`entity_id` to `cik` and left-pads it to ten digits.

### Staging and Control Tables

| Table | Written by | Rows | Clustered by |
| ----- | ---------- | ---- | ------------ |
| `mirror_standardized_facts` | `mirror_standardized_facts.sql` | Current rows of the current units of `standardized_facts` that gold reads, with the one-year segment values of `Revenue` and `OperatingIncome`, less the values that an open `ProductTotal` finding of the current units of `findings` names | `cik`, `concept` |
| `mirror_filings` | `mirror_filings.sql` | One row per 10-K or 10-Q filing of the view `silver.filings` | `cik` |
| `mirror_share_totals` | `refresh_mirror.sql` | One total of shares outstanding per filing and date, of the candidate units in the ledger | `cik` |
| `mirror_share_counts` | `refresh_mirror.sql` | One share count per silver unit, filing, concept, place, member, and period, of the candidate units in the ledger. A filing in an instance unit and in a Notes unit has each count twice | `concept`, `cik` |
| `mirror_member_labels` | `mirror_member_labels.sql` | One label per filing, member, and role of the current units of `member_labels`, for the members of `mirror_standardized_facts`, `mirror_share_totals`, and `mirror_share_counts` | `cik` |
| `mirror_segment_axes` | `mirror_segment_axes.sql` | One row per segment axis and one row per member with a role, of the view `silver.segment_axes` | None |
| `mirror_filing_templates` | `mirror_filing_templates.sql` | One industry template per filing, and one per segment member of a filing with a template of its own, of the current units of `filing_templates` | `cik` |
| `mirror_company_tickers` | The load job of step 1 | One row: the SEC file `company_tickers.json` as text | None |
| `built_units` | `refresh_mirror.sql` | One row per candidate unit whose rows `mirror_share_totals` and `mirror_share_counts` hold | None |
| `build_lock` | `refresh_mirror.sql` | One lock row, or more after first builds that overlap | None |
| `build_runs` | `refresh_mirror.sql` | One row per run of `gold-daily` | None |

"Staging" gives the columns and the rules of each staging and control table.

### Output Tables

Each output table has one SQL file of the same name, and each is clustered by `cik`. An amount is
`BIGNUMERIC`, a ratio is `FLOAT64`. A row with a `null` value stays out of `statement_lines` and
`metrics`.

| Table | One row per | Columns | Feeds |
| ----- | ----------- | ------- | ----- |
| `tickers` | Company in the SEC file | `cik`, `tickers` (`ARRAY<STRING>`, the main ticker first), `name` (the SEC title) | `companies` |
| `companies` | Company with a 10-K or 10-Q | `cik`, `name`, `tickers`, `currency`, `fiscal_year_end_month`, `sic`, `latest_filed`, `template`, `template_rule` | `companies.json`, `company` |
| `filings` | Filing | `cik`, `accession_number`, `form`, `filed`, `period_of_report`, `fiscal_year`, `fiscal_period` | `filings` |
| `statement_periods` | Company, block, and period end | `cik`, `block` (`annual` or `quarterly`), `period_end` | `financials.*.period_ends` |
| `statement_lines` | Value of a line | `cik`, `block`, `period_end`, `concept`, `value`, `derived`, `filing_id`, `filed` | `financials.*.lines`, `financials.*.derived` |
| `split_events` | Split that a company reported | `cik`, `filing_id`, `filed`, `ratio` | `shares`, `per_share_lines`, `share_counts.splits` |
| `shares` | Balance sheet date | `cik`, `period_end`, `shares_outstanding` (`INT64`), `split_factor` (`FLOAT64`) | `shares` |
| `per_share_lines` | Split-adjusted per-share value | `cik`, `block`, `period_end`, `concept` (`EarningsPerShareBasic` or `EarningsPerShareDiluted`), `value` | The per-share lines of `financials` |
| `metrics` | Value of a metric | `cik`, `block`, `period_end`, `metric`, `value` (`FLOAT64`), `amount` (`BIGNUMERIC`) | `financials.*.metrics` |
| `screener` | Company | `cik` and each column of `screener.json` except `ticker`, `name`, `currency`, `active`, `latest_filed`, and `template` | `screener.json` |
| `segments` | Segment and fiscal year | `cik`, `axis` (`business`, `geographic`, `product`, or `subsegment`), `parent_member` (null except for a part or a product inside a business segment), `member`, `name`, `name_source` (`filed` or `rule`), `fiscal_year_end`, `revenue`, `operating_income`, `template` | `segments` |
| `share_counts` | Share count as filed | `cik`, `concept`, `kind`, `measure`, `place`, `member`, `name`, `period_start`, `period_end`, `value` (`BIGNUMERIC`), `filed` | `share_counts.counts` |
| `files` | Gold file | `path`, `cik` (null for the two list files), `kind` (`companies`, `screener`, or `company`), `schema_version`, `body` (the JSON text) | The release |

`statement_lines` holds the derived quarters and the derived subtotals with `derived` set to
`true`. The rule of [`../DESIGN.md`, "Derived Subtotals"](../DESIGN.md#derived-subtotals) applies
to every company, in each block and period where `GrossProfit` or `OperatingExpenses` has no
value. It fills both lines of Amazon, Meta, and Alphabet, and `OperatingExpenses` of Microsoft.
`statement_lines.filed` is the filing date of the value. `per_share_lines` uses it to apply each
split filed after the value. A row of `metrics` sets exactly one of `value` and `amount`. An amount
metric, such as `free_cash_flow`, sets `amount`. `files.sql` takes the per-share lines from
`per_share_lines`, not from `statement_lines`.

## Staging

Six SQL files write the staging tables: `mirror_standardized_facts.sql`, `mirror_filings.sql`,
`refresh_mirror.sql`, `mirror_member_labels.sql`, `mirror_segment_axes.sql`, and
`mirror_filing_templates.sql`. All but `refresh_mirror.sql` read every current unit of their silver
dataset each day. `refresh_mirror.sql` reads only the changed candidate units, through the ledger.

### Full Reads of the Current Units

`build_mirror_standardized_facts` reads every current unit of `standardized_facts` each day, and
`build_mirror_filings` reads the view `silver.filings` in full.
`build_mirror_standardized_facts` also reads 11 columns of the current series units of `findings`,
to drop the values that an open `ProductTotal` finding names. Each procedure replaces all rows of its table with `TRUNCATE TABLE` and
`INSERT`, as "The SQL" says.

A view returns the rows of the current units only, but a large query on it can bill the files of
the replaced units too. So `build_mirror_standardized_facts`, `build_mirror_member_labels`, and
`build_mirror_filing_templates` read the external tables of all units, such as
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
- It has no `scope`.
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
are 10-K, 10-Q, 10-KT, 10-QT, and the amendment `/A` of each. `sic` is the industry code of silver
if its scheme is `sic`. The column `tickers` keeps the symbols of silver in their order, but no
output table reads it. The tickers of the files come from the SEC file,
as "Tickers" says.

### Labels of Members

`build_mirror_member_labels` reads every current unit of `member_labels` each day, after
`refresh_mirror`. It keeps the rows with the role `label` or `terseLabel` whose filing and member a
fact of `mirror_standardized_facts`, a class of `mirror_share_totals`, or a row of
`mirror_share_counts` names. So the table holds the labels of the segment members, of the classes of
stock, and of the components of equity.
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

### The Ledger of Candidate Units

A daily read of the full view `candidates` costs more than the read of the units that changed.
`refresh_mirror` reads only the candidate units that changed since the last run. The ledger
`built_units` holds the units that `mirror_share_totals` and `mirror_share_counts` hold.

`mirror_share_totals` has the columns `filing_id`, `cik`, `period_end`, `value`, `rule`,
`input_members`, `filed`, `accepted`, `source`, `unit_key`, and `classes`. A candidate of silver enters the
table if its concept is `SharesOutstanding` at an instant (`quarters` 0 and no `period_start`), with no
dimensions and no scope: the total of shares of a filing and date ([ADR 0128](../../docs/adr/0128-share-total-as-a-standardized-fact.md),
Amendment 1). `value` is null for a blocked total. `input_members` holds the axis and member pairs
of the inputs of the candidate, in the order of the inputs and of their dimensions. It keeps the shape of silver: a repeated record
`item` with `axis` and `member`
([ADR 0102](../../docs/adr/0102-silver-list-columns-keep-the-item-field.md)).

`classes` holds the count of each class of stock that silver gives for the filing and date of the
total: the candidates of `SharesOutstanding` of a class rule `core/share-total/class@<version>`,
with one pair ([ADR 0128](../../docs/adr/0128-share-total-as-a-standardized-fact.md), Amendment
2). A class enters the row of the total with the same filing, entity, date, unit, `source`, and
`unit_key`. Each entry holds `axis`, `member`, and `value`, sorted by axis and member. `value` is
null for a blocked class. A class without a total of its filing and date does not enter. A total
without a class holds an empty list. The class candidates sit in the same candidate units as the
totals.

`mirror_share_counts` holds one row per candidate of a share-count concept, as filed
([ADR 0144](../../docs/adr/0144-one-concept-per-filed-share-count.md)). It has the columns
`filing_id`, `cik`, `concept`, `kind`, `measure`, `place`, `axis`, `member`, `period_start`,
`period_end`, `value`, `rule`, `filed`, `accepted`, `source`, and `unit_key`:

- **`kind` and `measure`** come from one list in `refresh_mirror.sql`, which names each standard
  concept of a share count. The test `gold/tests/it/share_count_list.rs` compares the list with
  `ShareCountConcept`. `xbrl` is a dev-dependency of `gold`, so a change to either list runs the test,
  and a change to the code of `xbrl` builds no new `gold-export`
  ([ADR 0141, Amendment 1](../../docs/adr/0141-one-image-key-per-crate.md#amendment-1-the-key-leaves-out-dev-dependencies)).
- **`place`** is `company` for a candidate without dimensions, if its rule is no
  `core/share-total/` rule. Such a rule gives a sum of classes or the count of a component, so its
  candidate enters only `mirror_share_totals`. Silver gives no `component` candidate of
  `SharesOutstanding` until STA-896. So if a filing gives these shares only on the component of
  common stock, the count is in `mirror_share_totals` and in no row of this table. A candidate with one pair is a
  `class` if its rule is `core/share-total/class@<version>`, and a `component` if its rule is
  `core/share-total/component@<version>`. Any other candidate stays out.
- **`value`** is null for a blocked count. A count without a total of its filing and date enters too.
- **`period_start`** is null for a balance. It is also null for the few flows whose start the source
  does not give.

Both tables take their rows from one read of the same units, so one ledger covers both. A daily run
fills `mirror_share_counts` only for the units that changed. A run in the mode `full` fills it for
every unit. So the table misses the units that the ledger already holds when the table is new, until
a run in the mode `full`. Until then, `split_events` finds the older splits only from the totals,
class sums included.

`built_units` has the columns `dataset`, `source`, `unit_kind`, `unit_key`, `execution_id`,
`written_at`, `build_id`, and `built_at`. Its key is all columns but `build_id` and `built_at`.

`refresh_mirror` first copies the ledger into a temporary table, the snapshot. Then it compares the
candidate units of `silver.unit_manifests` with the snapshot:

1. **Insert set.** A current candidate unit with no ledger row of the same `dataset`, `source`,
   `unit_kind`, `unit_key`, `execution_id`, and `written_at`. A new filing day, a new Notes file,
   and a retry that replaces a unit land here.
2. **Delete set.** A ledger row with no current unit. A replaced unit lands here.
3. **Guard.** In the mode `daily`, if the Parquet files of the insert set hold more than 2 GB,
   `refresh_mirror` raises an error before it reads a candidate. It changes nothing. The files
   of a unit list their bytes in `unit_manifests`. A person starts the mode `full` for a larger
   read.
4. **Read.** Read the rows of the insert set into a temporary table, before the transaction.
5. **Delete.** In the transaction, delete the rows of `mirror_share_totals` and of
   `mirror_share_counts` whose `source` and `unit_key` belong to the delete set or the insert set. A
   replaced unit keeps its `unit_key`, so its old version is in the delete set and its new version is
   in the insert set. Each `DELETE` bills the size of its whole table, as "Cost" says. If both sets
   are empty, the mode `daily` skips the `DELETE` statements and the `INSERT` statements of step 6.
6. **Insert.** Insert the rows of the temporary table into both tables.
7. **Ledger.** Delete the ledger rows of the delete set. Insert the rows of the insert set with the
   `build_id`.
8. **Run.** Insert the row of `build_runs`.

In the mode `full`, `refresh_mirror` empties `mirror_share_totals`, `mirror_share_counts`, and the ledger, and every current
candidate unit is in the insert set. The guard does not apply. Only a person starts the mode `full`,
with the argument `full: true` of `gold-daily`. A run with an empty ledger puts every candidate
unit in the insert set: about 0.7 GB of files on 2026-12-16, under the guard of 2 GB, so the mode
`daily` can build it.

`refresh_mirror` raises an error if `mode` is not `daily` or `full`, or if `build_id` is empty.
Each test case of `gold/tests/cases/refresh_mirror/` names the step it checks in its
`description`.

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
2026-12-04). A failed transaction leaves both tables of shares, the ledger, and `build_runs` as the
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

Each `source` has its own variable of keys. The read also filters on `_FILE_NAME`, with the files
that `unit_manifests` lists for the units of the insert set. A folder also holds the files of a
replaced version and of a failed attempt of its unit, and this filter skips them. A manifest lists
the path of a file below the bucket, and `_FILE_NAME` starts with `gs://<bucket>/`. The SQL knows
only `${gold}` and `${silver}`, not the bucket, so the filter drops the bucket from `_FILE_NAME`.

One `SET` statement fills all variables of the script, because each statement bills at least 10 MB
for each table it reads.

The sizes of the candidate units, from `silver.unit_manifests` on 2026-12-16: 35 filing days of 0.02
GB in all, at most 2 MB each, and 80 Notes units of 0.66 GB in all, at most 12 MB each. A read
bills at least 10 MB per table, so the read of a filing day bills 10 MB, and the read of a Notes
unit about 12 MB.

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
among the current units of `standardized_facts`, `candidates`, and `filings` in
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

  The procedures of `mirror_standardized_facts`, `mirror_member_labels`, and
  `mirror_filing_templates` first declare the two variables of "Full Reads of the Current Units".
  The procedures of `mirror_member_labels`, `mirror_segment_axes`, and `mirror_filing_templates` wrap
  the `INSERT` in a block that catches one error, as "Labels of Members" says.

- `refresh_mirror.sql` is a script. It is the body of the procedure
  `gold.refresh_mirror(mode STRING, build_id STRING)`.
- Only `mirror_standardized_facts.sql`, `mirror_filings.sql`, `refresh_mirror.sql`,
  `mirror_member_labels.sql`, `mirror_segment_axes.sql`, and `mirror_filing_templates.sql` read `${silver}`. Every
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
computes no value. Each row holds the path and the JSON text of one file.

The job reads three environment variables:

- `ARKAD_FILES_TABLE`: the table `gold.files`, as `project.dataset.table`.
- `ARKAD_FILES_BUCKET`: the bucket of the releases.
- `GOLD_BUILD_ID`: the build ID, which `daily-run` sets as a run override.

The job names the release `<as_of>-<build_id>`. It reads `as_of` from the body of `companies.json`.

The job runs these checks on each file, in this order. One failed check fails the job, and the
error names the file and the check:

1. `kind`: the kind of the row is `companies`, `screener`, or `company`.
2. `path`: the path fits the kind, with a CIK of 10 digits for a company file.
3. `unique_path`: no other row has the same path.
4. `json`: the body is JSON text.
5. `schema`: the body passes its JSON Schema of `gold/contract/`. The binary compiles the schemas
   in.
6. `table_lengths`: all arrays of each table of the body have the same length.
7. `segment_years`: each date of `segments.fiscal_year_ends` is a date of
   `financials.annual.period_ends`.
8. `schema_version`: the schema version of the row is the `schema_version` of the body.
9. `body_cik`: the body of a company file names the CIK of its path.

After the last page, the check `company_listing` runs: each company of `companies.json` has a
company file, and `companies.json` lists each company file once.

## Bucket and Paths

The job writes the release to the bucket `<project>-gold-files`, `arkad-dev-516509-gold-files` in
development. The bucket grants `roles/storage.objectViewer` to `allUsers`, so anyone can read it.

| Path | Content |
| ---- | ------- |
| `releases/<as_of>-<build_id>/gold.tar.gz` | All files, at the paths that the frontend serves |
| `releases/<as_of>-<build_id>/manifest.json` | `schema_versions`, `as_of`, `build_id`, the path of the archive, its `sha256`, and its count of `files` |
| `latest.json` | The pointer to the current release, with the fields of the manifest and `Cache-Control: no-store` |

The job writes `latest.json` last. If a check fails, the job writes no pointer, so `latest.json`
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
   `/data/screener.json`, and `/data/companies/<cik>.json`.

The script picks its source by the branch that Pages builds, from `CF_PAGES_BRANCH`:

| Branch | Source | On a failed download or check |
| ------ | ------ | ----------------------------- |
| `main` and `dev` | The bucket of development | The build fails, and Pages keeps the last good deployment |
| A preview branch | The bucket of development | The script copies the fixtures of the frontend |

`main` reads the bucket of development until production has a release
([ADR 0109](../../docs/adr/0109-gold-files-fetched-by-the-pages-build.md), Amendment 2). The daily
run starts no build of `main`, so the data of `main` has the date of the last build of `main`.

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
contract checks this length. `segments.sql` joins `mirror_member_labels` on `filing_id` and
`member`.

A member that gets its name from a filed label has `name_source` `filed`. A member that gets its
name by the rule has `name_source` `rule`. The query
`SELECT DISTINCT cik, member, name FROM gold.segments WHERE name_source = 'rule'` lists these
members.

## Coverage

The files cover every company with a 10-K or 10-Q in silver, as
[`../DESIGN.md`, "Coverage"](../DESIGN.md#coverage) says
([ADR 0110](../../docs/adr/0110-gold-files-cover-every-10-k-and-10-q-filer.md)).

- On 2026-12-04, silver in development holds 15,298 such companies. Their first filing is from
  2009-04-15.
- A Pages deployment holds at most 20,000 files. The frontend adds its own files to the company
  files and the two list files.

## Cost

BigQuery bills nothing for the first 1 TiB (1,100 GB) of queries each month
([BigQuery pricing](https://cloud.google.com/bigquery/pricing), accessed 2026-12-04). Above it, a
query in `europe-west6` costs US$8.75 per TiB
([ADR 0106](../../docs/adr/0106-gold-in-bigquery-served-as-static-files.md)). Each statement that
reads a table bills at least 10 MB. `TRUNCATE TABLE` is a metadata operation and bills 0 bytes
([TRUNCATE TABLE statement](https://cloud.google.com/bigquery/docs/reference/standard-sql/dml-syntax#truncate_table_statement),
accessed 2026-12-04). A `DELETE` bills the size of the whole table.

The sizes of the gold tables in development, from `gold.__TABLES__` on 2026-12-09:

| Table | Rows | Size |
| ----- | ---- | ---- |
| `mirror_standardized_facts` | 14,785,382 | 2.38 GB |
| `statement_lines` | 12,071,333 | 1.41 GB |
| `files` | 15,301 | 0.25 GB |
| `metrics` | 2,001,431 | 0.13 GB |
| `mirror_filings` | 416,618 | 0.06 GB |
| `per_share_lines` | 524,617 | 0.05 GB |
| `mirror_member_labels` | 468,389 | 0.04 GB |
| Each other table | Less than 420,000 | Less than 0.03 GB |

`mirror_standardized_facts` also holds the one-year `Revenue` and `OperatingIncome` values with
dimensions: about 1 million rows, about 0.2 GB more. This is an estimate from 14,991 rows in 1 of 64
buckets ([ADR 0113](../../docs/adr/0113-gold-reads-standardized-values-from-silver.md)).
`mirror_share_totals` holds one row per filing, date, and unit. The share facts of the as-is units
with zero or one dimension gave 904,248 such rows on 2026-12-16, so the table
holds about 0.9 million rows of about 150 bytes, about 0.14 GB. This is an estimate.
The size of `mirror_share_counts` is not measured: silver holds every share count only after its next
full replay.

Each `build_<table>` step bills the read of its input tables. The table below gives the bytes of
each step in the mode `daily`, from the workflow result of the run `cf65a3ca` on 2026-12-08. The run
`da9b9812` on 2026-12-07 billed the same bytes in each step. The rows of steps 2, 3, and 5
name a later date. Each value is rounded.

| Step | Bytes billed per day | Basis | `maximum_bytes_billed` |
| ---- | -------------------- | ----- | ---------------------- |
| 0. List of the executions | 0 | A call of the Workflows API runs no query | None |
| 1. Load of the tickers | 0 | Measured | None |
| 2. `build_mirror_standardized_facts` | 5.94 GB | Measured on 2026-12-22, with the body of the procedure on a temp table. The read of 11 columns of `findings`, for all kinds, is part of it. BigQuery bills the columns of every row, so the cost grows with all findings, not with the product totals | 20 GB |
| 3. `build_mirror_filings` | 0.34 GB | Measured on 2026-12-22, with the `SELECT` alone | 20 GB |
| 4. `refresh_mirror`, mode `daily` | 0.15 GB on a day without a changed unit. About 0.3 GB on a day with one | 0.15 GB measured on a day without a changed unit. A changed unit adds the `DELETE` of step 5 of "The Ledger of Candidate Units", the size of `mirror_share_totals`, an estimated 0.14 GB, the size of `mirror_share_counts`, and the read of the changed units: 10 MB for a filing day, about 12 MB for a Notes unit. Not measured | 20 GB |
| 5. `build_mirror_member_labels` | 3.10 GB | Measured on 2026-12-22, with the body of the procedure on a temp table. The table `mirror_share_counts` was empty, so the read of its `filing_id` and `member` is not in the number | 20 GB |
| 6. `build_mirror_segment_axes` | 0.01 GB | The view `silver.segment_axes` held 12 rows of `us-gaap/2026` in dev on 2026-12-09, under the minimum of 10 MB. Not measured | 20 GB |
| 7. `build_mirror_filing_templates` | About 0.1 GB | Six short columns and the path columns of at most one row per filing and source. Not measured | 20 GB |
| 8. `build_tickers` | 0.02 GB | Measured | 5 GB |
| 9. `build_companies` | 1.18 GB | Measured without `mirror_filing_templates`. The segment rows and the column `dimensions` add an estimated 0.1 GB | 5 GB |
| 10. `build_filings` | 0.05 GB | Measured | 5 GB |
| 11. `build_statement_periods` | 1.26 GB | Measured. The segment rows and the column `dimensions` add an estimated 0.1 GB | 5 GB |
| 12. `build_statement_lines` | 2.39 GB | Measured. The segment rows add an estimated 0.2 GB | 5 GB |
| 13. `build_split_events` | About 0.15 GB, plus `mirror_share_counts` | It reads `mirror_share_totals` and `mirror_filings`: 0.15 GB by a dry run on 2026-12-22. It also reads the rows of `SharesOutstanding` of `mirror_share_counts`, not measured | 5 GB |
| 14. `build_shares` | About 0.15 GB | As step 13. Not measured | 5 GB |
| 15. `build_per_share_lines` | 1.08 GB | Measured | 5 GB |
| 16. `build_metrics` | 1.00 GB | Measured without `companies` | 5 GB |
| 17. `build_screener` | 1.01 GB | Measured | 5 GB |
| 18. `build_segments` | About 1.6 GB | Seven columns of all rows of `mirror_standardized_facts`: about 15 million rows of about 100 bytes, 1.5 GB. `mirror_segment_axes`, six columns of `mirror_filings`, `statement_periods`, `mirror_member_labels`, and `mirror_filing_templates`: about 0.1 GB. Not measured. | 5 GB |
| 19. `build_share_counts` | About 0.1 GB, plus `mirror_share_counts` | `mirror_filings` and `mirror_member_labels` hold 0.1 GB. `mirror_share_counts` is not measured: about 3 GB, for 17 concepts with about 0.9 million rows each, as in `mirror_share_totals`, and about 200 bytes per row. Classes and components add rows. Most concepts have fewer rows | 5 GB |
| 20. `build_files` | 1.24 GB, plus `share_counts` | Measured without `share_counts`, which holds about 1 GB by an estimate | 5 GB |
| `gold-export` | 0 | `tabledata.list` runs no query | None |

Each measured step stays under its cap. Of these, step 12 has the least room: it bills about 2.6 GB, under a cap of 5 GB.
Steps 13 and 19 also read `mirror_share_counts`, and step 20 `share_counts`. No run has filled these for every unit. Check their
`bytes_billed` after the first run in the mode `full` that follows the full silver replay. In the
mode `full`, `refresh_mirror` reads every current candidate unit: the columns it selects of about
0.7 GB of files, so at most about 1 GB. Not measured. If a step passes its cap, BigQuery cancels the
step, and the run fails.

The measured runs billed 22.5 GB on a day without a changed unit, and about 23 GB on a day with
one. The segment values of `mirror_standardized_facts` add an estimated 1.8 GB a day, in steps 5,
6, 9, 11, 12, and 18. So a daily run
bills about 24 GB to 25 GB. Then 30 daily runs bill at most
about 750 GB, 68% of the free tier of 1,100 GB. The other work in
development keeps about 400 GB of each month.

These totals leave out the share counts as filed. After the first run in the mode `full` that follows
the full silver replay, step 19 adds about 3 GB a day, and step 20 about 1 GB. On a day with a changed
unit, the `DELETE` of step 4 adds about 3 GB more. Then 30 daily runs bill about 870 GB to 960 GB,
79% to 87% of the free tier. With the other work, each month passes the free tier by about 170 GB to
260 GB, which costs about US$1.40 to US$2.10. By an estimate, steps 5 and 13 add less than 1 GB a day.
[ADR 0108](../../docs/adr/0108-gold-build-runs-one-sql-procedure-per-table.md) is open again if a
daily build bills more than about 30 GB, or a month more than about 900 GB. So measure steps 4, 5,
13, 19, and 20 after that run.

December leaves little headroom. Two runs in the mode `full` billed 104.7 GB and 107.8 GB. All runs
of `gold-daily` up to 2026-12-08 billed 297 GB. With a daily run each day to 2026-12-31, the runs of
December bill about 810 GB at the measured rate, and about 860 GB with the segment values. On
2026-12-04, other work in development used about 600 GB of December. December then reaches about
1,400 GB to 1,450 GB, about 300 GB to 350 GB over the free tier. That costs about US$2.40 to
US$2.80, plus the cost of each other query of December. One more run in the mode `full` in
December, on top of the daily runs, brings the runs of December past 900 GB, the bound at which ADR 0108 reopens.

The staging and output tables take about 4.9 GB of the 10 GiB of free storage, plus an estimated
0.2 GB of segment values in `mirror_standardized_facts`. After the first run in the mode `full` that
follows the full silver replay, `mirror_share_counts` adds about 3 GB, `share_counts` about 1 GB, and
`files` about 0.3 GB. None of them is measured.

## Access

STA-708 creates the service accounts and their roles.

| Principal | Roles | Why |
| --------- | ----- | --- |
| `gold-build` | `roles/bigquery.dataEditor` on `gold`, `roles/bigquery.dataViewer` on `silver`, `roles/bigquery.jobUser` on the project | Runs the workflow `gold-daily` and its procedures |
| `gold-build` | `roles/workflows.viewer` on the project | Lists the executions of `gold-daily` and `daily-run` in step 0 |
| `gold-build` | `roles/storage.objectViewer` on the datasets bucket, and on the raw bucket under `sec/company_tickers/` | Reads the external tables of silver and the tickers file |
| `gold-export` | `roles/bigquery.dataViewer` on `gold`, `roles/storage.objectAdmin` on `<project>-gold-files` | Reads `gold.files` and writes the release |
| The runtime of `daily-run` | Runs `gold-daily` and the job `gold-export`, reads the secret `pages-deploy-hook` | Starts the steps and calls the deploy hook |
| Each entry of `agent_members` | `roles/bigquery.dataViewer` on `gold` | Reads gold, as it reads silver |

## Open Points

- **SQL tests in CI.** CI runs no BigQuery query, so no CI job runs the SQL tests. How CI tests the
  SQL is a fog item of the project.
- **Alerts.** A failed step fails the run `daily-run`. No alert on a failed run exists, so a person
  sees it only in the list of executions.
- **Prices.** Silver holds no price, so `screener.json` holds no ratio that needs one.
- **Cost of a changed unit.** No measured daily run had a changed candidate unit. The bytes of
  `refresh_mirror` on such a day are an estimate.
- **Limit of a script.** Each `CALL` sets `maximum_bytes_billed`. STA-717 checks whether BigQuery
  applies it to the whole script or to each statement.
- **Production.** The deploy hook belongs to the branch `dev`. Production has no release and no
  hook.
