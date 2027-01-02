# Transform per Filing

> **Status:** proposed, for review by the owner.
> [ADR 0048](../../../docs/adr/0048-one-value-per-filing-between-transform-states.md),
> [ADR 0042](../../../docs/adr/0042-rejected-filing-and-unit-threshold.md), and
> [ADR 0043](../../../docs/adr/0043-standardize-filing-once-per-source.md) hold the decisions of
> this document.
>
> **Marks:** "Measured" means checked on 2026-11-07, 2026-11-08, or 2026-11-09 against a downloaded
> SEC file, as the Linear documents "STA-425 Findings: Data Model and Processing of the Silver
> Layer", "STA-424 Findings: Silver Parquet Layer and Polars for the Transform Step", and "Silver
> Prototype Findings" record it. "Estimate" means not measured. Every other statement
> is a proposal.

This document sets the filing step of the transform. A transform task turns one raw document into
whole filings. Each filing becomes the rows of six silver datasets. The task runner, the silver
writer, the job plan, and the series step are set in
[`silver_writer_and_jobs.md`](silver_writer_and_jobs.md). This document fills in the reader threads
of that runner, and does not change its shape. The silver contract is
[`silver_layer.md`](silver_layer.md).

## Reading Guide

- [Overview](#overview) gives the diagram and the split of the work. Read it first.
- [The Notes Reader](#the-notes-reader) and [The Filing Day Reader](#the-filing-day-reader) turn
  one unit into filings.
- [The Filing Machine](#the-filing-machine) lists the states of one filing.
- [Validation Layers](#validation-layers) and [Rejected Filings](#rejected-filings) say what fails a
  row, a filing, and a unit.
- [Where Resolve and the Checks Sit](#where-resolve-and-the-checks-sit),
  [Handover to Silver and Gold](#handover-to-silver-and-gold), and
  [Company Facts and the Old Transform](#company-facts-and-the-old-transform) place the step among
  the other designs.
- [Implementation Tickets](#implementation-tickets) and [After This Design](#after-this-design) list
  the work.

## Overview

```mermaid
flowchart LR
    classDef reader fill:#f4e1c1,stroke:#a0522d
    classDef state fill:#dae8fc,stroke:#6c8ebf
    classDef writer fill:#e6e6e6,stroke:#666666

    subgraph R["Unit reader, reader threads"]
        NR["Notes reader<br/>open, check, split by adsh"]:::reader
        DR["Filing day reader<br/>instances of one day"]:::reader
    end

    subgraph M["Filing machine, one per filing, on N worker threads"]
        PN["ParseNotesFiling"]:::state
        PI["ParseInstanceFiling"]:::state
        SF["StandardizeFiling"]:::state
        BR["BuildFilingRows"]:::state
        PN --> SF
        PI --> SF
        SF --> BR
    end

    WR["Silver writer<br/>one thread"]:::writer

    NR -- "NotesFilingInput and split,<br/>bounded channel" --> PN
    DR -- "InstanceFilingInput,<br/>bounded channel" --> PI
    BR -- "WorkerOutcome: Written" --> WR
    PN -. "WorkerOutcome: Rejected" .-> WR
    PI -. "WorkerOutcome: Rejected" .-> WR
    BR -. "WorkerOutcome: Rejected" .-> WR
```

A transform task runs one unit. The work has three parts:

| Part | Runs | Holds | Fails |
| ---- | ---- | ----- | ----- |
| Unit reader | Once per unit, on the reader threads of the task runner, outside the state machine | Every I/O of the step: the raw store reads, the ZIP, the tables, the daily index | The unit |
| Filing machine | Once per filing, on the worker threads of the task runner | No I/O. Parse, standardize filing, and the provenance of the rows | The filing only. A failed filing is a rejected filing |
| Silver writer | Once per unit, on one thread | The parts, the digest, the counts, the `unit_manifests` row | The unit |

The unit reader and the writer belong to the task runner of `silver_writer_and_jobs.md`, "Threads
Inside a Transform Task". For a Notes file, the reader has one thread per table stream of `num.tsv`
and `txt.tsv`, and a join by `adsh`. For a filing day, it is one thread. The filing machine is the
filing step that the runner takes as a function.

For a filing day, the task reads the SICs of the Notes filings from the dataset store before the
reader starts. If this read fails, the unit fails.

### One Value per Filing

The states of the filing machine pass one value: the rows, the facts, or the candidates of one
whole filing. No state outputs a stream of records. Only the unit reader streams, and it streams
whole filings through the bounded channel of the runner
([ADR 0048](../../../docs/adr/0048-one-value-per-filing-between-transform-states.md)).

- The largest filing has 27,529 rows in `num.tsv` of `2025q3` (measured). Its facts, candidates,
  and rows fit in memory many times over.
- So the MVP needs neither streamable states nor fork and join. The runner starts one machine per
  filing. No machine forks or joins.
- The runner drives each machine by its transitions in a plain loop, with a current-thread
  executor per worker. It does not read the event stream of the machine, so no state data enters
  event JSON.

## The Notes Reader

The Notes reader turns one stored Notes file into a sequence of `NotesFilingInput` values. Its
input is a `NotesArchiveRef` from the `RawDocumentSource` of the plan step. It reads the bytes through a
`ReadRepository<Record = RawDocument<RawNotesArchive>>`. The raw store checks the size and the
SHA-256 against the metadata on each read.

### Steps

1. **Open.** It reads the archive and runs the container checks of layer 2, see
   [Validation Layers](#validation-layers). It reads the metadata member for the column list of
   each table. `sec::shared::notes_archive` holds this step and the table reads of step 2. `zip`
   reads the ZIP index, `flate2` unzips each member, and `csv` reads the fields
   ([ADR 0065](../../../docs/adr/0065-zip-flate2-and-csv-for-notes-files.md)).
2. **Read the small tables.** It reads `sub.tsv`, `dim.tsv`, and `tag.tsv` into maps: `sub`
   by `adsh`, `dim` by `dimh`, and `tag` by `tag` and `version`. `sub.tsv` and `dim.tsv` hold about
   81 MB of text in `2025q3` (measured). The `dim.tsv` map takes most of the 463 MB peak of a read
   of `2024q1` (measured). Of `cal.tsv`, it keeps the groups that
   the rustdoc of `NotesMaps` names. `sec::shared::notes_reader` holds this step and steps 3 to 5.
3. **Select filings.** It keeps the `sub` rows whose form is in `SELECTED_FORMS`, with their
   amendments. This is the same rule as the daily path
   ([`extraction_overview.md`](extraction_overview.md), "Filings We Select"). The rows of the other
   filings count in `dropped_rows` with the reason `FormNotSelected`. `2024q1` drops 1,259,028
   rows this way (measured).
4. **Split by `adsh`.** It streams `num.tsv` and `txt.tsv` side by side, first in one pass, and in
   K passes over hash buckets after the first row out of order. See [The Split](#the-split).
5. **Assemble.** For each selected filing, it builds an `xbrl::adapter::edgar::notes::NotesFiling`:
   the `sub` row, the `num` and `txt` rows, the `dim` rows that the rows name through `dimh`, the
   `tag` rows that the `num` rows name, and the kept `cal` rows of the filing. It adds the provenance of the raw document and sends
   the filing to the channel.

`cal.tsv` holds the calculation linkbase of each filing, with the elements of the filer. `negative`
is `1` or `-1`, the weight of the child. The table is near empty before `2013q3` (measured on
2026-12-25 for the selected forms):

| Notes file | Filings | With `cal` rows |
| ---------- | ------- | --------------- |
| `2011q3` | 7,016 | 10 |
| `2013q1` | 6,556 | 94 |
| `2013q2` | 8,794 | 89 |
| `2013q3` | 7,674 | 7,096 |
| `2014q1` | 6,888 | 6,844 |
| `2016q2` | 7,269 | 7,258 |
| `2024q1` | 5,762 | 5,605 |

[ADR 0176](../../../docs/adr/0176-investing-sums-from-the-linkbase-of-the-filer.md) says why silver
needs them. `StandardizeFiling` passes them to `add_filed_sums`. Its sum gives the capital expenditures, or
confirms the value of another rule. It also passes them to `add_flow_parts`, which reads how the two parts of a cash
flow total relate ([ADR 0182](../../../docs/adr/0182-a-cash-flow-total-from-its-two-filed-parts.md)). `add_proven_parts` also gets them. It gives a
missing revenue or pretax income, and it replaces a filed revenue that the income statement does not use
([ADR 0188](../../../docs/adr/0188-names-from-our-rules-sums-from-the-filing.md), Amendment 1). It also replaces a
revenue that is only one line of the proven part (Amendment 2 of the same ADR). It replaces a filed pretax income
that only a note shows ([ADR 0185](../../../docs/adr/0185-the-tax-line-proves-a-pretax-income-part.md), Amendment 4). It also gives a missing net income of the parent, and replaces a filed one that holds the net income of all owners
([ADR 0193](../../../docs/adr/0193-the-net-income-of-the-parent-from-its-filed-sum.md)). It gives a missing effect of exchange
rates on cash (Amendment 4 of ADR 0188). `add_parent_equity` gives a missing equity of the parent
([ADR 0194](../../../docs/adr/0194-the-equity-of-the-parent-from-a-line-of-the-filer.md)). `add_balance_lines` gives a missing cash value. The calculation tree of every other rule comes from the taxonomy release. `ren.tsv` stays unread.

`NotesMaps::read` also reads `pre.tsv`. For the totals and lines of the kept `cal` rows, and for the earnings per share, it keeps the labels of the cash flow
statement, the income statement, the statement of comprehensive income, and the balance sheet. `add_filed_sums` needs them to sort a line
with a general name ([ADR 0177](../../../docs/adr/0177-capital-expenditures-from-the-filed-sums.md), Amendment 2).
`add_proven_parts` and `add_parent_equity` need them to find the shares of other owners,
such as preferred stock of a subsidiary. `add_flow_parts` needs them to find a discontinued flow that the filer reports with
another element. `find_unreported_lines` needs them to find an operating income under another element. `find_unreported_cash` needs them to find
free cash in a line with restricted cash. `add_balance_lines` needs them to see if the cash line holds restricted cash.
`add_shared_amounts` needs them to find
earnings per share that stand for the basic and the diluted amount
([ADR 0215](../../../docs/adr/0215-one-amount-for-basic-and-diluted-earnings-per-share.md)).

### The Split

The split follows "Unit of Work and Memory" of the silver contract: the stream first, and the
bucket split as the fallback.

| Split | When | Peak for `2024q1` (measured) |
| ----- | ---- | ---------------------------- |
| Stream | Always first, unless the current unit of the key has `split = buckets` | 463 MB, 45.6 s for the whole unit |
| Buckets of 256 MB | On the first row of `num.tsv` or `txt.tsv` whose `adsh` is smaller than the `adsh` before it | 714 MB, 97.3 s with K = 11 |

Both peaks and times leave out the read of `cal.tsv`. For `2024q1`, `NotesMaps::read` keeps 263,710
`cal` rows of 5,273 filings (measured on 2026-12-26). The 165,316 rows with a cash flow total take 88 MB after the read.
With them, the peak of the read stays the same, and its time grows from 4.3 s to 5.8 s (measured on 2026-12-25). At the
same size per row, all rows take about 140 MB. They stay in memory for the whole unit, so they add to the peaks in the
table.

- **Stream.** A merge of two sorted lists. The reader holds the rows of the current `adsh` of each
  table. When both tables move past an `adsh`, it hands that filing on.
- **Switch.** The reader thread that reads the first row out of order tells the join. The join
  stops the stream and returns `StreamEnd::Stopped` with that row. The reader thread of the task
  then sends the restart message to the writer, and runs `bucket_filings`. The writer calls
  `TransformUnitWriter::restart_with_buckets`: it drops what it holds, and writes the bucket parts
  under `<execution_id>-<attempt>-b`. The list file of the task names the same attempt. The parts
  of the stream stay unread, as the contract says. Rejected filings and dropped rows count again
  from zero.
- **The split of each filing.** Each message of the channel, a `SplitFiling`, carries the split
  of its filing, `stream` or `buckets`. The worker pairs each outcome with the split of its input, as
  `WorkerOutcome { split, outcome }`. Up to 2 × N stream filings can still sit in the channels and
  the workers at the restart. Once the writer has the split `buckets`, it drops each outcome of
  `stream`, so no filing enters the bucket parts twice. The hook of rejected filings can still
  report a filing twice: once from the stream before the restart, and once from a pass.
- **Buckets.** `bucket_count` gives K: the text size of `num.tsv` and `txt.tsv` from the ZIP index,
  divided by 256 MB and rounded up. `bucket_of` gives the bucket of a filing: `xxh3_64(adsh)` with
  seed 0, modulo K. Pass `p` reads both tables whole, on a thread each, and keeps the rows of
  bucket `p`. It groups them by `adsh` and hands one filing at a time to the channel. It ends with
  the count of filings of the pass, in `pass_filings` of `BucketEnd`.
- **The count of filings.** After the last outcome, the task runner compares the filings that the
  writer took, written and rejected, with the filings that the reader sent: each selected filing in
  the stream, or the sum of `pass_filings`. If the two differ, the unit fails with
  `UnexpectedFilingCount`. The writer writes a part per about 64 MB of rows, in both splits, so
  a part can hold the filings of two passes
  ([ADR 0082](../../../docs/adr/0082-count-check-for-the-bucket-split.md), Amendment 1).
- **The filings of a pass.** A pass walks the selected `sub` rows of its bucket, so a filing with
  no `num` or `txt` row appears in exactly one pass. The count of a pass includes the filings that
  the machines reject, because each one still sends an outcome to the writer.
- **Filings with no `sub` row.** A `num` or `txt` row whose `adsh` has no `sub` row counts in
  `dropped_rows` with the reason `NoSubRow`. Measured files hold no such row, so the reason
  stays for a damaged file.
- **A `sub` row with no `num` or `txt` row** still gives a filing. It writes a `filings` row and no
  fact.
- **A rerun.** If the current unit of the key, in a dataset that does not skip, has
  `split = buckets`, `TransformUnitWriter::start` starts with the bucket split. The reader then
  skips the stream and runs `bucket_filings` at once.

### `NotesFilingInput`

```rust
/// The rows of one selected Notes filing and the raw document they came from.
pub struct NotesFilingInput {
    pub rows: NotesFiling,
    pub source: SourceDocument,
}

/// The raw document of a row, for the ingestion provenance of each row of `as_is_facts` and
/// `filings`.
pub struct SourceDocument {
    pub kind: SourceKind,           // Notes or Instance
    pub key: DocumentKey,
    pub sha256: Sha256Digest,
    pub ingestion_mode: IngestionMode,
}
```

The reader fills `SourceDocument` once per unit for Notes, and once per instance for a day. It
takes `ingestion_mode` from the raw metadata of the document, so no step branches on the mode.

## The Filing Day Reader

The filing day reader turns one day into a sequence of `InstanceFilingInput` values. Its unit key
is the day of the daily index, as "Where Units Come From" of the job design gives it. The code is
`read_filing_day` in `sec::shared::filing_day_reader`.

1. It reads the stored daily index `sec/daily-index/index.<YYYYMMDD>.json` of the day.
2. It keeps the rows of `SELECTED_FORMS` and their amendments, as `SelectFilings` of extract does.
3. For each filing, it reads the stored instance by its key. If the store holds no instance for
   the filing, the filing is not part of the unit. A later run writes the day again when it
   arrives.
4. For each filing, it reads the stored label file `lab.xml` by `labels_key`. If the store holds
   none, `labels` is `None`, and the parse reads the labels in the calculation file of step 5. This file can be the schema of
   a filer that puts its linkbases there (Amendment 3 of
   [ADR 0176](../../../docs/adr/0176-investing-sums-from-the-linkbase-of-the-filer.md)). If it holds no label either, the
   filing gives no `member_labels` row and no `line_labels`. If the label file is not
   UTF-8 or not XML, the parse keeps the facts of the filing and gives an `InvalidLabelFile`
   finding in place of the rows.
5. For each filing, it reads the stored calculation file `cal.xml` by `calculations_key`. If the store
   holds none, `calculations` is `None`, and the filing gives no filed sum. If the file is not UTF-8,
   is not XML, or breaks a rule, the parse keeps the facts of the filing and gives an
   `InvalidCalculationFile` finding in place of the sums.
6. It reads the stored `submissions` file of each CIK of the day once, and takes `sic` from it. If
   that gives no SIC, it takes the SIC of the latest Notes filing of the company from the
   `NotesIndustries` that the caller passes.
7. It hands one `InstanceFilingInput` per filing to the channel.
8. It hands the writer the inputs of the unit in its end value `FilingDayEnd`, as `InputDocument`
   values in the order of the key. The inputs are each instance, label file, calculation file, and
   `submissions` file that it read. Each Notes file that gives a SIC is also an input. The key and the SHA-256 of each
   input enter `input_digest` by rule 1 of a write, as the `filing_day` row of "The Write Unit" of
   the contract lists them.

```rust
/// The main instance of one filing, its company data, and the raw documents they came from.
pub struct InstanceFilingInput {
    pub filing: FilingRef,
    pub document: Vec<u8>,
    pub source: SourceDocument,
    pub labels: Option<Vec<u8>>,        // the stored lab.xml
    pub calculations: Option<Vec<u8>>,  // the stored cal.xml
    pub industry: Option<StoredIndustry>,
}

/// The SIC of the company, from its `submissions` file or from its latest Notes filing with a SIC.
pub struct StoredIndustry {
    pub code: IndustryCode,
    pub source: InputDocument,
    pub retrieved_at: jiff::Timestamp,
}
```

- Extract picks the main instance and skips the filing-fee exhibit, in `SelectFilingDocuments`.
  The store holds only the main instance under `instance_key`. So the transform picks nothing.
- If the store holds no `submissions` file for the CIK, `industry` is the SIC of the latest Notes
  filing of the company
  ([ADR 0146](../../../docs/adr/0146-sic-of-a-new-filing-from-its-notes-filings.md)). The `backfill`
  and `daily_filings` binaries fetch no `submissions` file
  ([ADR 0104](../../../docs/adr/0104-no-submissions-in-the-scheduled-runs.md)), so this case holds for
  each company whose `submissions` file no earlier run stored. If the company has no Notes filing
  with a SIC, `industry` is `None`, and the `sic_*` columns of `filings` stay null.
- The Notes units must exist before the day units. If a Notes file arrives after the window of
  `daily_filings` passed a day, the day takes no SIC from it until a replay.
- A `submissions` file whose `sic` is empty, is not a string, or breaks a rule of an industry code
  counts as a missing file. It still enters the inputs of the unit. A `submissions` file that is
  not a JSON object with at most one `sic` field, or a JSON array with at most one element, fails
  the unit.
- A `submissions` file that arrives later changes the inputs of the day. The raw store listing
  backend hands out every filing of the window of `daily_filings`, so a run of that backend writes
  the day again with the SIC. The write log and the queue hand out no reference for a
  `submissions` file, so with them the day keeps its rows until a replay. A day outside the window
  keeps its rows until a replay, with every backend.
- The reader reads one instance at a time. The largest unit of the prototype held 394.7 MB of XML
  for 167 filings, with a peak of 78 MB (measured).

## The Filing Machine

`run_filing` runs one filing through three states: the parse state of its source, then the two
shared states. It moves from one state to the next by the `TryFrom` transitions, as
[The Filing Step](#the-filing-step) says.

| State | Input | Output | Calls |
| ----- | ----- | ------ | ----- |
| `ParseNotesFiling` | `NotesFilingInput` | `ParsedFiling` | `xbrl::adapter::edgar::notes::parse` |
| `ParseInstanceFiling` | `InstanceFilingInput` | `ParsedFiling` | UTF-8 decode, then `xbrl::adapter::edgar::instance::parse`, `labels::parse`, and `calculations::parse` |
| `StandardizeFiling` | `ParsedFiling` | `StandardizedFiling` | `adapter::edgar::registrant::FilerFacts`, `core::dedup::more_precise`, `core::alias::resolve_aliases`, `core::proven_part::add_proven_parts`, `core::wrong_sign::reverse_wrong_signs`, `core::zero_revenue::replace_zero_revenues`, `core::parent_equity::add_parent_equity`, `core::flow_part::add_flow_parts`, `core::closing_balance::add_closing_balances`, `core::balance_line::add_balance_lines`, `core::closing_balance::move_outside_lines`, `core::entity_split::add_split_lines`, `core::shared_amount::add_shared_amounts`, `core::per_share_sum::add_per_share_sums`, `core::per_share_class::add_class_values`, `core::cents_per_share::convert_cents`, `core::line_sum::add_line_sums`, `core::filed_sum::add_filed_sums`, `core::share_total::add_share_totals`, `core::share_place::add_share_places`, `core::cadence_filter::keep_by_cadence`, `core::template::assign_template`, `core::unreported_line::find_unreported_lines`, `core::unreported_per_share::find_unreported_per_share`, `core::unreported_cash::find_unreported_cash` |
| `BuildFilingRows` | `StandardizedFiling` | `FilingRows` | The row types of `sec::datasets` |

### Data Between the States

```rust
/// The as-is output of one filing, from either parser.
pub struct ParsedFiling {
    pub facts: Vec<AsIsFact>,
    pub filing: Filing,
    pub findings: Vec<Finding>,         // UnmappedRow, UndeclaredFamily, InvalidLabelFile,
                                        // InvalidCalculationFile
    pub member_labels: Vec<MemberLabel>,
    pub filed_sums: Vec<CalculationArc>, // the calculation linkbase of the filer
    pub line_labels: LineLabels,         // the labels of the totals and lines of `filed_sums`, and of the earnings per share
    pub source: SourceDocument,
    pub industry_source: Option<StoredIndustry>,
    pub counts: SourceCounts,           // rows in, rows dropped by reason
}

/// The as-is output, the candidates, the Conflict and NotReported findings, and the industry template of one
/// source of one filing.
pub struct StandardizedFiling {
    pub parsed: ParsedFiling,
    pub candidates: Vec<Candidate>,     // blocked ones included
    pub conflicts: Vec<Finding>,        // Finding::Conflict only
    pub not_reported: Vec<Finding>,     // Finding::NotReported only
    pub template: Option<TemplateAssignment>, // the industry template
}

/// The rows of one filing for the six datasets of a transform unit.
pub struct FilingRows {
    pub filing_id: FilingId,
    pub as_is_facts: Vec<AsIsFactRow>,
    pub filing: FilingRow,
    pub candidates: Vec<CandidateRow>,
    pub findings: Vec<FindingRow>,      // step = filing
    pub member_labels: Vec<MemberLabelRow>,
    pub filing_templates: Vec<FilingTemplateRow>, // one row, or none
    pub counts: SourceCounts,
}
```

- The transitions only move data, as in `xbrl/DESIGN.md`, "4a) Transform Integration". Each
  `TryFrom` impl moves the output of one state into the input of the next, and keeps the context.
  It fails with `MissingOutput` only if the state has no output.
- `ParseInstanceFiling` sets `Filing::company.industry` from `industry`. The instance has no
  industry code.
- `StandardizeFiling` runs once per source of a filing
  ([ADR 0043](../../../docs/adr/0043-standardize-filing-once-per-source.md)). An instance unit and
  a Notes unit of one filing each write their own `candidates` rows. "Current Facts" of the
  contract picks one unit per filing at read time.
- `StandardizeFiling` adds one candidate of `SharesOutstanding` without dimensions per date for a
  filing that gives no count without dimensions, but gives one on the equity component of common
  stock. It runs after the alias rule
  ([ADR 0128](../../../docs/adr/0128-share-total-as-a-standardized-fact.md)). Its rule is
  `core/share-total/common-stock`. If the component counts the issued shares, the total is that count
  less the treasury shares, with the rule `core/share-total/issued-less-treasury` (`xbrl/DESIGN.md`,
  "Issued Shares on the Component"). No rule adds the classes of stock, so a filing that counts its
  shares only per class has no total
  ([ADR 0143](../../../docs/adr/0143-share-counts-as-filed.md)). A unit of `transform_version` 6
  to 12 holds the sum over the classes. A unit of `transform_version` 23 or older holds the issued
  shares where the component counts them. A full replay corrects both: `transform-notes` for the Notes
  files, and `transform-daily` with `ARKAD_UNITS=all` for the filing days. The project lead decides
  when it runs ("Replays" of the job design).
- `StandardizeFiling` gives one candidate per filed share count, also for preferred,
  redeemable, and treasury shares and for buyback counts
  ([ADR 0144](../../../docs/adr/0144-one-concept-per-filed-share-count.md)). They are rows of
  `candidates` with no new column. `concept` gives the kind and the measure, and `dimensions` holds
  the class or the component as filed. A balance has `quarters` 0 and no `period_start`. A flow has
  both. `xbrl/DESIGN.md`, "Share Counts as Filed", lists the concepts and the elements. A unit of
  `transform_version` 13 or later holds all of them. A unit of version 11 or 12 holds the classes of
  `SharesOutstanding` with an older rule and no component of it. A full replay corrects each older
  unit, and the project lead starts it.
- `StandardizeFiling` gives one candidate per period for the basic and one for the diluted weighted
  average shares, from the values without dimensions. One filed value for both gives two candidates
  ([ADR 0148](../../../docs/adr/0148-weighted-average-shares-show-a-split.md)). A unit of
  `transform_version` 12 or later holds them. A unit of an older version gets them from a full
  replay, which the project lead starts.
- `StandardizeFiling` assigns the industry template of the consolidated company from the facts after
  the dedup ([ADR 0142](../../../docs/adr/0142-industry-template-per-filing.md)). A filing without
  `Assets` near its period of report gets no template. An IFRS filing gets no template either.
  `BuildFilingRows` gives a template its row of `filing_templates`
  ([`silver_layer.md`](silver_layer.md#filing_templates)). A unit key of `transform_version` 11 can
  lack its unit of `filing_templates`, and a unit key of an older version has none. A full replay
  writes the missing unit. The project lead starts the replay.
- `StandardizeFiling` gives `InterestExpense` from `InterestExpenseOperating` or `InterestExpenseDebt`
  ([ADR 0153](../../../docs/adr/0153-interest-expense-of-banks-and-insurers.md)). A unit of
  `transform_version` 14 or later holds these values. A unit of an older version gets them from a
  full replay, which the project lead starts.
- `StandardizeFiling` gives the `CashAndEquivalents` of a bank with no total from its lines
  ([ADR 0156](../../../docs/adr/0156-blocking-lines-of-a-line-total.md)). A
  unit of `transform_version` 15 or later holds these values. A unit of an older version gets them
  from a full replay, which the project lead starts.
- `StandardizeFiling` gives the `DividendsPaid` and the `IntangibleAssets` of a filing with no total
  from its lines, and `PaymentsOfOrdinaryDividends` stands for `DividendsPaid`
  ([ADR 0156](../../../docs/adr/0156-blocking-lines-of-a-line-total.md), Amendment 1). A
  unit of `transform_version` 16 or later holds these values. A unit of an older version gets them
  from a full replay, which the project lead starts.
- `StandardizeFiling` gives `LongTermDebtIncludingCurrentMaturities` also from the debt with finance
  leases, with a scope
  ([ADR 0157](../../../docs/adr/0157-debt-with-finance-leases-as-a-scope.md)). A unit of
  `transform_version` 17 or later holds these values. A unit of an older version gets them from a
  full replay, which the project lead starts.
- `StandardizeFiling` gives candidates of seven cash flow lines of every company, such as
  `Acquisitions` and `DebtRepaid`
  ([ADR 0151](../../../docs/adr/0151-statement-lines-per-template.md)). A unit of
  `transform_version` 19 or later holds them. A unit of an older version gets them from a full
  replay, which the project lead starts.
- `StandardizeFiling` gives candidates of six balance sheet lines of every company, such as
  `AccruedLiabilities` and `OperatingLeaseAssets`
  ([ADR 0151](../../../docs/adr/0151-statement-lines-per-template.md)). A unit of
  `transform_version` 20 or later holds them. A unit of an older version gets them from a full
  replay, which the project lead starts.
- `StandardizeFiling` gives the lines of the bank on the balance sheet and the cash flow statement,
  such as `LoansNet` and `Deposits`, for every filing that reports them
  ([ADR 0159](../../../docs/adr/0159-template-concepts-in-unlisted-groups.md)). A unit of
  `transform_version` 21 or later holds these candidates. A unit of an older version gets them from
  a full replay, which the project lead starts.
- `StandardizeFiling` gives the lines of the insurer on the income statement, such as
  `PremiumsEarned` and `BenefitsLossesAndExpenses`, for every filing that reports them
  ([ADR 0159](../../../docs/adr/0159-template-concepts-in-unlisted-groups.md)). A unit of
  `transform_version` 22 or later holds these candidates. A unit of an older version gets them from
  a full replay, which the project lead starts.
- `StandardizeFiling` gives the lines of the bank on the income statement, such as `NetInterestIncome`,
  for every filing that reports them. It also gives `PretaxIncome` from the domestic amount if the
  filing reports no other pretax amount. A unit of `transform_version` 23 or later holds these
  candidates. A unit of an older version gets them from a full replay, which the project lead starts.
- `StandardizeFiling` gives the asset and cash flow lines of the insurer, such as `Investments` and
  `PolicyholderDeposits`, for every filing that reports them
  ([ADR 0159](../../../docs/adr/0159-template-concepts-in-unlisted-groups.md)). A unit of
  `transform_version` 25 or later holds these candidates. A unit of an older version gets them from
  a full replay, which the project lead starts.
- `StandardizeFiling` writes the rule kind `narrow-part` for a narrow part, and the series step reads
  it ([ADR 0161](../../../docs/adr/0161-a-weaker-value-gives-way-to-a-filed-total.md)). A unit of
  `transform_version` 26 or later holds this kind. In a unit of an older version, a narrow part has
  the kind `part` and replaces a filed total, until a full replay writes the unit again.
- `StandardizeFiling` gives the liability lines of the insurer, such as `UnpaidClaims`, for every
  filing that reports them
  ([ADR 0159](../../../docs/adr/0159-template-concepts-in-unlisted-groups.md)). A unit of
  `transform_version` 27 or later holds these candidates. A unit of an older version gets them from
  a full replay, which the project lead starts.
- `StandardizeFiling` gives `ShareRepurchases` also from the cost of the treasury shares, with a scope
  ([ADR 0163](../../../docs/adr/0163-treasury-cost-as-share-repurchases.md)). A unit of
  `transform_version` 28 or later holds these values. A unit of an older version gets them from a
  full replay, which the project lead starts.
- `StandardizeFiling` writes the scope `IncludesUnpaidClaims` for the combined line of the future policy
  benefits and the unpaid claims, and the series step reads it
  ([ADR 0151](../../../docs/adr/0151-statement-lines-per-template.md), Amendment 4). A unit of
  `transform_version` 29 or later holds this scope. In a unit of version 27 or 28, the line has no
  scope. Such a line replaces the benefits of an older filing and wins over a newer combined line with
  the scope. The claims do not remove it. A full replay writes the unit again with the scope.
- `StandardizeFiling` gives `CapitalExpenditures` from the sum of the filed lines if the filing reports no
  total ([ADR 0166](../../../docs/adr/0166-sum-of-the-capital-expenditure-lines.md)). A unit of
  `transform_version` 31 or later holds these values. In a unit of an older version, property and
  equipment has the kind `part`. Silver derives no quarter from the two kinds, until a full replay
  writes the unit again. The project lead starts the replay.
- If the filing reports only parts of its property and equipment, `CapitalExpenditures` is their sum
  ([ADR 0173](../../../docs/adr/0173-capital-expenditures-from-the-parts-of-property-and-equipment.md)). A unit
  of `transform_version` 35 or later holds these values. A unit of an older version has no value there,
  until a full replay writes the unit again.
- A buyback element on an axis of a related party does not stop the cost of the treasury shares as
  `ShareRepurchases` ([ADR 0163](../../../docs/adr/0163-treasury-cost-as-share-repurchases.md), Amendment 1).
  A unit of `transform_version` 37 or later holds these values. A unit of an older version has no value
  there, until a full replay writes the unit again.
- `StandardizeFiling` gives a cash flow total also from the flows of the continuing and the discontinued operations
  ([ADR 0182](../../../docs/adr/0182-a-cash-flow-total-from-its-two-filed-parts.md)). A unit of `transform_version` 45 or
  later holds these values. A unit of an older version has no value there, until a full replay writes the unit
  again. The project lead starts the replay. A unit of `transform_version` 65 or later also holds the corrected total of
  a filer that gives the continuing flow the element of the total (Amendment 2 of the same ADR).
  A unit of `transform_version` 67 or later also holds two more kinds of corrected totals (Amendment 3 of the same ADR). In the
  first, only the label names the discontinued flow. In the second, the flow is within the rounding, and the linkbase adds
  it next to the total.
- `StandardizeFiling` gives `ExchangeRateEffect` also to a filer whose note repeats the effect
  ([ADR 0188](../../../docs/adr/0188-names-from-our-rules-sums-from-the-filing.md), Amendment 4). A unit of
  `transform_version` 70 or later holds these values, and the cash flow totals that they prove. A unit of an older version
  has no effect there, and can hold a total without the discontinued operations, until a full replay writes the unit again.
- `ParseInstanceFiling` also reads the labels in the schema of a filing without a label file
  ([ADR 0176](../../../docs/adr/0176-investing-sums-from-the-linkbase-of-the-filer.md), Amendment 3). A unit of
  `transform_version` 74 or later holds these `member_labels` rows and the values that the labels decide. In such a unit, the
  word `consideration` alone in a label does not leave out a payment for productive assets. In an older unit, it does. A unit of an older
  version has no such row, and values without the labels, until a full replay writes the unit again.
- `StandardizeFiling` gives `CashAndEquivalents` also to a filer that reports its cash only without its consolidated funds and
  for the funds ([ADR 0187](../../../docs/adr/0187-the-cash-line-of-the-balance-sheet.md), Amendment 3). A unit of
  `transform_version` 66 or later holds these values. A unit of an older version has no value there, until a full replay
  writes the unit again.
- `ParseInstanceFiling` finds the namespace of the filer by the date of its schema file
  ([ADR 0178](../../../docs/adr/0178-namespace-of-the-filer-by-the-date-of-its-schema-file.md)). An instance unit of
  `transform_version` 38 or later holds the filing ID as the family of the facts and the members in this
  namespace. In an older unit, they have an undeclared family if their prefix does not name the schema file. A full
  replay writes the unit again.
- If no other rule gives the capital expenditures, the filing gets the sum of the purchase lines of its own
  calculation linkbase. If its complete statement has none, the value is 0
  ([ADR 0177](../../../docs/adr/0177-capital-expenditures-from-the-filed-sums.md)). A unit of
  `transform_version` 39 or later holds these values. A unit of an older version has no value there, until a full
  replay writes the unit again. A filing day whose calculation files the store does not hold gets these values only
  after a daily run stores the files. A stored calculation file is an input of the unit, so the next transform of the
  day writes the unit again.
- The filed sum also replaces a value of the other rules that differs from it, and confirms a value that is equal
  (Amendment 1 of the same ADR). A unit of `transform_version` 42 or later holds the replaced and the confirmed values. A
  unit of an older version has the value of the other rules, until a full replay writes the unit again.
- The label of a line decides if a payment for productive assets is a capital expenditure (Amendment 2 of the same ADR). A
  unit of `transform_version` 51 or later leaves out the purchases of businesses, intangible assets, and digital assets. A unit of an older version counts them, until a full
  replay writes the unit again.
- A line that the filing reports only by member can prove the filed sum too (Amendment 3 of the same ADR). A unit of
  `transform_version` 52 or later holds these values. A unit of an older version has no value there, or one that is not
  confirmed, until a full replay writes the unit again.
- Next to a line "Capital expenditures", a purchase of real estate, its development, or a deposit on it does not count
  (Amendment 4 of the same ADR). A unit of
  `transform_version` 54 or later holds these values. A unit of an older version has the higher value, until a full replay
  writes the unit again.
- A line whose name says independent power, solar power, energy system, or energy storage counts as a capital
  expenditure (Amendment 5 of the same ADR). A purchase of power plants under a general name still follows its label
  (Amendment 2). A unit of
  `transform_version` 57 or later holds these values. A unit of an older version has the lower value, until a full replay
  writes the unit again.
- If a filer reports each line of the investing section as cash in or cash out, the filed sum gives its purchases above zero
  (Amendment 6 of the same ADR). A unit of `transform_version` 62 or later holds these values. A unit of an older version
  has them below zero, until a full replay writes the unit again.
- If a filing gives no capital expenditures, the labels of the filer sort the lines with an unclear name (Amendment 7 of the
  same ADR). A unit of `transform_version` 69 or later holds these values. A unit of an older version has no value there,
  until a full replay writes the unit again.
- If a statement has no investing section and its other flows give the change in cash, the capital expenditures are zero
  (Amendment 9 of the same ADR). A unit of `transform_version` 73 or later holds these values. A unit of an older version has no
  value there, until a full replay writes the unit again.
- If a filer reports only some of its cash out below zero, the filed sum still proves the capital expenditures (Amendment 11 of
  the same ADR). A unit of `transform_version` 75 or later holds these values. A unit of an older version can have no
  value, another amount, or the same amount without the proof, until a full replay writes the unit again.
- A line whose name says mine development counts as a capital expenditure (Amendment 12 of the same ADR). A unit of
  `transform_version` 77 or later holds these values. A unit of an older version has the lower value or none, until a full
  replay writes the unit again.
- Silver holds the transition reports 10-KT and 10-QT
  ([ADR 0213](../../../docs/adr/0213-both-paths-keep-transition-reports.md)). A unit of `transform_version` 78 or later
  holds them. A unit of an older version has none of them, until a full replay writes the unit again. A replay reads only
  stored documents, so `daily-filings` must first store the reports filed from 2026-10-24.
- The net income available to common shareholders can give the net income of the parent
  ([ADR 0193](../../../docs/adr/0193-the-net-income-of-the-parent-from-its-filed-sum.md)). A unit of `transform_version` 55
  or later holds these values. A unit of an older version has no value there, or a derived one, until a full replay
  writes the unit again.
- The net income available to common shareholders replaces a filed net income of the parent that holds the net income of all
  owners (Amendment 1 of the same ADR). A unit of `transform_version` 82 or later holds these values. A unit of an older version
  has the net income of all owners there, until a full replay writes the unit again.
- The net income of the parent is the amount after the adjustment of a redeemable noncontrolling interest. A line that the filer
  named itself can also give it (Amendment 2 of the same ADR). A unit of `transform_version` 91 or later holds these
  values. A unit of an older version has a derived value or the net income of all owners there, until a full replay writes the
  unit again.
- A line that the filer named itself can give the equity of the parent
  ([ADR 0194](../../../docs/adr/0194-the-equity-of-the-parent-from-a-line-of-the-filer.md)). A unit of `transform_version` 56 or later holds these
  values. A unit of an older version has no value there, or a derived one, until a full replay writes the unit again. If a line inside
  this equity has no value, the unit needs version 92 or later (Amendment 1 of the same ADR).
- A proven part of the revenue replaces a part that is one line of it
  ([ADR 0188](../../../docs/adr/0188-names-from-our-rules-sums-from-the-filing.md), Amendment 2). A unit of
  `transform_version` 58 or later holds these values. A unit of an older version has the value of the line, until a full replay
  writes the unit again.
- A filed revenue of zero gives way to the revenue that the calculation of the filer uses
  ([ADR 0196](../../../docs/adr/0196-a-filed-revenue-of-zero-gives-way.md)). A unit of `transform_version` 60 or later holds these
  values. A unit of an older version has the zero until a full replay writes the unit again.
- An exact value that lies on a half agrees with the rounded value on each side
  ([ADR 0219](../../../docs/adr/0219-a-half-agrees-with-both-rounded-values.md)). A unit of `transform_version` 90 or later holds the
  figures that this rule fills. A unit of an older version has no value there, until a full replay writes the unit again.
- `RegulatedAndUnregulatedOperatingRevenue` gives the revenue of a utility
  ([ADR 0056](../../../docs/adr/0056-revenue-of-banks-utilities-and-producers.md), Amendment 4). A unit of
  `transform_version` 43 or later holds these values. A unit of an older version has a contract revenue or no value
  there, until a full replay writes the unit again.
- If no alias and no part gives the revenue, a part that the calculation linkbase of the filer proves to be the whole
  gives it ([ADR 0183](../../../docs/adr/0183-a-calculation-proves-a-revenue-part.md)). A unit of
  `transform_version` 44 or later holds these values. A unit of an older version has no value there, until a full
  replay writes the unit again.
- Other operating income after the costs does not stop that proof (Amendment 5 of the same ADR). A unit of
  `transform_version` 79 or later holds these values. A unit of an older version has no value there, or a filed total
  that is not the revenue of the income statement, until a full replay writes the unit again.
- The same linkbase can prove a part of the pretax income
  ([ADR 0185](../../../docs/adr/0185-the-tax-line-proves-a-pretax-income-part.md)). A unit of
  `transform_version` 46 or later holds these values. A unit of an older version has no value there, until a full
  replay writes the unit again. A line that the filer names itself can also be the pretax income (Amendment 2 of the
  same ADR). A unit of `transform_version` 49 or later holds these values. So can a standard element with another meaning, if
  its label says that it is the income before the income tax (Amendment 3 of the same ADR). A unit of `transform_version`
  59 or later holds these values. The part also replaces a filed total that only a note shows (Amendment 4 of the same ADR). A unit of
  `transform_version` 94 or later holds these values. A unit of an older version has the total of the note, until a full replay
  writes the unit again.
- A filed pretax income gets the other sign if the operating income and the net income of the filing prove it
  ([ADR 0217](../../../docs/adr/0217-two-lines-reverse-the-sign-of-a-pretax-income.md)). A unit of `transform_version` 84 or later
  holds these values. A filed effect of exchange rates gets the other sign if the cash flows and two balances prove it
  (Amendment 1 of the same ADR). A unit of `transform_version` 96 or later holds these values. A unit of an older version has the
  filed sign, until a full replay writes the unit again.
- The same linkbase can show that the cash line of the balance sheet has the element of cash with restricted cash
  ([ADR 0187](../../../docs/adr/0187-the-cash-line-of-the-balance-sheet.md)). A unit of `transform_version` 47 or later
  holds these values. A unit of an older version has no value there, until a full replay. A cash line with another element
  counts if it equals the element of cash with restricted cash (Amendment 2 of the same ADR). A unit of
  `transform_version` 64 or later holds these values. A filing with an amount of restricted cash gets a value if its labels or its
  amounts show what the line holds (Amendment 4 of the same ADR). A unit of `transform_version` 87 or later holds these values.
  Cash that a filer reports only per group of entities needs version 89 or later for each case of Amendment 5 of the same ADR.
  A cash line next to the cash of the consolidated funds needs version 95 or later (Amendment 6 of the same ADR).
- The proof of a revenue part accepts a gain after the costs, and it also proves `RegulatedOperatingRevenue`
  ([ADR 0183](../../../docs/adr/0183-a-calculation-proves-a-revenue-part.md), Amendment 3). A unit of
  `transform_version` 48 or later holds these values. A unit of an older version has no value there, until a replay
  writes the unit again.
- The earnings per share of continuing operations stand for the earnings per share of a filing that reports no income
  outside the continuing operations
  ([ADR 0191](../../../docs/adr/0191-earnings-per-share-of-continuing-operations.md)). A unit of
  `transform_version` 50 or later holds these values. A unit of an older version has no value there, until a replay
  writes the unit again.
- `StandardizeFiling` gives earnings per share also to a filer that reports them only per class of shares
  ([ADR 0204](../../../docs/adr/0204-earnings-per-share-of-a-share-class.md)). A unit of `transform_version` 68 or later
  holds these values. The values per class of partners, for a joined class, for a common stock with another member name, and
  for three or more classes need version 83 or later. A unit of an older version has no value there, until a full replay writes the unit again.
- `StandardizeFiling` adds the earnings per share of the continuing and the discontinued operations if the filing reports no total
  and its income proves the sum
  ([ADR 0222](../../../docs/adr/0222-earnings-per-share-from-two-proven-parts.md)). A unit of `transform_version` 98 or later
  holds these values. A unit of an older version has no value there, until a full replay writes the unit again.
- `StandardizeFiling` divides earnings per share that a filer reports in cents by 100
  ([ADR 0223](../../../docs/adr/0223-the-income-proves-an-amount-per-share-in-cents.md)). A unit of `transform_version` 99 or later
  holds these values. A unit of an older version has the amount in cents, until a full replay writes the unit again.
- `StandardizeFiling` takes the closing cash of a bank as `CashAndEquivalents` if the cash lines of the bank add up to it
  ([ADR 0156](../../../docs/adr/0156-blocking-lines-of-a-line-total.md), Amendment 2). A unit of `transform_version` 86 or
  later holds these values. A unit of an older version has the sum of two lines or no value there, until a full replay
  writes the unit again.
- `StandardizeFiling` makes the deposits in banks a line of the assets if the cash of the bank leaves them out (Amendment 3 of
  the same ADR). A unit of `transform_version` 88 or later holds this line. A unit of an older version has the deposits below the
  cash, until a full replay writes the unit again.
- If a label of the filer says that one amount is the basic and the diluted earnings per share, both can get this amount. The
  filing must report the other amount nowhere. It must also report no part that belongs only to the other amount
  ([ADR 0215](../../../docs/adr/0215-one-amount-for-basic-and-diluted-earnings-per-share.md)). A unit of `transform_version` 80
  or later holds these values. A unit of an older version has only one of the two, until a full replay writes the unit again.
- `StandardizeFiling` takes the net income per limited partnership unit as the earnings per share, and the average number of units as
  the average number of shares ([ADR 0216](../../../docs/adr/0216-a-partnership-unit-stands-for-a-share.md)). A unit of
  `transform_version` 81 or later holds these values. A unit of an older version has no value there, until a full replay writes the
  unit again.
- A proven revenue part replaces a filed total that the income statement does not use
  ([ADR 0188](../../../docs/adr/0188-names-from-our-rules-sums-from-the-filing.md), Amendment 1). A unit of
  `transform_version` 53 or later holds these values. A unit of an older version holds the filed total there, until a
  replay writes the unit again.
- `BuildFilingRows` adds the run columns to each row, and the ingestion provenance to each row of
  `as_is_facts` and `filings`. It computes `entity_bucket` as "Entity Buckets" of the job design
  gives it. The provenance joins each row here, not in the parser, because `xbrl` knows no raw
  document.
- `BuildFilingRows` rounds a numeric value of an as-is fact or a candidate with more than 10
  digits after the point half to even to 10 digits, so the value fits `decimal128(38, 10)`. Each
  rounded as-is fact gives one `RoundedValue` row in `findings` with `step = filing`
  ([ADR 0131](../../../docs/adr/0131-round-a-long-decimal-value.md)). A unit of
  `transform_version` 7 or later holds the rounded value. A unit of an older version lacks the
  filing, because that version rejected it. The next `transform-notes` run writes each older Notes
  unit again. For an instance unit, a `transform-daily` run with `ARKAD_FROM` and `ARKAD_TO` on its
  filed days writes it again.
- The `Conflict` findings and the parser findings `UnmappedRow`, `UndeclaredFamily`,
  `InvalidLabelFile`, and `InvalidCalculationFile` go to `findings` with `step = filing`
  ([ADR 0041](../../../docs/adr/0041-parser-findings-in-silver.md)). `dropped_rows` counts the
  row of each `UnmappedRow` under the reason `UnmappedRow`.
- Each `NotReported` finding of `StandardizeFiling` also goes to `findings` with `step = filing`
  ([ADR 0211](../../../docs/adr/0211-a-filing-proves-that-it-has-no-operating-income.md)). A unit of `transform_version` 72
  or later holds these findings. For a filing with its labels in the schema, an instance unit holds them only from
  version 74 on. A unit of an older version has none, until a full replay writes the unit again.
  A finding for the earnings per share needs version 85 or later (Amendment 2 of the same ADR). A finding for the cash needs
  version 97 or later (Amendment 3 of the same ADR).
- Each parse state fills `SourceCounts` from the parser output: `rows_in`, the `UnmappedRow`
  findings, and `duplicate_rows` under the reason `DuplicateRow`. The parsers count the rows they
  read and the rows they merge, so no count comes from a subtraction
  ([ADR 0053](../../../docs/adr/0053-duplicate-rows-and-row-counts-from-the-parsers.md)).

### The Filing Step

The runner calls one function per filing:

```rust
/// Runs the filing machine on one filing.
pub async fn run_filing(input: FilingInput, context: &FilingContext) -> FilingOutcome;

pub enum FilingInput {
    Notes(NotesFilingInput),
    Instance(InstanceFilingInput),
}

pub enum FilingOutcome {
    Written(Box<FilingRows>),
    Rejected(RejectedFiling),
}

pub struct RejectedFiling {
    pub filing: String,                 // the adsh, or the accession number
    pub error: StateMachine,            // the error of the state or the transition that failed
    pub counts: SourceCounts,           // every source row of the filing, dropped with the reason RejectedFiling
}
```

- `run_filing` is `async`, because the states are. No state waits on I/O, so the future completes
  in one run of the current-thread executor of the worker.
- `SourceCounts` of a rejected filing holds the source rows the machine knows when it fails: the
  `num` and `txt` rows of a Notes filing, the fact elements of an instance whose parse succeeded,
  and none for an instance whose parse failed. An instance that is not XML has no countable fact.

The split is a concern of the runner, not of the machine. So the worker wraps the outcome for the
writer:

```rust
/// The outcome of one filing, as the writer receives it.
pub struct WorkerOutcome {
    pub split: Split,                   // copied from the channel message
    pub outcome: FilingOutcome,
}

/// The split of the Notes file that gave a filing. A filing day always has `Stream`.
pub enum Split {
    Stream,
    Buckets,
}
```

`run_filing` returns no `Result`. Every error of a filing machine is an error of the data of one
filing, so it rejects the filing. A bug that panics ends the process, as the failure table of the
job design says.

### The Context

`FilingContext` holds the registry, the `transform_version`, the `execution_id`, and `loaded_at`.
Every state of the machine takes it.

- The task builds one `Registry` at its start with `RegistryHandle::us_gaap`, and keeps it for its
  whole run, as `&'static Registry<'static>`. The `UsGaap` plug-in is a static value, so the
  registry borrows nothing short-lived.
- The registry holds `UsGaap` as `Plugin::WithSegmentAxes`. The alias rule gives a candidate for a
  fact with dimensions only if the registry names each of its axes as a segment axis. A registry
  from `Registry::new` names none, so it gives no segment candidate.
- `RegistryHandle` wraps the reference. Its `Eq`, `Ord`, and `Hash` compare the release IDs of the
  plug-ins, so the context has the value traits that every state context needs.
- A test passes a registry of fake plug-ins through the same handle.
- `loaded_at` is the start time of the task. `BuildFilingRows` writes it to every row
  ([ADR 0054](../../../docs/adr/0054-loaded-at-from-the-task-start.md)).

A 20-F or 40-F filer can report in IFRS. The registry holds no IFRS plug-in in the MVP. The facts
of such a filing reach `as_is_facts` with an undeclared family and a `UndeclaredFamily` finding,
and give no candidate.

### Errors

Each state error follows `AGENTS.md`, "Error Display Format". The leaf is the error of `xbrl`.

| State | Error | When |
| ----- | ----- | ---- |
| `ParseNotesFiling` | `FailedNotesParse`, `Caused by:` the `ParseErrorKind` | The `sub` row breaks a rule of a core type |
| `ParseInstanceFiling` | `InvalidInstanceText`, with `Reason:` | The bytes are not UTF-8 |
| `ParseInstanceFiling` | `FailedInstanceParse`, `Caused by:` the `ParseErrorKind` | The text is not XML, or a cover fact is missing or breaks a rule |
| `StandardizeFiling` | None | The functions it calls return no error |
| `BuildFilingRows` | `FailedRowBuild`, `Caused by:` the `ArrowRowError` | A value does not fit its Arrow type, for example a decimal with more than 28 digits before the point |

`RejectedFiling` holds the `StateMachine` error of `sec`. It passes each state error and each
transition error through, as `#[error(transparent)]`, and adds no segment.

## Validation Layers

The extraction design sets four layers of validation, each in the state that first sees the data
([`ingestion_paths.md`](ingestion_paths.md), "Validation"). The transform runs layers 2 to 4.

| Layer | Where | On failure |
| ----- | ----- | ---------- |
| 2. Container | The Notes reader, step 1: the ZIP signature, the ZIP index, the eight tables and one metadata member, deflate only, no path separator in a member name, the size limits | Bad unit |
| 3. Table format | The table readers of the Notes reader: UTF-8, tab-separated fields with the quote rule of [`ingestion_paths.md`](ingestion_paths.md) "Validation", the header equal to the columns of the metadata member, one field count per table, the CRC-32 of each member | Bad unit |
| 4. Row content, one row | The parsers. A row that breaks a rule of a core type gives an `UnmappedRow` finding | The row: an `UnmappedRow` finding, and `dropped_rows`, reason `UnmappedRow` |
| 4. Row content, one filing | The parse states. A `sub` row or a cover fact that breaks a rule, an instance that is not XML | The filing: a rejected filing |
| 4. Row content, the unit | The Notes reader. Two `sub` rows with one `adsh` | Bad unit |
| 4. Row content, references | The Notes reader. A `num` or `txt` row with no `sub` row | The row: `dropped_rows`, reason `NoSubRow` |

The instance path has no layers 2 and 3. The daily index of the day is the one table it reads, and
extract checked it when it stored it. A daily index that does not parse is a bad unit.

## Rejected Filings

A filing is rejected when its filing machine returns an error
([ADR 0042](../../../docs/adr/0042-rejected-filing-and-unit-threshold.md)).

- The unit goes on without the filing. The filing writes no row in any dataset.
- `dropped_rows` of `as_is_facts` counts every source row of the filing with the reason
  `RejectedFiling`, and `dropped_rows` of `filings` counts its `sub` row or its instance. So check
  3 of the contract, "Row counts", still holds.
- The task logs one `filing_rejected` event per filing, as `warn`, with the unit key, the filing,
  and the error text. `rejected_filings` of `task_summary` counts them.
- **The unit fails if more than 5% of its selected filings are rejected and at least 3 are, or
  if every selected filing is rejected.** The writer checks this after the last filing, before
  rule 4 of a write. The floor of 3 keeps one bad filing from failing a day of 10 filings. The
  second clause fails a day of 2 filings that a broken parser rejects in full.
- A failure of this kind is a bad unit in the failure table of the job design.

In the code, the writer loop of the task runner hands each `Rejected` outcome to
`TransformUnitWriter::reject_filing`, which adds its counts to `dropped_rows`.
`TransformUnitWriter::finish` checks the threshold before it writes the last parts, and returns
`UnitWriteError::TooManyRejectedFilings`. The writer loop also calls the `RejectionHook` of the unit
work with the unit key and the filing, as the filing arrives. A library does not log, so the
binary passes a hook that logs `filing_rejected` and counts the filing. So the log names each
rejected filing of a unit that fails, too.

| Failure | Example | Result |
| ------- | ------- | ------ |
| Transient | A raw store read times out | The unit fails, in the reader. The machine does no I/O, so a transient error never rejects a filing |
| Bad unit | Layer 2 or 3 fails, a stored file has another SHA-256 than its metadata | The unit fails, in the reader |
| Rejected filing | A `sub` row with a broken `fye`, an instance that is not XML | The filing leaves the unit |
| Too many rejected filings | A parser change rejects most 10-Q filings | The unit fails, in the writer |
| Bug, with a panic | An index out of range | The process ends |

A rejected filing stays out of silver until its unit is written again: by new raw bytes, or by a
new `transform_version` after a parser fix. Rule 2 of a write skips the unit otherwise.

## Where Resolve and the Checks Sit

| Step | Where | Source |
| ---- | ----- | ------ |
| `resolve(cik, period_end)` | Load, as its first step. Silver keeps the entity as filed, `sec` and the CIK | The accepted findings of the entity resolution SPIKE: the load step reads the table of dated CIK ranges |
| The data checks: identity, coverage, facts, segments | Load, as its last step, and on a schedule | The accepted findings of the data expectations SPIKE: "The checks gate publishing, not persisting" |
| The roll-up and sum checks of `xbrl` | The series step | [`silver_writer_and_jobs.md`](silver_writer_and_jobs.md), "Per Entity" |
| Validation layers 2 to 4 | The transform, see [Validation Layers](#validation-layers) | This document |

The filing step runs no data check. A failed data check stops a load, never a silver write, as
"Fixed Inputs" of the contract says.

## Handover to Silver and Gold

- The as-is facts of each filing go to `as_is_facts`, and its `Filing` to `filings`. These two
  datasets are the fact store of the as-is fact model.
- Gold loads from silver
  ([ADR 0001, Amendment 1](../../../docs/adr/0001-mvp-database.md#amendment-1-load-reads-silver)).
  The load design sets the tables and the write rule.
- A replay of a rule of standardize filing runs the whole filing step again from the raw store.
  Parse costs little: the largest Notes file takes 45.6 s to split, parse, map, and write, and an
  instance takes at most 101 ms to parse (measured). So the MVP has no state that loads as-is
  facts from silver. A later design adds it if a replay of standardize filing alone becomes
  frequent.
- A Notes file that the SEC corrects has a new SHA-256. So rule 2 of a write finds a new
  `input_digest`, and the task writes a new unit.

## Company Facts and the Old Transform

The `companyfacts` JSON is a cross-check only, because it drops every value with a dimension
([ADR 0036](../../../docs/adr/0036-no-company-concept-or-frames-parser.md)). So it is no source of
silver.

- The existing transform, `ParseCompanyFacts` and `CreateFinancialStatements` behind `stream_etl`,
  maps the `companyfacts` JSON into statements. It stays as it is until the cross-check has a
  design, and gets no new state.
- The three planned tickets that store the `companyfacts` document and read it back into that
  transform end without code. The filing step reads the raw store through the unit readers above.
- The cross-check compares silver with the `companyfacts` values of a sample of companies. It is a
  check over silver, so the check design of the runner and the format owns it. It keeps 10-K and
  10-Q, as today.

## Implementation Tickets

Each ticket fits one PR under 400 reviewable lines (estimate). The list gives the order.

1. FEATURE: the Notes table reader: open the archive with the checks of layer 2, and a
   TSV reader with the quote rule and the checks of layer 3.
2. FEATURE: the stream split of the Notes reader: the maps of `sub`, `dim`, and `tag`, the form
   selection, the merge of `num` and `txt` by `adsh`, `NotesFilingInput`, and the stop on the first
   row out of order.
3. FEATURE: the bucket split of the Notes reader: K, the passes, the count of filings, and the
   restart message to the writer.
4. FEATURE: the filing day reader and `InstanceFilingInput`.
5. FEATURE: `ParseNotesFiling`, `ParseInstanceFiling`, `FilingContext`, and their errors.
6. FEATURE: `StandardizeFiling` and the transitions from both parse states.
7. FEATURE: `BuildFilingRows`, `run_filing`, and `FilingOutcome`.
8. FEATURE: rejected filings in the runner and the writer: the `dropped_rows` reasons, the
   threshold of the unit, and `filing_rejected`.

The end-to-end test from a raw filing to the silver datasets exists as its own ticket and follows
ticket 8.

## After This Design

Proposed for the project, in this order:

1. **Milestone "Transformation Done"** gets the eight tickets above, next to the tickets of the job
   design. Silver holds the as-is facts and the candidates of every unit when both sets are done.
2. **A design of the standardized layer for the MVP:** a thin first version with the 12 SFAC 6
   roll-ups and the screener values. It reads `candidates` and fills `standardized_facts` through
   the series step.
3. **A milestone "Load Done"** after it: the gold tables, `resolve`, the load-time checks, and the
   ledger of loaded units.

## Open Points

- **IFRS.** A filer in IFRS gets as-is facts but no candidates until an IFRS plug-in exists.
- **The share of 5% and the floor of 3** rest on no measurement of rejected filings. The
  prototype findings report no rejected filing for 167 instances and the Notes files `2024q1`,
  `2012q4`, and `2026_10`.
  The first full backfill measures the share, and ADR 0042 names the event that reopens it.
