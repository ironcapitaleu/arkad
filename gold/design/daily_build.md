# Daily Build and Export of Gold

This document describes how gold is built in BigQuery and how its files reach the frontend each
day. [`../DESIGN.md`](../DESIGN.md) defines the files and every value in them. This document
defines the tables, the SQL, the steps of the daily run, and the checks before a deploy.

Four ADRs hold the decisions behind this design:

- [ADR 0106](../../docs/adr/0106-gold-in-bigquery-served-as-static-files.md): gold lives in
  native BigQuery tables and reaches the frontend as static files.
- [ADR 0108](../../docs/adr/0108-gold-build-from-a-mirror-of-changed-silver-units.md): SQL
  procedures build gold from a mirror of the changed silver units, and the SQL tests run in
  BigQuery.
- [ADR 0109](../../docs/adr/0109-gold-files-fetched-by-the-pages-build.md): the export job
  publishes one archive, and the Pages build of the frontend fetches it.
- [ADR 0110](../../docs/adr/0110-gold-files-cover-active-filers.md): the files cover each company
  with a 10-K or 10-Q in the last 24 months.

## Terms

- **Unit**: one row of the view `silver.unit_manifests`. It names a dataset, a `unit_key`, and its
  Parquet files. `sec/design/pipeline/silver_writer_and_jobs.md` defines it.
- **Mirror**: the native tables of the dataset `gold` that hold copies of the silver rows that gold
  reads. Their names start with `mirror_`.
- **Ledger**: the table `gold.built_units`. It lists each unit whose rows the mirror holds.
- **Affected company**: a company with a mirror row that a build inserted or deleted.
- **Release**: one archive of all gold files of one build, with a manifest.

## The Daily Path

Cloud Scheduler starts the workflow `daily-run` at 07:13 UTC. After `silver-daily`, it calls the
workflow `gold-daily`. A failed step fails the run, and no later step starts.

```mermaid
flowchart TD
    sched["Cloud Scheduler 07:13 UTC"] --> daily["workflow daily-run"]
    daily --> filings["job daily-filings"]
    filings --> silver["workflow silver-daily"]
    silver --> gold["workflow gold-daily"]

    subgraph golddaily ["gold-daily"]
        build["CALL gold.build('daily', build_id)"] --> extract["BigQuery extract jobs:<br/>gold tables to Parquet"]
        extract --> export["job gold-export:<br/>files, schema checks, archive"]
        export --> release["write release and manifest.json<br/>to the bucket gold-files"]
        release --> deploy["Pages API: new deployment<br/>of the frontend branch"]
    end

    gold --> build
    um[("silver.unit_manifests")] --> build
    ext[("silver external tables")] -- "rows of changed units" --> build
    deploy --> pages["Cloudflare Pages build:<br/>fetches manifest.json and the archive"]
    pages --> site["arkadic.dev or arkadic.com"]
```

1. **Build.** The step calls the procedure `gold.build` with the mode `daily` and the ID of the
   workflow execution as `build_id`. The procedure refreshes the mirror from the changed units and
   rebuilds the output tables of each affected company, in one transaction.
2. **Extract.** One BigQuery extract job per output table writes Parquet files to
   `gs://<project>-gold/extracts/<build_id>/<table>/`. An extract job bills nothing.
3. **Export.** The Cloud Run job `gold-export` reads the Parquet files and writes the three kinds
   of file. It checks each file, packs all files into one archive, and writes the release. One
   failed check fails the job, and it writes no release.
4. **Deploy.** The workflow asks the Cloudflare Pages API for a new deployment of the frontend
   branch of the environment: `dev` in development, `main` in production. The Pages build fetches
   the release that `manifest.json` names.

A person starts a full rebuild with the argument `{"mode": "full"}` of `gold-daily`. Then
`gold.build` empties the mirror and the ledger, reads every current unit, and rebuilds every
company. The later steps run as in a daily run.

## Dataset `gold`

