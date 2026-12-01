# ADR 0083: A Lookback Run Writes the Ingestion Mode `incremental`

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-12-01 ([STA-651 comment `0c63a82f`](https://linear.app/state-machine/issue/STA-651#comment-0c63a82f), accessed 2026-12-01) |
| Date | 2026-12-01 |
| Deciders | The project owner |
| Ticket | [STA-651](https://linear.app/state-machine/issue/STA-651), accessed 2026-12-01 |

## Context

`IngestionMode` in `storage` has two values, `backfill` and `incremental`. The store writes the
value as text in the metadata of each raw document. Each silver data row copies the mode of its
own raw document into its `ingestion_mode` column. Each `unit_manifests` row holds the mode of the
job that wrote the unit. Serde and `ingestion_mode_from_name` decode the text. Both fail on a text
that is not one of the two values.

A lookback run goes back over filed dates that are already loaded. It loads the filings that the
SEC added to a past daily index, and it fills days that a run missed. The owner proposed a third
value for the rows of such a run. This ADR calls it a lookback run, because "catch-up" already
names the step of `backfill` that runs the daily path for past dates.

Facts on `main` at `cd753ca`, read on 2026-12-01:

- No step branches on the mode. The readers decode it, or copy it into rows. The series plan and
  the series tasks do not read it.
- The catch-up of `backfill` runs the daily path for past dates and writes `incremental`.
- A write of unchanged bytes to the raw store writes no file and keeps the stored metadata, the
  mode included. `daily_filings` skips a filing whose stored instance passes the size and SHA-256
  check.
- `UnitWriter` skips a unit if the current unit of its key has the same `input_digest` and
  `transform_version`. The mode is not part of the digest.
- `daily_filings` takes a range of filed dates through `ARKAD_FROM` and `ARKAD_TO`.
  `transform-daily` takes the four filed dates that end yesterday in New York, or every stored
  filing with
  `ARKAD_UNITS=all`. With `all`, each unit it writes has the job mode `backfill`.
- 72 files name `IngestionMode`, 68 of them `.rs` files.

The decision binds the plan of `transform-daily`, which stores the mode
([STA-648](https://linear.app/state-machine/issue/STA-648), accessed 2026-12-01), and the range of
`transform-daily` ([STA-667](https://linear.app/state-machine/issue/STA-667), accessed
2026-12-01).

## Decision

1. **A lookback run writes `incremental`.** Its raw documents, its silver data rows, and its
   `unit_manifests` rows carry `incremental`. A series delta that follows it writes `incremental`,
   as every series delta does.
2. **`IngestionMode` keeps two values until a reader branches on the mode.** A new value comes
   with the reader that acts on it. The readers take the value before any writer writes it.
3. **A lookback run is a range of filed dates.** It runs `daily_filings` and then
   `transform-daily` over the same range. A range of `transform-daily` writes the job mode
   `incremental`. Only `ARKAD_UNITS=all` writes `backfill`.

## Options Considered

Read on 2026-12-01 on `main` at `cd753ca`.

| Option | Rows it marks | Change to readers | Order of deploys | Rule for series units |
| ------ | ------------- | ----------------- | ---------------- | --------------------- |
| **A (chosen):** `incremental` over a range | The new and changed raw documents of the range, and the units whose inputs changed | None | None | None |
| B: a third value | The same rows as A, under another name | Serde of `storage`, `ingestion_mode_from_name`, every reader binary | Readers first, then writers | A delta reads units of mixed runs, so it needs its own rule |

- A wins because no reader acts on a third value. The raw store and the skip rule limit both
  options to the same rows, so B adds a name and not a set.
- Under B, a binary built before the third value fails on the first raw document or
  `unit_manifests` row that holds the value.
- A report of the corrections needs no third value. `unit_manifests` holds the `unit_key`, the
  `ingestion_mode`, and the `written_at` of each unit. Without a range, `transform-daily` reads the
  four filed dates that end yesterday in New York. So a `filing_day` unit in mode `incremental` is
  a correction if `written_at`, as a day in New York, is the fifth day after its filed date or
  later.

## Consequences

- `IngestionMode`, its serde, and its decoders stay as they are.
- A row does not show that a lookback run wrote it. A query on `unit_manifests` finds the units.
- The plan of `transform-daily` holds two modes. A range adds fields to the plan, not a mode.
- Rows written as `incremental` by a lookback run keep that value. A later third value does not
  relabel them.
- The decision does not cover a gap check that starts a run, or a schedule for lookback runs.

## Open Questions

- The cost of one lookback run over 30 days is not measured. The implementation of the range
  measures it.
- A report or a job that branches on the mode reopens decision 2.

## Sources

- `storage/src/implementations/repository/filesystem/shared/document_metadata/ingestion_mode/mod.rs`
  at `cd753ca`: the two values and their serde.
- `sec/src/lib/datasets/columns/mod.rs` at `cd753ca`: `ingestion_mode_from_name`.
- `storage/src/implementations/repository/filesystem/implementations/write_repository/mod.rs` at
  `cd753ca`: test
  `should_keep_the_stored_ingestion_mode_when_persisting_unchanged_bytes_with_another_ingestion_mode`.
- `sec/src/lib/datasets/unit_writer/mod.rs` at `cd753ca`: the skip rule.
- `sec/src/lib/implementations/extraction/all/mod.rs` at `cd753ca`: `BackfillAll`, the mode of
  the catch-up.
- `sec/src/bin/transform/main.rs` at `cd753ca`: `listing_of` and `daily_ingestion_mode`.
- `sec/src/lib/jobs/transform/implementations/raw_store_listing/mod.rs` at `cd753ca`:
  `FILING_WINDOW_DAYS` and the window of filed dates.
- `sec/src/bin/daily_filings/dates.rs` at `cd753ca`: `ARKAD_FROM` and `ARKAD_TO`.
- `git grep -l 'IngestionMode' cd753ca | wc -l` gave 72, and with `-- '*.rs'` gave 68, on
  2026-12-01.
- [Linear document: STA-651 Findings: Ingestion Mode of a Catch-Up Run of Past Filing Days](https://linear.app/state-machine/document/sta-651-findings-ingestion-mode-of-a-catch-up-run-of-past-filing-days-6c28aeea0df1),
  accessed 2026-12-01.
