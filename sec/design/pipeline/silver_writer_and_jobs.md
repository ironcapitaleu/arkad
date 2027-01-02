# Silver Writer and Transform Jobs

> **Status:** proposed, for review by the owner. [ADR 0032](../../../docs/adr/0032-one-writer-per-silver-unit-key.md),
> [ADR 0033](../../../docs/adr/0033-byte-form-of-content-digest.md),
> [ADR 0034](../../../docs/adr/0034-transform-jobs-chained-by-a-workflow.md),
> [ADR 0035](../../../docs/adr/0035-one-task-per-notes-file.md), and
> [ADR 0040](../../../docs/adr/0040-gcs-backend-in-storage.md) hold the decisions of this document.
>
> **Marks:** "Measured" means checked on 2026-11-08 against a downloaded SEC file, as the silver
> prototype findings record it. "Estimate" means not measured. Every other statement is a proposal.

This document sets how the code meets the silver contract of [`silver_layer.md`](silver_layer.md).
It covers how a unit reaches silver, how the series step runs, and how the jobs run and fail. It does not
change the contract. The per-filing work of the transform, its states, parsers, standardize filing,
and checks, belongs to the per-filing transform design, [`transform_per_filing.md`](transform_per_filing.md).
This document calls that work "the filing step".

## Reading Guide