The dataset `gold` lives in the region of silver, `europe-west6` in development. OpenTofu creates
the dataset, the tables, and their schemas in `deploy/tofu/`. The schemas live next to the silver
schemas, in `deploy/tofu/bigquery/gold/<table>.json`. No step creates or replaces a table at run
time. The procedures write rows with DML only.

Every table is a native table. No table has a partition, because the largest table holds about 15
million rows. Each output table is clustered by `cik`, so a build that touches 100 companies reads
a small part of it.

### Mirror Tables

Each mirror table holds the rows of one silver dataset that gold reads, for the current units
only. Each row keeps the `unit_key` of its unit, and `source` where the silver dataset has one. A
mirror row is a copy. Within the current units, the procedures choose the current row of a key,
as the silver view `segments` does for `standardized_facts`.

| Table | Rows from silver | Filter | Columns | Clustered by |
| ----- | ---------------- | ------ | ------- | ------------ |
| `mirror_standardized_facts` | `standardized_facts_all_units` | No dimension, no `scope`, `period_end` on or after 2014-01-01 | `entity_id`, `concept`, `period_start`, `period_end`, `quarters`, `unit`, `value`, `rule`, `restated`, `change`, `computed_at`, `loaded_at`, `unit_key` | `entity_id`, `concept` |
| `mirror_as_is_facts` | `as_is_facts_all_units` | `CommonStockSharesOutstanding` with any dimensions, or a segment fact: `quarters` 4, one of the four segment concepts of `../DESIGN.md`, and a dimension on the axis `BusinessSegments` or `Geographical` | `filing_id`, `entity_id`, `concept_name`, `period_start`, `period_end`, `quarters`, `unit`, `dimensions`, `value_numeric`, `copy_rank`, `filed`, `accepted`, `source`, `unit_key` | `entity_id`, `concept_name` |
| `mirror_filings` | `filings_all_units` | `form` is a 10-K or a 10-Q, a transition report, or an amendment of one | `filing_id`, `entity_id`, `form`, `is_amendment`, `filed`, `accepted`, `period_of_report`, `fiscal_year`, `fiscal_period`, `company_name`, `industry_code`, `fiscal_year_end_month`, `tickers`, `source`, `unit_key` | `entity_id` |
| `mirror_company_tickers` | `company_tickers_all_units` | The unit of the latest fetch only | `entity_id`, `ticker`, `exchange`, `position`, `fetched_at`, `unit_key` | `entity_id` |

`dimensions` keeps the shape of silver: an array of `item` records with `axis` and `member`
([ADR 0102](../../docs/adr/0102-silver-list-columns-keep-the-item-field.md)). The silver dataset
`company_tickers` does not exist yet. "Sources" names it, and the mirror reads it once it exists.

`mirror_company_tickers` differs from the other mirror tables. Each fetch is a new unit, and the
older fetches stay current in `unit_manifests`. So `refresh_mirror` replaces the whole table when a
newer fetch exists, and a fetch adds no affected company. `build_companies` writes the tickers of
every company on each run, from this table.

### Control Tables

| Table | One row per | Columns | Key |
| ----- | ----------- | ------- | --- |
| `built_units` | Unit whose rows the mirror holds | `dataset`, `source`, `unit_kind`, `unit_key`, `execution_id`, `written_at`, `computed_at`, `build_id`, `built_at` | `dataset`, `source`, `unit_kind`, `unit_key`, `execution_id`, `written_at` |
| `build_lock` | The table: one row, or more after first builds that overlap | `build_id`, `locked_at` | None |
| `build_runs` | Run of `gold.build` | `build_id`, `mode`, `started_at`, `finished_at`, `inserted_units`, `deleted_units`, `affected_companies`, `as_of` | `build_id` |

`as_of` is the date of the latest `written_at` among the units of the ledger after the build. The
export writes it into each file.

### Output Tables

The output tables hold the values of the files, one row per value. Each value type follows the
silver column it comes from: an amount is `BIGNUMERIC`, a ratio is `FLOAT64`.

