# ADR 0106: Gold in BigQuery, Served to the Frontend as Static Files

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-04 ([STA-695 comment `de7c7524`](https://linear.app/state-machine/issue/STA-695/design-data-contract-of-the-files-that-the-screener-and-the-company#comment-de7c7524)). [Amendment 1](#amendment-1-read-rule-tests-delivery-and-coverage) accepted by the project lead on 2026-12-04 ([STA-707 comment `39026701`](https://linear.app/state-machine/issue/STA-707#comment-39026701), accessed 2026-12-04). [Amendment 2](#amendment-2-segment-names-from-the-filed-labels) accepted by the project lead on 2026-12-05 ([STA-764 comment `16e2e56a`](https://linear.app/state-machine/issue/STA-764#comment-16e2e56a), accessed 2026-12-05). Its decision 2 accepted by the project lead on 2026-12-05 ([STA-764 comment `94fc8b2f`](https://linear.app/state-machine/issue/STA-764#comment-94fc8b2f), accessed 2026-12-05). |
| Date | 2026-12-04 |
| Deciders | The project lead |
| Ticket | [STA-695](https://linear.app/state-machine/issue/STA-695) |

## Context

The screener and the company page of the frontend show the fundamentals of each company. They run
on sample data. [ADR 0001](0001-mvp-database.md) puts the fact tier of gold in Supabase Postgres,
and the frontend reads it through the `/v1` API. Neither part exists: no step loads Postgres, and
the company routes of `/v1` answer `not_implemented`.

Silver in dev holds the standardized facts of every 10-K and 10-Q, and BigQuery reads them
([ADR 0102](0102-silver-list-columns-keep-the-item-field.md)). A prototype dashboard of
[STA-693](https://linear.app/state-machine/issue/STA-693) (accessed 2026-12-04) built the
statements, metrics, shares outstanding, and segments of six companies from silver with SQL.

The project lead set three goals on 2026-12-04: the screener and the company pages load fast, the work
reaches real data with the least new infrastructure, and the cost stays in the free tiers.

The choice binds the daily build of gold, the export job, the data client of the frontend, and the
epic MVP Integration, which plans the frontend to read `/v1`.

Terms:

- **Native table**: a BigQuery table whose data BigQuery stores. An external table reads Parquet
  files in GCS at each query.
- **Static file**: a JSON file that the frontend deploy ships, and that the CDN of Cloudflare
  Pages serves as it is.

## Decision

1. **Gold lives in native BigQuery tables, in the region of silver.** SQL builds them once a day,
   after the daily run. No Rust code builds gold. Each table is clustered by company.
2. **The daily build reads only the units of silver that changed since the last build.** A filter
   on the Hive column `unit_key` limits the read to their files. Native tables keep the parts of
   silver that gold needs, and the build replaces the rows of each changed unit. A full read of
   silver runs only when a person starts it, such as after a replay.
3. **The frontend reads gold as static files.** A daily job exports gold to the files that
   [`gold/DESIGN.md`](../../gold/DESIGN.md) defines. It deploys them with the frontend on
   Cloudflare Pages. The screener filters its file in the browser.
4. **The `/v1` API serves API customers, not the screener and the company page.** The frontend
   reads gold through one data interface with an adapter per source. An adapter for `/v1` serves
   the data that no file can hold, such as saved screens.
5. **The files carry their schema.** `gold/contract/` holds a JSON Schema for each file. A change
   to a schema raises its `schema_version`.

## Amendment 1: Read Rule, Tests, Delivery, and Coverage

> **Accepted by the project lead on 2026-12-04** ([STA-707 comment `39026701`](https://linear.app/state-machine/issue/STA-707#comment-39026701), accessed 2026-12-04). It changes decision 2 and answers three of
> the four Open Questions. Decisions 1 and 3 to 5 stay.

### Why

The project lead made four decisions on 2026-12-04 for the ticket
[STA-707](https://linear.app/state-machine/issue/STA-707) (accessed 2026-12-04). The design of the
daily build read the changed units of every silver dataset. Then a change to one unit of
`standardized_facts` or `filings` made the build find each affected company and rebuild its rows
in every output table. The lead rejected that rebuild for its complexity.

Facts measured on 2026-12-04 in BigQuery in dev (`arkad-dev-516509`, `europe-west6`), read only:

- A full read of the view `silver.standardized_facts` bills about 8.1 GB.
- A full read of the columns of the view `silver.filings` that gold needs billed 110 MB, for
  429,292 rows. 417,275 of them have the form of a 10-K or a 10-Q, or a variant of one.
- A full read of `as_is_facts` bills about 98 GB.
- A read of the changed units of `silver.as_is_facts_all_units` for one filing day (2026-12-03),
  with the unit keys in a script variable and `unit_key IN UNNEST(keys)`, processed 6.5 MB and
  billed 10 MB. The step that fills the variable billed 10 MB.
- A filter on `STRUCT(source, unit_key)` skipped no unit and billed 136 GB.
- `silver.filings` holds 15,298 companies with a 10-K or 10-Q, the first filed on 2009-04-15.
  6,486 of them filed one since 2024-12-04.

### Decision

1. **Only the read of `as_is_facts` uses changed units.** This part changes decision 2. A ledger
   in gold lists the units of `as_is_facts` that gold holds. Each day, the build reads the units
   that `silver.unit_manifests` lists and the ledger lacks, and deletes the rows of the units that
   are no longer current. The build reads the views `silver.standardized_facts` and
   `silver.filings` in full each day. A full read of `as_is_facts` runs only when a person starts
   it.
2. **Agents test the SQL in BigQuery in dev.** A local runner creates the input tables of a case
   from literal rows in the session of one script, runs the SQL, and compares the output. Agents
   run it while they work. CI runs no BigQuery query, and no CI account for SQL tests exists.
3. **The files reach Pages through a bucket and a deploy hook.** The export job writes one archive
   and a pointer `latest.json` to a public GCS bucket. Then the daily run calls the deploy hook of
   the branch `dev` of the Pages project `arkad-frontend`. The build of the frontend downloads the
   archive that the pointer names. No Pages API token exists.
4. **The files cover every company with a 10-K or 10-Q in silver.** The tickers and the names come
   from the SEC file `company_tickers.json`. The job `daily-filings` copies it each day, and the
   daily build loads it into gold.

### Answers to the Open Questions

- **Tickers and names.** The SEC file `company_tickers.json` gives the tickers and the name of
  each company. The labels of segment members come from `gold/segment_labels.csv`, with the
  columns `cik`, `member`, and `label`. A label has at most 24 characters. An empty `cik` matches
  every company. For a member without an entry, a fixed rule builds the label from the member
  name:
  - Drop a final `Segment`, `Segments`, or `Member`, and a final period.
  - Split the words before a capital that follows a lowercase letter, and before a digit that
    follows a letter.
  - Write `and`, `of`, `the`, `for`, and `in` in lowercase, except as the first word.
  - If the label has more than 24 characters, keep the leading whole words that fit in 23, and
    add `…`. If the first word alone has more than 23 characters, keep its first 23, and add
    `…`.
- **Coverage.** Every company with a 10-K or 10-Q in silver: 15,298 on 2026-12-04, against the
  limit of 20,000 files of a Pages deployment.
- **Changed units.** A ledger of built units finds them, for `as_is_facts` only. Decision 1 of this
  amendment holds the rule.
- **Prices.** This question stays open.

### Consequences of the Amendment

- A daily build bills an estimated 23 GB: 8.1 GB for `standardized_facts`, 0.11 GB for `filings`,
  about 1.1 GB for the changed units of `as_is_facts`, and about 13.4 GB for the rebuild of the
  output tables. The 1.1 GB is mostly the `DELETE` of the units that are no longer current. This
  `DELETE` bills the size of the native copy of `as_is_facts`, an estimated 1 GB. A Notes file adds
  about 0.27 GB once a month.
- Thirty daily builds bill about 680 GB, 62% of the free tier of 1 TiB (1,100 GB). On 2026-12-04,
  other work in dev used about 600 GB of December. If the builds start on 2026-12-05, December
  passes the free tier by about 110 GB, about US$1.
- 680 GB a month passes the 500 GB of the second event under "Open Questions". This amendment
  answers that event: the native tables keep the parts of `standardized_facts`, `filings`, and
  `as_is_facts` that gold needs.
- A restated value in `standardized_facts` or `filings` reaches gold on the next daily build,
  because the build reads both views in full.
- A wrong SQL change can pass CI, because CI runs no query. How CI tests the SQL stays open.
- The files cover about 15,300 companies. The room under 20,000 files shrinks with each new
  filer and with each file of the frontend.
- A company without an entry in `company_tickers.json` has no ticker in the files.

### Sources of the Amendment

- The four decisions of the lead: [STA-707 comment `c8cca06b`](https://linear.app/state-machine/issue/STA-707#comment-c8cca06b-8b7b-4707-9da7-61d9fb7a4cdf)
  (accessed 2026-12-04).
- The job statistics: `bq show -j` in `arkad-dev-516509`, on 2026-12-04, for the read of the
  changed units (`gold_measure_scriptvar2_1796405504`), the count of companies
  (`gold_measure_coverage_1796405516`), and the read of `filings`
  (`gold_measure_filings_view_1796406785`). The 8.1 GB and the 98 GB come from the jobs that
  "Sources" names. The 136 GB comes from the job `bqjob_r34c71cd0f3c826c5_000001a241decb4f_1`.
- The 600 GB of other work in December: the use of the project on 2026-12-04, as the work on STA-707
  stated it. No job of this amendment measured it. The sizes of the native tables are estimates.
- ([SEC company tickers](https://www.sec.gov/files/company_tickers.json), accessed 2026-12-04):
  the file of tickers and names.
- ([Pages deploy hooks](https://developers.cloudflare.com/pages/configuration/deploy-hooks/),
  accessed 2026-12-04): a URL that starts a build of one branch.

## Amendment 2: Segment Names From the Filed Labels

> **Accepted by the project lead on 2026-12-05** ([STA-764 comment `16e2e56a`](https://linear.app/state-machine/issue/STA-764#comment-16e2e56a), accessed 2026-12-05). Decision 2 accepted by the project lead on 2026-12-05 ([STA-764 comment `94fc8b2f`](https://linear.app/state-machine/issue/STA-764#comment-94fc8b2f), accessed 2026-12-05). It changes the answer of Amendment 1 to the Open
> Question "Tickers and names" for the labels of segment members. The rest of Amendment 1 stays.

### Why

Amendment 1 takes the name of a segment from the hand-made file `gold/segment_labels.csv`, else
from a rule over the member name. On 2026-12-05, in the review of
[ironcapitaleu/arkad#868](https://github.com/ironcapitaleu/arkad/pull/868) (accessed 2026-12-05),
the project lead made three decisions for the ticket
[STA-764](https://linear.app/state-machine/issue/STA-764) (accessed 2026-12-05):

- No file of the repository holds a label.
- The US GAAP names that gold uses come from silver.
- The rule splits the words of a member name so that a person can read them.

Facts on 2026-12-05:

- At `e860c53`, `gold/segment_labels.csv` holds 49 rows for six companies. Every other company
  gets each name from the rule.
- Silver stores the label that a filing gives each member in the dataset `member_labels`, with the
  roles `label` and `terseLabel` ([ADR 0029](0029-segment-values-keep-their-dimensions.md),
  Amendment 3). The dataset names a member as `dimensions` of `as_is_facts` names it.
- Development holds no file of `member_labels` yet. A read of `silver.unit_manifests` for the
  datasets `member_labels`, `as_is_facts`, and `filings` found no unit of `member_labels`.
- The rule of Amendment 1 splits only before a capital that follows a lowercase letter. So
  `USAndCanada` becomes `USAnd Canada`.

### Decision

1. **The name of a segment is the label that the company filed for the member, else a name that
   the rule builds from the member name.** No file of the repository holds a label. The daily
   build copies the labels of `silver.member_labels` into a staging table of gold, as it copies
   `silver.filings`.
2. **The label of a segment is the label of the latest filing that reports a member of the segment
   and gives that member a label.** Only the filing that gold picks for a fiscal year counts. In
   that filing, `terseLabel` wins over `label`. A final ` [Member]`, ` [Domain]`, or ` [Axis]` is
   dropped. A label of more than 24 characters is cut as the rule cuts a name.
3. **The rule also splits after a run of two or more capitals that a capital and a lowercase
   letter follow.** So `USAndCanada` becomes `US and Canada`, and `IPhone` stays `IPhone`.

### Options of the Amendment

| Option | Companies with filed names | Labels in the repository | Name of a member without a filed label |
| ------ | -------------------------- | ------------------------ | -------------------------------------- |
| **A: the filed label, else the rule (chosen)** | Every company with a row in `member_labels` | None | The rule |
| B: `gold/segment_labels.csv`, else the filed label, else the rule | Every company with a row in `member_labels` | 49 rows | The rule |
| C: the filed label only | Every company with a row in `member_labels` | None | The member name as filed |

- B keeps a hand-made file of labels, which the lead ruled out.
- C shows a name such as `AmazonWebServicesSegment` for each member without a filed label. A
  member without a suffix, such as `US`, gets no row in `member_labels` (ADR 0029, Amendment 3).

### Consequences of the Amendment

- A change of a segment name needs a new filing or a change of silver, not a change of the
  repository.
- Until development holds the files of `member_labels`, every segment name comes from the rule.
- The backfill gives the label of the taxonomy for a standard member, not the label of the filing
  (ADR 0029, Amendment 3). So the name of such a member is the label of the taxonomy.
- The daily build reads the view `silver.member_labels` in full each day. The bytes of the read
  are an estimate until development holds its files.
- The fixtures of the frontend keep names that a person chose until a later build replaces them.

### Sources of the Amendment

- `gold/segment_labels.csv` at the commit `e860c53`: the count of rows.
- The read of `silver.unit_manifests`: `bq show -j sta764_manifest_sizes_1796484081` in
  `arkad-dev-516509`, on 2026-12-05.
- [ADR 0029](0029-segment-values-keep-their-dimensions.md), Amendment 3: the dataset
  `member_labels`, the label of a standard member, and the member without a suffix.

## Options Considered

Measured on 2026-12-04 in BigQuery in dev (`europe-west6`), on the statements query of the
prototype dashboard.

| Option | Time to first real data | Read per page view | Monthly cost at the free tiers | New infrastructure |
| ------ | ----------------------- | ------------------ | ------------------------------ | ------------------ |
| **A (chosen):** native BigQuery tables, static files in the Pages deploy | SQL, one export job | One file from the CDN | 0, if the build reads only the changed units | One BigQuery dataset, one scheduled job |
| B: gold in Postgres, frontend reads `/v1` ([ADR 0001](0001-mvp-database.md)) | The load step, the Postgres schema, the `/v1` handlers | One API call, one database query | Supabase Pro plan | Load step, schema, handlers |
| C: the frontend queries BigQuery through the API | The API handlers | One BigQuery query | At least 10 MB billed per query | API handlers |
| D: as A, with the files in Cloudflare R2 | As A, plus an R2 bucket and a copy step | One file from the CDN | 0 up to 10 GB stored | R2 bucket, domain, copy step |

Facts behind the table:

- The statements query read 8.1 GB of the external tables for six companies and for all
  companies. An external table cannot skip files by company. It took 3.7 s for six companies and
  7.5 s for all, with 11.0 million rows and 820 MB as output.
- The queries of the share counts and the segments read `as_is_facts` of all units: 98 GB and
  96 GB. A count of the share facts of one unit, the Notes file of October 2026, read 0.12 GB.
- BigQuery bills the first 1 TiB of queries and the first 10 GiB of storage of a month at 0.
  Loading and exporting data cost nothing. A query in `europe-west6` above the free tier costs
  US$8.75 per TiB.
- A full read of silver for the statements, share counts, and segments bills about 210 GB. Once a
  day, that is about 6.2 TB a month, or about US$41 above the free tier. Gold of all companies
  takes about 1 GB of the 10 GiB.
- The company file of Apple is 63 KB, and 15 KB compressed.
- Cloudflare Pages on the free plan serves up to 20,000 files per site, of up to 25 MiB each, and
  builds up to 500 times a month. A daily deploy uses about 30 builds.

Why A won:

- A needs SQL and one job, and no new service. B needs three parts that do not exist yet.
- A serves each page from the CDN, with no query per view. B and C query a database for each view.
- C bills at least 10 MB for each filter change, and each query took seconds in the measurement.
- D adds a bucket and a copy step that A needs only past 20,000 files.

## Consequences

- Gold changes once a day. The files show the data of the last daily run.
- Each data change redeploys the frontend.
- The screener can filter only the columns of its file. A filter on another value needs a new
  column and a new schema version.
- The data that no file holds, such as saved screens or a watchlist, needs the `/v1` adapter.
- The fact tier of ADR 0001 moves to BigQuery. [Amendment 2 of ADR 0001](0001-mvp-database.md#amendment-2-gold-facts-in-bigquery)
  records it. The graph tier stays as ADR 0001 decides.
- The epic MVP Integration plans adapters that read `/v1`. Its screener and company page read the
  files.

## Open Questions

- Where the tickers and the names to show come from. Silver holds tickers for few filings, and
  no label for a segment member. The export job needs a source for both.
- Which companies the files cover: the S&P 500 or every SEC filer.
- How the build finds the units that changed. It can compare `unit_manifests` with a ledger of
  the units it built.
- Which source gives the prices for the screener. Silver has no prices.

Each of these events reopens the decision:

- The files pass 20,000, or the data must change without a deploy: move the files to R2 (option D).
- The daily build passes 500 GB a month: keep more of silver in native tables.
- A feature needs a query that no file can answer, such as a screen over many years: add a
  serving store behind `/v1`.

## Sources

- The job statistics: `bq show -j` in `arkad-dev-516509`, on 2026-12-04, for the statements
  query (`perf2_six_1796386853`, `perf2_all_1796386862`), the share count and segment queries
  (`bqjob_r36342a8aee0ed12_000001a2411aa9c5_1`, `bqjob_r20cc08f227783010_000001a2411abe09_1`), and
  the read of one unit (`unit_read_1796388790`).
- The price per TiB: the Cloud Billing catalog, SKU `E6AE-8436-2928` "Analysis (europe-west6)",
  read on 2026-12-04.
- ([BigQuery pricing](https://cloud.google.com/bigquery/pricing), accessed 2026-12-04): the free
  tier of queries and storage, and free loads and exports.
- ([Cloudflare Pages limits](https://developers.cloudflare.com/pages/platform/limits), accessed
  2026-12-04): files per site, file size, and builds per month.
- ([Cloudflare R2 pricing](https://developers.cloudflare.com/r2/pricing), accessed 2026-12-04):
  the free tier of R2.
- The sizes of the fixture files: `gold/fixtures/` at the commit of this ADR.
