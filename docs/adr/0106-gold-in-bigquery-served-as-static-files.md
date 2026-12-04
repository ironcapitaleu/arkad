# ADR 0106: Gold in BigQuery, Served to the Frontend as Static Files

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-04 ([STA-695 comment `de7c7524`](https://linear.app/state-machine/issue/STA-695/design-data-contract-of-the-files-that-the-screener-and-the-company#comment-de7c7524)) |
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