| Table | One row per | Columns | Key | Feeds |
| ----- | ----------- | ------- | --- | ----- |
| `companies` | Company | `cik`, `name`, `tickers` (`ARRAY<STRING>`, the main ticker first), `currency`, `fiscal_year_end_month`, `sic`, `latest_filed` | `cik` | `companies.json`, `company` |
| `statement_periods` | Company, block, and period end | `cik`, `block` (`annual` or `quarterly`), `period_end` | `cik`, `block`, `period_end` | `financials.*.period_ends` |
| `statement_lines` | Value of a line | `cik`, `block`, `period_end`, `concept`, `value`, `derived` | `cik`, `block`, `period_end`, `concept` | `financials.*.lines`, `financials.*.derived` |
| `metrics` | Value of a metric | `cik`, `block`, `period_end`, `metric`, `value` | `cik`, `block`, `period_end`, `metric` | `financials.*.metrics` |
| `shares` | Balance sheet date | `cik`, `period_end`, `shares_outstanding` (`INT64`), `split_factor` (`FLOAT64`) | `cik`, `period_end` | `shares` |
| `split_events` | Split that a company reported | `cik`, `filing_id`, `filed`, `ratio` | `cik`, `filing_id` | The per-share values of `statement_lines` |
| `segments` | Segment and fiscal year | `cik`, `axis` (`business` or `geographic`), `member`, `name`, `name_source` (`mapping` or `rule`), `fiscal_year_end`, `revenue`, `operating_income` | `cik`, `axis`, `member`, `fiscal_year_end` | `segments` |
| `filings` | Filing | `cik`, `accession_number`, `form`, `filed`, `period_of_report`, `fiscal_year`, `fiscal_period` | `cik`, `accession_number` | `filings` |
| `screener` | Company | `cik` and each column of `screener.json` except `ticker` | `cik` | `screener.json` |

All output tables are clustered by `cik`. A row with a `null` value stays out of `statement_lines`
and `metrics`. The export writes `null` for each period without a row.

The view `segment_labels` holds the segment-label mapping. OpenTofu writes its query from
`gold/segment_labels.csv`, so a change to the mapping deploys through CD. "Segment Labels"
describes it.

### Access

| Principal | Role on `gold` | Why |
| --------- | -------------- | --- |
| `gold-build` | `roles/bigquery.dataEditor` | Runs the procedures and the extract jobs |
| Each entry of `agent_members` | `roles/bigquery.dataViewer` | Reads gold, as it reads silver |

`gold-build` is the service account of the workflow `gold-daily`. It also needs
`roles/bigquery.dataViewer` on `silver`, `roles/storage.objectViewer` on the datasets bucket for
the external tables, and `roles/bigquery.jobUser` on the project.

## The SQL

The SQL lives in `gold/sql/`, one file per procedure. OpenTofu creates each procedure as a
`google_bigquery_routine` in the dataset `gold`. It renders the file with `templatefile`. A file
uses only the plain variables `${gold}` and `${silver}`, the full names of the two datasets. So
`envsubst` renders the same file for a test.

| Procedure | Does |
| --------- | ---- |
| `build(mode, build_id)` | Computes the insert and delete sets and applies the guard. Then it reads the rows of the insert set into a temporary table. Then, in one transaction, it runs the steps below and writes `build_runs` |
| `refresh_mirror()` | Takes the sets and the temporary table of `build`. Deletes and inserts the mirror rows, writes the ledger, and fills the temporary table `affected_companies` |
| `build_statements()` | Writes `statement_periods` and `statement_lines` |
| `build_shares()` | Writes `shares` and `split_events` |
| `build_metrics()` | Writes `metrics`, the split-adjusted per-share values, and `screener` |
| `build_segments()` | Writes `segments` |
| `build_companies()` | Writes `companies` and `filings` |