- [Overview](#overview) gives the diagram of the jobs. Read it first.
- [The Silver Writer](#the-silver-writer) and [Byte Form of `content_digest`](#byte-form-of-content_digest)
  describe the code that every writer shares.
- [The Series Step](#the-series-step) and [Series Runs and Deltas](#series-runs-and-deltas) describe
  the standardize series super-state.
- [One Writer per Unit Key](#one-writer-per-unit-key), [The Parallel Plan](#the-parallel-plan), and
  [Time per Task](#time-per-task) describe the jobs.
- [Failure Handling](#failure-handling) lists what each failure does to a unit and a run.
- [Implementation Tickets](#implementation-tickets) lists the features in their order.
- [Open Points](#open-points) lists what this design leaves open.

## Overview

```mermaid
flowchart TB
    classDef step fill:#dae8fc,stroke:#6c8ebf
    classDef store fill:#e6e6e6,stroke:#666666
    classDef ctl fill:#fff2cc,stroke:#bf9000

    subgraph W["Workflow silver-daily or silver-backfill"]
        direction TB
        TP["transform plan<br/>1 task"]:::step
        TW["transform work<br/>1 task per unit"]:::step
        SP["series plan<br/>1 task"]:::step
        SW["series work<br/>1 task per bucket set"]:::step
        CK["checks"]:::step
        LD["load"]:::step
        TP -- "barrier" --> TW -- "barrier" --> SP -- "barrier" --> SW -- "barrier" --> CK -- "barrier, passed only" --> LD
    end

    subgraph C["Control bucket"]
        LT[("lease<br/>transform-notes or<br/>transform-daily")]:::ctl
        LS[("lease<br/>series")]:::ctl
        PL[("plans")]:::ctl
    end

    subgraph S["Silver bucket"]
        DS[("datasets")]:::store
        SF[("unit_manifests")]:::store
    end

    TP -- "take" --> LT
    TP -- "write" --> PL
    TW -- "check" --> LT
    TW -- "units" --> DS
    TW -- "rows last" --> SF
    SP -- "take" --> LS
    SP -- "read" --> SF
    SP -- "write" --> PL
    SW -- "check" --> LS
    SW -- "base or delta units" --> DS
    SW -- "rows last" --> SF
    CK -- "read" --> SF
    LD -- "read" --> SF
```

- The workflow deletes each lease after the worker step of its job kind ends. The diagram leaves
  these edges out.
- `silver-daily` runs after the extract job `daily_filings`, with the kind `transform-daily`.
  `silver-backfill` runs by hand, with the kind `transform-notes`. A `RawDocumentSource` holds the
  work of both, see [Where Units Come From](#where-units-come-from).
- The checks and load have their own designs. This document sets only their place in the chain.

## The Silver Writer

### Where the Code Lives

| Part | Crate | Holds |
| ---- | ----- | ----- |
| Silver backend | `storage`, module `write_once` | `Blob`, `ListedBlob`, and `WriteOnceFilesystemRepository`, a write-once backend of the existing `WriteRepository`, `ReadRepository`, and `ListRepository`. Silver stores its Parquet parts and control objects as blobs |
| Lease port | `storage` | `LeaseRepository`, a standalone trait, with `FakeLeaseRepository` and `FilesystemLeaseRepository` |
| GCS backend | `storage`, behind the cargo feature `gcs` | `WriteOnceGcsRepository` in module `write_once::gcs`, and `GcsLeaseRepository` in module `lease::gcs`, on the GCS JSON API, beside the filesystem backends, and the `GcsClient` they share in module `gcs` |
| Row digest | `sec`, modules `shared::row_digest` and `shared::transform_version` | `ByteForm`, `DigestRow`, and `content_digest`, which the transform states, the writer, and the checks use, and `TRANSFORM_VERSION` |
| Datasets | `sec`, module `datasets` | `ArrowRow`, the row types, the writer, the reader, and the decisions of the series plan in `datasets::series_plan` |
| Plans | `sec`, modules `shared::plan_id` and `jobs::plan` | `PlanId` in `shared::plan_id`, because the series plan also prints it. In `jobs::plan`: the keys of a plan and of a done object, `write_plan` and `read_plan` through the write-once store, `latest_plan_id` and `is_unit_done`, which the carry-over reads, `record_unit_done`, which a worker task writes, and `LeaseTerms`, which give the lease expiry. Every job kind uses them |
| Series jobs | `sec`, module `jobs::series` | `SeriesPlan`, the plan of a series run, with its `InputUnit` and `PlannedEntity`, and `plan_series`, the plan step |
| Transform jobs | `sec`, module `jobs::transform` | `RawDocumentSource`, its listing backend `RawStoreListing` over the `RawStoreReaders`, the plan step, and the task runner |
| Series rules | `xbrl`, module `core::series` | `standardize_series`, the order of the rules per entity |

Two traits of `storage` are new, `LeaseRepository` and `LeaseDeletion`. No existing trait changes
(`AGENTS.md`, "Open-Closed Principle"):

- **Writes go through `WriteRepository::persist`.** Each write-once repository writes each blob once.
  If the blob exists, `persist` returns `WriteError::ConflictingWrite` and changes nothing. The
  raw store backend `FilesystemRepository` does not fit: it replaces a document whose bytes
  differ, and it writes a JSON metadata file next to each document.
- **The writer computes the size and the CRC32C of each part from its bytes.** The GCS backend
  sends that CRC32C with the upload, so GCS rejects a damaged upload, and the object stores the
  same CRC32C. Integrity check 1 compares the two later.
- **Reads take whole objects** through `ReadRepository`. A part holds about 25 to 60 MB. GCS can
  read a byte range of an object, so a range read can come later without a change to this
  design.
- **`LeaseRepository`** has `acquire` and `current`. The workflow deletes a lease through the GCS API.
  See [One Writer per Unit Key](#one-writer-per-unit-key).
- **`LeaseDeletion`** has `delete`, which deletes the lease of a job kind if the lease has the
  generation of the caller. Otherwise it fails with `StaleLeaseGeneration` and changes nothing. A
  binary whose plan step fails after it took the lease deletes the lease through this trait. The
  filesystem backend writes the marker `leases/<kind>/<n>.deleted`, so a generation never
  repeats. The GCS backend deletes the object with `ifGenerationMatch=<generation>`. GCS answers
  412 if the object has another generation, and 404 if no object exists.

The GCS backend sets `ifGenerationMatch=0` on each object write, and `ifGenerationMatch=<generation>`
when it replaces an expired lease. The bucket mount shows no generation, so silver does not use
it. The backend sits behind the cargo feature `gcs`. A build that turns the feature on compiles the
client into each of its binaries, the extract binaries included
([ADR 0040](../../../docs/adr/0040-gcs-backend-in-storage.md)). The backend sends its requests
through `reqwest`, which `sec` already compiles, so `cargo tree -i openssl-sys` still finds no
package.

`GcsClient` takes its access token from an `AccessTokenSource`, which the binary passes in. On Cloud
Run the binary passes a `MetadataToken`. `MetadataToken` takes the token of the default service
account from the metadata server, and keeps it until 5 minutes before it expires. A run outside
Cloud Run can pass a `GcloudToken`, which runs `gcloud config config-helper` and keeps the token
for 5 minutes. The runtime image has no `gcloud`. Each upload sends
the CRC32C of its bytes in the header `X-Goog-Hash`. If a generation precondition fails, GCS answers
412, and the client returns `UploadOutcome::PreconditionFailed`. The client retries no request.

The filesystem backend writes and syncs each file to a hidden temporary file in the directory of
its key, then links the temporary file to the key. The link fails if a file exists at the key. So a
key shows a file only with all its bytes, and a second write of the key returns `ConflictingWrite`.
A listing skips the temporary files. A write that stops leaves its temporary file. The cleanup of
unread files ([Rules of a Write](silver_layer.md#rules-of-a-write)) must remove it with its own
walk, see [Open Points](#open-points). Tests and local runs use this backend.

### `ArrowRow` and `DigestRow`

```rust
/// A row type of one dataset and its Arrow form.
pub trait ArrowRow: Sized {
    const DATASET: &'static str;
    const SCHEMA_VERSION: u16;
    fn schema(version: u16) -> Option<SchemaRef>;
    fn to_batch(rows: &[Self]) -> Result<RecordBatch, ArrowRowError>;
    fn from_batch(batch: &RecordBatch, version: u16) -> Result<Vec<Self>, ArrowRowError>;
}

/// A row that enters `content_digest`.
pub trait DigestRow {
    fn write_group_id(&self, out: &mut ByteForm);
    fn write_row_key(&self, out: &mut ByteForm);
    fn write_row(&self, out: &mut ByteForm);
}

/// The order of the rows of one dataset in a part.
pub trait PartOrder {
    fn write_sort_key(&self, out: &mut ByteForm);
    fn write_row_group_key(&self, _out: &mut ByteForm) {}
}
```

- One row type per dataset: `AsIsFactRow`, `FilingRow`, `CandidateRow`, `FilingTemplateRow`,
  `StandardizedFactRow`, `FindingRow`, `MemberLabelRow`, `TaxonomyElementRow`, `SegmentAxisRow`,
  and `UnitManifestRow`, the row type of `unit_manifests`. A row type wraps its `xbrl` type and
  adds the provenance and run columns of the contract. `FindingRow` holds the columns instead,
  because a `Finding` holds more fields than `findings` stores. The steps that write findings,
  `BuildFilingRows` and the series step, map a `Finding` to a `FindingRow`. `UnitManifestRow` has no
  `xbrl` type.
- `to_batch` builds the Arrow arrays column by column. It does not go through JSON. The prototype
  found that the `arbitrary_precision` feature of `serde_json`, which `xbrl` turns on, breaks the
  Arrow JSON decoder.
- `from_batch` takes the `schema_version` of the unit from its `unit_manifests` row. It rejects a
  batch whose fields differ from the schema of that version. Each row type keeps the schema of
  every version that a stored unit can hold, because a unit stays current until a replay.
- A field that an older version lacks is an `Option` in the row type, and `from_batch` sets it to
  `None` for a unit of that version.
- `DigestRow` is a separate trait. A type can have a digest without an Arrow form, for example the
  fixture rows of the golden test.
- `PartOrder` is a separate trait too. It gives the row group key and the sort key of a row in a
  part, both as `ByteForm` bytes. A part sorts by the row group key, then by the sort key, and
  starts a new row group where the row group key changes. `candidates`, `filing_templates`,
  and `standardized_facts` have `entity_bucket` as their row group key, and sort by their row key
  ([ADR 0059](../../../docs/adr/0059-entity-bucket-in-standardized-facts.md)). `as_is_facts`,
  `filings`, `member_labels`, `taxonomy_elements`, and `segment_axes` sort by the row key, and
  `findings` sorts by the digest group, then the row key. The sort keys of `as_is_facts`,
  `filings`, `candidates`, `filing_templates`, and `member_labels` start with `filing_id`. The sort key of a finding
  starts with `filing_id`, or with `entity_scheme` and `entity_id` if the finding has no filing.
  `as_is_facts`, `filings`, `findings`, `member_labels`, `taxonomy_elements`, and `segment_axes`
  have no row group key.

### Schema Tests

Each dataset has three tests:

1. **Round trip.** Rows to a batch and back give equal rows. The fixture covers a numeric value at
   38 digits, text with non-ASCII characters, `Infinite` decimals, and a row with every nullable
   field empty.
2. **Snapshot.** The schema prints as text, one line per field: name, type, and nullability. The
   printer belongs to `sec::datasets`, not to the `Display` of Arrow, which changes between releases.
   The text is checked in. A change of the text needs a new `SCHEMA_VERSION`.
3. **Folder labels.** No field name equals a folder label of the path of the dataset: `source` and
   `unit_key`, or `execution` and `task` for `unit_manifests`.

### Rules of a Write

The writer takes the unit key, the inputs, the row stream, and the run context. It follows the four
rules of the contract in this form:

1. **Digest.** It computes `input_digest` from the sorted list of input keys and SHA-256 values:
   the SHA-256 over the `ByteForm` of a list of structs, one per input, each with its key and the
   hex text of its SHA-256, sorted by key, then by SHA-256
   ([ADR 0055](../../../docs/adr/0055-byte-form-of-input-digest.md)).
2. **Skip.** It reads the current unit of the key through the silver reader. If that unit has the
   same `input_digest` and `transform_version`, it writes nothing and reports the unit as skipped.
   The writers of one task take their current units from one read of the list files.
3. **Parts.** It writes each part to
   `<dataset>/source=<source>/unit_key=<key>/<digest16>-v<version>/<execution_id>-<attempt>/part-<n>.parquet`
   through `WriteRepository::persist`. The series datasets leave out `source=`. Each part:
   - sorts its rows by `filing_id`, then by the value key, or by `entity_bucket`, then
     `filing_id` for `candidates` and `filing_templates`, or by `entity_bucket`, then the entity for
     `standardized_facts`. A finding with no filing sorts by its entity.
   - has row groups of about 100,000 rows. `candidates`, `filing_templates`, and
     `standardized_facts` start a new row group at each change of `entity_bucket`.
   - uses zstd at level 3.
   - holds the footer entries `dataset`, `schema_version`, `unit_key`, and `transform_version`,
     through `WriterProperties::set_key_value_metadata`.
   - `write_part` writes one part and returns its `UnitFile`: the path, the row count, the size,
     and the CRC32C in base64 of its 4 big-endian bytes.
4. **List row.** It writes the `unit_manifests` row last, to
   `unit_manifests/execution=<execution_id>/task=<n>-<attempt>.parquet`, with the size and CRC32C of
   each part as the writer computed them. It sets `written_at` to the later of the time now and the
   `written_at` of the current unit plus 1 ms ([ADR 0032](../../../docs/adr/0032-one-writer-per-silver-unit-key.md)).

A transform task writes one unit key in each of six datasets: `as_is_facts`, `filings`,
`candidates`, the filing rows of `findings`, `member_labels`, and `filing_templates`. A series task
writes one unit key in `standardized_facts` and one in `findings`. Each task writes the `unit_manifests` rows of its units
in its one list file, at its end. So the units of one task appear together, or not at all.

The writer never holds a whole unit. It flushes a part when the rows of the part reach about 256
MB of input text, and drops them. For each digest group, it keeps only the 32-byte hash.

In the code, `UnitWriter::start` and `UnitWriter::start_from` run rules 1 and 2. `start` reads the
list files, and `start_from` takes a snapshot. `UnitWriter::push_groups` takes the rows of whole
digest groups, and `UnitWriter::finish` writes the last part and computes `content_digest`.
The size of the rows is the length of their `ByteForm`, so a part flushes at 256,000,000 bytes of
that form, after a call and so on a group boundary. `write_task_manifest` runs rule 4 for the units
of one task.

`TransformUnitWriter` writes the six units of one key of a transform task. It starts one
`UnitWriter` per dataset with the same `UnitSpec`, and skips the key if all six skip. If only some
skip, it writes the others, so a new dataset gets its unit at an unchanged `transform_version`
([ADR 0033](../../../docs/adr/0033-byte-form-of-content-digest.md), Amendment 3). It takes the
`FilingRows` of one filing at a time, and pushes the rows of each dataset as one digest group. It
adds the dropped rows of each filing to `dropped_rows` of `as_is_facts`. It adds the rows that the
reader dropped before any parse to `dropped_rows` of `as_is_facts` and `filings`, each from its own
`SourceCounts`. It counts each rejected filing in `dropped_rows` of both datasets, and its `finish`
fails the unit if too many filings are rejected. The caller gives the `source_rows` of
`as_is_facts` and `filings` at the end. `candidates`, `findings`, `member_labels`, and
`filing_templates` get neither count.

### The Silver Reader

One reader serves every Rust caller. It reads `unit_manifests` and never lists a dataset folder.

- `current_units(dataset, source)` takes, per unit key, the unit with the latest `written_at`.
- `read_unit_snapshot(keep)` takes the current units of every dataset and source whose rows `keep`
  accepts, from one read of the list files. `UnitWriter::start_from` takes the current unit of its
  key from the snapshot. So the writers of one task share one read.
- `current_units_as_of(dataset, source, t)` takes the units with `written_at` at or before `t`.
- `series_units(dataset)` takes the newest `series_base` of a run that counts, and every
  `series_delta` of a run that counts after it, as "Series Deltas" of the contract says. It groups
  the series units of the dataset by `computed_at`, so a run is the units of one plan, and keeps
  per `unit_key` the unit with the latest `written_at`. A run counts when each unit has a
  `computed_at` and a `run_tasks` equal to the count of its unit keys. If no `series_base` run
  counts, the call returns no unit
  ([ADR 0095](../../../docs/adr/0095-series-run-is-the-units-of-one-computed-at.md)).
- `read_plan_units(keep)` serves the series plan step. From one read of the list files, it takes the
  units of `series_units` of every dataset, and the current units whose rows `keep` accepts. It
  empties the `inputs` of each row as it reads the row. A series unit names every part that its task
  read, so the `inputs` of many series runs take tens of MiB.
- Each of these calls reads the bytes of up to 16 list files at once. It decodes one list file at a
  time, in key order, and keeps only the rows it returns
  ([ADR 0147](../../../docs/adr/0147-sixteen-list-files-at-once.md)).
- `read_entities(files)` reads each part whole, checks its size and CRC32C against its entry, and
  decodes only the columns `entity_scheme` and `entity_id`. It returns the set of entities.
- `read_rows::<R>(unit, filter)` reads each part whole through `ReadRepository`, checks its size
  and CRC32C against its entry in `files`, skips the row groups that the filter excludes by their
  statistics, and returns rows of type `R`. It decodes
  with the `schema_version` of the unit, so a unit of an older version reads into `R`.
- `read_files::<R>(dataset, schema_version, files, filter)` reads as `read_rows` does, for a unit
  that a plan names by its files. `read_files_with_inputs` also returns the path and the SHA-256 of
  each part, which a series unit lists in its `inputs`.
- The filter is `RowFilter::All`, `RowFilter::EntityBuckets(set)`, `RowFilter::Entities(set)`,
  or `RowFilter::EntitiesInBuckets { buckets, entities }`. The bucket filter skips each row group
  whose minimum and maximum `entity_bucket` hold no bucket of the set, and drops the other rows of
  the kept row groups. The entity filter decodes the entity columns first, and the other columns
  only for the rows of the set. `EntitiesInBuckets` skips the row groups as the bucket filter does,
  and keeps the rows as the entity filter does. `ReadSeriesInputs` uses it on the `candidates`,
  `filing_templates`, and `standardized_facts` parts, so a delta task with entities in many buckets holds only the rows of
  its entities.
- The current facts rule of the contract, one unit per filing, runs on top of these calls.
  `current_filings_and_candidates` holds it for the `filings` and `candidates` rows of the series
  step. It ranks each unit with `UnitPreference`: instance, then quarterly Notes, then monthly
  Notes. It copies `accepted` from the Notes `filings` row to a kept instance filing and its
  candidates. The caller passes only current units. `kept_units` returns the rank of the unit it
  keeps per filing, so a reader of the `findings` of the same units keeps the `Conflict` rows of
  that unit. `current_templates` keeps one `filing_templates` row per filing and dimensions, by the
  same rank, from the units that have a row of the filing.

## Byte Form of `content_digest`

[ADR 0033](../../../docs/adr/0033-byte-form-of-content-digest.md) sets the form. The code lives in
`sec::shared::row_digest`:

- `ByteForm` is a byte buffer with one method per Arrow type of the contract, for example
  `decimal(&BigDecimal)` and `date(jiff::civil::Date)`, plus `null()`, `list(len)`, and `struct_(fields)`.
- Each `DigestRow` writes its columns in schema order and skips `execution_id`, `loaded_at`, and
  `computed_at`.
- The writer hashes one digest group when the group is whole. The filing step hands over one whole
  filing, and the series step one whole entity. So the writer calls `group_hashes` on the rows of
  one group, and keeps the `GroupHash`: the group ID and the hash. At the end of the unit,
  `content_digest` sorts the pairs and computes the digest. If two pairs have one group ID, it
  returns `DuplicateDigestGroup`, because the digest would then depend on the split.
- The golden test `content_digest_golden` holds one fixture unit with every column type, and a table
  of `transform_version` to expected digest. It pins the print rules, the sort order, and the frame.
  `TRANSFORM_VERSION` holds the version of the build.
- Each dataset has its own golden test in the module of its row type. The test compares the digest
  of the fixture rows with the entry of the dataset in `GOLDEN_DIGESTS` of `datasets/fixtures.rs`.
  It pins the columns of the row and their order. A new `DigestRow` type adds its entry and its test.

## The Series Step

### Entity Buckets

`entity_bucket` is `xxh3_64` with seed 0 over the UTF-8 bytes of `entity_scheme`, `:`, and
`entity_id`, modulo 64. The split of a Notes file uses the same hash with a fixed seed, so no
second hash enters the code. The count 64 comes from "Cloud Run Sizing" of the contract. A run with
`n` tasks gives task `t` the buckets `b` with `b mod n = t`.

### Per Entity

`xbrl::core::series::standardize_series(candidates, filings, assignments, conflicts, required, registry) -> SeriesOutcome`
runs the rules of one entity. First, `with_restored_years(candidates)` gives an amount of a year the dates of the
year, if the filing gives it only the dates of the fourth quarter
([ADR 0202](../../../docs/adr/0202-a-year-filed-only-as-a-quarter.md)). Next, `without_years_as_quarters(candidates)`
drops each fourth quarter that holds the amount of the year ([ADR 0197](../../../docs/adr/0197-a-year-with-the-dates-of-a-quarter-gives-way.md)). Then
`without_contradicted_totals(candidates, &templates)` drops each total that its parts and the income contradict
([ADR 0179](../../../docs/adr/0179-a-contradicted-total-gives-way.md)). Last, `without_mislabeled_totals(candidates)`
drops each other comprehensive income that is the comprehensive income or the net income, and a value near the
net income if the period, or the year of the nine months, holds such a total
([ADR 0210](../../../docs/adr/0210-a-mislabeled-comprehensive-income-gives-way.md)). The steps below
read the candidates that are left, except step 8, which reads all of them. The order is:

1. `newest_filing(candidates)` gives the `Series`: step 3 of the dedup order.
2. `derive_q4(&series, candidates)` gives the fourth quarters.
3. `derive_from_closed_groups(&series, &fourth_quarters, &templates)` gives the roll-up values, for each unit
   on its own ([ADR 0221](../../../docs/adr/0221-a-closed-group-derives-in-each-currency.md)). Steps 2 and 3 are step 4 of
   the dedup order.
4. `sum_segments(candidates, &series, &added, registry)` gives the segment sums, for example the cash of
   Berkshire Hathaway. No rule derives a value from them.
5. `added` is the fourth quarters, then the roll-up values, then the segment sums.
6. `check_roll_ups(&series, &added, &templates)` gives `RollUpMismatch`, `NegativeOther`, `MixedStarts`,
   `MixedScopes`, and `RollForwardMismatch` findings.
7. `check_all_sums(&series, &added)` gives `SumMismatch` findings.
8. `check_required(&series, &added, candidates, filings, required, &templates)` gives `MissingRequired`
   findings. Steps 6, 7, and 8 take the same `added`.
9. `check_chronology` runs on the series with `added` merged in, with `conflicts` as the findings of
   dedup. It gives `Gap`, `Overlap`, `MissingReport`, `Restatement`, and `SuspiciousPeriod`, then
   the conflicts.

`SeriesOutcome` holds the standardized facts of step 9 and the findings of steps 6 to 9.
`standardize_series` returns no error, because none of the functions it calls returns one.

- `candidates` holds one `candidates` unit per filing, by the current facts rule of the contract.
- `filings` holds the `filings` rows of the entity, for the forms and the fiscal year end.
- `assignments` holds the industry templates of the filings, and `templates` is the `PeriodTemplates` of
  them. The series step passes one assignment per filing and dimensions, by `current_templates`. A
  period whose filings have no template takes the groups that hold for every company.
- `conflicts` holds the `Conflict` rows of `findings` with `step = filing` for the filings of
  `candidates`. The series step writes them again with `step = series`.
- `required` holds `UsGaap::required_concepts()`.
- `registry` gives the kind of each segment axis. The state `StandardizeSeries` passes the registry of the
  context of the task.

Segment values pass through step 1 with their dimensions. Step 4 reads them. The other steps from 2 to 9 read
only values without dimensions, by the rules of each function. The series step never calls `segment::reconcile`, so
silver gets no line of the segment reconciliation
([ADR 0030](../../../docs/adr/0030-segment-reconciliation-per-report.md)). A test runs the series
step on a filing with segment values and asserts that no output row carries a rule that
`ReconciliationLine::role_rule` returns.

The state `StandardizeSeries` then adds the `ProductTotal` findings of
`xbrl::core::product_level::product_total_findings` on the candidates of the entity. It takes the
registry from the context of the task: the `us-gaap` plug-in and its segment axes
([ADR 0121](../../../docs/adr/0121-product-totals-as-findings.md)).

### The Super-State

The series step is a super-state per set of buckets, run once per task. `run_series_task` of
`sec::implementations::series_machine` runs its four states in order, and moves from one to the
next by the `TryFrom` transitions:

| State | Input | Output |
| ----- | ----- | ------ |
| `ReadSeriesInputs` | The plan, the task index | The candidates, filings, templates, conflicts, and current series rows of the entities of the task |
| `StandardizeSeries` | The inputs per entity | One `SeriesOutcome` per entity |
| `CompareWithCurrent` | The outcomes and the current rows | The rows to write, with `change` and `computed_at` |
| `WriteSeriesUnit` | The rows to write | A `WrittenSeriesTask`: the unit key, the row counts of the units of the task, and the count of units an earlier attempt wrote |

- `ReadSeriesInputs` reads every `candidates` part of the plan. In the row groups of the buckets
  of the task, it decodes only the rows of the entities of the task. It reads the
  `filing_templates` rows and the current `standardized_facts` rows the same way. It reads the `filings` and `findings` units of the plan with `RowFilter::Entities`, which decodes the
  `entity_scheme` and `entity_id` columns of a part first, and the other columns only for the
  rows of the entities of the task. It keeps the `filings` and `candidates` rows of one unit per
  filing, one `filing_templates` row per filing and dimensions, and the rows with `step = series`. It keeps a `Conflict` row with `step = filing` only
  from the unit that `kept_units` keeps for the filing. A base reads no unit of a series run,
  because it compares with no current row. The state keeps the path and the SHA-256 of each part
  it reads, for the `inputs` of the units of the task.
- `StandardizeSeries` runs `standardize_series` on N worker threads, one entity at a time. It
  passes no conflict to `standardize_series`, which would append the conflicts to its findings
  unchanged. The `Conflict` rows pass through as rows, and `CompareWithCurrent` writes them again
  with `step = series`.
- `CompareWithCurrent` turns the facts of each entity into `standardized_facts` rows, and its
  findings and `Conflict` rows into `findings` rows with `step = series`. It calls
  `compare_series` per dataset. A delta passes the current rows. A base passes no row, so it writes
  every row with `change = new`. Its error `FailedSeriesCompare` names the entity next to
  the `SeriesCompareError`.
- `WriteSeriesUnit` writes the `standardized_facts` and the `findings` unit of the task, also with
  no changed row, so each task of the run has its units. It also writes the list file of the
  task. Both units have the unit key of the task, the
  kind `series_base` or `series_delta`, the `computed_at` and `run_tasks` of the plan, and each
  part that the task read as an input. A base has the ingestion mode `backfill`, a delta
  `incremental`. A retry skips a unit that an earlier attempt wrote with the
  same inputs, by rule 2 of a write.
- A bucket holds about 0.9 million candidate rows (estimate: about 450,000 filings of about 130
  candidate rows each, over 64 buckets). On synthetic data of 58.6 million candidate rows, one base
  task with 783,552 candidate rows peaks at 2,304 MiB. The read alone, in its own process, peaks at
  1,874 MiB. On real data, a base task peaks at about 2.7 GiB, and delta tasks run out of
  memory at 4 GiB. A series task gets 8 GiB and 2 CPU
  ([ADR 0081, Amendment 1](../../../docs/adr/0081-memory-of-a-series-task.md#amendment-1-a-series-task-gets-8-gib-and-2-cpu)). The example `series_measure` of `sec`
  gives these numbers. The worker threads of `StandardizeSeries` borrow the candidates, so a task
  holds them once. The `Conflict` rows and the current rows sit in the input and in the output of
  the state, so a task holds them twice.

## Series Runs and Deltas

### The Series Plan

The plan step of a series run, `sec::jobs::series::plan_series`, reads the clock once. The time is
the plan ID, the `computed_at` of the run, and the start of the lease. The step reads
`unit_manifests` and the plan of the latest run that counts, takes the lease `series`, and writes
the plan. It takes the lease after the reads, because the expiry depends on `run_tasks`. So another
run can plan, run, and free the lease while the step reads. After `acquire`, the step lists the
plans of `series` and reads the list files a second time. This read gives the counted series units
and the units that decide `unit_keys`. If a plan is at or after its plan ID, or the counted units
differ, its reads are stale: it fails with `StaleSeriesPlan`, writes no plan, and returns the
generation of the lease
([ADR 0073](../../../docs/adr/0073-series-plan-step-reads-before-the-lease.md)). If a read or the write of
the plan fails after `acquire`, the step fails with `FailedAfterLease`, which holds the generation
and the inner error. An error before `acquire` holds no generation, because the step holds no lease.
`SeriesPlanStepError::lease_generation` returns the generation of `StaleSeriesPlan` and
`FailedAfterLease`, so the caller can delete the lease. The plan:

| Field | Meaning |
| ----- | ------- |
| `plan_id`, `computed_at` | The ID of the run, and its start time. The plan ID is the plan time, printed as `YYYY-MM-DDTHHMMSS.mmmZ`, for every job kind. For a series run, it equals `computed_at`, which every task writes |
| `mode` | `base` or `delta` |
| `run_tasks` | The task count. A delta run has `ceil(entities / 100)` tasks, at least 1 and at most 64. A delta with no entity has one task, which writes an empty `series_delta` unit, so the run counts. A base run has 64 |
| `unit_keys` | The unit key of each task, in task order: task `t` writes its units with the key at index `t`. See [Mode](#mode) for the keys ([ADR 0071](../../../docs/adr/0071-unit-keys-in-the-series-plan.md)) |
| `transform_version` | The version of the binary |
| `inputs` | The current `candidates`, `filings`, `filing_templates`, and `findings` units, and the units of the current series rows. The `findings` units hold the `Conflict` rows that the tasks copy. Each holds the dataset, source, kind, key, schema version, and `files` of its `unit_manifests` row |
| `entities` | The entities to compute, each with its `entity_scheme`, `entity_id`, and `entity_bucket` |

`sec::jobs::series::SeriesPlan` is the plan, and its JSON form has one key per field. A decode
fails with `InvalidSeriesPlan` if `unit_keys` does not hold `run_tasks` keys.
`sec::datasets::series_plan` holds the decisions of the plan: `series_mode`, `changed_units`,
`run_tasks`, `unit_keys`, and `plan_id`. They read no store, so the plan step passes them the rows
it read, the file paths of the `candidates` and `filing_templates` units, and the entity sets of
[Entity Set of a Delta](#entity-set-of-a-delta).

Every task reads the plan, not `unit_manifests`. So every task of a run reads the same units, even if
a transform run writes during the series run.

`sec::jobs::series::run_series_job_task` runs one task of the worker step:

1. It reads the lease through `LeaseRepository::current`, and fails with `LostLease` if the lease
   does not cover the task. The check is the check of a transform task. See
   [One Writer per Unit Key](#one-writer-per-unit-key).
2. It reads the plan, and takes the entities of its task index.
3. It runs `run_series_task` of [The Super-State](#the-super-state).

A series task writes no done object. Rule 2 of a write ([Rules of a Write](#rules-of-a-write))
skips the units that an earlier attempt wrote, so a retry writes nothing twice.

### Mode

The plan step picks `base` if one of these holds. Otherwise it picks `delta`.

- No run that counts wrote a `series_base`.
- The newest `series_base` of a run that counts has another `transform_version` than the binary.
- The entity set of a delta covers more than half of all entities with a current `candidates`
  unit. A delta that rewrites most rows costs as much as a base, and the next read then starts from
  the new base.
- The operator sets `ARKAD_SERIES_MODE=base`.

A base run computes every entity with a current `candidates` unit. It writes each row with
`change = new`, and each open finding again with `change = new`. If `unit_manifests` holds no
`series_base` unit, the run has the unit keys `base-t<n>`. Otherwise it has
`base-<computed_at>-t<n>`, as the contract gives them. So a base that follows a failed base gets new
keys, and rule 2 of a write cannot skip its tasks. A test of the plan step covers this case.

### Entity Set of a Delta

The plan step compares two sets of units, for `candidates` and for `filing_templates`:

- **Now:** the current units, by the current facts rule.
- **Then:** the units of the dataset in the `inputs` field of the plan of the latest run that counts.
  The plan ID of a series run is its `computed_at`, so the plan step finds that plan from the
  `computed_at` of the run in `unit_manifests`. The control bucket keeps every plan.

The entity set is the entities of each unit in "now" and not in "then", plus the entities of each
unit in "then" and not in "now". The second part covers a unit that a replay replaced, so an entity
that the replay drops gets `removed` rows. The plan step reads the entities of a unit from its
`entity_scheme` and `entity_id` columns only, through `read_entities` of `sec::datasets`. It reads
each `candidates` unit of "now" once, and each one of "then" that is not in "now". Of
`filing_templates`, it reads only the units that are in exactly one of "now" and "then". So a new
template marks its entity also if no candidate changed. It keeps two sets: the entities of all current
`candidates` units, and the entities of the changed units. An entity is in many units,
so the memory of the step grows with the count of entities, not with the count of units
([ADR 0130, Amendment 1](../../../docs/adr/0130-memory-of-the-series-plan-step.md#amendment-1-the-plan-step-holds-no-series-inputs-and-one-entity-set)).

Each unit with a `written_at` after the `computed_at` of the latest run that counts is in "now" and
not in "then". So the set holds every unit that the contract asks for. It also holds a unit whose
`written_at` lies before that `computed_at` but whose `unit_manifests` row appeared after the plan
of that run read the list. A rule by time alone misses such a unit.

### Compare

`CompareWithCurrent` compares per key of the contract, for each entity of the task:

| Current row | New row | Written |
| ----------- | ------- | ------- |
| None, or `removed` | Present | The new row, `change = new` |
| Present | Present, other byte form | The new row, `change = changed` |
| Present | Present, same byte form | Nothing |
| Present | None | A copy of the current row, `change = removed` |

- Two rows have the same byte form if their bytes of [ADR 0033](../../../docs/adr/0033-byte-form-of-content-digest.md)
  are equal without the run columns, `computed_at`, and `change`.
- For `findings`, a finding is current while it is open. A new finding gives `new`. A new `reason` of
  a finding that is not from a check, a new `confirmed_by`, or a new `confidence` gives `changed`. An open finding that the run does not give again
  gives a copy with `change = resolved`.
- A row of `findings` with `step = filing` is not a current row. So the first series run writes a
  copied `Conflict` as `new`, and no series run resolves a finding of the parser.
- Every written row gets the `computed_at` of the plan and the run columns of the task. A copy keeps
  every other column of the row it copies.
- `sec::datasets::compare_series` runs the table for the rows of one entity, through the trait
  `SeriesRow` of `StandardizedFactRow` and `FindingRow`. It fails with `DuplicateRowKey` if two new
  rows share a key, because a key has one current row.
- The compare also fails with `UnexpectedLaterRow` if a current row has a `computed_at` after the
  `computed_at` of the run. A read keeps the row with the latest `computed_at`, so no read would
  take the rows of the run. The lease of the plan step keeps two runs from overlapping, so this
  error means the lease failed.
- Each task writes its `series_delta` unit with the key `<computed_at>-t<n>`, also with no changed
  row. `<computed_at>` prints as `YYYY-MM-DDTHHMMSS.mmmZ`, so two runs in one minute get two keys.
- Each task writes with its own `execution_id`. The run counts when `unit_manifests` holds
  `run_tasks` distinct unit keys of its `computed_at`. Until then, no read takes its units, and the
  next plan compares against the run before it.

## One Writer per Unit Key

[ADR 0032](../../../docs/adr/0032-one-writer-per-silver-unit-key.md) sets the rule. The parts in
the code:

- `LeaseRepository::acquire(kind, plan_id, expires_at)` creates `leases/<kind>` in the control bucket
  if absent. It replaces the object if its expiry passed. Otherwise it returns `LeaseHeld` with
  the plan that holds it.
- The plan step computes `expires_at`: the time of the clock read that gives the plan ID, plus
  `ceil(units / parallel tasks)` times the task timeout times the attempts per task, plus 20
  minutes ([ADR 0032](../../../docs/adr/0032-one-writer-per-silver-unit-key.md), Amendment 2). The
  20 minutes cover the rest of the plan step, at most 10 minutes, and the start of the worker step.
  The series plan step reads the clock before it reads the entities of the `candidates` units, so
  for a series run the 10 minutes also cover those reads. For 80 Notes files,
  8 parallel tasks, a timeout of 1 hour, and 2 attempts, that is 20 hours and 20 minutes.
- Each worker task calls `LeaseRepository::current(kind)` before its first write. It fails with
  `LostLease` if no lease is stored, the lease names another plan, or less than one task timeout
  plus 1 minute remains before the expiry. Cloud Run stops an attempt at its timeout, so the task ends before
  the expiry. The minute covers clock skew between the task and the next plan step.
- The workflow deletes the lease after the worker step, with the generation that `acquire` returned.

The control bucket holds the leases and the plans. It is not the silver bucket, so the cleanup of
unread silver files never meets a control object.

## The Parallel Plan

### Jobs and Steps

[ADR 0034](../../../docs/adr/0034-transform-jobs-chained-by-a-workflow.md) sets the chain. Three
binaries run the steps, each in its own image ([ADR 0002](../../../docs/adr/0002-static-binaries.md)):

| Binary | Step | Plan | Tasks of the worker step |
| ------ | ---- | ---- | ------------------------ |
| `transform` | `ARKAD_JOB_STEP=plan` | Lists the units, see [Where Units Come From](#where-units-come-from) | One per unit |
| `transform` | `ARKAD_JOB_STEP=work` | | Task `i` takes unit `i` of the plan |
| `series` | `ARKAD_JOB_STEP=plan` | See [The Series Plan](#the-series-plan) | `run_tasks` |
| `series` | `ARKAD_JOB_STEP=work` | | Task `t` takes its buckets |
| `checks` | One step. It writes no silver unit, so it takes no lease | | Set by the design of the checks |

- The plan of `transform-notes` sorts the Notes files by size, largest first, so the largest files
  get the lowest task indexes. With more than one parallel task, Cloud Run does not keep the index
  order ([ADR 0035](../../../docs/adr/0035-one-task-per-notes-file.md), Amendment 1). So the order
  is a hint, and the job does not rely on it.
- The workflow passes `ARKAD_PLAN`, the plan ID, to the worker step.
- `transform` and `series` read `CLOUD_RUN_TASK_INDEX`, `CLOUD_RUN_TASK_COUNT`, and
  `ARKAD_JOB_STEP`. In the worker step, the binary also reads `ARKAD_PLAN`. `transform` also reads
  `ARKAD_JOB_KIND`, and its plan step reads `ARKAD_UNITS`, `ARKAD_FROM`, and `ARKAD_TO`. `series` also reads `ARKAD_SERIES_MODE`. The design of the checks names the variables of
  `checks`. Each binary passes the values to the runner and to the source as arguments. The runner,
  the source, and the states read no environment variable.
- The task runner sits outside the state machine, as the facade of extract does. It starts one
  machine per filing and runs them on its threads. No machine forks or joins.
- The binary `transform` runs the job that `ARKAD_JOB_KIND` names: `transform-notes` or
  `transform-daily`. A run without the variable fails at startup. The lease terms of
  `transform-notes` set 8 parallel tasks of 4 GiB
  ([ADR 0098, Amendment 3](../../../docs/adr/0098-eight-parallel-series-tasks.md#amendment-3-eight-notes-tasks-of-4-gib)).
  Those of `transform-daily` set 4 parallel tasks. Both set a task
  timeout of 1 hour and 2 attempts per task. `ARKAD_STORAGE_ROOT` names the raw store, a path
  or `gs://bucket/prefix`, `data` if it is unset or empty. `RawStore` reads it through the
  filesystem or the GCS backend.
- `transform` and `series` build their stores at startup through the shared `RunStores`.
  `ARKAD_DATASET_ROOT` names the datasets, `datasets` if unset or empty. `ARKAD_CONTROL_ROOT` names
  the plans, the done objects, and the leases, `control` if unset or empty. Each names a path or
  `gs://bucket`, and the scheme picks the backend
  ([ADR 0091](../../../docs/adr/0091-store-location-scheme-picks-the-backend.md), with
  Amendment 1):

  | Location | Datasets and control store | Leases |
  | -------- | -------------------------- | ------ |
  | A path | `WriteOnceFilesystemRepository` | `FilesystemLeaseRepository` under the path |
  | `gs://bucket` | `WriteOnceGcsRepository` | `GcsLeaseRepository`, the object `leases/<kind>` of the bucket |

  The workflow `leased-job` reads the lease in the control bucket with its GCS generation. A run
  checks both locations and builds every GCS client before it creates a root, so a failed check or
  client creates no root. These values fail at startup:
  - A path in `ARKAD_DATASET_ROOT` or `ARKAD_CONTROL_ROOT` on Cloud Run, where `CLOUD_RUN_JOB` is
    set: `MissingGcsLocation`. A path on Cloud Run is a bucket mount, which has no hard links.
  - A `gs://` location with a prefix, such as `gs://bucket/a`: `UnsupportedPrefix`. The GCS
    stores write at the root of the bucket, where `leased-job` reads `leases/<kind>`.
  - A value that names no location: `InvalidStoreLocation`.
- A task of the worker step also reads `CLOUD_RUN_TASK_ATTEMPT`, 0 if unset. The attempt is part
  of the names of its folder and its list file. Each task takes a new random `execution_id`, so
  each task writes its own list file `unit_manifests/execution=<execution_id>/task=<n>-<attempt>.parquet`.
- The Notes listing hands out every stored Notes file, so `ARKAD_UNITS`, `ARKAD_FROM`, and
  `ARKAD_TO` change no plan of `transform-notes`. The plan step of `transform-notes` still parses
  them, so a value that fails the plan step of `transform-daily` fails it too.
- The plan step of `transform-daily` lists one of three sets of filings:

  | Variables | Lists | Ingestion mode | Range in the plan |
  | --------- | ----- | -------------- | ----------------- |
  | None set | The window of the daily indexes of the four days that end yesterday in New York | `incremental` | None |
  | `ARKAD_UNITS=all` | Every stored filing | `backfill` | None |
  | `ARKAD_FROM`, and optionally `ARKAD_TO` | The daily indexes of the days of the range | `incremental` | `filed_date_range` |

  `ARKAD_FROM` and `ARKAD_TO` take the form of `daily_filings`: a date, `yesterday`, or
  `yesterday-N`. An unset `ARKAD_TO` means yesterday. A lookback run sets the same range for
  `daily_filings` and then for `transform-daily`, so it loads the filings that the SEC added to
  past daily indexes ([ADR 0083](../../../docs/adr/0083-lookback-run-writes-incremental.md)). A
  value of `ARKAD_UNITS` other than `all`, a range that does not parse, or `ARKAD_UNITS=all` with
  a range fails the plan step at startup. The plan step logs `units` (`window`, `all`, or
  `range`), `ingestion_mode`, and `filed_date_range`.
- A plan of a range also holds the units that it carries over from the latest plan, so it can hold
  days outside the range.
- The worker step of `transform-daily` takes the ingestion mode and the range from the fields
  `ingestion_mode` and `filed_date_range` of the plan, and reads none of `ARKAD_UNITS`,
  `ARKAD_FROM`, and `ARKAD_TO`. A task checks the lease before it reads the mode, as
  `run_task` does, so a lost lease fails as `LostLease`. A plan without the field fails each task with
  `MissingIngestionMode` before its unit starts, so the next plan carries the units over. The
  worker step logs `ingestion_mode` and `filed_date_range`. A plan of `transform-notes` holds no mode, because each unit
  takes the mode of its Notes file
  ([ADR 0070, Amendment 4](../../../docs/adr/0070-shape-of-a-transform-plan.md#amendment-4-a-plan-holds-the-ingestion-mode-of-its-run)).
- The plan step logs `transform_plan_written` with the plan ID, the lease generation, and the
  number of units. A run without units logs `transform_plan_empty` and takes no lease. Both end
  with success. After the plan step, the workflow reads `leases/<kind>`. It starts the worker step
  only if the lease exists, names the latest plan, and expires later than one task timeout plus 1
  minute from now. Otherwise it ends without a worker step
  ([ADR 0070, Amendment 3](../../../docs/adr/0070-shape-of-a-transform-plan.md#amendment-3-the-workflow-learns-of-a-run-without-units-from-the-lease)).
  The workflow `leased-job` runs these steps for each job kind
  ([ADR 0085](../../../docs/adr/0085-one-workflow-runs-each-leased-job.md)). Its steps are in
  [`deploy/README.md`](../../../deploy/README.md), "A Run of `leased-job`".
- The binary `series` runs the job kind `series`, with the roots of `transform`. Its lease terms
  set 4 parallel tasks, a task timeout of 30 minutes, and 2 attempts per task
  ([ADR 0098, Amendment 2](../../../docs/adr/0098-eight-parallel-series-tasks.md#amendment-2-four-series-tasks-of-8-gib)).
  `ARKAD_SERIES_MODE=base` asks the plan step for a base run. Unset asks for none, and another
  value fails the plan step at startup.
- If `plan_series` fails while it holds the lease, the plan step deletes the lease with the
  generation of the error. After a first `StaleSeriesPlan`, it logs `series_plan_stale` as `warn`
  with the job kind, `asks_for_base`, and the attempt, and plans once more. A second `StaleSeriesPlan` or any other error fails the
  step ([ADR 0073](../../../docs/adr/0073-series-plan-step-reads-before-the-lease.md)) and logs
  `series_plan_failed`. If the delete of the lease fails, that log holds the error of
  `plan_series` as `plan_error` in its context. The step logs `series_plan_written` with the plan
  ID, the lease generation, the mode, `run_tasks`, and the number of entities. A task logs
  `series_task_finished` with its unit key, its entities, the row counts of its two units, and the
  units it skipped.

### The Release Job

The binary `taxonomy_elements` writes the `taxonomy_elements` unit and the `segment_axes` unit of
the vendored release, with its own image. It runs once per release, after a PR vendors a new
release. It is not a step of the chain of ADR 0034, and it takes no lease, because one person
starts it by hand.

- It runs one task with a new `execution_id` and attempt 0. So a retry writes into a new folder.
- `sec::datasets::write_release_units` builds the rows, writes each unit with `UnitWriter`, and
  then writes one list file for the units it wrote. Each unit has one digest group, the release.
- Each unit has two inputs. The first is the release ID with the release checksum. The second
  holds the SHA-256 over the byte form of the rows that the release checksum does not cover:
  `<release ID>/removed` over the removed rows of `taxonomy_elements`, and
  `<release ID>/segment_axes` over every row of `segment_axes`. A rerun with the same inputs and
  `transform_version` skips a unit by rule 2. Each unit skips on its own.
- The unit key is the release ID with `-` for `/`, for example `us-gaap-2026`
  ([ADR 0066](../../../docs/adr/0066-unit-key-of-a-release-unit.md)).
- `ARKAD_DATASET_ROOT` names the root of the datasets, `datasets` if it is unset or empty. The
  binary writes through `WriteOnceFilesystemRepository`.
- The `ingestion_mode` of the unit is `backfill`, because the job loads the whole release.

### Where Units Come From

The transform plan step takes its units through one port, `RawDocumentSource`, in
`sec::jobs::transform`. A source hands out references to stored raw documents: a `NotesArchiveRef`
for each Notes file, and a `FilingDocumentsRef` for each filing. The workflow only starts a run
([ADR 0034](../../../docs/adr/0034-transform-jobs-chained-by-a-workflow.md)).

The port has two methods. `take` returns the references and a receipt. `acknowledge` takes the
receipt back after the plan step wrote its plan. Each backend sets its receipt: the IDs of the
queue messages, the position of the write log, or nothing for the listing
([ADR 0068](../../../docs/adr/0068-raw-document-source-receipt.md)).

| Backend | Hands out | Used for |
| ------- | --------- | -------- |
| Raw store listing | Each stored Notes file, or each filing of the daily indexes of the window of `daily_filings`, the last four days. With `ARKAD_FROM`, each filing of the daily indexes of the days of the range. With `ARKAD_UNITS=all`, every stored document. A filing counts if its daily index is stored and the store holds its instance | Runs until the queue exists, a lookback run, and a full replay |
| Raw write log | The entries of the write log of the raw store: from a checkpoint or, with `ARKAD_UNITS=all`, from the start | Normal runs and a full replay |
| Queue | The messages that extract publishes for each stored document | Normal runs |

The write log keeps every write, so a replay reads it. The queue keeps a message only until a
consumer acknowledges it, so it hands out new work and holds no history. This design sets the
port, not the format of the log. The log then becomes one more backend.

A replay always builds its units from the raw store as it is now. To read the past, use the read that
the contract defines: silver as it held the data at time T.

The checkpoint of the write log is a control object `checkpoints/<job kind>` in the control
bucket. Only a normal run moves it, under the lease of its job kind. A full replay does not move
it.

A plan step runs these steps on what its source hands out:

1. **Take.** The plan step takes every reference that its source hands out for its path.
2. **Group.** Each reference names its unit key. A `NotesArchiveRef` gives its `NotesPeriod`, for
   example `2024q1`. A filing gives the day of the daily index that lists it. That day is the filed
   date of the filing, unless the SEC lists a late filing in the index of a later day
   ([ADR 0070](../../../docs/adr/0070-shape-of-a-transform-plan.md), Amendment 5). Each distinct
   key becomes one unit and one task.
3. **Carry over.** The plan step adds each unit of the latest plan of its job kind whose task did
   not succeed. A task succeeds if it wrote the unit, or skipped it by rule 2 of a write. Each
   task records its result as a write-once object `plans/<job kind>/<plan id>/done/<unit key>`
   in the control bucket, after rule 4 of a write or after a skip by rule 2. If the object exists,
   the task counts its result as recorded. The carried units go through the same grouping, so a
   key is in a plan once. So a unit that failed runs again, and a skipped unit does not.
4. **Order and take the lease.** The plan step sorts the units by size, largest first, then by
   unit key. It then takes the lease of its job kind, with the expiry of `LeaseTerms` for the
   number of units. A held lease fails the step before it writes or acknowledges anything.
5. **Write the plan, then acknowledge.** The plan step writes the plan, then acknowledges the
   references: it acknowledges the messages of the queue, or it moves the checkpoint of the write
   log. From then on, the plan holds the work. A run can last hours, longer than a queue keeps a
   pulled message without an acknowledgement.

`sec::jobs::transform::plan_transform` runs these steps. It returns a `WrittenPlan`: the plan ID,
the `LeaseGeneration` that the workflow deletes the lease with, and the `TransformPlan`. If the run
has no unit, the step acknowledges the take, takes no lease, writes no plan, and returns `None`. The
binary then ends the workflow without a worker step. The step reads the clock after the take and
the carry-over, just before it takes the lease.

`sec::jobs::transform::run_task` runs one task of the worker step:

1. It reads the lease through `LeaseRepository::current`, and fails with `LostLease` if the lease
   does not cover the task. See [One Writer per Unit Key](#one-writer-per-unit-key).
2. It reads unit `i` of the plan.
3. If the done object of the unit exists, the task ends and does no work.
4. It writes the unit through the port `UnitWork`. The port returns whether it wrote the unit or
   skipped it by rule 2.
5. It writes the done object with `record_unit_done`. If the done object exists by then, the result
   counts as recorded.

A unit that fails writes no done object, so the next plan carries it over.

`NotesUnitWork` is the `UnitWork` of a Notes unit. It reads the Notes file of the period of the
unit key from the raw store, runs the threads of
[Threads Inside a Transform Task](#threads-inside-a-transform-task), finishes the six units, and
writes the list file of the task. The one input of each unit is the Notes file, with its key,
SHA-256, requested URL, and time of storage.

`FilingDayUnitWork` is the `UnitWork` of a filing day unit. It parses the unit key as the day of a
daily index. One `read_unit_snapshot` gives the current units of the day and the Notes units of
`filings`. `read_notes_industries` reads the latest SIC of each company from the current Notes
units of `filings`, for the filings without a SIC in a `submissions` file
([ADR 0146](../../../docs/adr/0146-sic-of-a-new-filing-from-its-notes-filings.md)). Then the work
reads the day twice ([ADR 0074](../../../docs/adr/0074-two-reads-of-a-filing-day.md)), and both reads
take the same SICs:

1. `read_filing_day_inputs` gives the inputs of the unit: each instance, label file, calculation
   file, and `submissions` file of the day. Each Notes file that gives a SIC is also an input. An input is a
   key and a SHA-256.
   The writer starts with them. If the day skips by rule 2, the work ends without a parse.
2. `write_filing_day` writes the six units. If its reader finds other inputs than the first read,
   the unit fails with `UnexpectedInputChange`, and the next plan carries it over.

The work then finishes the units and writes the list file of the task. The `ingestion_mode` of
each unit is the mode of the plan, which the caller reads with `read_plan_run` and gives.

Each read skips a filing of the daily index whose instance the store does not hold, so the unit
holds the other filings of the day. If the store holds no daily index of the date, the unit fails
with `MissingDailyIndex`, a `bad_unit`, and the next plan carries it over.

The plan is JSON with a list `units` in task order. Task `i` takes `units[i]`. Each unit holds
its `unit_key` and its `size_in_bytes`: the sum of the sizes of its Notes files, or 0 for a filed
date ([ADR 0070](../../../docs/adr/0070-shape-of-a-transform-plan.md)). For example:

```json
{"units":[{"unit_key":"2024q2","size_in_bytes":81234567},{"unit_key":"2024q1","size_in_bytes":70000000}]}
```

A plan of `transform-daily` also holds the field `ingestion_mode`, the mode of its run, and a
plan of a range holds the field `filed_date_range`. A plan of `transform-notes` has neither field.
For example:

```json
{"units":[{"unit_key":"2026-10-27","size_in_bytes":0}],"ingestion_mode":"incremental","filed_date_range":{"first_day":"2026-10-01","last_day":"2026-10-30"}}
```

A reference only names a key. The worker task builds the unit from every document of that key in
the raw store, not only from the filings of the references. For each filing in the stored daily
index `sec/daily-index/index.<YYYYMMDD>.json` of that day, the unit holds the filing if the store
holds the instance of the filing. So the unit does not depend on which references arrived in which
batch.

The transform never waits for a day to be complete. A filing that arrives later gives a new
reference, and the next run writes its day again, with every filing of the day. The contract covers
this case in "Replays": a late filing of a past day gives a new unit of the same key. A reference
that arrives twice changes nothing, because rule 2 of a write skips a unit whose inputs did not
change. A day unit holds about 10 MB of Parquet (measured: 10.2 MB for 167 filings), so a rewrite
costs little.

### Threads Inside a Transform Task

```mermaid
flowchart LR
    classDef th fill:#dae8fc,stroke:#6c8ebf
    R1["reader<br/>num.tsv"]:::th --> J["join by adsh"]:::th
    R2["reader<br/>txt.tsv"]:::th --> J
    J -- "one filing,<br/>bounded channel" --> F1["filing worker 1"]:::th
    J --> F2["filing worker N"]:::th
    F1 -- "rows of one filing" --> WR["writer"]:::th
    F2 --> WR
```

- **One reader per table stream.** Each reader inflates one table of the ZIP. The join hands one
  whole filing to the channel. A `filing_day` unit has one reader, which reads the instances of the
  day one after the other.
- **N filing workers.** Each worker runs the filing step on one filing: parse, standardize filing,
  and the rows of the filing. N is the number of cores of the task, at least 1. Measured on one
  thread, `2024q1` took 45.6 s, so N bounds cost, not the target.
- **One writer.** It receives the rows of whole filings and writes the parts of every dataset of
  the unit. It hashes each filing when it arrives.
- **Bounded channels** of 2 × N filings cap the memory. The largest filing has 27,529 rows in
  `num.tsv` of `2025q3` (measured).
- In the bucket split, the reader counts the filings of each pass. The writer checks the sum
  after the last filing ([ADR 0082](../../../docs/adr/0082-count-check-for-the-bucket-split.md)).

`sec::jobs::transform::write_notes_filings` runs these threads for a Notes unit. The writer runs on
the calling task and takes the rows through `TransformUnitWriter`. The counts of the reader reach
the writer in this order:

1. The reader thread reads `NotesMaps`, and runs `stream_filings`, or `bucket_filings` if the
   writer has the split `buckets`. It returns the counts of the split with the count of `sub` rows
   and of the filings it sent. It sends no count on a channel.
2. Each filing worker ends when the channel from the reader closes, or when the writer is gone.
   The channel to the writer closes when the last worker ends, and the reader thread ends.
3. The writer then joins the reader thread. It checks that it took as many filings as the reader
   sent. It adds `as_is_facts` and `filings` of the reader to `dropped_rows` of the two datasets.
   The rows of `num.tsv` and `txt.tsv` that the reader read, and the `sub` rows of `NotesMaps`,
   give `source_rows`.
4. During step 1, on `StreamEnd::Stopped`, the reader thread sends the restart message on the
   channel to the writer, and then runs `bucket_filings`. The writer restarts its units with the split `buckets`,
   and drops each outcome of the stream that arrives after the restart message.

So the counts reach the writer after every filing, and never on the channel of the filings. On an
error, the writer stops at the first error it receives, drops its channel, and joins every thread
before it returns. A rejected filing is no error of the loop: the writer counts it, and goes on
([`transform_per_filing.md`](transform_per_filing.md), "Rejected Filings").

`sec::jobs::transform::write_filing_day` runs the same threads for a `filing_day` unit, with the
filing workers and the writer loop of the Notes unit:

- The one reader is `read_filing_day`. It is async, and blocks its thread on each send. So it runs
  with `block_on` on a thread of its own, with a current-thread runtime for its reads. Each channel
  message is an `InstanceFilingInput`.
- The writer counts `source_rows` itself: the fact elements of each instance as `instance_facts`
  for `as_is_facts`, and one row per instance as `instances` for `filings`. A rejected instance
  counts too, so its drops balance the count. The reader drops no row before a parse, so the unit gets no reader drops.
- The function returns the `FilingDayEnd` of the reader, so the caller can compare its inputs with
  the inputs it started the writer with.
- `read_filing_day_inputs` runs the reader alone and drops every filing, to learn the inputs of
  the unit before the writer starts
  ([ADR 0074](../../../docs/adr/0074-two-reads-of-a-filing-day.md)).

The filings arrive at the writer in any order. So the content of each part can differ between two
runs. The rows of each part are sorted, and `content_digest` does not depend on the parts.

### Barriers

| Before | After | Barrier |
| ------ | ----- | ------- |
| Extract `daily_filings` | Transform plan | End of the extract execution |
| Transform work | Series plan | End of the transform work execution, also if it failed |
| Series work | Checks | End of the series work execution |
| Checks | Load | The checks execution succeeded |

A `series_base` run and a `series_delta` run never overlap, because both take the lease `series`.

## Time per Task

[ADR 0035](../../../docs/adr/0035-one-task-per-notes-file.md) keeps one task per Notes file. The
target is 15 minutes per largest Notes file, within the task timeout of one hour. The
prototype measured about 2.4 minutes for the worst case of `2024q1`, on one thread. The print,
sort, and hash of `content_digest` add about 11 seconds per largest Notes file.
[ADR 0033, Amendment 1](../../../docs/adr/0033-byte-form-of-content-digest.md#amendment-1-the-cost-of-the-print-and-the-hash)
holds the measurement.

- Each task logs `unit_slow` when one unit runs past 15 minutes.
- If the decision reopens, the fallback splits a Notes file into T tasks by hash bucket of `adsh`.
  Each task writes its parts and a part manifest to the control bucket: its `files`, its counts,
  and the group IDs and hashes of its filings. A finalize step, after a barrier, checks that all T
  manifests exist. It merges the pairs, sums the counts, and writes the one `unit_manifests` row of
  the unit.

| Job | Task timeout | Memory | Parallel tasks |
| --- | ------------ | ------ | -------------- |
| `transform`, Notes | 1 hour | 4 GiB and 2 CPU ([ADR 0098, Amendment 3](../../../docs/adr/0098-eight-parallel-series-tasks.md#amendment-3-eight-notes-tasks-of-4-gib)). Measured peak 3.1 GiB on Cloud Run, and 2.65 GiB locally on `2021q1` with parts of 64 MB. Tasks of 2 GiB ran out of memory on the full history | 8 |
| `transform`, days | 1 hour | 4 GiB ([ADR 0105](../../../docs/adr/0105-memory-of-a-transform-daily-task.md)). Tasks of 1 GiB ran out of memory on the peak days of 10-Q filings | 4 |
| `series`, work | 30 minutes | 8 GiB and 2 CPU ([ADR 0081, Amendment 1](../../../docs/adr/0081-memory-of-a-series-task.md#amendment-1-a-series-task-gets-8-gib-and-2-cpu)). Measured peak about 2.7 GiB for a base task on real data. Delta tasks of 4 GiB ran out of memory | 4 ([ADR 0098, Amendment 2](../../../docs/adr/0098-eight-parallel-series-tasks.md#amendment-2-four-series-tasks-of-8-gib)) |
| Plan steps | 10 minutes | 512 MiB for `transform`. 2 GiB for `series` ([ADR 0130](../../../docs/adr/0130-memory-of-the-series-plan-step.md)). Measured peak 98 to 120 MiB for the `series` plan step on a copy of the dev store of 2026-12-16 | 1 |

## Failure Handling

| Failure | Example | Unit | Task and run | Retry |
| ------- | ------- | ---- | ------------ | ----- |
| Transient | GCS answers 429 or 503, a read times out, a connection drops | Fails if three attempts fail | The task exits with an error | Each request: 3 attempts, waits of 1 s and 2 s with jitter, as for SEC requests. Then Cloud Run retries the task once. A later run skips each written unit by rule 2 |
| Bad filing | The parser rejects one filing | Written without the filing. `dropped_rows` counts it as `RejectedFiling` | The run summary counts it | None |
| Bad unit | The SHA-256 of the raw file differs from its metadata, the ZIP is damaged, a table is missing, too many filings rejected | Fails. Its attempt files stay unread | The task exits with an error. The run fails | Cloud Run retries the task once, and the unit fails again |
| Timeout | A unit runs past one hour | Fails. Its attempt files stay unread | Cloud Run stops the task | Cloud Run retries the task once. A second timeout fails the execution. `unit_slow` warns at 15 minutes |
| Out of memory | A task passes its memory limit | As a timeout | As a timeout | As a timeout |
| Bug, with a panic | `panic = "abort"` of the release profile ends the process | As a timeout | As a timeout. A series run with a panic never counts | As a timeout. Each later run fails the same way until a fix |
| Bug, wrong output | A rule gives a wrong value and no error | Written | Not detected by the run | A fix gets a new `transform_version`. A replay of the as-is layer writes new units, and the next series run writes a base |
| Bad silver unit in the series | A `candidates` or `filing_templates` unit cannot be read or has an unknown `schema_version` | The series unit of the task is not written | The task fails. The run never counts, and each later run fails the same way | An unknown `schema_version`: deploy a `series` binary that reads it. A unit that cannot be read: a replay with a new `transform_version`, because rule 2 skips a replay with the same digest and version |
| Lease held | Another run of the job kind is in progress | Not started | The plan step fails before any write. The workflow stops. The references stay with their source | The next run of the workflow |
| Acknowledgement failed | The source rejects the acknowledgement after the plan step wrote the plan | Written by the worker step | `plan_transform` returns `FailedAcknowledgement`, which holds the written plan and the lease generation. The binary logs `transform_plan_unacknowledged` as `warn` and ends the plan step with success, so the worker step runs the plan ([ADR 0070, Amendment 2](../../../docs/adr/0070-shape-of-a-transform-plan.md#amendment-2-a-failed-acknowledgement-runs-the-worker-step)) | The source hands out the same references again. A later run plans their keys again, and rule 2 skips each written unit |
| Lease lost | A worker task finds another plan in the lease, or less than one task timeout plus 1 minute before its expiry | Not started | The task fails before any write | Cloud Run retries the task once, and it fails again |

- [`transform_per_filing.md`](transform_per_filing.md), "Rejected Filings", sets which filing the
  parser rejects, and the share of rejected filings that fails a unit.
- A series task that fails leaves its run without a count. The next series run compares against the
  run before it, so it recomputes every entity of the failed run.
- A unit that fails stays in the next plan through the carry-over of
  [Where Units Come From](#where-units-come-from). The design of failure modes and dead letters
  decides after how many runs a unit leaves the plan as a dead letter, and which signal raises an
  alert.

### Run Summary

Each task logs one JSON event `task_summary` at its end, with these keys in `context`:

| Key | Meaning |
| --- | ------- |
| `job_kind`, `plan_id`, `task_index`, `attempt` | The task |
| `units_planned`, `units_written`, `units_skipped`, `units_failed` | Counts |
| `failed_units` | The unit key and the error kind of each failed unit: `transient`, `bad_unit`, or `lease` |
| `rejected_filings` | Count over the units of the task |
| `rows_written` | Per dataset |
| `slowest_unit`, `slowest_unit_seconds` | The unit with the longest time |
| `series` | For a series task: `mode`, `entities`, rows `new`, `changed`, `removed`, findings `new`, `changed`, `resolved` |

The task also logs `unit_written`, `unit_skipped`, `unit_failed`, and `unit_slow` for each unit,
and `filing_rejected` for each rejected filing.
The summary of a run is the set of `task_summary` events with its `plan_id`. A task exits with an
error if a unit failed. The workflow ends as failed if a step failed.

In the `transform` binary, `run_work` logs these events. A task owns one unit, so `units_planned`
is 1. `TimedWork` wraps the unit work: it logs `unit_slow` while the unit still runs, and records
the time of the unit for `slowest_unit_seconds`. `UnitOutcome::Written` carries the rows per
dataset, and `TaskOutcome` carries the unit key. The kind of a failed unit comes from
`TaskError::failure_kind`:

| Kind | Errors |
| ---- | ------ |
| `lease` | `LostLease` |
| `transient` | A failed read of the lease, a store that fails to read or write a file, a closed channel, inputs of a day that changed between the two reads |
| `bad_unit` | A missing plan, unit, or raw file, stored bytes with another size or SHA-256 than their metadata, a Notes file or day that fails a check, too many rejected filings, and every other error that fails the same way in each attempt, such as a part that fails to encode |

A transient failure fails the unit at once. No layer retries a GCS request.

## Implementation Tickets

Each ticket fits one PR under 400 reviewable lines (estimate). Proposed. The list gives the order.

1. FEATURE: `WriteOnceFilesystemRepository`, a create-only filesystem backend of `WriteRepository`,
   `ReadRepository`, and `ListRepository`, and the port `LeaseRepository` with a fake and a
   filesystem backend.
2. FEATURE: the GCS backends of the write-once repository and `LeaseRepository`, behind the cargo
   feature `gcs`.
3. FEATURE: `ByteForm`, `DigestRow`, and `content_digest`, with the golden test.
4. FEATURE: `ArrowRow` for `as_is_facts` and `filings`, with the schema tests.
5. FEATURE: `ArrowRow` for `candidates`, `findings`, and `unit_manifests`.
6. FEATURE: `ArrowRow` for `standardized_facts` and `taxonomy_elements`.
7. FEATURE: the silver writer and the silver reader, with a test that reads units of two schema
   versions.
8. FEATURE, in three tickets:
   - The plan storage of `jobs::plan`, and `RawDocumentSource` with the raw store listing. Test:
     the listing hands out the four days of the window, and every stored document with
     `ARKAD_UNITS=all`.
   - The transform plan step. Tests: a skipped unit leaves the next plan, and a unit whose task
     failed before rule 4 stays in it.
   - The task runner and the binary `transform`: one unit per task, threads, and the lease check.
9. FEATURE: failure handling and the run summary of the transform task.
10. FEATURE: `xbrl::core::series::standardize_series`.
11. FEATURE: the series plan and `compare_series`, with the keys of a base after a failed base.
12. FEATURE: the standardize series super-state per set of entity buckets, and the binary `series`.

The workflows `silver-daily` and `silver-backfill` are not in this list. They live in
`deploy/workflows/` ([ADR 0084](../../../docs/adr/0084-deployment-files-in-deploy.md)), and
[`deploy/README.md`](../../../deploy/README.md) describes them.

## Open Points

- **Gap in the contract: the `Conflict` rows of an entity.** The series step copies the `Conflict`
  findings of each entity. `findings` sorts its filing rows by `filing_id`, with no entity bucket.
  So each task of a base run reads every `findings` part of silver, and decodes the entity
  columns of every row. It decodes the other columns only for its own entities. The prototype found 99
  `Conflict` rows in one 10-Q. The cost is not measured. The owner decides whether `findings` gets
  `entity_bucket` as `candidates` has it.
- **Cost of the byte form.** Not measured. The feature of the digest measures it on `2024q1`.
- **Memory of a series task.** The peak of a delta task is not measured. Delta tasks ran out of
  memory at 4 GiB, and a base task peaks at about 2.7 GiB. A task of 8 GiB runs 2 workers, and the
  peak grows with the worker count. STA-664 holds a read that holds fewer
  candidates at once.
- **Time of a series task.** On local disk with a warm cache, 4 cores, and 4 workers, one base
  task takes 14 seconds with the write, and its read 6.2 seconds. The read takes all 168 parts of the plan whole,
  496 MB of synthetic data, to decode the row groups of one of 64 buckets. At 20 to 40 bytes per
  row, a base run of 64 tasks reads 75 to 150 GB. The time on GCS is not measured.
- **The startup of an execution.** Not measured. ADR 0034 names it.
- **Leftover temporary files.** The cleanup of unread files lists keys through `ListRepository`,
  and a listing of the filesystem backend skips temporary files. So the cleanup needs its own walk
  of the temporary files that stopped writes leave.
- **A signal for a rule change.** The design of the replay of the standardized layer adds a signal
  that starts a base run. The plan step reads it next to the conditions of [Mode](#mode).
- **Gold.** The load step and its ledger belong to the gold design.
