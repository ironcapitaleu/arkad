# Ingestion Paths: Extraction

> **Overview:** [`extraction_overview.md`](extraction_overview.md) describes the extraction step as
> the code runs it today. This document holds the decisions and the measurements behind it.

> **Status:** draft for review, STA-328. Round 1 of 3. Round 2 designs the SEC fact model and the
> fact store (STA-331). Round 3 designs transform for both paths (STA-332).
>
> **Marks:** "Measured" means checked against the SEC website or a downloaded file on 2026-10-28.
> "Estimate" means not measured. "Proposed" means not yet accepted by the lead.

## Reading Guide

- [Sources](#sources) and [Extraction Overview](#extraction-overview) give the frame and the
  diagram. Read them first.
- [Backfill Extract](#backfill-extract) carries the decisions of the lead from 2026-10-28. The
  subsection [Notes ZIP Findings](#notes-zip-findings) is new and changes three of them: the file
  name, the content type check, and the table parser.
- [New-Filing Extract](#new-filing-extract) is new and fully proposed. It needs the most scrutiny.
- [Calling the Machines](#calling-the-machines) is rewritten for STA-399 and accepted on
  2026-11-01. It defines the batch `run()` of the facade and moves the run logic of the binaries
  into it. The ingestion mode in the metadata is decided.
- [Repository in the Machines](#repository-in-the-machines) is new. The lead accepted its three
  decisions on 2026-10-31 (STA-398).
- [Cut-Over Between the Paths](#cut-over-between-the-paths) and
  [Idempotent Writes](#idempotent-writes) list their assumptions. Check them first.
- [Path Independence](#path-independence) is new and proposed. It states what transform must
  guarantee when a filing can come from either path. [STA-402 measured the sources](#measured-result)
  and recommends option 2. The lead decides.
- [Raw Store](#raw-store), [Handover to Transform](#handover-to-transform),
  [Deployment](#deployment), and [Implementation Tickets](#implementation-tickets) are new and
  proposed.
- [Open Questions](#open-questions) lists what the lead must decide.

## Sources

The MVP decisions (STA-284) chose these SEC sources:

| Source | Path | Use |
| ------ | ---- | --- |
| Financial Statement and Notes files | Backfill | All values of all filings since 2009, with dimensions |
| XBRL instance, `_lab.xml`, and calculation file of each filing | New filing | The values, the company labels, and the sums of one new filing |
| `submissions` JSON | New filing | The SIC code of a new filing. Without a stored file, the latest Notes filing of the company gives it. The name, tickers, and former names come from the filings (see [Company Data](#company-data)) |
| `companyfacts` JSON | Neither | Cross-check only. It drops every value with a dimension. |

The pipeline extracts only `companyfacts` today. `ExtractCompanyFactsSuperState` runs
`ValidateCikFormat` → `PrepareSecRequest` → `ExecuteSecRequest` → `StoreCompanyFacts`
(`sec/src/lib/implementations/states/extract/`).

## Extraction Overview

Each path has its own extract SuperStates. One machine handles one unit of work: one Notes file,
one filing, or one company. The facade loops over the units of a batch with a capped loop. See
[Calling the Machines](#calling-the-machines). Fork and join replaces the loops later (STA-329).

```mermaid
flowchart TB
    classDef reused fill:#d9ead3,stroke:#38761d
    classDef new fill:#fff2cc,stroke:#bf9000

    subgraph CF["ExtractCompanyFactsSuperState (exists)"]
        direction LR
        CF1["ValidateCikFormat"]:::reused --> CF2["PrepareSecRequest"]:::reused --> CF3["ExecuteSecRequest"]:::reused --> CF4["StoreSecResponse&lt;CompanyFacts&gt;"]:::reused
    end

    subgraph BF["Backfill: ExtractNotesSuperState, one per Notes file"]
        direction LR
        N1["ValidateNotesPeriod"]:::new --> N2["PrepareSecRequest"]:::reused --> N3["ExecuteSecRequest"]:::reused --> N4["StoreSecResponse&lt;NotesFile&gt;"]:::reused
    end

    subgraph DT["New filing: DetectFilingsSuperState, one per day"]
        direction LR
        D1["ValidateIndexDate"]:::new --> D2["PrepareDailyIndexRequest"]:::new --> D3["DownloadDailyIndex"]:::new --> D4["StoreDailyIndex"]:::new --> D5["SelectFilings"]:::new
    end

    subgraph FL["New filing: ExtractFilingSuperState, one per filing"]
        direction LR
        F1["PrepareSecRequest"]:::reused --> F2["ExecuteSecRequest"]:::reused --> F7["StoreFilingIndex"]:::reused --> F3["SelectFilingDocuments"]:::new --> F4["PrepareSecRequest"]:::reused --> F6["ExecuteSecRequest"]:::reused --> F5["StoreFilingDocuments"]:::new
    end

    subgraph SB["Both paths: ExtractSubmissionsSuperState, one per company"]
        direction LR
        S1["ValidateCikFormat"]:::reused --> S2["PrepareSecRequest"]:::reused --> S3["ExecuteSecRequest"]:::reused --> S4["StoreSecResponse&lt;Submissions&gt;"]:::reused
    end

    BF -- "NotesArchiveRef" --> TB["Transform, backfill (STA-332)"]
    DT -- "FilingRef per filing" --> FL
    FL -- "FilingDocumentsRef" --> TN["Transform, new filing (STA-332)"]
    FL -- "CIK" --> SB
    SB -- "SubmissionsRef" --> TN
```

Green states exist today. `PrepareSecRequest`, `ExecuteSecRequest`, and `StoreSecResponse` are
generic over the request kind, and a path reuses them with its kind. Each kind implements the trait
the state bounds: `RequestKind` for `PrepareSecRequest`, `RespondsWith` for `ExecuteSecRequest`,
and `StoredAs` for `StoreSecResponse`. See [Store Step](#store-step). The Notes path uses
`PrepareSecRequest` with the `NotesFile` kind, under the alias `PrepareNotesRequest`. The
Submissions path reuses all three with the `Submissions` kind.
Yellow states are new.

### Store Step

`StoreSecResponse<E, R>` writes the response to a request of kind `E` as one raw document
(STA-383). `sec_request/kind.rs` defines `StoredAs`. Each kind implements it in its store module,
for example `store_company_facts/mod.rs` and `store_notes_archive/mod.rs`:

```rust
pub trait StoredAs: HasResponse {
    type Source: RawSource;
    type Output: StateData + Display + Serialize;
    const STATE_NAME: &'static str;
    fn store(response: &Self::Response, request_input: &Self::Input, requested_url: &Url,
             user_agent: &UserAgent, run: RunFields) -> (RawDocument<Self::Source>, Self::Output);
}
```

- The state bounds its repository by `RawRepository<E::Source>`. A repository of another source
  does not compile.
- `STATE_NAME` is the name in `state_name()`, in the stream, and in the producer of the document.
- The label of the request input in error messages, for example `CIK`, is
  `RequestKind::INPUT_LABEL`, next to `INPUT_NAME`. Every request check reads it (STA-418).
- The context holds the request input, the `execution_id`, the ingestion mode, the repository,
  and the inputs. The state adds the inputs to the document that `store` builds, so `store` takes
  none. They are empty unless the caller sets them with `with_inputs`. The input holds the
  response in an `Arc`, the requested URL, and the `User-Agent`. The run sets the mode, because
  `submissions` runs in both modes. STA-384 moved the mode into the context.
- One generic transition moves `ExecuteSecRequest<E, C>` into `StoreSecResponse<E, R>`. It takes
  the `execution_id`, the ingestion mode, and the repository from the run.
- `StoreCompanyFacts<R>` is an alias of `StoreSecResponse<CompanyFacts, R>`.
  `StoreNotesArchive<R>` is an alias of `StoreSecResponse<NotesFile, R>`.
  `StoreSubmissions<R>` is an alias of `StoreSecResponse<Submissions, R>`.

| Store state | Kind | Status |
| ----------- | ---- | ------ |
| `StoreCompanyFacts` | `CompanyFacts` | `StoredAs` impl (STA-383) |
| `StoreNotesArchive` | `NotesFile` | `StoredAs` impl (STA-384) |
| `StoreSubmissions` | `Submissions` | `StoredAs` impl (STA-408) |
| `StoreDailyIndex` | `DailyIndex` | Own state. Its input and output are `Option`s, because `DownloadDailyIndex` turns a 404 into `None`. A follow-up can give it its own transition into `StoreSecResponse<DailyIndex, R>`. |
| `StoreFilingDocuments` | `FilingDocumentSet` | Own state. It writes two sources, and `StoredAs` names one. |

### Ingestion Mode

Each run has an ingestion mode: `backfill` or `incremental`. The backfill runs in mode `backfill`.
The new-filing path runs in mode `incremental`. The enum `IngestionMode` in `storage` holds the
two values. Decided by the lead on 2026-10-29. A run of the daily path over past filed dates, such
as the catch-up of `backfill`, also runs in mode `incremental`
([ADR 0083](../../../docs/adr/0083-lookback-run-writes-incremental.md)).

### Calling the Machines

> **Status:** accepted on 2026-11-01 (STA-399). STA-363, STA-414, STA-415, STA-416, and STA-358
> build it.
> The facade, its two calls for mode and source, and one `execution_id` per handle are older
> decisions of the lead (2026-10-28 and 2026-10-29).

#### Goal

`Extraction` is the one entry point for extraction. It builds each extract super-state, and it
runs a batch of units of one source: the cap on units in flight, the rules of the source, and the
summary. So each `main` reads as one or two facade calls. These parts stay outside the facade,
in each `main`:

- The reading of the environment: dates, periods, and the cap.
- The logger and every log call, because a library does not log (`AGENTS.md`).
- The SEC client, the stores, and `create_root`.
- The exit code, from the summary.

Two binaries run the facade:

| Binary | Facade calls | Run |
| ------ | ------------ | --- |
| `backfill` | `backfill().all()`: the Notes periods and, at the same time, `incremental().daily_filings()` from the cut-over date to yesterday | By hand, once. Rerun by hand. |
| `daily_filings` | `incremental().daily_filings()` over the last days | Cloud Scheduler, through the workflow `daily-run`, once a day ([ADR 0099](../../../docs/adr/0099-one-trigger-starts-the-daily-run.md)) |

So one run of `backfill` extracts everything up to yesterday, and it sets the cut-over date
itself. `daily_filings` then keeps the store current. The binary `backfill` replaced
`notes_backfill` (STA-416). A Notes-only copy of `notes_backfill` moved to `sec/examples/` as a
deprecated example, next to `stream_extract`. See [Deprecated Binaries](#deprecated-binaries).

#### What the Binaries and the Example Run Today

| | `backfill` | `notes_backfill` (example) | `stream_extract` | `daily_filings` |
| - | ---------- | -------------------------- | ---------------- | --------------- |
| Unit | Notes period and, at the same time, as `daily_filings` from the cut-over date | Notes period | CIK of a fixed list | date, then filing, then CIK |
| Loop | as `notes_backfill` and as `daily_filings`, at the same time | `buffer_unordered`, sorted by index after | `buffer_unordered`, sorted by index after (facade, STA-358) | dates in order, `buffer_unordered` per date, sorted by index after |
| Cap | `ARKAD_FILES_IN_FLIGHT`, default 2, for the Notes step, and `DEFAULT_MACHINES_IN_FLIGHT` = 16 for the catch-up | `ARKAD_FILES_IN_FLIGHT`, default 2 | all CIKs (`in_flight(CIKS.len())`), facade default 4 | `DEFAULT_MACHINES_IN_FLIGHT` = 16 (facade) |
| Task per unit | as `notes_backfill` for the Notes step, none for the catch-up | `tokio::spawn` (STA-344, open in STA-360) | no | no |
| Rules | the rules of both, and the cut-over date from one `HEAD` request before any download | skip of an intact stored file, transient retry, unpublished at the end | none | transient retry, pending, unextractable |
| Summary | `AllRunSummary`, `FailedAllBackfill` (facade) | `NotesRunSummary`, `FailedBackfill` (facade, STA-414) | `CompanyFactsRunSummary`, `FailedCompanyFactsBackfill` (facade, STA-358) | `DailyRunSummary`, `FailedDailyRun` (facade, STA-415) |
| Logging | one observer for both steps, one summary per step | observer with `RunEvent` and `ErrorKind` (facade, STA-414) | observer with `RunEvent` and `ErrorKind` (facade, STA-358) | observer with `RunEvent` and `ErrorKind` (facade, STA-415) |
| Exit | error if the cut-over probe, a period, a date, a filing, or a CIK failed | error if a period failed | error if a CIK failed | error if a date, filing, or CIK failed |

Common to all four: the logger, the SEC client and its User-Agent warning, `create_root`, one
`execution_id`, a capped loop over units, one outcome per unit, a summary, and an exit code from
the summary. Specific to one binary: the environment variables, and the rules in the row "Rules".
The facade takes the common loop and the rules. The environment stays in `main`.

#### Call Chains

There are three shapes. Each starts with the mode and the source.

```rust
// Single unit: build() returns the concrete super-state (decision of 2026-10-28, kept).
Extraction::backfill().notes().period(p).sec_client(c).repository(r).build()

// Batch: run() over many units of one source.
Extraction::backfill().notes().periods(ps).sec_client(c).repository(r).in_flight(n).run(observer)
Extraction::backfill().company_facts().ciks(cs).sec_client(c).repository(r).in_flight(n).run(observer)
Extraction::backfill().submissions().ciks(cs).sec_client(c).repository(r).in_flight(n).run(observer)

// Pipeline of the backfill: the cut-over probe, then the Notes periods and the catch-up at the
// same time.
Extraction::backfill().all().periods(ps).until(d).sec_client(c).repositories(rs).in_flight(n).run(observer)

// Pipeline of the new-filing path: per date, detection, then filings, then companies.
Extraction::incremental()
    .daily_filings()
    .dates(ds)
    .as_of(d)
    .sec_client(c)
    .repositories(rs)
    .in_flight(n)
    .retry_delays(waits)
    .run(observer)
```

- A source takes either one unit (`period`, `cik`, `date`, `filing_ref`) and ends in `build()`, or
  many units (`periods`, `ciks`, `dates`) and ends in `run()`. The typestate builder offers
  `build()` only after one unit and `run()` only after many.
- `in_flight(n)` caps the machines that run at once. In a batch, these are the units. In a
  pipeline, these are the machines inside one step. In `all()`, `n` caps the Notes periods,
  because each Notes file costs memory. Its catch-up uses the default of 8. In
  `daily_filings()`, `n` caps the filings and the CIKs of one date. The dates run in order,
  because the pending rule depends on the order. Without the call, the source uses its default:
  2 for Notes, 8 for `daily_filings()`, and 4 for the CIK sources. The rate limiter of the SEC
  client still caps the requests.
- `all()` and `daily_filings()` are the two pipelines. `all()` first finds the cut-over date with
  one `HEAD` request (see [Cut-Over Between the Paths](#cut-over-between-the-paths), rule 1). It
  then runs `notes()` over the periods and `daily_filings()` from the cut-over date to `until(d)`
  at the same time, with one `execution_id`. A failed Notes period does not stop the catch-up. It
  fails `result()`, and a repeat run downloads the period. `all()` runs no `submissions` step for
  the companies in the Notes files (see [Company Data](#company-data)).
- The units of `daily_filings()` are the dates. Per date, the facade runs
  `DetectFilingsSuperState` once, one `ExtractFilingSuperState` per selected filing, and one
  `ExtractSubmissionsSuperState` per distinct CIK. The chain is code in the facade, not a fork of
  one machine. With `submissions(SubmissionsMode::Skip)`, the facade runs no
  `ExtractSubmissionsSuperState`, and `all()` passes the mode to its catch-up. The `backfill` and
  `daily_filings` binaries set `Skip`
  ([ADR 0104](../../../docs/adr/0104-no-submissions-in-the-scheduled-runs.md)).
- `incremental()` also offers `daily_index()`, `filing()`, and `submissions()` for one unit.
  `backfill()` offers `notes()`, `company_facts()`, and `submissions()`.
- `companyfacts` goes through the facade: `backfill().company_facts()` takes `cik(c)` for one
  unit or `ciks(cs)` for a batch. Every error of a CIK is `ErrorKind::Failed`, and the unit is
  `Unit::Cik`.
- `run()` is `async` and returns the summary of the source, not a `Result`. A failed unit does not
  stop the others. `main` calls `summary.result()` for the exit code. `all()` is the exception: it
  returns a `Result`, because it fails before any download if it finds no cut-over date.

#### Observer and Summary

`run(observer)` calls `observer` once for each stream item and once for each error, at the moment
the machine emits it. So the log runs during the run, not after it. The summary comes at the end.

```rust
pub enum RunEvent<'a> {
    Item(&'a StreamItem),
    Error(&'a StreamError, ErrorKind),
}

observer: impl Fn(&Unit, RunEvent<'_>) + Send + Sync + 'static
```

- `Unit` names the unit of the event: the period, the CIK, or the date with the accession number
  or the CIK. It has a `Display` and a JSON form, for the log context.
- `ErrorKind` is one enum for all sources: `Retried`, `Pending`, `Absent`, `Unextractable`, and
  `Failed`. `main` picks the log level from the kind, and logs every kind but `Failed` as `warn`.
- `Absent` marks a Notes file that the SEC answers with 403 or 404. The observer cannot know
  yet whether the file is unpublished, because the periods run out of order. The summary decides
  at the end of the run, by the order of the period list. The absent periods at the end of the
  list are unpublished, at most `MAX_UNPUBLISHED` (1). Any other absent period fails the run. So `result()`, not the kind, decides the exit code.
- Each source has its own summary type, with `result()` and `entries()`, as the binaries have
  today.
- `NotesRunSummary`, the summary of `notes()`, also has `cut_over_date()`. It returns the last day
  of the newest stored Notes month. It fails if a Notes period failed, so a gap can never pass
  into the catch-up. It also fails if no Notes period is stored, for example when every period is
  unpublished. Its error `MissingCutOverDate` names the case: `FailedBackfill` or
  `MissingStoredPeriod`. `all()` does not use it, because its catch-up starts before the Notes
  step ends. See [Cut-Over Between the Paths](#cut-over-between-the-paths).
- `AllRunSummary`, the summary of `all()`, holds the summary and the run time of each step, the
  cut-over date, and the dates of the catch-up. Its `result()` fails if a Notes period or a part
  of the catch-up failed.
- The callback replaces a returned event stream. A stream gives the same timing, but each `main`
  then needs its own loop.

#### Rules of Each Source

The rules move from the binaries into the facade, next to their source. A `main` passes only
values.

| Source | Rules in the facade | Values from `main` |
| ------ | ------------------- | ------------------ |
| `all()` | the rules of `notes()` and of `daily_filings()`, the cut-over date from one `HEAD` request, both steps at the same time | periods, `until`, cap |
| `notes()` | skip of an intact stored file, task per period, transient retry, unpublished at the end, `cut_over_date()` | periods, cap, retry waits |
| `company_facts()` | none | CIKs, cap |
| `submissions()` | none | CIKs, cap |
| `daily_filings()` | transient retry, pending, unextractable, `AmbiguousFilingDocument` fails the run | dates, `as_of`, cap, retry waits |

The rules of `daily_filings` from STA-378 stay as they are. `ARKAD_FROM` and `ARKAD_TO` stay in
`main`, in Eastern time. The window of 4 days stays an operator setting. `as_of(d)` is an input,
so a test can fix `d`. The pending rule counts back from `d`, and a date after `d` also counts as
pending.

#### Ingestion Mode

The handle sets the mode. `Backfill` passes `IngestionMode::Backfill` and `Incremental` passes
`IngestionMode::Incremental` to the builder of each super-state. Each extract builder takes
`.ingestion_mode(m)` and passes it on to its store state (STA-363, ironcapitaleu/arkad#382). No
super-state or store state fixes a mode itself. So only the facade picks a mode, and a caller
without the facade must name one.

#### Two Handles, No Type Parameters

`Backfill` and `Incremental` stay two handle types. `Extraction<Mode, Source>` adds no
compile-time check (STA-363, report of 2026-10-31). `Extraction::incremental().notes()` fails with
E0599 with two handles too. The cost is the `submissions()` method on both handles, about 10 lines.

#### Fork and Join

The facade owns the call chain and the summary. A plain capped loop inside the facade runs the
units. When fork and join (STA-329) exists, it replaces that loop, and the calls of
[Call Chains](#call-chains) stay the same. STA-329 then also owns the chain of `daily_filings()`
as a dynamic fork per filing. The facade does not wait for STA-329.

#### Room for the Bookmark and the Full Index

`dates(ds)` takes the dates as input. Today `main` reads them from `ARKAD_FROM` and `ARKAD_TO`.
`run_from_full_index` takes the same dates, but finds their filings in the full index of each
quarter in place of one daily index per date. The catch-up of `all()` calls it. The listing design
can later replace the dates with the full index minus the stored filings (see
[`repository_listing.md`](../../../storage/design/data_model/repository_listing.md), "Bookmark or
Full Index"). This changes only the input of the source, not the shape of the facade.

`run_from_full_index` runs one `DetectQuarterFilingsSuperState` per quarter, with retry. Then,
for each date, it detects and stores the daily index of the date, and runs the filings of the date
as `run` does. Silver lists a day from its stored daily index
([ADR 0003](../../../docs/adr/0003-full-index-source.md), Amendment 2). A date whose daily index
fails still runs its filings, then fails or is pending under the pending rule of the daily index.
The rules of `run_from_full_index` for a quarter:

- If the SEC answers 403 or 404 for the full index, each date of the quarter is pending, if the
  first date of the quarter in the run is recent and is not the first date of the run. This is
  the pending rule of the daily index, applied to the first date of the quarter.
- Every other failure fails each date of the quarter.
- The header line `Last Data Received` names the last date that the full index covers, for
  example `November 12, 2026`. A later date without rows fails with
  `MissingFullIndexDate`, or is pending under the pending rule of the daily index: the date is
  recent and is not the first date of the run. A date after the header that has rows is
  processed. The header of a closed quarter names its last calendar day, also on a weekend, so a
  closed quarter leaves no date after its header ([ADR 0003](../../../docs/adr/0003-full-index-source.md),
  Amendment 1).
- A date up to `Last Data Received` without rows in the full index counts as empty: a day without
  filings. If the header names no date, every date without rows counts as empty.

#### Diagram

The diagram shows the batch runs. The calls for one unit are in [Call Chains](#call-chains).

```mermaid
flowchart LR
    BF["backfill (binary)"]
    DF["daily_filings (binary)"]
    EX["stream_extract (deprecated example)"]
    subgraph facade["Extraction"]
        NOTES["backfill().notes()"]
        ALL["backfill().all()"]
        DFS["incremental().daily_filings()"]
        CF["backfill().company_facts()"]
    end
    BF -->|run| ALL
    DF -->|"run over the last days"| DFS
    EX -->|run| CF
    ALL -->|"runs notes()"| NOTES
    ALL -->|"runs from the cut-over date,<br/>at the same time"| DFS
    NOTES -->|per period| ENS[ExtractNotesSuperState]
    DFS -->|"1. per date"| DET[DetectFilingsSuperState]
    DFS -->|"2. per filing"| EFS[ExtractFilingSuperState]
    DFS -->|"3. per CIK"| ESS[ExtractSubmissionsSuperState]
    CF -->|per CIK| ECS[ExtractCompanyFactsSuperState]
```

#### Each `main` on the Facade

Startup, the logger, and the summary log stay as today. The run becomes one or two calls.

```rust
// backfill
let now = Utc::now();
let summary = Extraction::backfill()
    .all()
    .periods(notes_periods(&sec_client, now.date_naive()).await?)
    .until(previous_day_in_new_york(now))
    .sec_client(sec_client)
    .repositories(repositories)
    .in_flight(files_in_flight_from_env()?)
    .run(log_event)
    .await?;
log_summary(summary.notes());
log_summary(summary.catch_up());
summary.result()?;

// daily_filings
let now = Utc::now();
let summary = Extraction::incremental()
    .daily_filings()
    .dates(run_dates(env::var_os(FROM_ENV_VAR), env::var_os(TO_ENV_VAR), now)?)
    .as_of(previous_day_in_new_york(now))
    .sec_client(sec_client)
    .repositories(repositories)
    .run(log_event)
    .await;
log_summary(&summary);
summary.result()?;
```

- Both steps of `backfill` carry one `execution_id`, so the logs and the metadata name one run.
  Each document still records its own mode: `backfill` for the Notes files, `incremental` for the
  daily indexes and filings.
- `backfill` exits with an error if a Notes period or the catch-up failed.
- `run_dates` stays in `daily_filings`, because it reads time and the environment. `all()` lists
  the dates of its catch-up itself, from `CATCH_UP_LOOKBACK_DAYS` (7) days before the cut-over
  date to `until(d)`, and runs them with `run_from_full_index`.

#### Deprecated Binaries

A Notes-only copy of `notes_backfill` is in `sec/examples/` (ticket 6, STA-416). `stream_extract` is
there too (ticket 7, STA-358). Each gets a header comment that marks it deprecated. On each PR that selects `sec`, CI runs
`cargo clippy -p sec --all-targets --all-features`. This compiles the examples, so the build keeps them on the current facade.
`cargo test` in CI does not build them. They are the reference for a run of one source against the live SEC. The hermetic
integration tests of the facade go in `sec/tests/it/`, with the fake SEC clients of `sec::tests`.

- The examples load `sec_client.rs` and `storage_root.rs` through `#[path]`. From `sec/examples/`,
  the paths change. Each example gets an `[[example]]` entry with
  `required-features = ["tracing-logging"]`, as the binaries have today. The logger crates stay
  optional dependencies behind that feature, because `backfill` and `daily_filings` need them.
- No container image holds an example. The header of the root `Dockerfile` lists the binary of each
  image.
- `sec/tests/it/notes_backfill.rs` calls the facade (STA-414). `sec/tests/it/daily_filings.rs` calls
  the facade too (STA-415).
- `stream_etl` builds its machines with `backfill().company_facts().cik(c)`, from one handle per
  run (decision of the lead, 2026-10-29). It keeps its own loop and its own logs.
- `extraction`, a demo of `ExtractCompanyFactsSuperState`, stays as it is, outside the facade.
### Repository in the Machines

> **Status:** accepted by the lead on 2026-10-31 (STA-398), with all three decisions. The first
> paragraph and the subsection "Why the Repository Sat in the States" describe `main` before
> STA-398. The code PRs of STA-398 change `main` step by step.

Before STA-398, `PrepareSecRequest<K, R>` and `ExecuteSecRequest<E, R, C>` bound `K: StoredAs` and
`R: RawRepository<K::Source>`. Neither state read the repository. STA-398 removes the bound and the
parameter `R`, so a kind that is only read, such as `FilingIndex`, runs through both states.

#### Why the Repository Sat in the States (Before STA-398)

Paths start at `sec/src/lib/implementations/`. Each place in the table holds or moves the repository.
None of them reads it. Only the store states at the end of each machine read it.

| Place | File and line | What it does with the repository |
| ----- | ------------- | -------------------------------- |
| `PrepareSecRequestContext` | `states/extract/prepare_sec_request/context/mod.rs:66` | Holds it. The updater can replace it. |
| `ExecuteSecRequestContext` | `states/extract/execute_sec_request/context/mod.rs:66` | Holds it. The updater can replace it. |
| `ValidateCikFormatContext` | `states/extract/validate_cik_format/context/mod.rs:67` | Holds it for the company facts and submissions machines. |
| `ValidateNotesPeriodContext` | `states/extract/validate_notes_period/context/mod.rs:23` | Holds it for the Notes machine. |
| Validate → prepare | `transitions/from/validate_cik_format/prepare_sec_request.rs:54`, `transitions/from/validate_notes_period/prepare_notes_request.rs:43` | Moves it from the validate context into the prepare context. |
| Validate date → prepare | `transitions/from/validate_index_date/prepare_daily_index_request.rs:38` | Takes it from the super-state and puts it into the prepare context. |
| Prepare → execute | `transitions/from/prepare_sec_request/execute_sec_request.rs:62` | Moves it from the prepare context into the execute context. |
| Prepare → download | `transitions/from/prepare_sec_request/download_daily_index.rs:38` | Drops it. `DownloadDailyIndex` has no repository. |
| Execute → store | `transitions/from/execute_sec_request/store_sec_response.rs:94` | Moves it from the execute context into the store context. |
| Download → store | `transitions/from/download_daily_index/store_daily_index.rs:42` | Takes it from the super-state. |
| `ExtractCompanyFactsSuperStateContext` | `states/extract/company_facts/mod.rs:124` | Holds a second copy. No transition reads it. |
| `DetectFilingsSuperStateContext` | `states/extract/daily_index/mod.rs:111` | Holds it and passes a clone to two transitions (lines 373 and 435). |
| `ExtractNotesSuperStateContext`, `ExtractSubmissionsSuperStateContext` | `states/extract/notes/mod.rs:109`, `states/extract/submissions/mod.rs:110` | Hold no repository. |

So the only job of the repository in the validate, prepare, and execute states is to reach the store
state.

The daily index machine does half of this. Its super-state holds the repository and gives it to
`StoreDailyIndex`. It also puts a clone into `PrepareSecRequest`, which drops it at the download.

#### Decision 1: Where the Repository Goes

The super-state context holds the repository. The transition into the store state takes it from the
super-state as a tuple member, as `StoreDailyIndex::try_from((state, execution_id, repository))`
does today. The prepare, execute, and validate states hold no repository.

The two options of the ticket are not exclusive. A transition is a function with no state, so it
cannot keep the repository between two steps. Some value must own the repository from `build()` to
the store step. The super-state is the only value that lives that long. The transition is the place
that hands it over.

Reasons:

- The SEC client takes the same path since STA-352 and STA-353. The super-state context holds it,
  and the transition into `ExecuteSecRequest` takes a clone. STA-386 finishes this for the client.
  The repository then follows one rule with the client.
- The daily index machine already gives the repository to its store state this way. The company
  facts super-state already holds a copy.
- A state context holds only what the state reads. A store state reads the repository, so only the
  store contexts keep it.

Cost for the existing machines:

- `ExtractNotesSuperState<S, C>` and `ExtractSubmissionsSuperState<S, C>` get a parameter `R`, as
  `<S, R, C>`. This matches `ExtractCompanyFactsSuperState` and `DetectFilingsSuperState`. Callers
  that only call `builder()` do not change. Code that writes the type out changes: the `build()`
  return types, `implementations/extraction/mod.rs:114`, the super-state tests, and about 20 impl
  headers in each of `notes/mod.rs` and `submissions/mod.rs`.
- The three execute → store transitions take `R` in their tuple. The super-state passes a clone.
- Transition tests that assert "the repository moves from the source context" now assert that the
  repository moves from the tuple. Their expected values stay. Machine tests, builder tests, and
  state tests keep their assertions. Test setup that builds a context with a repository changes.

#### Decision 2: Order with STA-373

Decided: STA-398 lands first, with the bounds of `main`. `ExecuteSecRequest<E, C>` binds
`E: RespondsWith` and the pinned `C: SecClient<Response<E::Body> = SecResponse<E::Body>, Error =
FailedSecRequest>`. STA-373 then swaps these bounds for `E: HasResponse` and `C: Executes<E>`.

- STA-398 stays a removal. It adds no trait and needs no review of design 5 code.
- `HasResponse` and `Executes<K>` belong to STA-373. Its Definition of Done lists them with their
  tests and the kinds that use them.
- The swap in STA-373 touches about ten lines of bounds: the `State`, `SMState`, and `Display` impls
  of `ExecuteSecRequest`, and the transition from `PrepareSecRequest`.
- The DoD of both tickets stays as written. The DoD of STA-373 already names `C: Executes<E>` and
  `K: HasResponse` without `R`.

The other order puts the two traits into STA-398 and moves part of STA-373 into a refactor ticket.
That breaks the scope of both tickets and gives no gain on the critical path, because STA-373 waits
for STA-398 in both orders.

#### Decision 3: `RawFilingIndex`

Decided: drop it. STA-376 does not store `index.json`.

- The lead chose to store it (option 2 of STA-376) because `FilingIndex` had to satisfy
  `StoredAs`. After STA-398 that reason is gone.
- The metadata of each stored document keeps the SEC file name in `requested_url`, so the result of
  the selection is on record.
- A new fetch of `index.json` gives the member list that the rules saw, if the folder did not change
  after the SEC accepted the filing. This is an assumption, not measured. If the SEC edits a folder
  later, for example to remove a document, the stored record does not show the old list.
- The lead accepted this risk on 2026-10-31, against the cost of the write.
- Without the write, STA-376 needs no second store step, no new `RawSource`, and no super-state
  field that keeps the folder index response.

Reversed by the lead on 2026-11-01 (STA-413): the run stores `index.json` as `RawFilingIndex`.
Before this change, a filing without an XBRL instance stored nothing, so each run fetched its
folder again. The
stored folder index lets a later run skip it with no request. See
[Unextractable Record](#unextractable-record).

#### Plan for the Code

Each step is one PR on a stack, and `main` compiles after each. Line counts are estimates of
reviewable lines.

1. The super-states own the repository. Notes and submissions get `R` in their context. The three
   execute → store transitions take the repository from the tuple. About 200 lines.
2. `ExecuteSecRequest<E, C>` and `ExecuteSecRequestContext<E>` lose `R` and `StoredAs`. The
   transition from `PrepareSecRequest` drops the repository. About 250 lines.
3. `PrepareSecRequest<K>` and its context, updater, and builder lose `R` and `StoredAs`. The three
   transitions into it drop the repository. About 300 lines.
4. `ValidateCikFormat` and `ValidateNotesPeriod` lose `R`. About 250 lines. If STA-386 lands first,
   this PR merges `main` first, because both PRs edit `ValidateCikFormatContext`.

Steps 2 and 3 each add a doctest that shows `FilingIndex` runs through the state:
`ExecuteSecRequest<FilingIndex, SecClient>` and `PrepareSecRequest<FilingIndex>` implement `State`.
This guards the bound. A doctest that only shows an old parameter is gone describes the past, so
the steps add none (lead, 2026-10-31).

The steps also change `compile_fail` doctests that exist on `main`. A changed type or tuple can make
such a doctest fail for another reason than the property it names, and it then stays green. A
default type parameter, such as `C = SecClient`, can also absorb a dropped parameter, so the error
code stays the same. So each step follows one rule:

- For each `compile_fail` doctest that the step touches, make its kinds match and compile the body
  as a plain doctest. It must compile. Then the guard fails only for its own property.

The cases known today:

- Step 1: the doctests at `execute_sec_request/store_submissions.rs:18` and
  `execute_sec_request/store_notes_archive.rs:19` call `try_from` without a repository. After step
  1 no `TryFrom` takes that tuple, so they fail for any kind. Step 1 adds the repository to their
  tuple. STA-384 and STA-408 later deleted both files. The doctest at
  `execute_sec_request/store_sec_response.rs:15` now guards the kind of every `StoreSecResponse`
  transition.
- Step 2: the doctest at `prepare_sec_request/execute_sec_request.rs:15` names `ExecuteSecRequest`
  with three parameters, and the two store doctests (see step 1) name
  `ExecuteCompanyFactsRequest<R, SecClient>`.
  Step 2 drops `R` from all three.
- Step 3: the doctests at `prepare_sec_request/execute_sec_request.rs:21` and
  `validate_cik_format/prepare_sec_request.rs:19` write `PrepareCompanyFactsRequest<R>` and
  `PrepareNotesRequest::<R>`. These aliases lose `R`, so step 3 drops it from both.
- Step 3: `prepare_sec_request/builder.rs` holds three `compile_fail,E0599` doctests.
  - `:42` (no input) then fails because `.repository` is gone. Step 3 drops `.repository(...)` and
    its hidden setup from it.
  - `:61` (no repository) names a property that no longer exists. Step 3 deletes it.
  - `:72` (the repository must store the source of the kind) names a property that moves to the
    super-state builders, whose `build()` keeps the bound `R: RawRepository<…>`. Step 3 moves it to
    `notes/builder.rs` as a `compile_fail,E0599` doctest that builds `ExtractNotesSuperState` with
    a Company Facts repository.
- Step 4: the doctest at `validate_cik_format/prepare_sec_request.rs:14` wrote
  `ValidateCikFormat<R>`. Step 4 rewrote it to `ValidateCikFormat<SecClient>`. STA-386 later
  removed `C`, so the doctest now names `ValidateCikFormat`.
- The builders of `ValidateCikFormat` and `ValidateNotesPeriod` hold no `compile_fail` doctests.

Each step updates the docs that its change makes false. Examples: the module docs of
`notes/mod.rs` and `submissions/mod.rs` ("Each state holds its own clone of the storage
repository"), the context doc in `company_facts/mod.rs:116`, and the module docs of the transitions
into the store states and into `ExecuteSecRequest`.

## Backfill Extract

### Shape

One state machine handles one Notes file. It mirrors the `companyfacts` machine:

| Today (`companyfacts`) | Backfill (Notes) |
| ---------------------- | ---------------- |
| One machine = one CIK | One machine = one Notes file |
| The run loops over the `CIKS` list with `join_all` | The run loops over a list of Notes periods, with a cap on files in flight |
| `ValidateCikFormat`: raw string → `Cik` | `ValidateNotesPeriod`: raw string → `NotesPeriod` |
| `SecRequest::builder().all_company_facts().cik(cik).build()` | `SecRequest::builder().notes_file().period(period).build()` |
| `ExecuteSecRequest` reads a JSON body | `ExecuteSecRequest<NotesFile, …>` reads a binary body of up to 0.85 GB |
| `StoreCompanyFacts` writes `sec/companyfacts/CIK##########.json` | `StoreNotesArchive` writes `sec/notes/<file name>` |

A separate REFACTOR renames the existing `ExtractSuperState` to `ExtractCompanyFactsSuperState`.

### States

1. `ValidateNotesPeriod` parses a raw string such as `2024q1` or `2025_10` into a `NotesPeriod`.
2. `PrepareNotesRequest`, the alias of `PrepareSecRequest<NotesFile>`, builds
   `SecRequest::builder().notes_file().period(p).build()`. The transition into
   `ExecuteSecRequest` takes the client from the super-state context.
3. `ExecuteSecRequest<NotesFile, C>` sends the request and reads the whole body into memory.
   Its state name is "Execute SEC Request", as for every kind. The stream data names the kind
   through the `notes_period` field of the context. It runs the transport checks of [Validation](#validation), layer 1. Its output holds the
   `SecResponse<ZipBody>` in an `Arc`, because the state traits require `Clone`. The transition
   into `StoreNotesArchive` takes the `execution_id` from the super-state context.
4. `StoreNotesArchive`, the alias of `StoreSecResponse<NotesFile, R>`, writes the bytes as a
   `RawDocument<RawNotesArchive>` and outputs a `NotesArchiveRef`.

`ExtractNotesSuperState::run_to_archive` runs the stream, hands each item to the caller, and
returns the `NotesArchiveRef` as a typed value. The caller never parses the JSON of a stream item
(lead, 2026-10-29).

### `NotesPeriod`

`NotesPeriod` is a domain type in `sec/src/lib/shared/`. It holds either a quarter (year and
quarter) or a month (year and month).

- Construction rejects a year before 2009 and nothing else. A quarter or a month after the newest
  file also parses. The type does not know which periods the SEC publishes.
- About a year after a quarter ends, the SEC merges its three monthly files into one quarterly file
  and removes the months (assumption A4). The merge came 367 to 458 days after the quarter end in
  the last 10 quarters. Within 24 months, the date does not tell whether a quarter is merged. On
  2026-11-07 the SEC published
  80 files: the quarters 2009q1 to 2025q3, and the months 2025_10 to 2026_10.
- `published_periods(sec_client, through, retry_delays, on_retry)` in
  `sec/src/lib/implementations/extraction/notes/` asks the SEC which form exists. A quarter up to `LAST_MERGED_QUARTER` (2025q3), or one that
  ended 24 months or more before `through`, counts as merged. For every later quarter, it sends one
  `HEAD` request for the quarterly file (`NotesFileProbe`), at most 8 per run. On 200, the list
  holds the quarter. On 404, it holds the three months. A transient failure, such as 503, gets the
  retries of the downloads: the retry per request of the client, then `retry_while` in
  `extraction/retry.rs`. `on_retry` gets the
  quarter and the error. Any other answer, 403 included, fails the run with `FailedNotesProbe`. A
  403 can mean that the SEC refused the request, so `FailedSecRequest::is_not_found` counts only
  404. The months of the quarter that has not ended follow, up to the month of `through`.
- `notes_periods(sec_client, today, on_retry)` in `sec/src/bin/shared/notes_periods.rs` calls it
  with the month before today and `DEFAULT_RETRY_DELAYS`. `backfill` logs each retry as
  `batch_notes_probe_retried`, with the quarter. A monthly file that the store holds but whose quarter the SEC has merged is
  not requested. Its quarter covers the same filings, so silver holds such a filing in both files.
  A read takes the quarterly file, see [`silver_layer.md`](silver_layer.md#current-facts), "Current Facts".
- `NotesPeriod::file_name()` returns the SEC file name. See [File Names](#file-names).
- Early in a month, the SEC has not posted the file of the last month yet. If the last period gets
  403 or 404, the run counts it as unpublished, not as failed, and the next run asks for it again.
  Every other 403 or 404 stays a failure, so a run that the SEC refuses in full fails.
- Before each download, `backfill` reads the stored file of the period. If the file passes
  the size and SHA-256 check, the run skips the download (STA-400). So a rerun downloads only the
  files that are missing or that the store cannot verify. If the store cannot verify a file, the
  run summary marks the new download as `replaced`. A file that the SEC replaces after the run stored it stays old.
- `sec::shared::notes_period::Quarter` (Q1 to Q4) holds the quarter part, and
  `sec::shared::notes_period::Month` holds the month part.

The 2009q1 file holds the table headers and no rows (SEC readme, section 2). The run keeps it in
the list, because it tests the empty case at the cost of one request of 28 KB.

### File Names

The URL is `https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/` plus the file
name. Measured: all 79 links on the SEC page use this prefix.

Most file names follow the period: `2024q1_notes.zip`, `2025_10_notes.zip`. Three do not:

| Period | Linked file (Last-Modified) | File the pattern gives (Last-Modified) |
| ------ | --------------------------- | -------------------------------------- |
| 2010q1 | `2010q1_notes_1.zip` (2024-09-25) | `2010q1_notes.zip` (2020-12-22) |
| 2010q2 | `2010q2_notes_0.zip` (2024-09-25) | `2010q2_notes.zip` (2020-12-22) |
| 2010q3 | `2010q3_notes_0.zip` (2024-09-25) | `2010q3_notes.zip` (2020-12-22) |

Both names return HTTP 200, so the pattern downloads an old version of the data without an error.
So `NotesPeriod::file_name()` reads a table of overrides in `constants.rs`. A unit test
asserts all 79 names against the list measured on 2026-10-28.

The request URL and the store key both use `NotesPeriod::file_name()`, so the keys of stored files
stay the same.

Risk: if the SEC adds a suffix to another file, the run downloads the old version without an
error, or fails if the name of the pattern returns 404. An operator then adds the name to the
overrides. The run reads no page, so it cannot find a new name by itself.

### Request

- `SecRequestType` gets two variants next to `FetchAllCompanyFacts { cik }`:
  `FetchNotesFile { period: NotesPeriod }` and `ProbeNotesFile { period: NotesPeriod }`. The
  probe has the URL of the Notes file and sends `HEAD`. See "Download".
- The builder gets the same typestate pattern. `notes_file()` returns `NotesFileBuilder<NoPeriod>`,
  and `notes_file_probe()` returns `NotesFileBuilder<NoPeriod, NotesFileProbe>`. `.period(p)` sets
  the period. Only a builder with a period has `build()`.
- The request carries its kind: `SecRequest<K: RequestKind = CompanyFacts>`. The kind names the
  input and builds the `SecRequestType`:

  ```rust
  pub trait RequestKind {
      type Input;
      /// `GET` by default. `NotesFileProbe` sets `HEAD`.
      const METHOD: Method = Method::GET;
      fn request_type(input: Self::Input) -> SecRequestType;
  }
  ```

  - `CompanyFacts` has `Input = Cik`. `NotesFile` and `NotesFileProbe` have `Input = NotesPeriod`.
  - The builder sets the kind. `.all_company_facts().cik(c).build()` returns
    `SecRequest<CompanyFacts>`, `.notes_file().period(p).build()` returns `SecRequest<NotesFile>`,
    and `.notes_file_probe().period(p).build()` returns `SecRequest<NotesFileProbe>`.
  - Generic code builds a request without the builder: `SecRequest::<K>::new(input)`, with
    `input: K::Input`. A wrong input does not compile.
  - The request knows nothing about responses. The client maps each request kind, an SEC
    endpoint, to its body kind, see "Download".

### Download

The run downloads the whole file, not HTTP range reads.

- The SEC limit counts requests, not bytes. A whole file is one request.
- STA-284 downloaded all 79 files in 14 minutes, about 32 MB/s. The session of 2026-10-28
  downloaded `2024q1_notes.zip` (619 MB) in 25 seconds.
- A local file can seek, so the `zip` crate reads it directly.

The download goes through the existing layers: `SecRequest` → `SecClient` → `InnerClient`.
`SecResponse<B>` is generic over its body kind `B`. The body kind sets the checks and stores the
body. `SecResponse<JsonBody>`, the default, holds a Company Facts, a `submissions`, or a filing
folder index reply. `SecResponse<ZipBody>` holds a Notes file or a daily index as raw bytes.

The `RespondsWith` trait on the client side maps each SEC endpoint to its body kind, once for
every client. `CompanyFacts`, `DailyIndexListing`, `Submissions`, and `FilingIndex` have
`Body = JsonBody`.
`NotesFile` and `DailyIndex` have `Body = ZipBody`. `NotesFileProbe` sends a `HEAD` request
to the URL of a Notes file and has `Body = ZipHeadBody`. `ZipHeadBody` checks the status and the
content type like `ZipBody`, and skips the length check. This
keeps `shared::request` independent of `shared::response`.

The `SecClient` trait has one method for every endpoint. Its default body waits on the rate limiter,
sends the request through the inner client, and builds the response:

```rust
async fn execute_sec_request<E>(
    &self,
    request: SecRequest<E>,
) -> Result<Self::Response<E::Body>, Self::Error>
where
    E: RespondsWith;
```

`E` is the SEC endpoint the request queries. `RespondsWith::Body` of `E` sets the response type,
so the caller does not choose it.
`Response<B>` is a generic associated type, so the trait names no `reqwest` or `http` type. The
concrete `SecClient` sets `Response<B> = SecResponse<B>`. A Notes request gives an
`SecResponse<ZipBody>`. Code that expects an `SecResponse<JsonBody>` from it does not compile.

`SecResponse<B>` holds the URL, the headers, the content type, the status code, the body, and the
SHA-256 of the body. `ZipBody` accepts only status 200 and the content types `application/octet-stream`
and `application/zip`. If the `Content-Length` header is present, the byte count must match it.
The client asks for gzip bodies. For a gzip body, `reqwest` removes `Content-Length`, because it
states the gzip length. `hyper` then checks the gzip length on the wire, and the gzip decoder
checks the CRC-32 and the length in the gzip trailer. The decoded bytes equal the file, so the
stored size and SHA-256 do not depend on gzip.
Each later file kind gets its own body kind, for example the XML files of the new-filing path.
The daily index is the exception: it reuses `ZipBody`, because the SEC sends it as
`application/octet-stream` and the store keeps it as raw bytes. Decided in STA-369.

### Storage

- `StoreNotesArchive` reuses `FilesystemRepository` unchanged. `RawDocument` and
  `RawDocumentMetadataContext` get a constructor from `SecResponse<ZipBody>`. The key is
  `sec/notes/<file name>`, for example `sec/notes/2024q1_notes.zip`.
- The repository writes temp files and renames them. If the stored pair matches the new bytes, it
  skips the write. If the bytes differ, the new bytes replace the old.
- The comparison leaves out the `Producer` with its git commit (STA-419). So a rerun after a new
  deploy skips every file whose bytes are equal, instead of rewriting 27.7 GB for the backfill.
  The stored `producer` names the first build that wrote the bytes.
- The files live on the Cloud Storage bucket mounted into the Cloud Run job. The states read the
  ZIP from there.
- Storing all 79 files takes 27.7 GB, under $1 a month (estimate).

To check during implementation:

- How the mount handles a large write before upload. It can stage the file locally, and on Cloud
  Run local disk counts as memory.
- The read speed of the ZIP through the mount.
- A rename on the mount is not atomic.

### Memory and the Cap on Files in Flight

The rate limiter limits requests per second. It does not limit downloads in flight, so it does not
bound memory. The run caps the Notes files in flight, with `buffer_unordered` instead of
`join_all`. The cap is 2 by default (`DEFAULT_FILES_IN_FLIGHT`). The environment variable
`ARKAD_FILES_IN_FLIGHT` sets another positive integer per machine, with no rebuild (STA-404). An
invalid value stops the run at startup.

The default stays at 2. Measured on 2026-10-29 in a cloud container (not Cloud Run) and on a Mac on
Wi-Fi, the network limits the download. More files in flight make each file slower and raise the
peak memory, but the total time stays the same. Measure once on Cloud Run before you change the
cap. The numbers are in
[notes_backfill Network and Stream Cut-Off: Findings](https://linear.app/state-machine/document/notes-backfill-network-and-stream-cut-off-findings-2238f0c1e060).
The method is in
[`network.md`](../../../.claude/skills/performance/references/profiling/network.md) of the
`performance` skill.

`ZipBody` and `RawDocument` hold the body as `bytes::Bytes`. `RawDocument::from_file` borrows the
`SecResponse<ZipBody>` and shares its body buffer, so the response body and the `RawDocument` bytes
are one copy. A clone of a `RawDocument` also shares the buffer. A rerun adds a second copy: the
stored file that `persist` reads to compare digests. The measured peaks confirm this: about one copy
of each body in flight on a first run, plus about 0.4 GB for the rest of the process. The largest
file is 0.85 GB, so two of the largest files in flight need about 2.1 GB on a first run and about
3.8 GB on a rerun (estimates from the measured peaks). The findings document holds the measured
peaks.

Each SHA-256 of a file body runs on the blocking thread pool through
`Sha256Digest::of_owned_async`, so the task polls other futures during the hash. This covers the
digest in `SecResponse::<ZipBody>::from_inner`, the content check in `persist` and `get`, and the
digest check of a stored file on a rerun. `RawDocument::from_file` takes the digest of the response
and does not hash the body again.

The run gives each period its own task. STA-344 added this split after two periods in one task
failed twice, and blamed the hash of one file for stopping the body read of the other. Later, 8
runs with one shared task passed, on the code before and after the hash moved off the task. So the
failure did not reproduce, and its cause is open. Whether the run keeps the split is an open
decision (STA-360).

The output of `ExecuteSecRequest<NotesFile, …>` holds the response in an `Arc`. The transition to
`StoreNotesArchive` moves the `Arc` into the input of `StoreNotesArchive`. The state builds the
document from a borrow of the response. A second clone of the `Arc` does not stop the write, but
it keeps the body buffer alive, so a transition must never keep one.

### Archive Metadata

- The repository records the size and SHA-256 of the whole file, as for every raw document.
- The table list from the ZIP index (name, sizes, CRC-32) goes into the output of the first
  transform state, which opens the ZIP anyway. A SHA-256 per table needs every table unzipped.

### Notes ZIP Findings

Measured on 2026-10-28 against `2024q1_notes.zip`, `2012q1_notes.zip`, and `2026_09_notes.zip`,
and the SEC readme (`https://www.sec.gov/files/aqfsn_1.pdf`).

**Transport.** `2024q1_notes.zip` returned HTTP 200 with `Content-Type: application/octet-stream`,
not `application/zip`. `Content-Length` was 619,443,584 and equaled the bytes received. Every
Notes file checked with `HEAD` returned `application/octet-stream`.

**Members.** Each ZIP holds ten members, all compressed with deflate (method 8):

| Member | Zipped 2024q1 | Unzipped 2024q1 | Rows 2024q1 | Content |
| ------ | ------------- | --------------- | ----------- | ------- |
| `sub.tsv` | 1.6 MB | 7.4 MB | 24,364 | One row per filing: `adsh`, CIK, form, period, filed date, SIC |
| `tag.tsv` | 27.7 MB | 189.0 MB | 1,012,939 | Tag metadata and labels |
| `dim.tsv` | 32.7 MB | 102.3 MB | 703,169 | Dimension hash to segments |
| `num.tsv` | 134.7 MB | 1,423.5 MB | 9,101,360 | Numeric values |
| `txt.tsv` | 298.2 MB | 1,290.2 MB | 1,443,193 | Text values |
| `ren.tsv` | 15.1 MB | 123.2 MB | 519,609 | Rendering of each report |
| `pre.tsv` | 100.2 MB | 799.2 MB | 6,279,813 | Position of each value in the statements |
| `cal.tsv` | 9.2 MB | 117.4 MB | 878,377 | Calculation relationships |
| `readme.htm` | under 0.1 MB | 0.3 MB | | The readme |
| `notes-metadata.json` | under 0.1 MB | 0.1 MB | | Table schema in the W3C CSVW format |

Total for 2024q1: 0.619 GB zipped, 4.052 GB unzipped. The readme names the tables with `.txt`. The
files use `.tsv`.

**Headers.** The column headers of all eight tables are identical in 2012q1, 2024q1, and 2026_09.
The SEC regenerated the 2012q1 file in September 2024 (assumption A4), so this result does not prove that the format
never changed. `notes-metadata.json` lists the columns, their types, and the primary key of each
table. Its column names equal the headers, except one: the header of `dim.tsv` names its first
column `dimhash`, and the metadata member names it `dimh`. Measured on 2026-11-28 in `2009q1` and
`2026_10`. The header check of layer 3 holds this one alias
([ADR 0057](../../../docs/adr/0057-dim-hash-header-alias.md)).

**Quoting.** The files use two forms. Measured on 2026-12-04 in 2015q1, 2020q1, and 2024q1.

- In 2024q1, each field that holds a `"` or a tab is in double quotes, and each `"` inside is
  doubled. Two rows of `dim.tsv` quote a field that holds a tab, so a split on every tab reads them
  with 4 fields instead of 3. 23,218 fields of `txt.tsv` and 3,079 of `tag.tsv` are quoted.
- In 2015q1 and 2020q1, a `"` is text as the filer wrote it. A field can start with a `"` that no
  `"` closes, for example `tlabel` on line 464,198 of `tag.tsv` in 2015q1, or hold single quotes
  such as `"Net sales" and "Sundry income (expense) - net."` in `num.tsv` of 2020q1. A split on
  every tab reads every row of all eight tables with the expected field count. A reader that takes
  `"` as a quote reads past the end of such a row.

No field holds a newline. No line ends with CRLF. All tables decode as UTF-8.

**Content of `sub.tsv`.** 2024q1 holds 24,364 filings of 6,587 companies, filed from 2024-01-02 to
2024-03-29. The most common forms are 8-K (16,272), 10-K (3,987), and 10-Q (1,044). The column
`instance` names the XBRL instance file of each filing, for example `ae-20240221_htm.xml`.

**Order of the rows.** Measured on 2026-11-08 by a streamed read of each table, with the CSVW
dialect above. A table is sorted if each `adsh` forms one run of adjacent rows, in ascending order.

| File | `num.tsv` rows, filings | `num.tsv` sorted | `txt.tsv` rows, filings | `txt.tsv` sorted | `sub.tsv` sorted |
| ---- | ----------------------- | ---------------- | ----------------------- | ---------------- | ---------------- |
| `2010q1_notes_1.zip` | 197,149, 495 | No: 191,466 runs | 16,265, 495 | Yes | No |
| `2012q4_notes.zip` | 5,926,063, 8,116 | No: 5,901,119 runs | 506,044, 8,087 | No: 504,020 runs | No |
| `2020q4_notes.zip` | 6,183,770, 6,295 | Yes | 818,459, 16,119 | No: 818,086 runs | Yes |
| `2024q1_notes.zip` | 9,101,360, 7,573 | Yes | 1,443,193, 24,364 | Yes | No |
| `2025q3_notes.zip` | 7,697,635, 7,441 | Yes | 1,216,238, 23,459 | Yes | No |
| `2026_10_notes.zip` | 1,488,444, 1,496 | Yes | 271,414, 6,670 | Yes | No |

- The order of the rows differs between files and between the tables of one file. A reader must
  not rely on it. This check covers seven of 80 files: the six files above, which have rows, and
  `2009q1`, which has none (see "Empty file").
- If a table is sorted, one streamed pass can cut it at each change of `adsh`. On `num.tsv` of
  `2025q3`, such a pass took 13.8 s in Python and peaked at 36 MB. An eager read of the same table
  as text peaked at 2.87 GB.
- `sub.tsv` holds one row per filing, 7.4 MB unzipped in 2024q1, so its order does not matter for
  memory.

**Empty file.** The metadata member of `2009q1_notes.zip` is named `2009q1_notes-metadata.json`,
not `notes-metadata.json`. The file has no rows (see [`NotesPeriod`](#notesperiod)).

**Publication.** The SEC page reads "January 2009 - September 2026". The page says that the SEC
has updated the data sets monthly since November 2020. The file list still has quarterly files up
to 2025q3 and monthly files from 2025_10. Filings after 5:30 PM Eastern on the last day of the month go
into the next file. The Last-Modified dates of recent monthly files:

| File | Last-Modified |
| ---- | ------------- |
| `2025_10_notes.zip` | 2025-12-01 |
| `2026_07_notes.zip` | 2026-08-05 |
| `2026_08_notes.zip` | 2026-09-08 |
| `2026_09_notes.zip` | 2026-10-07 |

A monthly file appears in the first 8 days of the next month, from three samples. About a year
after a quarter ends, the SEC merges the monthly files of that quarter into one quarterly file and
removes the monthly files. For example, `2025q3_notes.zip` first appeared on 2026-10-07. The SEC
also corrects old files about once a year (assumption A4). A rerun skips a stored file that passes
its check, so the store keeps the version it first downloaded.

### Validation

Four layers, each in the state that first sees the data. Layers 1 to 3 fail the file. Layer 4
quarantines the row or the filing, and the file goes on.

1. **Transport**, in `SecResponse<ZipBody>`, which `ExecuteSecRequest<NotesFile, …>` gets from
   `SecClient::execute_sec_request`: HTTP 200, a content type of `application/octet-stream` or
   `application/zip`, and a byte count equal to `Content-Length` if the header is present. A gzip
   body has no `Content-Length` after decoding. The gzip trailer checks it instead (see
   [Download](#download)).
2. **Container**, in the first transform state: the bytes start with the ZIP signature `PK\x03\x04`,
   the ZIP index parses, all eight tables and exactly one metadata member are present (`notes-metadata.json`,
   or `<period>_notes-metadata.json` as in 2009q1), every member uses
   deflate, every member name has no path separator, and the unzipped size stays under a limit.
   Proposed limit: 16 GB unzipped per file, and 50 times the zipped size per member. Measured
   maximum ratio in 2024q1: 12.8 (`cal.tsv`).
3. **Table format**, in each read state: UTF-8, one row per line with a tab between fields, a
   header equal to the columns in the metadata member, the same field count in every row, and the
   CRC-32 of the member. A field is quoted if it starts with `"`, doubles each `"` inside, and ends
   with a `"` before the next tab or the end of the line. The reader takes its text without the
   quotes. Any other field is text as written. If the quoted fields give another count than the
   header, the row fails
   ([ADR 0065](../../../docs/adr/0065-zip-flate2-and-csv-for-notes-files.md), Amendments 1 and 2).
   One exception: a `txt.tsv` row with more fields than the header. Its last column
   `value` holds free text, and some SEC rows hold a tab in it without quotes. The reader joins the
   extra fields into `value` with a tab. It tries the quoted fields first, then the split at each
   tab. If `footlen` then holds no count after both, or `context` starts
   with a digit, a tab split the free text of `footnote`, and the row fails. The check misses two
   tabs in `footnote` with an empty or all-digit piece between them. In 2015q3, each of the 8 rows
   with extra fields has an empty `footnote`.
4. **Row content**, in the parse states and the Notes reader: types and references between tables.
   [`transform_per_filing.md`](transform_per_filing.md), "Validation Layers", places this layer.

### Tests

- Unit tests for `NotesPeriod`: the first year, the parse of both forms, and all 79 file names.
- Unit tests for `published_periods` with a fake client: no merged quarter after 2025q3 gives the
  80 periods of 2026-11-07, a merged `2025q4` replaces its months, and a 403 fails the run.
- Unit tests for the builder: the URL of a quarterly file, a monthly file, and an override.
- State tests with a fake `SecClient` that returns a small ZIP fixture, as the `companyfacts`
  states do today.
- A fixture ZIP of a few KB with all ten members and one quoted field with a tab. It never holds
  real SEC data larger than a few rows.
- `DownloadDailyIndex`: a 403 or 404 for a date that a quarter listing has passed gives an empty
  list. A 403 or 404 for any other date fails the run.
- `SelectFilings`: two rows with one accession number give one `FilingRef`. `10-K/A`, `10-KT`,
  `10-QT`, `20-F`, and `40-F` are kept. `8-K` is dropped.
- `SelectFilingDocuments`: the fallback rule without `_htm.xml`, a filing without `_lab.xml`, and a
  filing without an instance.
- No state or SuperState test downloads from the SEC. The integration test `sec/tests/it/notes_backfill.rs`
  downloads the two smallest Notes files, 2009q1 and 2009q2, as the other integration tests in
  `sec/tests/` call live services (lead, 2026-10-29).

### Later Improvements

Out of MVP scope. Recorded in the MVP Data project, "Later: Notes download improvements":

- Skip and change detection with `HEAD` or a conditional `GET`.
- A completion marker instead of a rename.
- Streaming the download to the file instead of holding it in memory.

## New-Filing Extract

> **Status:** detection, forms, and companies decided by the lead on 2026-10-28. The rest is
> proposed.

### Detection

The SLA for the start is T+1: a filing is in the raw store on the morning after its filed date.
Decided by the lead on 2026-10-28. To meet it, the job reads the EDGAR daily index
`index.YYYYMMDD.json` once a day, not the latest-filings feed every 2 minutes.
[ADR 0124](../../../docs/adr/0124-daily-index-from-index-json.md) records why the job reads this
file.

| | Daily index | Latest-filings feed |
| - | ----------- | ------------------- |
| URL | `https://www.sec.gov/Archives/edgar/daily-index/YYYY/QTRn/index.YYYYMMDD.json` | `https://www.sec.gov/cgi-bin/browse-edgar?action=getcurrent&type=10-Q&output=atom` |
| Requests | 1 per day | 1 per poll and form, plus paging |
| Complete | Yes, all filings of the day | 100 entries per page at most |
| Gaps after an outage | None. Read the missed days. | Entries older than the feed window are lost. |
| Delay | The index of 2026-10-27 appeared at 02:16 UTC on 2026-10-28 | Minutes |
| Format | A JSON list, `application/octet-stream` | Atom XML |

`DetectFilingsSuperState` runs `ValidateIndexDate` → `PrepareSecRequest<DailyIndex>` →
`DownloadDailyIndex` → `StoreDailyIndex` → `SelectFilings`. Its context holds the repository,
because `ValidateIndexDate` and `DownloadDailyIndex` hold none. `run_to_filings` returns the
selected `FilingRef` list (STA-374). `run_to_detected_filings` also returns the stored index as an
`InputDocument`.

`ValidateIndexDate` turns a raw `YYYY-MM-DD` string into an `IndexDate`. The `IndexDate` gives the
three date parts of the URL: the year, the quarter folder `QTR1` to `QTR4`, and `YYYYMMDD`. The state
rejects two ranges of dates:

- A date before 1998-05-18. Until 1998-05-17, the SEC named the daily index `form.YYMMDD.idx`.
  The SEC quarter listings showed this on 2026-10-30. The SEC also serves `index.YYYYMMDD.json`
  for older days, for example 1998-08-03.
- A date after the current UTC date. This rejects typos and dates in the future. It does not reject
  every date that the SEC has not yet published: the SEC dates the index in Eastern time and
  publishes it in the evening of that day or later. Such a date reaches the 404 rule below and fails with
  `MissingDailyIndex`, the same as a rerun that starts before the SEC publishes.

The MVP has no requirement for a delay of minutes. The daily index needs no cursor, and a missed
day needs only a rerun for that date. The feed can come later for a shorter delay, and the daily
index then fills its gaps.

Rows for the selected forms, measured: 77 on 2026-10-27, 197 on 2026-03-02, and 295 on
2026-08-10. Other peak days are not measured.

A day without filings, such as a weekend, has no index file. An index that the SEC has not yet
published has no file either. For both, the SEC returns 404, or 403 with an S3 `AccessDenied` body.
The SEC returned 403 for the missing `index.20261003.json` on 2026-12-12. `DownloadDailyIndex`
tells the two cases apart with the listing of the quarter, `daily-index/YYYY/QTRn/index.json`,
which costs one request, and a second one for the listing of the next quarter in the last case
below. The state applies these cases in order:

- If the SEC sends no listing (403 or 404), or the listing names `index.YYYYMMDD.json` of the
  date, the run fails with `MissingDailyIndex`, and Cloud Run retries it. The SEC also answers 403
  when it refuses a request, for example at its rate limit. A listed date means the file exists,
  so the 403 or 404 came from a refused request.
- If the listing names no `index.YYYYMMDD.json`, the run fails with `MissingDailyIndex`.
- If the listing names another daily file of the date, such as `company.YYYYMMDD.idx`, the SEC
  publishes the day in a format that the job does not read. The date fails with
  `UnexpectedDailyIndexFormat`, which is never pending, so `daily-filings` exits with code 1 and
  `daily-run` fails. A rerun reads the same files. The check comes before the next case, so a
  change of format cannot pass as a day without filings
  ([ADR 0125](../../../docs/adr/0125-unexpected-daily-index-format-fails-the-run.md)).
- If the listing has an index for a later date, the day had no filings. The result is an empty
  list.
- Otherwise, once the next quarter has started, any index in its listing shows that the day had no
  filings. This covers a quarter that ends on days without filings, such as 2024-03-30 and
  2024-03-31. If the next quarter has not started, or its listing is empty or refused, the run
  fails with `MissingDailyIndex`.

This rule needs no list of SEC holidays. The listings of the quarters before 2026 Q4 name no
`index.YYYYMMDD.json`, so for a date in those quarters a 403 or 404 always fails with
`MissingDailyIndex`.

### Daily Index Storage

`StoreDailyIndex` writes the index as one `RawDocument<RawDailyIndex>` under
`sec/daily-index/index.YYYYMMDD.json`, with the ingestion mode `incremental`. It builds the
document with `RawDocument::from_file`, as `StoreNotesArchive` does. That constructor takes the body
as `Bytes`, so the state copies no bytes.
Decided in STA-370:

- The output holds the key and the index text as `bytes::Bytes`. The text shares the body buffer
  of the response. `SelectFilings` parses it.
- For a day without filings, the state writes no file, and the output holds no index.
- The state reads the response from its input and does not take it. The index is tens of KB, so
  the input can keep it. A taken response would leave `None` behind, which means a day without
  filings, so a second run would skip the write.

### Filing Selection

`SelectFilings` keeps the rows whose form is 10-K, 10-Q, 10-KT, 10-QT, 20-F, or 40-F, or an
amendment of one of them (`/A`). It keeps the filings of all companies, with no company list.
[ADR 0213](../../../docs/adr/0213-both-paths-keep-transition-reports.md) says why the list holds 10-KT and 10-QT. The backfill
also covers all companies, because each Notes file holds every filer.
Foreign filers of 20-F and 40-F can report in IFRS, and transform must handle this taxonomy
(STA-332).

Both paths keep the same forms. Decided by the lead on 2026-10-28. The Notes files hold every
form, so transform of the backfill drops the other forms (STA-332). Measured on 2024q1,
with the transition reports among the other forms:

| | 10-K, 10-Q, 20-F, 40-F, and their amendments | All other forms |
| - | ---------------------------------------- | --------------- |
| Filings | 5,762 (24%) | 18,602 (76%) |
| Values in `num.tsv` | 8.36 million (92%) | 0.75 million (8%) |

The 8-K filings (16,701 with amendments) hold about 4,500 values. The other forms with values are
mostly S-1, S-4, 6-K, and DEF 14A.

One shared constant holds the form list. Each entry is a `Form` value, not a string:

```rust
/// The forms that both ingestion paths keep.
pub const SELECTED_FORMS: [Form; 6] = [
    Form::TenK,
    Form::TenQ,
    Form::TenKt,
    Form::TenQt,
    Form::TwentyF,
    Form::FortyF,
];
```

- `SelectFilings` and the transform of the backfill both read `SELECTED_FORMS`.
- `Form::from_sec_str` parses the SEC form text into a `ParsedForm`. A form with `/A` matches its
  base form and sets `is_amendment`. Any other text returns an `UnsupportedForm` error.
- The `companyfacts` cross-check keeps only 10-K and 10-Q, with no amendments. It is a check over
  silver, see [`transform_per_filing.md`](transform_per_filing.md), "Company Facts and the Old
  Transform".
- To widen the list later, add a variant to `Form` and to `SELECTED_FORMS`. The raw store already
  holds all forms of the backfill in the Notes ZIPs, and the stored daily indexes list the skipped
  filings. So widening needs no new download of the Notes files.

A filing with several filers has one row per filer in the index. `SelectFilings` keeps one
`FilingRef` per accession number: the first row. It outputs one `FilingRef` per kept filing:

```rust
pub struct FilingRef {
    cik: Cik,
    accession_number: AccessionNumber,
    form: Form,
    is_amendment: bool,
    filed_date: jiff::civil::Date,
}
```

`AccessionNumber` and `Form` exist in `sec/src/lib/shared/accession_number/` and
`sec/src/lib/shared/form/`. `Form` has only `TenK` and `TenQ` today. It gets the variants `TwentyF` and `FortyF`. `is_amendment` marks the `/A` forms, so
amendments need no extra variants.

`parse_daily_index_json` (`shared/form_index_row`) reads the index into one `FormIndexRow` per
entry: the form text of `formType`, the CIK of `cik`, the date filed of `dateFiled`, and the
accession number from `fileName`. It ignores `companyName` and `url`. Bytes that are not a JSON
list of such entries return `InvalidJsonIndex`. An invalid CIK returns `InvalidJsonIndexCik` with
its entry number and the `CikError` as its source. A malformed date filed or file name returns
`InvalidJsonIndexEntry` with its entry number. `FilingRef::try_from` converts a row whose form
parses with `Form::from_sec_str` and is in `SELECTED_FORMS`, and returns `UnsupportedForm` for any
other form.

The readers of a stored day, such as the filing day reader of silver, read only
`sec/daily-index/index.YYYYMMDD.json` and parse it with the same parser.

Decided in STA-372:

- The input of `SelectFilings` is the `Option<StoredFormIndex>` of the `StoreDailyIndex` output.
  `None` gives an empty list.
- The JSON parser takes the bytes as they are. A byte that is not UTF-8 in `cik`, `formType`,
  `dateFiled`, or `fileName` fails the parse. The parser skips `companyName` and `url` without a
  check of their bytes.
- The state keeps the rows that `FilingRef::try_from` accepts, and then the first row of each
  accession number. It adds no second form filter.
- An index that does not parse fails the state with `InvalidDailyIndex`, which wraps the
  `FormIndexError`. The state skips no entry, because a skipped entry drops filings without a
  trace.

### Fetch of Each Filing

One `ExtractFilingSuperState` runs per `FilingRef`. It sends up to four requests:

1. The folder index `https://www.sec.gov/Archives/edgar/data/<cik>/<accession without dashes>/index.json`.
   This is JSON, so `ExecuteSecRequest` reads it unchanged. The kind `FilingIndex` has
   `Input = FilingRef` and `Body = JsonBody`. The URL holds the CIK without leading zeros, as the
   daily index writes it. `Cik::unpadded` gives this form. Measured: the padded form answers
   with a redirect (301).
2. The XBRL instance.
3. The `_lab.xml` label file.
4. The calculation file, which holds the calculation linkbase of the filer.

`SelectFilingDocuments` picks the three file names from the folder index:

- The instance is the member that ends in `_htm.xml`. If none exists, it is the one `.xml` member
  that is not `FilingSummary.xml` and does not end in `_cal.xml`, `_def.xml`, `_lab.xml`, or
  `_pre.xml`.
- The label file is the member that ends in `_lab.xml`. If a filing has none, the machine stores
  no label file, and `labels_key` is `None`. The labels can then be in the `.xsd` that the machine stores as the
  calculation file.
- The calculation file is the one member that ends in `_cal.xml`. If none exists, it is the one
  `.xsd` member, because a filer can put its linkbases into its schema. If the folder has two such
  members, or none, the filing has no calculation file, and its other files stay stored. Measured on
  2026-12-25: of 240 annual filings, 210 have a `_cal.xml`, and the other 30 hold the linkbase in
  their `.xsd`.
- If a filing has no instance, the machine fails with an error that names the accession number.

Decided in STA-371:

- `FolderIndex` in `shared::filing_documents` holds the member names of the folder.
  `FolderIndex::try_from(&SecResponse)` parses the `index.json`. The transition from
  `StoreFilingIndex` calls it. Before STA-413, the transition from `ExecuteSecRequest` called it.
  A body that does not parse fails in the transition from `StoreFilingIndex` with
  `FailedOutputConversion`, before `SelectFilingDocuments` runs. Its `InvalidFolderIndex` names
  the URL, which holds the CIK and the accession number.
- `FolderIndex::select_documents` holds the rules. The state calls it.
- Input: the accession number and the `FolderIndex`. Output: `FilingDocuments`, the instance
  name, an optional label file name, and an optional calculation file name.
- A rule for the instance or the label file that matches more than one member fails with `AmbiguousFilingDocument`. The state picks
  no member by chance.
- The rules compare ASCII letters without case.
- A failed selection is `StateError::FailedDocumentSelection`, which wraps a
  `FilingDocumentsError` with the accession number: `MissingXbrlInstance` or
  `AmbiguousFilingDocument`.

Measured on one filing (`0000003545-26-000047`): the folder holds `alco-20260908_htm.xml` and
`alco-20260908_lab.xml`, both served as `text/xml`. The `instance` column of `sub.tsv` uses the
same names. The fallback rule is measured on one filing without inline XBRL
(`0000320193-17-000070`, a 10-K of 2017). Its folder holds `aapl-20170930.xml` and four
linkbases, so the rule picks `aapl-20170930.xml`.

The SEC also serves the `.xsd` of `0000003545-26-000047` as `text/xml`, measured on 2026-12-25. This `.xsd` holds no
linkbase, so a stored calculation file can lack the sums.

The machine fetches the instance, then the label file and the calculation file if they exist. The
instance and the label file are small (2.8 KB and 22.8 KB for this filing). A `.xsd` with linkbases can have 4.2 MB.
The machine holds the files of the filings in flight only, so the run still caps filings by the rate limiter only.

A failed request for the instance or the label file fails the filing. A 404 or a content type other
than XML for the calculation file does not: the machine stores the other files. The next run over this date
finds no calculation file and fetches the filing again. Every other failure of the calculation file, such as a 403, a
500, or a 503 after the retries, fails the filing, so that a rerun fetches the sums too
([ADR 0176](../../../docs/adr/0176-investing-sums-from-the-linkbase-of-the-filer.md), amendment 1).

For a filing folder that does not exist, the SEC answers 404 or 503 to the request for its
`index.json`. Measured on 2026-11-01 between 07:25 and 07:41 UTC for
`0000003545-99-999999/index.json`:

| Time (UTC) | Source | Answer |
| ---------- | ------ | ------ |
| about 07:25 and 07:31 | two runs of the live test | 404 |
| about 07:37 to 07:39 | CI, two local runs, two probe rounds | 503 |
| about 07:40 | two probe rounds | 404 |

Two other missing folders of CIK 3545 gave 503 and 404 in the same probe rounds. An existing
folder answered 200 in the same minutes. The data cover one CIK and 16 minutes.

- The machine fails at `ExecuteSecRequest` for both codes, with `InvalidSecResponse` and the code.
- `FailedSecRequest::is_absent_file` counts 403 and 404 only. So a caller that skips absent files
  sees a missing folder as absent on one request and as a server failure on the next.
- `daily_filings` retries a filing that fails with a 503 and never counts it as absent. It finds
  the 503 with `FailedSecRequest::is_transient`. See [Daily Run](#daily-run).
- The live test in `sec/tests/it/extract_filing.rs` accepts both codes for a missing folder. Any
  other status code or a network error fails it.

STA-390 proposes design 5: the client runs each request kind through its own implementation. The
filing documents then pass through the generic `PrepareSecRequest` and `ExecuteSecRequest`, as one
request of the kind `FilingDocumentSet`. The lead accepted this design on 2026-10-31, together with
the change to the types of `ExecuteSecRequest` that it needs.

At commit `6af78fb`, before STA-373, these places limited a request to one HTTP call. Paths start
at `sec/src/lib/`, and the line numbers refer to that commit.

| Place | File and line | What it limits |
| ----- | ------------- | -------------- |
| `SecRequest<K>` | `shared/request/implementations/sec_request/mod.rs:53` | The field `inner` holds one `reqwest::Request`. `new` (line 124) builds one URL. `Serialize`, `PartialEq`, `Hash`, and `Ord` (lines 59 to 210) read that URL. |
| `SecRequest` trait | `shared/request/traits/sec_request.rs:32` | `inner` returns one inner request. |
| `SecClient::execute_sec_request` | `shared/http_client/traits/sec_client.rs:87` | One rate-limiter turn (line 94), one round trip (line 96), and one `from_inner` (line 101). |
| `RespondsWith` | `shared/http_client/traits/responds_with.rs:18` | One body kind for each endpoint. |
| `SecResponse<B>` | `shared/response/implementations/sec_response/mod.rs:47` | One URL, one status code, one content type, one body, and one digest. |
| `ResponseBody` | `shared/response/implementations/sec_response/body/mod.rs:45` | `check_status_and_content_type` and `from_raw` (line 55) check one reply. |
| `FailedSecRequest` | `shared/http_client/implementations/sec_client/error.rs:19` | Holds no URL, so it does not name the file that failed. |
| `PrepareSecRequest` | `implementations/states/extract/prepare_sec_request/mod.rs:170` | Builds one `SecRequest<K>` from one `K::Input`. |
| `ExecuteSecRequest` | `implementations/states/extract/execute_sec_request/mod.rs:177` | Pins `C::Response<E::Body>` to `SecResponse<E::Body>`, and sends one request (line 189). |
| `ExecuteSecRequestOutput<E>` | `implementations/states/extract/execute_sec_request/data/output/mod.rs:48` | Holds one `Arc<SecResponse<E::Body>>`. |
| `ensure_request_matches_input` | `implementations/transitions/from/execute_sec_request/request_check.rs:23` | Compares one URL (line 29), and names one URL in its error (line 34). |

Before STA-398, both generic states also bound `K: StoredAs` (prepare line 163, execute line 175).
A kind has one `StoredAs::Source`, but the two files go to two sources, `RawXbrlInstance` and
`RawXbrlLabels`. STA-398 removes this bound. See [Repository in the Machines](#repository-in-the-machines).

STA-390 compares five designs:

1. **Execution on the request.** `RespondsWith` gets a default method `fetch`, and
   `execute_sec_request` calls `E::fetch`. The default sends one call. A new kind
   `FilingDocumentSet` overrides `fetch` and sends one or two calls.
2. **Batch request.** `SecRequest<K>` holds a list of `reqwest::Request`.
   `execute_sec_request` sends the calls in order, and one response holds every reply.
3. **Hook on the kind.** A trait `Executes` on the kind sets the output type of
   `ExecuteSecRequest`. Each kind implements it.
4. **Thin state.** A kind `FilingDocument` names one file. A new state `DownloadFilingDocuments`
   calls `execute_sec_request` for the instance, and once more if a label file exists.
5. **Client generic over the kind.** The client implements `Executes<K>` for each kind. One blanket
   impl covers every kind with one call. The kind `FilingDocumentSet` gets its own impl, which sends
   one to three calls.

```rust
// 1. Execution on the request.
#[async_trait]
pub trait RespondsWith: RequestKind {
    type Body: ResponseBody;

    async fn fetch<C: SecClient>(
        client: &C,
        request: SecRequest<Self>,
    ) -> Result<C::Response<Self::Body>, C::Error> {
        client.execute_one_call(request).await // the body of execute_sec_request today
    }
}
// `FilingDocumentSet` overrides `fetch`. `ExecuteSecRequest` pins the result to one
// `SecResponse<FilingFilesBody>`, so the URL and the status code describe the instance call only.

// 2. Batch request.
pub struct SecRequest<K: RequestKind> {
    calls: Vec<Request>, // a list of one for each of the six kinds today
    kind: PhantomData<K>,
}

// 3. Hook on the kind. `ExecuteSecRequestOutput<E>` becomes `E::Output`.
#[async_trait]
pub trait Executes: RespondsWith {
    type Output: StateData;

    async fn execute<C: SecClient>(
        client: &C,
        request: SecRequest<Self>,
    ) -> Result<Self::Output, C::Error>;
}

// 4. Thin state.
async fn compute_output_data_async(&mut self) -> Result<(), StateError> {
    let instance = self.download(self.input.documents.instance()).await?;
    let labels = match self.input.documents.label_file() {
        Some(file_name) => Some(self.download(file_name).await?),
        None => None,
    };
    self.output = Some(DownloadFilingDocumentsOutput::new(instance, labels));
    Ok(())
}

// 5. Client generic over the kind.
pub trait HasResponse: RequestKind {
    // The traits of a state output, because `ExecuteSecRequestOutput` holds the response.
    type Response: Debug + Display + Eq + Ord + Hash + Serialize + Send + Sync;
}

impl<K: RespondsWith> HasResponse for K {
    type Response = SecResponse<K::Body>;
}

impl HasResponse for FilingDocumentSet {
    type Response = FilingDocumentResponses;
}

#[async_trait]
pub trait Executes<K: HasResponse> {
    async fn execute(&self, request: SecRequest<K>) -> Result<K::Response, FailedSecRequest>;
}

// Every kind with one call: the body of `execute_sec_request` today.
impl<C, K> Executes<K> for C
where
    K: RespondsWith,
    C: SecClient<Response<K::Body> = SecResponse<K::Body>, Error = FailedSecRequest>,
{ /* … */ }

// The filing documents: one call for the instance, and one more each for the label file and the
// calculation file if they exist. Each call goes through `execute_sec_request`.
impl<C> Executes<FilingDocumentSet> for C
where
    C: SecClient<Response<XmlBody> = SecResponse<XmlBody>, Error = FailedSecRequest>,
{ /* … */ }
```

| Design | Files it touches | Cost for the existing kinds |
| ------ | ---------------- | --------------------------- |
| 1 | `responds_with.rs`, `sec_client.rs`, a composite body under `sec_response/body/`, a new `ErrorReason` variant | None in the kind impls. Every request passes through `E::fetch`. |
| 2 | `sec_request/mod.rs`, `sec_client.rs`, `sec_response/`, `request_check.rs` | Every request holds a list of one. `Serialize`, `PartialEq`, and the request check change for all six kinds. |
| 3 | `execute_sec_request/` with its output, the three store transitions, `responds_with.rs` | Each of the six kinds writes `type Output` and `execute`. |
| 4 | New: the kind `FilingDocument`, `XmlBody`, the state `DownloadFilingDocuments`, one `StateError` variant | None. |
| 5 | New: `HasResponse` and `Executes` under `shared/http_client/traits/`, the kinds `FilingDocument` and `FilingDocumentSet`, `XmlBody`, `FilingDocumentResponses` with the traits of a state output, one `ErrorReason` variant. Changed: `sec_request/mod.rs` (the request keeps its input), the bounds and the output of `ExecuteSecRequest` with its updater, and the bound `K: RespondsWith` of the transition from `PrepareSecRequest` (`transitions/from/prepare_sec_request/execute_sec_request.rs:42`) | None. The blanket impls cover the six kinds and every client whose response is `SecResponse`: `SecClient`, `AlwaysRespondingSecClient`, and `RoutingSecClient`. `FakeSecClient` stays out, as it does for `ExecuteSecRequest` today. |

| Question | 1. Execution on the request | 2. Batch request | 3. Hook on the kind | 4. Thin state | 5. Client generic over the kind |
| -------- | --------------------------- | ---------------- | ------------------- | ------------- | ------------------------------- |
| `ExecuteSecRequest` unchanged? | Yes. The types under it change. | Yes, if one `SecResponse` holds the batch. Else its output changes. | No | Yes. It does not run the downloads. | Its logic stays: one call to `client.execute(request)`. Its bounds and its output type change. |
| One rate-limiter turn for each call? | Yes, if `fetch` sends each file through the one-call path | Yes, one `await_turn` for each entry | Yes, inside `execute` | Yes, through `execute_sec_request` | Yes, through `execute_sec_request` |
| Optional label file | `fetch` reads an `Option` from the request input | A list of one or two calls. The position marks the label file. | `execute` reads an `Option` | `match` on `FilingDocuments::label_file` | `match` on `FilingDocuments::label_file`, inside the impl |
| Does an error name the file? | Only with a new `ErrorReason` variant | Only with a new `ErrorReason` variant | Only with a new error | Yes, with a new `StateError` variant | Yes, with a new `ErrorReason` variant |
| Compiles on stable Rust? | Yes. A default method is stable. | Yes | Yes, but only because each kind writes its `Output` | Yes | Yes. The impls do not overlap, because `FilingDocumentSet` does not implement `RespondsWith`. |
| Code of the six existing kinds stays the same? | Yes | The kind impls stay. The shared request code changes. | No | Yes | Yes |
| Needs STA-398? | Yes, two sources for one kind | Yes, two sources for one kind | Yes, two sources for one kind | No. `FilingDocument` has no `StoredAs`. | Yes, two sources for one kind |
| New state for each later kind with several calls? | No | No | No | Yes | No |

The proposal is design 5, for these reasons:

- The client drives every HTTP call. The request says what to fetch, and the impl for its kind says
  how.
- The machine reuses `PrepareSecRequest` and `ExecuteSecRequest`, with no new state. Design 4 adds
  one state now, and one more for each later kind with several calls. Measured on `main`, a
  scaffolded state with its tests has 998 lines (`SelectFilingDocuments`) to 2,116 lines
  (`ExecuteSecRequest`).
- Each reply stays one `SecResponse`. Designs 1 and 2 put two replies into one `SecResponse` with
  the URL and the status code of one.
- The existing kinds and the clients need no new code.

The costs:

- The bounds and the output type of `ExecuteSecRequest` change. The state binds `C: Executes<E>`
  in place of the pinned `SecResponse<E::Body>`. `ExecuteSecRequestOutput<E>` holds
  `Arc<E::Response>`. For the six existing kinds, `E::Response` is `SecResponse<E::Body>`, so their
  transitions keep their code.
- STA-373 waits for STA-398, because `FilingDocumentSet` writes two documents to two sources.
- Two new traits: `HasResponse` on the kind, and `Executes<K>` on the client. A new trait is needed
  because only a trait impl can give one kind its own `execute`. A generic `SecClient<K>` does the
  same job, but then every `C: SecClient` bound takes a `K`, and each client writes the impl for
  `FilingDocumentSet` again.

The shape of design 5:

- `FilingDocument` is a kind for one file. Its `Input` holds the `FilingRef` and one file name. It
  builds `FetchFilingDocument` with the URL
  `https://www.sec.gov/Archives/edgar/data/<cik>/<accession without dashes>/<file name>`, with the
  CIK from `Cik::unpadded`. It has `Body = XmlBody`. Only the impl for `FilingDocumentSet` uses it.
- `FilingDocumentSet` is the kind that the machine runs. Its `Input` holds the `FilingRef` and the
  `FilingDocuments` that `SelectFilingDocuments` picked. It builds `FetchFilingDocumentSet` with the
  URL of the filing folder. It has no `RespondsWith`, and its `HasResponse::Response` is
  `FilingDocumentResponses`.
- The `Input` of `FilingDocument` is `FilingDocumentRef`, and the `Input` of `FilingDocumentSet` is
  `FilingDocumentSetRef`. Both live in `shared::filing_documents` and implement `Display`,
  `Serialize`, `Ord`, and `Hash`, as `RequestKind::Input` requires.
- `SecRequest<K>` keeps the input it was built from. The impl for `FilingDocumentSet` reads the file
  names from it. Equality, hashing, and ordering compare the input. For `FilingIndex`, this is
  stricter than the comparison of the URL today, because the URL does not hold the form, the
  amendment flag, or the date filed. The order of requests also changes. The URL holds the CIK
  without zeros in front, so it sorts `"1067983"` before `"320193"`. `Cik` holds ten digits, so it
  puts the CIKs in numeric order. The request check in `request_check.rs` then also compares the form, the amendment flag,
  and the date filed.
- `XmlBody` checks status 200, the content type `text/xml` or `application/xml`, and the
  `Content-Length` header, as `ZipBody` does. Its content is `[u8]`.
- The impl for `FilingDocumentSet` downloads the instance first. A failed instance call ends the
  request before the label call. The `ErrorReason` variant `FailedFilingDocument` wraps the failure
  with the file name.
- `StoreFilingDocuments` receives `FilingDocumentResponses`: `instance: SecResponse<XmlBody>`,
  `labels: Option<SecResponse<XmlBody>>`, and `calculations: Option<SecResponse<XmlBody>>`, behind the `Arc` of `ExecuteSecRequestOutput`. The
  transition moves the `Arc`, as the transition into `StoreNotesArchive` moves its one.
- `StoreFilingDocuments<I, L, K>` holds three repositories, `I: RawRepository<RawXbrlInstance>`,
  `L: RawRepository<RawXbrlLabels>`, and `K: RawRepository<RawXbrlCalculations>`. A
  `WriteRepository` has one `Record` type, so one repository cannot write two sources (STA-375).
- The state writes the label file and the calculation file first, then the instance. If one of the
  first two writes fails, the state writes no instance and returns `FailedDocumentWrite` with no
  output. If the instance write fails, the other files stay stored. A new run stores the same bytes,
  which `persist` skips, and writes the instance. So a stored instance means that every downloaded file of the filing was
  stored, and the `daily_filings` run can skip a filing by its instance key (STA-413). A file can
  still go missing or break later, so the skip also checks the other two files (see
  [One Date](#one-date)).

Decided in STA-376:

- The context of `ExtractFilingSuperState` holds the `FilingRef`. The transition into
  `PrepareSecRequest<FilingDocumentSet>` takes `(SelectFilingDocuments, FilingRef)`, and the
  super-state passes a clone of its `FilingRef`. `SelectFilingDocuments` keeps the accession
  number only, because its rules need nothing else.
  - The builder takes the `FilingRef` and puts it in the context. The super-state hands the SEC
    client, the `execution_id`, and the repositories to its states from the context in the same
    way.
  - The transition compares the accession number of the `FilingRef` with the one of
    `SelectFilingDocuments`. A mismatch fails with `FailedContextConversion`, because the request
    URL follows the `FilingRef`.
- The super-state holds the three repositories of `StoreFilingDocuments`. Its builder takes them
  with `.instance_repository(…)`, `.labels_repository(…)`, and `.calculations_repository(…)`, the
  parameter names of the transition into `StoreFilingDocuments`. A call to `build()` without all
  three does not compile.
- STA-376 does not write `index.json`. STA-413 adds the write (see
  [Unextractable Record](#unextractable-record)).

### Company Data

`ExtractSubmissionsSuperState` mirrors the `companyfacts` machine and reuses three of its states:
`ValidateCikFormat`, `PrepareSecRequest` with the kind `Submissions`, and `ExecuteSecRequest`.
`StoreSubmissions`, the alias of `StoreSecResponse<Submissions, R>`, writes the JSON.

- The kind `Submissions` has `Input = Cik`, builds `FetchSubmissions { cik }`, and has
  `Body = JsonBody`. `SecRequest::builder().submissions().cik(cik).build()` builds the request.
- `StoreSubmissions` writes one `RawDocument<RawSubmissions>` and outputs its key. Its repository
  bound is `RawRepository<RawSubmissions>`.
- Both paths run the machine, so the context of `StoreSubmissions` holds the ingestion mode, and
  the state writes it into the metadata. `StoreCompanyFacts` always writes `backfill`.
- The builder of `ExtractSubmissionsSuperState` takes the ingestion mode, so a caller without the
  facade can set it. The machine returns no `SubmissionsRef` yet. `SubmissionsRef` and a
  `run_to_…` method come with the first caller that reads the stored key.

- URL: `https://data.sec.gov/submissions/CIK##########.json`. Measured: it holds `sic`,
  `sicDescription`, `name`, `tickers`, `exchanges`, `formerNames`, and the recent filings.
- New-filing path: one run per distinct CIK of the day's filings.
- Backfill: no run (see the decisions below). `backfill().all()` runs no `submissions` step for
  the companies in the Notes files.
- Single company: `backfill().submissions().cik(cik)` with `build()` reconciles one company.

Decided by the lead (STA-417, 2026-11-01 and 2026-11-03):

- The screener takes the ticker, the exchange, the name, the SIC, and the fiscal year end as
  filed, per filing. Delisted or acquired companies need no current data. No current ticker map
  for now.
- The transform (STA-425) sets the rule to compare the two sources of the fiscal year end. A
  day or month that moves through the rounding of `sub.tsv` is not a change of the fiscal year.
  See [Overlap of the Data](extraction_overview.md#overlap-of-the-data).
- Source of each attribute:

  | Attribute | Notes path (before the cut-over) | New-filing path |
  | --------- | -------------------------------- | --------------- |
  | Ticker, exchange | `txt.tsv` (`dei:TradingSymbol`, `dei:SecurityExchangeName`) | XBRL instance, same tags |
  | Name | `sub.tsv` `name` | XBRL instance, `dei:EntityRegistrantName` |
  | SIC | `sub.tsv` `sic` | `submissions` `sic`, current on the day of the fetch, or the SIC of the latest Notes filing |
  | Former names | The names as filed, in the order of the filings | Same |
  | Fiscal year end | `sub.tsv` `fye` (`MMDD`, rounded to the nearest month end) | XBRL instance, `dei:CurrentFiscalYearEndDate` (`--MM-DD`, the real day) |

- `submissions` stays in the daily path permanently. The XBRL instance has no SIC, and the filing
  header `<accession>.hdr.sgml` costs the same request per filing and needs a new request kind.
- `ExtractSubmissionsSuperState`, `StoreSubmissions`, and the kind `Submissions` stay.
- Every value downstream names its source document, its SHA-256, and the time of the write.
  A replaced `submissions` file loses its old bytes until the raw store keeps every version
  (STA-428).
- The companies of the Notes files get no `submissions` in the backfill. A 10-K filer files at
  least each quarter, so the daily path fetches its `submissions` within about 3 months. A 20-F or
  40-F filer files once a year, so the fetch can take up to 12 months. A backfill run of
  `submissions` costs one request per company, more than 6,587 (the companies of 2024q1 alone),
  so more than 12 minutes at 110 ms per request.

### Daily Run

> **Status:** proposed for STA-378 on 2026-11-01. The dates, the time zone, the 503 rule, the
> window of 4 days with pending dates, and the split of failures are decided in STA-378. The rest
> waits for review.

`daily_filings` runs the new-filing path for a range of dates. It builds each super-state through
`Extraction::incremental()` (STA-363). The run loop is in the facade:
`Extraction::incremental().daily_filings()` (STA-415).

#### Dates

Two environment variables set the range. Each takes a date (`YYYY-MM-DD`), the word `yesterday`,
or `yesterday-N`, the day `N` days before yesterday (`N` at least 1).

| Variable | Required | Unset |
| -------- | -------- | ----- |
| `ARKAD_FROM` | yes | Startup fails |
| `ARKAD_TO` | no | `yesterday` |

- The run reads every date from `ARKAD_FROM` through `ARKAD_TO`, both included, oldest first.
- All dates are Eastern time (`America/New_York`). The SEC dates its filings in Eastern time, and
  it publishes a daily index in the evening of that day or later. At 02:00 UTC on 2 November it is still 1
  November in New York. So `yesterday` is the day before today in New York, never in UTC.
- The dependency `jiff`, with the feature `static`, compiles the New York time zone and its
  daylight-saving rules into the binary ([ADR 0047](../../../docs/adr/0047-jiff-for-dates-and-time-zones.md)).
- If `ARKAD_FROM` is unset, a value does not parse, `ARKAD_FROM` is after `ARKAD_TO`, or
  `ARKAD_TO` is today or later, startup fails. The error names the variables.
- The binary reads no stored document to pick its dates. Resume from the store comes with the
  repository listing (STA-403). The facade takes the dates as input, so it does not change this.

| Use | Setting |
| --- | ------- |
| Daily scheduled job | `ARKAD_FROM=yesterday-3`, so each run reads the last 4 days (see [Window](#window)) |
| First catch-up | After STA-416, the second call of `backfill` (see [Calling the Machines](#calling-the-machines)). Before: `ARKAD_FROM` and `ARKAD_TO` in ranges of at most 7 days, from the start date of cut-over rule 1, or one run with a longer task timeout (see below) |
| Rerun one past day | `ARKAD_FROM=2026-10-15`, `ARKAD_TO=2026-10-15` |
| Rerun a past week | `ARKAD_FROM=2026-10-13`, `ARKAD_TO=2026-10-19` |

The task timeout of the job is 30 minutes. A new filing with all its files takes 4 requests. A filing that the store lets the run skip takes none (see [One Date](#one-date)). The rate
limiter allows one request each 110 ms. In 2024q1 the selection kept about 90
filings per business day. The busiest day measured, 2026-08-10, had 295. So 40 business days take about 26 minutes at the
rate limit alone. A timeout makes Cloud Run rerun the same range, which times out again. So a
catch-up runs in ranges of at most 7 days, or as one execution with a longer task timeout
(`gcloud run jobs execute --task-timeout`).

#### Window

Detection knows that a date without a daily index was a closed day only once a later index exists
(the 404 rule of [Detection](#detection)). Before that, it fails the date with
`MissingDailyIndex`. A run that reads only yesterday would fail every Sunday and Monday, and on the
day after each holiday.

So the scheduled run reads a window of 4 days, yesterday and the 3 days before it. Each date is
read in 4 runs:

- A date whose index exists is processed.
- A date without an index, but with a later index, counts as empty.
- A date that fails with `MissingDailyIndex` is **pending** if both hold: it is not the first date
  of the run, and it is from `yesterday-2` through yesterday. A pending date is logged
  as `warn` and does not set the error exit code. A later run reads it again. `PENDING_DAYS` (3) in
  the facade holds the number of dates that can be pending.
- Every other date that fails with `MissingDailyIndex` fails the run. For the scheduled run, the
  first date is `yesterday-3`, and this run is its last. No later run reads that date, so it must
  not leave the window without an alert.

The first date of a run is never pending, so the rule does not depend on the size of the window.
If an operator shortens the window to `yesterday-2`, its first date fails when it has no index and
no later index exists. That is a false alarm on the Tuesday after a Monday holiday, but no date
leaves the window without an alert. The same holds for a run of one exact date (`ARKAD_FROM` and
`ARKAD_TO` set to that date): `MissingDailyIndex` always fails it.

The size is 4 because the longest regular closure is 3 days, a weekend with a Monday holiday. The
closed days stay in the window until the next business day's index exists:

| Run on | Window | Result |
| ------ | ------ | ------ |
| Tue after a Monday holiday | Fri to Mon | Fri processed, Sat to Mon pending |
| Wed | Sat to Tue | Tue processed, Sat to Mon count as empty |

On Wednesday, Sat is the first date, in its last run. It counts as empty, so the run does not
fail.

- A closure of 4 or more days, such as Sat 22 to Tue 25 December 2018, fails one run. The operator
  checks the SEC notice of the closure. Nothing is lost, because closed days have no filings.
- A weekday index that the SEC publishes more than 4 days late fails one run. The operator reruns
  that date with `ARKAD_FROM` and `ARKAD_TO`.
- While the SEC publishes no index at all, each run fails on its first date, because no later index
  exists. Such a run exits with code 3, so `daily-run` still builds silver and gold from the dates
  that have an index, and then fails ([`daily_run.md`](../../../deploy/design/daily_run.md), "Failure"). Once the
  SEC publishes, the operator reruns the dates of the gap with `ARKAD_FROM` and `ARKAD_TO`.
- `MissingDailyIndex` also covers a refused request, such as a rate-limit 403. Such a date is
  pending too, and the next run reads it again.
- Each run reads up to 3 dates again. A second read of a date sends 1 request for the daily
  index and 1 per company for `submissions`. It sends none for a filing that counts as
  already stored (see [One Date](#one-date)), nor for an unextractable filing whose folder index the store holds (STA-413, see
  [Unextractable Record](#unextractable-record)). A peak day of 295 filings takes about 9 minutes
  at the rate limit when new, and under 1 minute when read again. So a window of 4 days fits in
  the task timeout. Every write is idempotent, so a second read writes no duplicate row.
- A rerun of dates older than `yesterday-2` has no pending dates. A date without an index fails.
- Later: the full index of the quarter minus the stored filings replaces the window. A run then
  needs no window and no pending dates. See
  [`repository_listing.md`](../../../storage/design/data_model/repository_listing.md), "Bookmark or
  Full Index".

#### One Date

All super-states of one run share one `execution_id`. For each date, in this order:

1. `DetectFilingsSuperState` for the date. `run_to_detected_filings` returns the selected
   `FilingRef`s and the stored daily index as an `InputDocument`. A weekend or a holiday returns an
   empty list and no index once a later index exists. Before that, the date is pending (see
   [Window](#window)).
2. For each `FilingRef`, the run first reads the store with `ReadRepository::get`, in the order of
   [Unextractable Record](#unextractable-record). The keys follow from the `FilingRef` alone
   (`shared/filing_documents_ref/mod.rs`). The filing counts as already stored if the stored
   instance passes the size and SHA-256 check, and each of the label file and the calculation file
   passes the same check or is not listed in the stored folder index. So a run over earlier dates
   also fetches the calculation file of a filing that was stored without it. If the store holds a folder index that
   lists no instance, the filing counts as skipped unextractable. Neither sends a request. A read
   error, such as a size or digest mismatch, counts as not stored, so the run fetches the filing
   again, as in STA-400. The reads are by key, not by a listing, which belongs to STA-403.
   One `ExtractFilingSuperState` runs for each other `FilingRef`, with the daily index as its
   input.
   `run_to_documents` returns the `FilingDocumentsRef`. At most `in_flight(n)` machines run at
   once, by default `DEFAULT_MACHINES_IN_FLIGHT` (16). A slot frees as soon as its machine ends,
   so a slow machine does not stop the machines after it. The outcomes return in the order of
   the filings. The global rate limiter of `SecClient` caps the requests at the SEC for any value
   of `in_flight`. [ADR 0111](../../../docs/adr/0111-catch-up-machines-finish-in-any-order.md) holds the
   choice of the cap and of the order.
3. One `ExtractSubmissionsSuperState` for each distinct CIK of the selected filings, with the
   ingestion mode `incremental`, and the same cap. It runs for the CIK of a failed
   filing too, because the company data does not depend on the filing.

The dates run one after another, so each entry of the summary belongs to one date.

Measured on 2026-11-13 in the cloud container, with the `daily_filings` binary alone: the run of
2026-11-02 (388 requests) in a fresh store, twice for each value, in the order 4, 8, 12, 16, 16,
12, 8, 4. With 4 machines, the catch-up of `backfill().all()` ran
below the rate limit in 2 of 3 runs while Notes files downloaded (see
[The Steps at the Same Time](#the-steps-at-the-same-time)).

| Machines in flight | Run time | Requests per second | Median request | 503 |
| ------------------ | -------- | ------------------- | -------------- | --- |
| 4 | 78.6 s, 47.4 s | 4.9, 8.2 | 388 ms, 409 ms | 0 |
| 8 | 43.2 s, 43.9 s | 9.0, 8.8 | 671 ms, 735 ms | 0 |
| 12 | 43.1 s, 49.3 s | 9.0, 7.9 | 879 ms, 1,121 ms | 0 |
| 16 | 45.9 s, 76.8 s | 8.5, 5.1 | 1,259 ms, 1,096 ms | 0 |

Each machine sends its requests one after another and mostly waits for the SEC. With 4 machines,
the run time follows the answer time of the SEC. With 8, both runs reached about 9 requests per
second, the cap of the rate limiter (1 request each 110 ms). On this local store, above 8
machines the requests only wait longer for the rate limiter. The request time includes that wait. No run got a 429 or a 503.

This measurement wrote to a local filesystem, so a machine spent almost all its time on requests.
On Cloud Run with the store on a mounted bucket, a machine also holds its slot during its writes,
about 44 % of its time. There, 8 machines reached 5.4 requests per second (STA-689).

#### Failures

Each machine ends in one of four outcomes:

| Outcome | When | Log | Exit code |
| ------- | ---- | --- | --------- |
| stored | the machine stored its documents | `info` | no effect |
| already stored | before the run, the store held an intact copy of every file that the selection picks, so no machine ran | none | no effect |
| skipped unextractable | the store held a folder index without an XBRL instance, so no machine ran | none | no effect |
| pending | detection fails with `MissingDailyIndex` on a date from `yesterday-2` through yesterday that is not the first date of the run | `warn` | no effect |
| unextractable | `SelectFilingDocuments` fails with `MissingXbrlInstance`: the folder has no XBRL instance | `warn` | no effect |
| failed | every other error: a request, a parse, a store, a detection, `AmbiguousFilingDocument`, `UnexpectedDailyIndexFormat`, `MissingDailyIndex` on any other date | `error` | error |

- An unextractable filing is a property of the filing, not a fault of the code. It fails the same
  way on every attempt, so a Cloud Run retry cannot fix it. The summary lists it with its error.
  It does not set the error exit code, so it does not make Cloud Run rerun the date. This changes
  the STA-378 rule "exits with an error if anything failed" for this one case.
- `AmbiguousFilingDocument` means the selection rules have a gap, so it fails the run. A warning
  would lose the filing's data without notice. The alert lasts while the date is in the window, up
  to 4 runs.
- A failed or pending detection skips the filings of that date. The run goes on with the next
  date.
- A failed filing or `submissions` machine goes into the summary as failed. The run goes on.
- The binary exits with an error if any machine failed. Pending and unextractable do not count as
  failed. Cloud Run retries the job. The retry is safe, because every write is idempotent.
- The exit code is 3 if each failure of the run is a date that failed with `MissingDailyIndex`.
  `FailedDailyRun::has_only_missing_daily_indexes` holds that rule. Every other failure exits with
  1. The workflow `daily-run` reads the code. On 3 only, it goes on to silver and gold, and fails
  after the deploy hook
  ([`daily_run.md`](../../../deploy/design/daily_run.md), "Failure").
- A filing comes from the SEC's own daily index, so its folder exists. The binary never treats a
  404 or a 503 for the folder, the instance, or the label file of a filing as absent, and calls no
  `is_absent_file` on the filing path. Only a 404 or a content type other than XML
  for the calculation file counts as absent (see
  [Fetch of Each Filing](#fetch-of-each-filing)).
- A transient SEC failure gets two levels of retry.
  [ADR 0012](../../../docs/adr/0012-request-retry-policy.md) records the policy.
  - **Per request.** `SecClient` retries inside its request cycle, in the default
    `execute_sec_request` of the trait (`shared/http_client/traits/sec_client.rs`). The default
    `RetryPolicy` of the concrete `SecClient` sends one request up to 3 times, with waits of 1 s
    and 2 s, each cut by jitter to between half and all of it. Each attempt takes its own permit
    of the rate limiter. A request of several files,
    such as the instance and the label file, retries each file on its own. All runs get this
    level, the `submissions` and Company Facts runs too. `backfill` and `daily_filings` log each
    retry as `batch_request_retried`, with the error, the URL, and the retry number.
  - **Per run.** The detection of a date, a filing machine, and a `submissions` machine that still
    fail with a transient SEC failure run once more, after the `DEFAULT_RETRY_DELAYS` of 60 s. A
    Notes period of `backfill().notes()` does the same. The retry lives in `extraction/retry.rs`
    of the facade. The `submissions` and Company Facts runs outside `daily_filings` do not have
    this level.
  - One request is sent at most 6 times: 3 attempts in each of 2 runs of its machine. The waits
    add up to at most 66 s: 3 s, 60 s, and 3 s. A failure that lasts longer fails the machine,
    and the Cloud Run retry of the job covers it.
- `FailedSecRequest::is_transient` decides which failures are transient: a 502, a 503, a 504, a
  429, a failed or timed-out request, and a failed or timed-out read of the body. Every other status, an
  invalid body, and a selection error are permanent. Like `is_absent_file`, it looks through
  `FailedFilingDocument`, so a 503 for the instance, the label file, or the calculation file counts too.

#### Stores

The run writes six raw document types under `ARKAD_STORAGE_ROOT`: `RawDailyIndex`,
`RawFilingIndex`, `RawXbrlInstance`, `RawXbrlLabels`, `RawXbrlCalculations`, and `RawSubmissions`. `sec/src/bin/shared/storage_root.rs`
gains a generic `raw_writer::<S>()` for any raw source, and `create_root` becomes generic over the
document type. Every document carries the ingestion mode `incremental`. The `Incremental` handle
passes it to the daily index, filing, and `submissions` builders. Each super-state hands it to
its store states.

#### Unextractable Record

> **Status:** decided by the lead on 2026-11-01 (STA-413) and built in three PRs: the source and
> its store state, then the store step in the filing machine, then the skip.

The filing machine runs `ExecuteSecRequest<FilingIndex>` → `StoreFilingIndex` →
`SelectFilingDocuments`. The transition into `StoreFilingIndex` checks that the request names
the filing of the context, as every `StoreSecResponse` transition does. The super-state holds a
repository for the folder index, set with `.filing_index_repository(…)`, and `DailyFilingsRepositories` gains
the field `filing_index`.

The run stores the folder `index.json` of every filing it fetches as the raw source
`RawFilingIndex`, under `sec/filings/CIK##########/<accession number>/index.json`. The store
state is `StoreFilingIndex`, the `StoreSecResponse` of the kind `FilingIndex`.

- It is an SEC file, so it fits the raw layer. A marker document or a ledger per date is a file we
  create, not an SEC file, so it does not belong in the raw layer.
- The run learns whether a folder holds an instance only from this file, so the store comes
  before `SelectFilingDocuments`. That is why every fetched filing stores it, not only an
  unextractable one. The file adds no request and a few KB per filing.
- Before any request for a filing, the run then checks the store in this order:
  1. An intact instance, and a label file and a calculation file that are each intact or not listed: the filing
     counts as already stored.
  2. An intact instance in any other case: the run fetches the filing.
  3. A stored `index.json` and no intact instance: the run reruns the selection on the stored file. If
     the selection fails with `MissingXbrlInstance`, the filing counts as unextractable with no
     request. Otherwise an earlier run failed after the folder request, and the run fetches the
     filing.
  4. No intact instance and no stored `index.json`: the run fetches the filing.
- The document keeps the body as the SEC sent it, through `RawDocument::from_filing_response`.
  Its metadata names the filing, as the instance and the label file do (see
  [Raw Store](#raw-store)).
- Its `inputs` name the daily index that listed the filing, as the `inputs` of the instance and
  the label file do. The filing machine hands its inputs to `StoreFilingIndex`, and the generic
  `StoreSecResponse` state adds them to the document after `StoredAs::store` builds it. The
  `filed_date` in its metadata names the date of the same daily index.
- A folder index stored before it had `inputs` keeps none until a run fetches its filing again.
  That write changes the metadata once and keeps the bytes.

#### Logs and Summary

JSON logs with the five fields of `AGENTS.md`, as in `backfill`:

- one line per stream item and per error, with the date, the accession number or the CIK, and the
  `execution_id` in `context`;
- one summary line at the end of the run. It holds one entry per date: the outcome of detection
  (processed, empty, pending, or failed), the selected filings, and the stored, already stored,
  skipped unextractable, unextractable, and failed filings and `submissions` files, each failure with its failed state. A pending date and a
  closed day both select no filings, so only the detection outcome tells them apart.

#### Module Layout

`sec/src/bin/daily_filings/` and the facade, built like the old binary `notes_backfill`:

| File | Holds |
| ---- | ----- |
| `main.rs` | Logging, startup, the call of the facade, the summary, the exit code |
| `dates.rs` | Parses `ARKAD_FROM` and `ARKAD_TO` against today in New York, and returns the dates |
| `constants.rs` | The variable names |
| `extraction/daily_filings/mod.rs` (library) | The builder, the loop over the dates and the three steps, and the defaults |
| `extraction/daily_filings/summary.rs` (library) | The `DailyRunSummary` and the rules for pending and unextractable |
| `extraction/retry.rs` (library) | The retry of a machine after a transient SEC failure, `retry_while` (the same loop for any error type, used by the Notes `HEAD` request), and `DEFAULT_RETRY_DELAYS` |

- `dates.rs` takes "now" as an argument, so its tests set the clock, for example 02:00 UTC.
- The builder takes `retry_delays` and `as_of`, and it is generic over the SEC client. So the
  tests pass zero delays, a fixed date, and a fake client.

#### Tests

A binary links the library built without `cfg(test)`, so the fixtures of `sec`, such as
`RoutingSecClient`, are out of its reach. A new feature `test-fixtures` of `sec` exposes
`sec::tests::fixtures`. The dependency `http`, which the fixtures use, becomes optional under that
feature, and stays in `[dev-dependencies]` for the library's own unit tests. `RoutingSecClient`
answers each URL with one fixed response. PR 2 adds a route that serves a list of responses in
order, for the test of a 503 followed by a 200. `sec` names itself as a dev-dependency with the
feature, so the integration tests and the unit tests of the binaries enable it. CI runs the tests
of `dates.rs` with `cargo test --bins --features tracing-logging`. `sec/tests/it/daily_filings.rs`
runs the facade offline, and `sec/tests/it/daily_filings_live.rs` runs it live.

- `dates.rs`: `yesterday` alone, `yesterday-3`, a range, one day, `ARKAD_FROM` unset, a value
  that does not parse, `yesterday-N` with a zero, a sign, or a leading zero, `ARKAD_FROM` after
  `ARKAD_TO`, `ARKAD_TO` of today or later, and 02:00 UTC, which gives the New York date of the
  day before.
- The facade, offline with `RoutingSecClient` and a temp-dir store: two dates, a weekday with
  filings and a weekend day without; a 503 that clears on the second attempt; a 503 on every
  attempt, which fails the filing and still runs the `submissions` machine; a folder without an
  instance, which is unextractable and leaves the exit code alone; a folder with two instances,
  which fails; a missing index on `yesterday-2`, not the first date, with an index on `yesterday-3` so that the
  first date passes, which is pending and leaves
  the exit code alone; a missing index on `yesterday-3`, the first date, which fails; a missing
  index on yesterday as the only date of the run, which fails; the ingestion mode `incremental`
  in the metadata of each of the four document types; one date run twice on one store, whose
  second run sends only the requests for the daily index and `submissions` and lists the filing
  as already stored; a stored instance that fails the size check, and one of the same size that
  fails the SHA-256 check, both of which the second run fetches again; one date with an
  unextractable filing run twice, whose second run sends no folder request and lists the filing
  as skipped unextractable; a stored folder index that lists an instance the store does not
  hold, which the second run fetches again (STA-413); a stored label file that is missing, and
  one that fails the SHA-256 check, both of which the second run fetches again; the same two cases for the
  calculation file; and a filing
  without a label file, whose second run sends no folder request.
- Live against `www.sec.gov`, in `sec/tests/it/daily_filings_live.rs`, as `sec/tests/it/extract_filing.rs`
  does: one past weekday, which stores the daily index, at least one filing, and its
  `submissions` file.

#### Delivery

Three PRs, each at most 400 reviewable lines:

1. `dates.rs` with its tests, `constants.rs` with the variable names, the dependency `jiff`,
   and `sec/tests/it/daily_filings.rs`.
2. The feature `test-fixtures` with the route of several responses, `FailedSecRequest::is_unavailable`,
   `run.rs` with the retry, the outcomes, the summary, and the offline tests, and the constants
   `IN_FLIGHT` and `PENDING_DAYS`.
3. The generic `raw_writer` and `create_root` in `storage_root.rs`, `RETRY_DELAYS`, `main.rs` with
   the logs and the exit code, the `[[bin]]` entry, and the live test.

### Cut-Over Between the Paths

The backfill runs by hand, up to the last published Notes file. Decided by the lead on
2026-10-28. After the backfill, the new-filing path catches each new filing. No step checks
whether a company or a filing already exists. See [Idempotent Writes](#idempotent-writes).

The backfill asks the SEC which recent quarters it has merged, and lists every period up to last
month, so it can run on any date. Early in a month, the SEC has not posted last month yet. The run
then counts that period as unpublished and stores everything before it. So the newest stored Notes
month depends on the day of the run, not on a fixed constant.

Rules:

1. The new-filing path starts `CATCH_UP_LOOKBACK_DAYS` (7) days before the last day of the newest
   published Notes period, the cut-over date. Before any download, `backfill().all()` sends one `HEAD` request for the file of the
   newest period of its list. If the SEC answers 200, the cut-over date is the last day of that
   period. If it answers 404, the cut-over date is the last day of the next older period. The
   date of today plays no part. The 8 days from 7 days before the cut-over date to the cut-over
   date are in both paths. This overlap covers assumption A2 below. A cut-over date that is too early costs only overlap, because rule 4
   keeps every write idempotent. A cut-over date that is too late leaves a gap that no step
   reports.

   `daily_filings` has no Notes step and sends no such request. `stored_cut_over_date` gives the
   date from the store: the last day of the newest stored Notes period. If no stored file covers
   a quarter from `2009q1` through the quarter of that period, the function fails and names the
   first such quarter. If a Notes
   period failed, this date is earlier than the date of `backfill().all()`. That costs only
   overlap. `daily_filings` does not call the function yet (rule 7).
2. The first run reads every day from the start date up to yesterday. The binary `backfill` runs
   the first load: the Notes periods and, at the same time, this catch-up. Each later run of
   `daily_filings` reads the last 4 days (`ARKAD_FROM=yesterday-3`). See [Window](#window).
3. If the run missed a day older than the window, rerun that date.
4. A filing that reaches both paths writes no duplicate row, because every write is idempotent.
   Silver keeps both copies, and a read takes the instance. See
   [`silver_layer.md`](silver_layer.md#current-facts).
5. Rule 1 leaves no gap only if the backfill stored every period up to the cut-over date. The
   catch-up runs at the same time as the Notes step, so it cannot wait for this check. A failed
   Notes period fails the run instead: `AllRunSummary::result()` returns `FailedAllBackfill`, and
   `backfill` exits with an error. Rerun the backfill (rule 8). The repeat downloads the failed
   period. The run also fails if the `HEAD` request found the newest period and no stored Notes
   period ends on or after the cut-over date. For example, the `HEAD` request answers 200, and the
   download of the same file then gets a 403.
   The Notes summary lists that period as unpublished, but `result()` counts it as failed. To
   check a run by hand, confirm that no entry in the Notes summary has a `failed_state`, and that
   the newest stored period ends on or after the cut-over date. The `first_date` of the catch-up
   summary is `CATCH_UP_LOOKBACK_DAYS` (7) days before the cut-over date. If the catch-up has no date, `first_date` is `null`. See
   [Calling the Machines](#calling-the-machines). Do not rely on the
   calendar. In three samples, the SEC posted a month in the first 8
   days of the next month. But `2025_10_notes.zip` has a Last-Modified of 2025-12-01 (see
   [Notes ZIP Findings](#notes-zip-findings)).
6. If a later backfill run stores newer months, those months overlap the new-filing path. Rule 4
   keeps the overlap free of duplicate rows.
7. The operator sets the first `ARKAD_FROM` of `daily_filings` by rule 1, after the check of
   rule 5. The binary `backfill` passes only the last date to `all()`, which finds the cut-over
   date itself, so no operator sets the start date. `stored_cut_over_date` checks this rule from
   the keys of the stored Notes files (rule 1). `daily_filings` does not call it yet.
8. A backfill run can repeat. It skips each stored file that passes the size and SHA-256 check
   (STA-400), so a repeat downloads only the files that are missing or that the store cannot
   verify.

Assumptions:

| Id | Assumption | Status | If it is false |
| -- | ---------- | ------ | -------------- |
| A1 | A monthly Notes file holds every filing of the selected forms with a filed date in that month | Measured for `2026_09`: its `sub.tsv` runs from 2026-09-01 to 2026-09-30 | A filing before the start date is lost. To check, compare `sub.tsv` with the daily indexes of that month. |
| A2 | A filing after 5:30 PM Eastern on the last day of a month gets the next business day as its filed date, and the daily index of that day lists it | Unverified | The overlap of 8 days covers a filing on the last day of the month. A longer gap needs a longer overlap. |
| A3 | The daily index lists every filing of its day, and the SEC does not change it after publication | Unverified | A late change is lost. A rerun of that date picks it up. |
| A4 | About a year after a quarter ends, the SEC merges the monthly Notes files of that quarter into one quarterly file. It removes the monthly files. Example: `2025q3` on 2026-10-07. The SEC also corrects old files about once a year, for example 2010q1 to 2013q4 in September 2024 | Measured on 2026-11-07 with `Last-Modified` of the 80 files listed on the SEC data-sets page that day, and the notes on that page. A `HEAD` of the merged monthly files `2025_07` to `2025_09` returns 404 | `backfill` sends a `HEAD` request for each quarterly file after 2025q3 that ended less than 24 months ago. After the merge of 2025q4, the request answers 200, so the run asks for `2025q4` and skips the stored months `2025_10` to `2025_12`. The merge came 367 to 458 days after the quarter end in the last 10 quarters. Within 24 months, the date does not tell whether a quarter is merged. If the SEC stops merging, every request answers 404 and the run keeps the months for 24 months. After that, the run counts the quarter as merged, asks for a file that does not exist, and fails. A merge that takes more than 24 months fails the same way, which shows the case. A run does not fetch a corrected file again. An amendment reaches the new-filing path as its own filing (10-K/A, 10-Q/A). |
| A5 | CIK and accession number never change and are never reused | Unverified, SEC practice | Idempotent writes on these keys merge two different things |
| A6 | The SEC publishes the daily indexes in date order | Unverified | The 404 rule counts a date as empty once a later index exists. An index published after a later one is lost with no alert. A rerun of that date picks it up. |

#### The Steps at the Same Time

`backfill().all()` runs the Notes step and the catch-up at the same time. In sequence, a run takes
the sum of both steps. At the same time, it takes about the longer of the two. The cut-over date
comes from one `HEAD` request, so the catch-up does not wait for the Notes step.
[ADR 0004](../../../docs/adr/0004-parallel-backfill.md) records this decision and the options.

Measured on 2026-11-13 in the cloud container (4 cores, about 13 to 15 MB/s to the SEC). Each run
used a fresh store, the Notes periods `2025q1`, `2025q2`, and `2026_10` (1.27 GB), and the
catch-up from 2026-10-31 to 2026-11-02. The sequence is the binary of `main` before this change.
The runs alternated, sequence first.

| Run | Variant | Run time | Notes step | Catch-up | Peak memory | Requests | 429 | 503 |
| --- | ------- | -------- | ---------- | -------- | ----------- | -------- | --- | --- |
| 1 | Sequence | 94.8 s | 51.2 s | 43.5 s | 1,604 MB | 395 | 0 | 0 |
| 1 | Parallel | 95.9 s | 57.4 s | 95.4 s | 1,659 MB | 397 | 0 | 1 |
| 2 | Sequence | 138.2 s | 62.8 s | 75.3 s | 1,679 MB | 395 | 0 | 0 |
| 2 | Parallel | 93.3 s | 51.6 s | 92.8 s | 1,742 MB | 401 | 0 | 2 |
| 3 | Sequence | 99.2 s | 54.9 s | 44.3 s | 1,793 MB | 395 | 0 | 0 |
| 3 | Parallel | 52.4 s | 52.0 s | 43.6 s | 2,219 MB | 396 | 0 | 0 |

- The median parallel run took 93.3 s, against 99.2 s for the sequence. In run 1, the parallel
  run was 1.1 s slower. Its best run took 52.4 s, the time of the Notes step alone.
- In runs 1 and 2 of the parallel variant, the catch-up made about 2 requests per second while the
  Notes files downloaded, against about 6.5 alone. Both steps share one network link. The cause is
  not measured.
- The parallel variant sent 1 to 6 more requests: the `HEAD` request of the cut-over date, and
  the retries after a 503. A retry runs the whole filing machine again, so it repeats the requests
  of that filing. Each 503 passed on its retry.
- The peak memory rose by 55 to 426 MB. The cap on Notes files in flight still bounds it.

### Idempotent Writes

> **Input for STA-331.** Decided as a direction by the lead on 2026-10-28. The fact store design
> (round 2) fixes the schema.

An upsert is one statement that inserts a row, or updates it if a row with the same key exists. In
Postgres, it is `INSERT … ON CONFLICT (key) DO UPDATE` or `DO NOTHING`. The database makes the
check and the write one atomic step, so two runs cannot both insert the same row.

```sql
INSERT INTO companies (cik, name, sic, as_of)
VALUES ('0000320193', 'Apple Inc.', '3571', '2026-10-28')
ON CONFLICT (cik) DO UPDATE
  SET name = excluded.name, sic = excluded.sic, as_of = excluded.as_of
  WHERE excluded.as_of >= companies.as_of;
```

`excluded` is the row that the statement tried to insert. The table name and the columns are an
example. STA-331 fixes the schema.

Rules:

- **No read before a write.** No step asks "does this company exist?" and then creates it. Every
  write is an upsert on a natural key.
- **Companies** are keyed by CIK: `ON CONFLICT (cik) DO UPDATE`. The first filing of a company
  creates the row. A later one updates it.
- **Company data only moves forward.** The update has a guard:
  `WHERE excluded.as_of >= companies.as_of`. Without it, a Notes file loaded late overwrites newer
  company data with older data.
- **Filings** are keyed by accession number: `ON CONFLICT (accession_number) DO NOTHING`.
- **Facts** hold the CIK and the accession number directly, not a surrogate id from a lookup. A
  fact is keyed by its accession number and its value key. The gold write rule is open, see below.
- **One transaction per filing.** The load writes the company, then the filing, then its facts.

So the order of Notes files, the order of days, a rerun, and an overlap do not create a duplicate.
Silver keeps the copy of each source, and a read takes one source per filing. See
[Path Independence](#path-independence).

Each as-is fact carries the `EntityId` of its filing, the CIK for the SEC, so a write needs no
lookup. A later gold design decides the write rule of the gold fact tier. With `DO NOTHING`, gold
keeps old facts after a replay.

### Path Independence

> **Proposed.** Requested by the lead on 2026-10-31. Input for STA-331 and STA-332. STA-402
> measured the sources on 2026-10-31. See [Measured Result](#measured-result).

A filing can reach the fact store by two paths: as rows in a Notes file, or as its instance XML.
Which path delivers a filing depends on how the backfill was split. Three cases:

- Notes files up to the newest stored Notes month, then daily indexes from the last day of that
  month. This is the plan. See rule 1 of [Cut-Over Between the Paths](#cut-over-between-the-paths).
- A possible later split: daily indexes back to 2009, with no Notes file.
- Both paths for the same filing: the overlap of 8 days in rule 1 of
  [Cut-Over Between the Paths](#cut-over-between-the-paths), or a backfill run after the
  new-filing path ran.

The goal: the fact store holds the same facts in all three cases. Same means the same value key
and the same value. Provenance (rule 5) differs between the cases by design.

Rules:

1. **The unit of transform is the filing, not the period or the day.** The Notes transform splits
   a file into its filings by `adsh` in `sub.tsv`. From then on, a Notes filing and an instance
   filing take the same steps.
2. **Two parsers, one output.** A Notes parser and an instance parser each map their input to the
   as-is facts of STA-331. Every step after the parser is shared and does not know the source.
3. **Same filing, same facts.** A test runs both parsers on filings that are in both sources. A
   difference in parser logic fails the test. A difference in the source data is a finding for
   rule 4, not a test failure.
4. **Order never decides a value.** Silver keeps the rows of each source, and a read takes the
   instance over Notes for a filing. This is option 3 in the table below. See [`silver_layer.md`](silver_layer.md#current-facts), "Current Facts".
5. **Provenance on every fact.** The DoD of STA-331 lists these fields: the ingestion path
   (`ingestion_mode` in the raw metadata, `backfill` or `incremental`), the source document
   (Notes file or instance, with its key and SHA-256), the `execution_id`, the load time, and the
   parser version.
6. **Transform replays from the raw store.** A change to a parser or a rule reruns transform. It
   does not need a new extract. Two limits apply today:
   - A replay adds a new silver unit next to the old one, and a read takes the current unit. How
     gold replaces the facts of a replayed filing is open for a later gold design.
   - The raw store keeps only the latest version of a Notes file (see [Raw Store](#raw-store)).
     A rerun keeps a stored file that passes its check, so a replay reads the bytes of the first
     run. If the store cannot verify the file, the run downloads the current SEC version and marks
     it `replaced`, and a replay reads that version.

Rule 4 removes the order from the result. It does not remove the split. If the sources differ for
a fact in any way, the fact store differs between the cases under every option. Example: in the
case "Notes only" the store holds the Notes value, and in the case "daily indexes only" it holds
the instance value. Only agreement between the sources gives the same result in every case.
[Measured Result](#measured-result) gives how often the sources differ.

The fact store design already has a rule for two sources (`hybrid_data_model.md` §2.1). It keys canonical facts by `source_ref` and never merges two sources
into one row. "Which value wins" is a read-time choice. Today `source_ref` names the filing
(`sec:accession`), so a Notes copy and an instance copy of the same filing share it. That rule
points to option 3, but does not decide this case. Silver takes option 3, see [`silver_layer.md`](silver_layer.md#current-facts), "Current Facts".

| Option | Rule | Same result across the cases? | Pro | Con |
| ------ | ---- | ----------------------------- | --- | --- |
| 1 | The sources agree, so `DO NOTHING` keeps one copy | Only for the 92.2% of facts that are identical in both sources | No extra rule | Fails on any difference |
| 2 | A fixed precedence, for example instance over Notes, applied by an upsert | No, for the 7.8% of facts that differ in form | One copy per fact, order-free within a case | Drops the other copy. Picks the value at write time, while the STA-145 rule picks it at read time |
| 3 | Both copies with their provenance, and reads pick one | No, for the 7.8% of facts that differ in form | Nothing is lost, fits the STA-145 rule | Every read needs the rule, and `source_ref` must name the source document |

#### Measured Result

STA-402 compared 622 filings in both sources on 2026-10-31. The set holds every filing of the last
two days of `2026_09`, and a spread of forms from `2026_09` and `2026_03`. The findings are in the
Linear document
[Notes Rows vs Instance XML: Findings](https://linear.app/state-machine/document/notes-rows-vs-instance-xml-findings-5d8b4e5d0abf).

- **Same facts.** The 168,528 facts of the instance that `sub.tsv` names pair one to one with Notes
  rows. None of these facts is on one side only. A second instance of the same filing is the
  exception, see "Instance selection" below.
- **No conflict.** No numeric value differs beyond the 4-decimal rounding of Notes. No text differs
  in content, except 11 text facts that the comparison could not check. See the second list below.
- **Key not unique.** In 395 cases, the provisional value key of STA-331 holds two instance facts
  of one filing with different values. So `DO NOTHING` on this key depends on order even with one
  source.
- **Filing row.** Form and filed date agree in all 622 filings. `sub.tsv` rounds `period` to a
  month end and `accepted` to a minute. `DocumentPeriodEndDate` equals the period of report in all
  579 filings that carry both.
- **Instance selection.** 11 filings hold a second instance, the filing-fee exhibit. Notes leaves
  out its facts. The new-filing path must read only the instance that `sub.tsv` names.

13,069 facts (7.8%) differ in form. A fact can show more than one kind, so the counts add up to
13,074. These kinds are losses on the Notes side:

- Notes drops `/shares` from per-share units: 5,856 facts.
- Notes drops or replaces non-ASCII characters in text: 6,527 facts.
- Notes drops footnotes that no statement page shows: 473 facts.
- Notes rounds to 4 decimal places: 139 facts.
- Notes reads an empty text fact as nil: 4 facts.

These kinds are not losses, or the comparison cannot tell whether they are:

- Notes writes the same dimension pairs as a different string: 49 facts.
- Two copies of one fact have the same value but differ in `decimals`, and the comparison pairs
  them in an ambiguous way: 10 facts.
- The text differs in a way the comparison did not explain: 11 facts.
- The footnotes differ in how Notes joins them: 5 facts.

Recommendation of the comparison: option 2, instance over Notes, applied by an upsert with a
fixed rank. The recommendation had two conditions:

- The rank works only on a unique key. STA-331 must first widen the value key, so that the 395
  cases above hold one fact per key.
- Today `source_ref` names the filing, so both copies have the same grain, and the upsert keeps one
  row per fact. But option 2 picks the value at write time. The STA-145 freeze picks "which
  value wins" at read time. STA-331 must accept that change, or take option 3.

Proposed in [`silver_layer.md`](silver_layer.md#current-facts), "Current Facts": option 3 with the same preference, instance over Notes, applied by a
read. Silver keeps every copy, so the Notes copy is not dropped at write time. The value key of
`xbrl/DESIGN.md`, with `copy_rank`, meets the first condition. Option 3 answers the second.

A filing that only Notes delivered keeps the Notes form of its lossy facts.

## Raw Store

All documents use a `DocumentStore` and `RawDocument<S>`. The store holds a `FilesystemRepository`
or a `GcsDocumentRepository`
([`document_store.md`](../../../storage/design/data_model/document_store.md)). Each source gets its own
`RawSource` marker, which holds the document type text as `DOCUMENT_TYPE`
([ADR 0008](../../../docs/adr/0008-raw-source-document-type-text.md)). Every marker in this table exists. The XBRL
instance, the label file, and the calculation file arrive as `XmlBody`, and `RawDocument::from_file` builds their
documents:

| Document | `RawSource` marker | Document type | Key |
| -------- | ------------------ | ------------- | --- |
| Company Facts JSON | `RawCompanyFacts` | `raw_company_facts` | `sec/companyfacts/CIK##########.json` |
| Notes ZIP | `RawNotesArchive` | `raw_notes_archive` | `sec/notes/<file name>`, for example `sec/notes/2010q1_notes_1.zip` |
| Daily index | `RawDailyIndex` | `raw_daily_index` | `sec/daily-index/index.YYYYMMDD.json` |
| Full index | `RawFullIndex` | `raw_full_index` | `sec/full-index/YYYY/QTRn/form.idx`. A later run replaces the file of the current quarter |
| XBRL instance | `RawXbrlInstance` | `raw_xbrl_instance` | `sec/filings/CIK##########/<accession>/instance.xml` |
| Label file | `RawXbrlLabels` | `raw_xbrl_labels` | `sec/filings/CIK##########/<accession>/lab.xml` |
| Calculation file | `RawXbrlCalculations` | `raw_xbrl_calculations` | `sec/filings/CIK##########/<accession>/cal.xml`, also if the SEC file is a `.xsd` |
| Folder index | `RawFilingIndex` | `raw_filing_index` | `sec/filings/CIK##########/<accession>/index.json` |
| `submissions` JSON | `RawSubmissions` | `raw_submissions` | `sec/submissions/CIK##########.json` |

- The accession number in a key keeps its dashes, for example `0000003545-26-000047`.
- The instance, the label file, and the calculation file get fixed names, so transform finds them without a listing.
  The metadata keeps the SEC file name in `requested_url`.
- The key of a filing's file names its CIK and accession number, not the day it was filed. So the
  metadata `context` of the instance, the label file, the calculation file, and the folder index also holds `filing`:
  the `filed_date`, the `form` (`10-Q`), and `is_amendment`. A metadata file without `filing`
  reads as no filing.
- The `inputs` of the instance, the label file, the calculation file, and the folder index name the daily index that
  listed the filing, with its key and SHA-256, so each filing points back to its index. A filing
  machine built without inputs records none (see [Unextractable Record](#unextractable-record)).
- The daily index is stored so that detection can run again without the SEC.
- A new fetch of `submissions` replaces the old file. The raw store holds the latest company data
  only. The same holds for a replaced Notes file.
- The metadata records the content type that the SEC sent as a `MediaType`, with the name that
  `ContentType` gives it. For example, a Notes ZIP keeps `application/octet-stream`, and an XML file sent as
  `text/xml` gets `application/xml`. A content type that is not of the form `type/subtype` is
  recorded as `application/octet-stream`.

### Ingestion Mode in the Metadata

The metadata of each raw document records the ingestion mode of the run that created it, as
`"ingestion_mode": "backfill"` or `"ingestion_mode": "incremental"`. Decided by the lead on
2026-10-28, with this key name.

- `ingestion_mode` is a run field in `DocumentMetadata`, next to `execution_id`, `produced_at`,
  and `producer`. Its type is the enum `IngestionMode` in `storage`, so `storage` does not depend
  on `sec`, and `sec` uses the same enum.
- `ingestion_mode` is required. Metadata without a mode does not compile. A stored file without
  the field, with `null`, or with any text other than `backfill` or `incremental` fails to read.
  Decided by the lead on 2026-10-29.
- `companyfacts` runs as a backfill, so `StoreCompanyFacts` writes `backfill`.
- `METADATA_VERSION` stays 1 until the MVP. Files written before the MVP do not need to stay
  readable.
- `persist` leaves `ingestion_mode` out of the comparison, as it does with `execution_id`,
  `produced_at`, and `producer`. If a run stores the same bytes again, the write is skipped and the stored run
  fields stay. A stored file without a valid mode fails the check of the run fields, so `persist`
  rewrites it.
- So the metadata names the run that created the document. `submissions` serves both modes. If
  `ingestion_mode` were part of the comparison, each run in the other mode would rewrite the file.
- Transform copies the mode of the source document onto each as-is row (`silver_layer.md`,
  "Provenance").

## Handover to Transform

Each extract machine outputs a small reference, not the bytes. Transform reads the bytes from the
raw store. It writes its output to the silver layer, see [`silver_layer.md`](silver_layer.md).

```rust
/// Backfill: one stored Notes file.
pub struct NotesArchiveRef {
    period: NotesPeriod,
    key: DocumentKey,
    size_in_bytes: u64,
    sha256: Sha256Digest,
}

/// New filing: the two stored files of one filing.
pub struct FilingDocumentsRef {
    filing: FilingRef,
    instance_key: DocumentKey,
    labels_key: Option<DocumentKey>,
}

/// Both paths: the stored company data of one company.
pub struct SubmissionsRef {
    cik: Cik,
    key: DocumentKey,
}
```

`DetectFilingsSuperState` outputs a `Vec<FilingRef>`. The binary starts one
`ExtractFilingSuperState` per entry.

## Deployment

Proposed for MVP Operations. Both paths run as Cloud Run jobs with the bucket mounted. Neither
path needs a service.

The root `Dockerfile` builds one image per binary (STA-431), as
[ADR 0002](../../../docs/adr/0002-static-binaries.md) decides. A shared build stage compiles every
binary once as a static musl binary. Each final stage holds one binary on
`gcr.io/distroless/static-debian13` and runs it as user `arkad` (`10001:10001`).

| Image | Build | Entrypoint |
| ----- | ----- | ---------- |
| `backfill` | `docker build --target backfill .` | `/usr/local/bin/backfill` |
| `daily-filings` | `docker build --target daily-filings .` | `/usr/local/bin/daily_filings` |
| `taxonomy-elements` | `docker build --target taxonomy-elements .` | `/usr/local/bin/taxonomy_elements` |

The image `taxonomy-elements` belongs to no ingestion path. It writes silver, and
[The Release Job](silver_writer_and_jobs.md#the-release-job) describes it.

| Path | Binary | Trigger | Size (estimate) |
| ---- | ------ | ------- | --------------- |
| Backfill | `backfill` | By hand, once. Rerun by hand. | 6 to 8 GiB memory, task timeout of 1 hour. With the catch-up of `backfill`, 12 hours |
| New filing | `daily_filings` | Cloud Scheduler, through the workflow `daily-run`, once a day at 07:13 UTC ([ADR 0099](../../../docs/adr/0099-one-trigger-starts-the-daily-run.md)) | 1 GiB memory, task timeout of 30 minutes |

- The catch-up of `backfill` reads 30 to 60 days, from the cut-over date to yesterday. At the
  rate limit, 40 business days take about 26 minutes (see [Dates](#dates)). [Window](#window)
  gives about 9 minutes per peak day, so 60 days take at most 9 hours. The timeout of 12 hours
  covers this upper bound (estimate).
  A rerun downloads each filing of those days again, because `daily_filings()` has no skip of
  stored files. Every write is idempotent, so the rerun is safe. A later ticket can add the skip.
  See [Implementation Tickets](#implementation-tickets).
- The scheduled `daily_filings` job sets `ARKAD_FROM=yesterday-3`. The first run and a rerun set
  `ARKAD_FROM`, and `ARKAD_TO` if needed, to dates. Without `ARKAD_FROM` the job fails at startup.
  All dates are Eastern time. See [Daily Run](#daily-run).
- `daily_filings` runs the three new-filing machines in order: detection, then one filing machine
  per `FilingRef`, then one `submissions` machine per distinct CIK.
- MVP Operations needs two alerts for `daily_filings`. One fires on an execution that fails after
  all Cloud Run retries. Its logs name the failed dates, for a rerun. A date without an index in
  its last run in the window fails the run too, so it raises this alert. The other fires when no
  execution succeeds in 36 hours, because the binary cannot notice a day on which Cloud Scheduler
  did not start it.
- If one machine fails, the job logs the failure and runs the other machines. At the end, the job
  exits with an error if any machine failed, and Cloud Run retries it. Pending and unextractable
  do not count as failed. The retry is safe, because
  every write is idempotent.
- `backfill` does not run the `submissions` machine for the Notes companies (decisions of
  2026-11-01 and 2026-11-03). See [Company Data](#company-data).
- `backfill` reads `ARKAD_FILES_IN_FLIGHT` for the number of Notes files in flight. Unset, it
  uses 2. STA-379 measures the value for Cloud Run.
- Both jobs share the SEC client, the User-Agent, and the storage root through
  `sec/src/bin/shared/`.

## Implementation Tickets

Each ticket fits one PR under 400 reviewable lines (estimate). Proposed. The order follows the
decision "backfill first".

Backfill:

1. REFACTOR: rename `ExtractSuperState` to `ExtractCompanyFactsSuperState`.
2. FEATURE: the required run field `ingestion_mode` in `DocumentMetadata` (`storage`), of the
   type `IngestionMode` (`storage`), left out of the comparison in `persist`.
3. FEATURE: `NotesPeriod`, with the range checks and the file names with overrides.
4. FEATURE: `SecRequestType::FetchNotesFile` and the builder `notes_file().period(p)`.
5. FEATURE: `SecResponse<ZipBody>` and the Notes request through
   `SecClient::execute_sec_request`, with the transport checks of layer 1.
6. FEATURE: `RawNotesArchive`, its document type, and the constructors of
   `RawDocument` and `RawDocumentMetadataContext` from `SecResponse<ZipBody>`.
7. FEATURE: the states `ValidateNotesPeriod` and `PrepareNotesRequest`.
8. FEATURE: the state `DownloadNotesArchive`.
9. FEATURE: the state `StoreNotesArchive` and `NotesArchiveRef`.
10. FEATURE: `ExtractNotesSuperState`, its transitions, and its builder.
11. FEATURE: the facade `Extraction` with `backfill().notes()`.
12. FEATURE: the binary `notes_backfill`, with `buffer_unordered(2)` over the Notes periods.

New filing and company data:

1. FEATURE: the `Form` variants `TwentyF` and `FortyF`, the `/A` parse, and `SELECTED_FORMS`.
2. FEATURE: `FilingRef` and the parser for `form.YYYYMMDD.idx`.
3. FEATURE: the request variants `FetchDailyIndex`, `FetchDailyIndexListing`, `FetchFilingIndex`,
   `FetchFilingDocument`, `FetchFilingDocumentSet`, and `FetchSubmissions`.
4. FEATURE: `RawDailyIndex`, `RawXbrlInstance`, `RawXbrlLabels`, and `RawSubmissions`.
5. FEATURE: the states `ValidateIndexDate` and `PrepareDailyIndexRequest`.
6. FEATURE: the state `DownloadDailyIndex`, with the 404 rule.
7. FEATURE: the state `StoreDailyIndex`.
8. FEATURE: the state `SelectFilings`.
9. FEATURE: `DetectFilingsSuperState`, its transitions, and its builder.
10. FEATURE: the kind `FilingIndex` and the state `SelectFilingDocuments`.
11. FEATURE: the traits `HasResponse` and `Executes<K>`, `XmlBody`, and the kinds `FilingDocument`
    and `FilingDocumentSet`.
12. FEATURE: the state `StoreFilingDocuments` and `FilingDocumentsRef`.
13. FEATURE: `ExtractFilingSuperState`, its transitions, and its builder.
14. FEATURE: `StoreSubmissions`.
15. FEATURE: `ExtractSubmissionsSuperState`, its transitions, and its builder. `SubmissionsRef`
    and a `run_to_…` method come with the first caller that reads the stored key.
16. FEATURE: the facade calls `incremental()`, `daily_index()`, `filing()`, and `submissions()`.
17. FEATURE: the binary `daily_filings`.
18. FEATURE: the `submissions` run in `notes_backfill`.

Facade, after [Calling the Machines](#calling-the-machines) (STA-399). It replaces items 16 and 18
above.
Moved code does not count toward the 400 lines.

1. REFACTOR: each super-state builder takes `.ingestion_mode(m)`, and `Backfill::notes()` passes
   `IngestionMode::Backfill`. The mode constants go away (STA-363).
2. FEATURE: `RunEvent`, `ErrorKind`, the capped loop, and `backfill().notes().periods(…).run()`.
   `NotesRunSummary` has `cut_over_date()`. `backfill.rs` moves from `notes_backfill` into the
   facade, and `sec/tests/it/notes_backfill.rs` calls the facade (STA-414).
3. FEATURE: the handle `Incremental` with `daily_index()`, `filing()`, and `submissions()` for one
   unit (STA-363).
4. FEATURE: `incremental().daily_filings().dates(…).run()`. `run.rs` moves from `daily_filings`
   into the facade. `daily_filings` and `sec/tests/it/daily_filings.rs` call it (STA-415).
5. FEATURE: `backfill().submissions().ciks(…).run()` and the pipeline `backfill().all()`, which
   passes on `cut_over_date()`. The CIKs come from `sub.tsv` of each stored Notes file (STA-377).
6. FEATURE: the binary `backfill` with its two calls. Its first call is `backfill().notes()`. It
   does not call `all()` of item 5 (decision of 2026-11-01). A Notes-only copy of `notes_backfill` moves
   to `sec/examples/` as deprecated, with its `#[path]` changes and `[[example]]` entry (STA-416).
7. FEATURE: `backfill().company_facts()`. `stream_extract` runs on it and moves to
   `sec/examples/`, with the `Dockerfile` and `README.md` (STA-358).

`daily_filings()` skips a filing before any request if the store holds its intact instance and
its label file and its calculation file are intact or not listed. `notes()` skips an intact stored Notes file the same way
(STA-400). The check reads the stored files by their keys per accession number (STA-413). A rerun
of `backfill` then downloads only the missing filings.

MVP Operations owns the Cloud Run jobs and the schedule. These tickets are not in this list.

## Open Questions

Decided by the lead on 2026-10-28:

- The SLA for the start is T+1, met with the daily index.
- Both paths extract 10-K, 10-Q, 20-F, 40-F, and their amendments, from one shared constant. All
  companies, with no company list.
  [ADR 0213](../../../docs/adr/0213-both-paths-keep-transition-reports.md) says why the list also holds 10-KT and 10-QT.
- The backfill runs once, by hand.
- The `Extraction` facade, and `ingestion_mode` in the metadata.

A later SLA under one hour polls the latest-filings feed every 15 minutes and keeps the daily index
to fill gaps. Detection outputs only a `Vec<FilingRef>`, so the filing machine does not change.

Still open from the findings: GLEIF access, detail depth, the `-xbrl.zip` and the inline parser.

Proposed in the silver design: silver keeps an amendment next to its original
([`silver_layer.md`](silver_layer.md#same-value-in-several-places)), and a read takes the instance
over Notes for a filing ([`silver_layer.md`](silver_layer.md#current-facts), "Current Facts"). How gold writes a replay is open for a later gold
design.