Each `build_*` procedure deletes the rows of the affected companies from its tables, then inserts
their new rows. Each `build_*` procedure reads only the mirror and the output tables written before
it. The order of the list is the order of the calls. `build_companies` also writes `tickers` of
every company, as "Mirror Tables" says. `screener` holds no ticker. The export takes the `ticker`
column of `screener.json` from `companies.tickers`.

BigQuery runs a multi-statement transaction over DML on native tables
([Multi-statement transactions](https://cloud.google.com/bigquery/docs/transactions), accessed
2026-12-04). So a failed build leaves the mirror, the ledger, and the output tables as the last
good build wrote them.

### Tests

The SQL tests run in BigQuery in development, not in an emulator.

- Each test case is a folder in `gold/sql/tests/`. It holds the input rows of each silver unit as
  newline-delimited JSON, the call, and the expected rows of each output table.
- A runner creates a dataset `gold_test_<run>` with a default table expiration of one day. It
  renders the schemas and the procedures into it.
- The runner writes the inputs as Parquet files under `gs://<project>-gold/tests/<run>/`, in the
  Hive layout of silver. It creates the `*_all_units` external tables and the view
  `unit_manifests` over them, as `deploy/tofu/` does for silver. So a test reads files the way the
  daily build does. Creating an external table bills nothing.
- The runner runs the call and compares each output table with the expected rows. It also fails if
  a file of `gold/sql/` holds the text `STRUCT(`, the filter form that reads every unit.
- CI runs the suite on each pull request that changes `gold/sql/` or the gold schemas, as the
  service account `gold-tester`. It can create datasets with the prefix `gold_test_` and run jobs.
  It can write objects in the bucket `<project>-gold` under an IAM condition
  `resource.name.startsWith("projects/_/buckets/<project>-gold/objects/tests/")`, so it cannot
  change `extracts/`. It cannot read `silver` or `gold`.
- Each query bills at least 10 MB. A suite of 50 statements bills about
  0.5 GB.

## Changed Units

`build` compares the view `silver.unit_manifests` with the ledger. It reads the units of
the datasets `standardized_facts`, `as_is_facts`, `filings`, and `company_tickers`.

1. **Insert set.** A current unit with no ledger row of the same `dataset`, `source`, `unit_kind`,
   `unit_key`, `execution_id`, and `written_at`. A new filing day, a new Notes file, a series delta,
   and a retry that replaces a unit all land here.
2. **Delete set.** A ledger row with no current unit. A replaced unit and each unit of an older
   series base land here.
3. **Guard.** If the Parquet files of the insert set hold more than 2 GB, and the mode is
   `daily`, `build` raises an error before it reads a row of silver, and changes nothing. The
   files of a unit list their bytes in `unit_manifests`. A full read of silver needs a person to start the mode `full`.
4. **Delete.** Delete the mirror rows whose `source` and `unit_key` belong to the delete set. A
   replaced unit keeps its `unit_key`, so its old version is in the delete set and its new version
   is in the insert set.
5. **Insert.** Insert the rows of the insert set. After the guard and before the transaction,
   `build` reads them from the `*_all_units` external tables, with the filters of "Mirror Tables",
   into a temporary table. So the transaction holds DML on native tables only.
6. **Affected companies.** Collect the `entity_id` of each row that step 4 deleted or step 5
   inserted.
7. **Ledger.** Delete the rows of the delete set. Insert the rows of the insert set with the
   `build_id`.

Steps 1 to 3 run in `build` before any read of silver. Steps 4 to 7 run in `refresh_mirror`,
inside the transaction. Three more steps stop two overlapping builds:

- Before the transaction, `build` inserts the row of `build_lock` if the table holds none. A test
  runs the same `build`, so each test dataset gets the row too.
- Inside the transaction, `refresh_mirror` first updates every row of `build_lock` with its
  `build_id`. If the update changes no row (`@@row_count = 0`), it raises an error. If first builds
  overlap, each can insert a row, and the table holds more than one. Each build updates every row,
  so two transactions still conflict.
- Then `refresh_mirror` checks the ledger against the sets. If a unit of the insert set already
  has a ledger row, or a unit of the delete set has none, another build committed in between.
  Then `refresh_mirror` raises an error, and the run fails and changes no table but `build_lock`.

The ledger check covers a build that committed before the transaction started, because a
transaction reads a snapshot. The lock covers a build that commits while the transaction runs:
every build updates every row of `build_lock`, so BigQuery cancels one of two overlapping transactions
([Multi-statement transactions](https://cloud.google.com/bigquery/docs/transactions), accessed
2026-12-04). So two overlapping runs of `gold-daily` never insert a unit twice. STA-713 confirms the
rule with two overlapping runs in development. No test case covers this check,
because a case would need a hook between `build` and `refresh_mirror`.

The read of step 5 filters in two ways:

- On the Hive columns themselves: `unit_key IN (…)` and `source IN (…)`. BigQuery then reads only
  the folders of those units. A filter on a `STRUCT` of the two columns skips no folder.
- On `_FILE_NAME IN (…)`, with the files that `unit_manifests` lists for the units of the insert
  set, as the silver views do. A folder also holds the files of a replaced version and of a failed
  attempt of its unit, and this filter skips them. A test case holds two executions of one unit,
  and expects the rows of the latest only.

Measured on 2026-12-04: the read of two filing days through `unit_key IN (SELECT …)`
processed 1 MB. The read of all current units of `as_is_facts` through
`STRUCT(source, unit_key) IN (SELECT …)` billed 136 GB, which is a scan of every unit, the replaced
ones included.

A restated value changes an older period of its company. The build rebuilds every period of each
affected company, so the restated value reaches every table. A day without a changed unit inserts
and deletes nothing, and the build ends with zero affected companies. The export still runs, so
`as_of` stays the date of the silver data.

## The Export Job

The export job is the Rust binary `gold-export` of a new workspace crate `gold`. It follows
`AGENTS.md`, "Deployment": a static build, a distroless image, and its own stage in the root
`Dockerfile`. It runs as the Cloud Run job `gold-export`, with the service account
`gold-export`.

The job does not compute a value. It reads the Parquet extracts of one build, groups the rows by
company, and orders them by period. It writes `null` where a period has no row. Gold SQL cannot
write these files. A BigQuery array holds no `NULL`, and `EXPORT DATA` writes shards, not one
file per company.

The job runs these checks. One failed check fails the job:

1. Each file passes its JSON Schema of `gold/contract/`. The binary compiles the schemas in.
2. All arrays of each table have the same length.
3. Each company in scope has a company file, and `companies.json` lists each company file.
4. Each date of `segments.fiscal_year_ends` is a date of `financials.annual.period_ends`.

The job then writes the release to the public bucket `<project>-gold-files`:

1. `releases/<as_of>-<build_id>/gold.tar.gz`: all files, at the paths that the frontend serves.
2. `manifest.json`, last: `schema_versions`, `as_of`, `build_id`, the path of the archive, its
   SHA-256, and its count of files. The object has `Cache-Control: no-store`.

A release that fails a check writes nothing, so `manifest.json` keeps naming the last good release.
A lifecycle rule deletes each release after 90 days.

## Delivery to Cloudflare Pages

The Pages project `arkad-frontend` builds the frontend from GitHub with `npm run build`
([ADR 0107](../../docs/adr/0107-shared-pages-project-with-a-domain-per-environment.md)). The data
reaches it at build time:

1. Before the build of the app, a script of the frontend reads `manifest.json` of the bucket of its
   environment. It downloads the archive, checks the SHA-256, and unpacks the files into
   `public/data/`. The site then serves `/data/companies.json` and the other files.
2. The script picks the bucket by the branch that Pages builds, from `CF_PAGES_BRANCH`: `main`
   reads the bucket of production, and each other branch reads the bucket of development. The two
   URLs are constants of the script, because the bucket names are not secret.
3. If the script finds no manifest or a wrong SHA-256, the build fails. Pages keeps serving the
   last good deployment.
4. Until production has its first release, the constant of `main` is empty, and the script copies
   the fixtures of the frontend into `public/data/`. STA-715 sets the constant once a release of
   production exists.

| | Development | Production |
| - | ----------- | ---------- |
| Bucket | `arkad-dev-516509-gold-files` | `<prod project>-gold-files` |
| Frontend branch | `dev` | `main` |
| Domain | `arkadic.dev` | `arkadic.com` |
| Deploy step | `POST …/pages/projects/arkad-frontend/deployments` with `branch=dev` | The same with `branch=main` |

The deploy step reads a Cloudflare API token with the permission "Pages Write" from Secret
Manager. A push to the frontend also builds with the last release, so the data and the code of the
frontend deploy on their own schedules.

## Sources

| Value | Source | Machine-readable form |
| ----- | ------ | --------------------- |
| Statement lines | `standardized_facts` | Silver Parquet |
| Shares outstanding | `as_is_facts`, `CommonStockSharesOutstanding` | Silver Parquet |
| Segment values | `as_is_facts`, as `../DESIGN.md`, "`segments`", defines | Silver Parquet |
| Company name, SIC, fiscal-year end, filings | `filings` | Silver Parquet |
| Tickers | The silver dataset `company_tickers`, from the SEC file `company_tickers.json` | JSON of the SEC |
| Segment labels | `gold/segment_labels.csv`, and the rule of "Segment Labels" | CSV in the repository |

### Segment Values

Gold reads the segment values from `as_is_facts`. On 2026-12-04 the view `silver.segments` of
`standardized_facts` holds the segment operating income of Alphabet, but not its segment revenue.
`as_is_facts` holds both. Gold moves to `standardized_facts` once silver holds every segment value
that the fixtures show. [STA-692](https://linear.app/state-machine/issue/STA-692) (accessed
2026-12-04) checks those values.

Silver names the geographic axis `Geographical`. A member of `BusinessSegments` gets the `axis`
value `business`, and a member of `Geographical` gets `geographic`. One member can sit on both
axes, so `axis` is part of the key of a segment.

Contract version 1 of `company.schema.json` has no `axis` and no limit on the length of `name`.
[STA-712](https://linear.app/state-machine/issue/STA-712) (accessed 2026-12-04) adds both to the
schema, to `../DESIGN.md`, and to the fixtures, with `schema_version` 2. Until then, the export
writes only the members of `BusinessSegments`.

### Tickers

The SEC file `company_tickers.json` lists each CIK with its tickers and names
([Company tickers](https://www.sec.gov/files/company_tickers.json), accessed 2026-12-04). It
is one JSON object, and it holds only current values. `sec/design/pipeline/silver_layer.md`,
"Time and Period Semantics", plans a daily silver table of these tickers.

- The job `daily-filings` fetches the file once a day into the raw store.
- The transform writes the silver dataset `company_tickers`: one row per CIK and ticker, with the
  position of the entry in the file and the time of the fetch.
- Gold takes the tickers of the latest fetch. The main ticker is the entry with the lowest
  position. A company without an entry has an empty `tickers` array.

Until `company_tickers` exists, gold takes the tickers of the latest filing from `filings.tickers`.
On 2026-12-04, 4,182 of 15,298 companies with a 10-K or 10-Q have a ticker in silver.

### Segment Labels

`gold/segment_labels.csv` maps a member to a label of at most 24 characters. It has three columns:
`cik`, `member`, and `label`. An empty `cik` matches each company. A row with a `cik` wins over a
row without one.

A member without a row gets its label by this rule:

1. Drop a final `Segment`, `Segments`, or `Member`, and a final period.
2. Split the name into words before each capital letter that follows a lowercase letter, and
   before each digit that follows a letter.
3. Write `and`, `of`, `the`, `for`, and `in` in lowercase, except as the first word.
4. If the label is longer than 24 characters, keep the leading whole words that fit in 23
   characters, and add `…`.

So `AmazonWebServicesSegment` becomes `Amazon Web Services`. The column `name_source` of
`segments` is `rule` for such a member. The export job logs one `warn` event,
`segment_label_missing`, with the count of these members, and the query
`SELECT DISTINCT cik, member, name FROM gold.segments WHERE name_source = 'rule'` lists them.

## Coverage

The files cover each company with a 10-K or 10-Q filed in the last 24 months
([ADR 0110](../../docs/adr/0110-gold-files-cover-active-filers.md)). The build computes every
company of the mirror. The export applies the rule: a company is in scope if its `latest_filed` is
on or after `as_of` less 24 months. So a company leaves the files on the day its last filing turns
24 months old, without a build of that company.

- On 2026-12-04, silver in development holds 6,486 companies with a 10-K or 10-Q filed since
  2024-12-04, and 15,298 with any such filing.
- A Pages deployment holds at most 20,000 files. The frontend adds its own files.
- No free machine-readable source lists the members of the S&P 500. The list belongs to S&P Dow
  Jones Indices.

## Cost

BigQuery bills nothing for the first 1 TiB of queries each month. The daily build must stay far below it,
because development also runs other queries.

| Step | Bytes billed | Source |
| ---- | ------------ | ------ |
| Read the manifests and the ledger | About 30 MB | 10 MB minimum per query, 3 queries |
| Mirror: 4 filing days of `as_is_facts` | 23 MB | Measured on 2026-12-04 |
| Mirror: the filings of the same days | 10 MB | Estimate: the files of all 27 filing days hold less than 5 MB, and a query bills at least 10 MB |
| Mirror: one series delta of `standardized_facts` | 149 MB for 1,789 companies | Measured on 2026-12-04, a delta of 18 tasks |
| Mirror: one Notes file, once a month | 267 MB | Measured on 2026-12-04, unit `2026_10` |
| Rebuild of the affected companies | 0.5 to 3 GB | Estimate: 10 statements over at most 3 GB of mirror and output, clustered by company |
| Extract jobs | 0 | Extract jobs bill nothing |
| SQL tests, per CI run | About 0.5 GB | Estimate, 50 statements at 10 MB |

A daily build bills about 1 to 4 GB, so about 30 to 120 GB a month. The workflow sets
`maximum_bytes_billed` of the job that calls `gold.build` to 10 GB in the mode `daily`, and to
60 GB in the mode `full`. A build over the limit fails and changes nothing. If BigQuery applies the
limit to the whole script, a daily build bills 300 GB a month at most. STA-713 checks this. The guard of "Changed Units"
stops a daily build whose insert set holds more than 2 GB of Parquet. A full rebuild reads every
current unit once. The files of the current units of `as_is_facts`, `standardized_facts`, and
`filings` hold about 12.3 GB, so a full rebuild bills an estimated 20 to 40 GB. The mirror and the
output tables take an estimated 3 GB of the 10 GiB of free storage.

## Shares Outstanding

Gold, not the `xbrl` crate, derives the shares outstanding. The split adjustment restates old
values on the basis of the latest split, so it changes a value as filed. Silver keeps values as
filed. The sum over the classes of stock and the check of the scale can move into a standard
concept of `xbrl` later. That move needs its own design.

The rules of `../DESIGN.md`, "`shares`", come from six companies. Once the mirror holds every
company, the build of the shares counts the values that each step drops, per company. The first
run in development checks the rule on more filers. The report names the companies where a step
drops more than one value in ten, and the known splits of 2024, such as Walmart, Chipotle, and
Broadcom.

## Open Points

- **The deploy trigger.** The Pages API documents `branch` on a new deployment of a project with a
  Git source. No run has checked it yet. If it fails, a deploy hook of the project starts the build.
- **Coverage.** The lead decides between the active filers, every SEC filer, and the S&P 500
  (ADR 0110).
- **Alerts.** A daily build that trips the guard fails the run `daily-run`. No alert on a failed
  run exists yet, so a person sees it only in the list of executions.
- **Prices.** Silver holds no price, so `screener.json` holds no ratio that needs one.
