# ADR 0108: The Gold Build Runs SQL Procedures on a Mirror of the Changed Silver Units

| Field | Value |
| ----- | ----- |
| Status | Proposed. The project lead confirms |
| Date | 2026-12-04 |
| Deciders | The project lead |
| Ticket | [STA-707](https://linear.app/state-machine/issue/STA-707), accessed 2026-12-04 |

## Context

[ADR 0106](0106-gold-in-bigquery-served-as-static-files.md) puts gold in native BigQuery tables,
built by SQL once a day. Its daily build reads only the units of silver that changed. It leaves
open how the build finds those units, where the SQL lives, what runs it, and how it is tested.

The choice binds the tables of the dataset `gold` ([STA-708](https://linear.app/state-machine/issue/STA-708),
accessed 2026-12-04), the SQL of each gold table (STA-709 to STA-712), the incremental build
(STA-713), and the steps of the daily run (STA-715).

Terms:

- **Unit**: one row of the view `silver.unit_manifests`, with its `unit_key` and its files.
- **Mirror**: native tables in `gold` that hold copies of the silver rows that gold reads, for
  the current units.
- **Ledger**: the table `gold.built_units`, which lists each unit that the mirror holds.

## Decision

1. **The mirror holds the silver rows that gold reads.** Three tables hold the filtered rows of
   `standardized_facts`, `as_is_facts`, and `filings`, with the `unit_key` of each row. The
   computation of gold reads the mirror, never the external tables. A fourth table holds the
   latest fetch of the tickers, once silver holds them. A new fetch replaces it as a whole and
   affects no company.
2. **The ledger finds the changed units.** A current unit that the ledger lacks is inserted. A
   ledger row that is no longer current is deleted. The read of the new units filters on the Hive
   columns `unit_key` and `source`, and on `_FILE_NAME` with the files of `unit_manifests`. A
   build whose sets no longer match the ledger, because another build committed in between, fails
   and changes nothing.
3. **The build rebuilds each affected company in full.** A company is affected if the build
   inserted or deleted one of its mirror rows. Its rows in every output table are deleted and
   written again.
4. **A guard stops a large daily read.** If the files of the new units hold more than 2 GB, the
   daily build fails and changes nothing. A person starts the full rebuild.
5. **The SQL lives in `gold/sql/` as BigQuery procedures.** OpenTofu creates them as routines in
   `gold`. The workflow `gold-daily` calls `gold.build`. It finds the changed units and applies
   the guard, reads the new rows from the external tables, then changes the tables in one
   transaction.
6. **The SQL tests run in BigQuery in development.** A runner writes small inputs as Parquet in
   the Hive layout of silver, creates external tables over them in a dataset `gold_test_<run>`
   that expires after one day, runs the procedures, and compares the output.

## Options Considered

Measured on 2026-12-04 in BigQuery in development (`europe-west6`).

| Option | Bytes billed per day | Restatement of an older period | New infrastructure |
| ------ | -------------------- | ------------------------------ | ------------------ |
| **A (chosen):** ledger, mirror, rebuild of each affected company | About 1 to 4 GB | Rebuilds the company | Mirror and ledger tables |
| B: full rebuild from the external tables each day | About 210 GB (ADR 0106) | Rebuilds all | None |
| C: append the rows of new units to the output tables | Below 1 GB | A period from an older filing needs the other filings of the company, which C does not read | None |
| D: track changes by the `written_at` of the last build | As A | As A | No ledger, but a replaced unit with an older `written_at` and a dropped series base stay unseen |

| Option for the runner | Fits the daily run | Version control | New service |
| --------------------- | ------------------ | --------------- | ----------- |
| **Procedures created by OpenTofu, called by the workflow (chosen)** | A workflow step | `gold/sql/` | None |
| Scheduled queries | Run on a clock, not after `silver-daily` | Outside the repository | None |
| Dataform | Its own trigger and its own repository link | Yes | Dataform |
| A Rust binary that sends the SQL | A Cloud Run job | Yes | A binary, an image, a job |

| Option for the tests | Fidelity to BigQuery | Bytes billed per run |
| -------------------- | -------------------- | -------------------- |
| **Scratch dataset in BigQuery (chosen)** | Full | About 0.5 GB |
| BigQuery emulator in CI | Not measured. The emulator covers a subset of GoogleSQL | 0 |
| Checks of the rendered SQL text in `tofu test` | None: it never runs the SQL | 0 |

Facts behind the tables:

- A read of two filing days of `as_is_facts_all_units` with `unit_key IN (SELECT …)` processed
  1 MB. The same read through a script variable processed 1 MB.
- A read of all current units of `as_is_facts_all_units` with `STRUCT(source, unit_key) IN
  (SELECT …)` billed 136 GB. The filter on the `STRUCT` skipped no file.
- The mirror read of four filing days billed 23 MB, of one series delta of 1,789 companies 149 MB,
  and of one Notes file 267 MB.
- The consolidated rows of `standardized_facts` from 2014 number 15.1 million. At about 60 bytes
  a row, they take an estimated 0.9 GB.
- BigQuery runs multi-statement transactions over DML on native tables
  ([Multi-statement transactions](https://cloud.google.com/bigquery/docs/transactions), accessed
  2026-12-04).

Why A won:

- A bills about one hundredth of B, and gets the same tables.
- C cannot handle a restatement: a period depends on other filings of the company.
- D misses two cases that the ledger catches.
- Procedures need no new service, run as a step of the daily run, and live in the repository.
- Only BigQuery runs every feature of the SQL, such as `QUALIFY`, scripts, and transactions.

## Consequences

- The mirror takes about 1 to 2 GB of the 10 GiB of free storage.
- A full rebuild bills an estimated 20 to 40 GB, because the mirror reads only the needed columns
  of the current units.
- A change to a filter of the mirror needs a full rebuild, because older units hold the old filter.
- Each SQL test run bills about 0.5 GB of the free tier, and CI needs the service account
  `gold-tester`.
- A procedure that a test does not call can still fail in the daily run. The suite calls
  `gold.build` once per case.

## Open Questions

- STA-713 measures the bytes of a daily build and of a full rebuild in development. If a daily
  build bills more than 10 GB, this decision reopens.
- If silver writes its own change log of entities, the ledger becomes redundant.
- Two builds whose transactions overlap rely on BigQuery to cancel one of two transactions that
  update the same row of `build_lock`. STA-713 confirms this with two overlapping runs in development.

## Sources

- The job statistics: `bq ls -j` in `arkad-dev-516509`, on 2026-12-04, for the jobs
  `bqjob_r2f6d5a3724f49547_000001a241da5265_1`, `bqjob_r1a1c6478adf6212e_000001a241da6a37_1`,
  and `bqjob_r34c71cd0f3c826c5_000001a241decb4f_1`.
- `silver.unit_manifests` in `arkad-dev-516509`, read on 2026-12-04: the units and the bytes of
  their files.
- [ADR 0106](0106-gold-in-bigquery-served-as-static-files.md): the cost of a full read.
- ([BigQuery pricing](https://cloud.google.com/bigquery/pricing), accessed 2026-12-04): the free
  tier, the minimum of 10 MB per query, and free loads and extracts.
