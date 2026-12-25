//! # `raw_to_silver` Integration Tests
//!
//! Stores the 10-Q `0001628280-26-068246` in a filesystem raw store in both sources: as a Notes
//! file and as an instance with its daily index and `submissions` file. Then runs the plan step and
//! each task of `transform-notes`, `transform-daily`, and `series`, as the binaries do, and reads
//! silver back through `unit_manifests`. After each task of a transform job, the tests read whether
//! the control store holds the done object of its unit.
//!
//! The pipeline runs twice on the same raw store. The second run must change no current unit and
//! no current value ("Replays" and "Series Deltas" in `sec/design/pipeline/silver_layer.md`).
//!
//! Both runs happen once per process, so under nextest once per test. Each test checks one dataset
//! of the rows they wrote.
//! Where both tests cover the same facts, the expected values match
//! `xbrl/tests/it/dedup_real_filing.rs`.
//!
//! ## External Dependencies
//!
//! None. Every store lives in a temp directory.

use std::fs;
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::Path;
use std::sync::LazyLock;

use jiff::civil::date;
use jiff::{SignedDuration, Timestamp};
use pretty_assertions::{assert_eq, assert_ne};
use storage::implementations::repository::filesystem::{FilesystemRepository, IngestionMode, Read};
use storage::implementations::repository::lease::FilesystemLeaseRepository;
use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
use storage::{JobKind, LeaseDeletion};
use tempfile::TempDir;
use uuid::Uuid;
use xbrl::core::candidate::CandidateValue;
use xbrl::core::elements::IncomeStatementConcept;
use xbrl::core::fact::{FactKey, FactValue};
use xbrl::tests::fixtures::data::instance::INSTANCE_DOCUMENT;
use xbrl::us_gaap::UsGaap;

use sec::datasets::implementations::UnitKind;
use sec::datasets::{
    ArrowRow, AsIsFactRow, CandidateRow, FilingRow, FilingTemplateRow, FindingRow, FindingStep,
    RowFilter, RunColumns, SourceKind, StandardizedFactRow, TaskAttempt, UnitManifestRow,
    current_units, read_rows, series_units,
};
use sec::implementations::filing_machine::RejectedFiling;
use sec::implementations::states::extract::store_daily_index::daily_index_key;
use sec::implementations::states::extract::store_notes_archive::notes_key;
use sec::jobs::plan::{LeaseTerms, is_unit_done};
use sec::jobs::series::{SeriesTaskSpec, plan_series, run_series_job_task};
use sec::jobs::transform::{
    FilingDayStores, FilingDayUnitWork, Listing, NotesUnitWork, RawStoreListing, RawStoreReaders,
    RejectionHook, TaskOutcome, TaskSpec, UnitFailure, UnitOutcome, UnitWork, plan_transform,
    run_task,
};
use sec::shared::accession_number::AccessionNumber;
use sec::shared::cik::Cik;
use sec::shared::filing_context::{FilingContext, RegistryHandle};
use sec::shared::filing_documents_ref::instance_key;
use sec::shared::filing_ref::FilingRef;
use sec::shared::form::{Form, ParsedForm};
use sec::shared::notes_period::NotesPeriod;
use sec::shared::raw_document::RawDocument;
use sec::shared::raw_source::{
    RawDailyIndex, RawNotesArchive, RawSource, RawSubmissions, RawXbrlInstance,
};
use sec::shared::series_task::SeriesTaskContext;
use sec::shared::stored_submissions::submissions_key;
use sec::shared::transform_version::TRANSFORM_VERSION;
use sec::tests::fixtures::sample_notes_archive::{NotesZipBuilder, fixture_filing_members};
use sec::tests::fixtures::sample_raw_store::{
    store_raw_document, store_raw_file, store_raw_file_in_mode,
};

/// The JSON daily index of the filed date, with the fixture filing as its only entry.
const DAILY_INDEX: &str = r#"[
{"cik":"2082247","companyName":"FEDEX FREIGHT HOLDING COMPANY, INC.","formType":"10-Q","dateFiled":"20261029","fileName":"edgar/data/2082247/0001628280-26-068246.txt"}
]"#;

/// The `submissions` file of the filer.
const SUBMISSIONS: &[u8] = br#"{"cik":"2082247","sic":"4513"}"#;

/// The start time of every task. A constant start time gives the expected rows a known `loaded_at`.
const LOADED_AT: Timestamp = Timestamp::UNIX_EPOCH;

/// The snapshot after the first and after the second run.
static SILVER: LazyLock<(Snapshot, Snapshot)> = LazyLock::new(|| {
    tokio::runtime::Runtime::new()
        .expect("Given a fresh test process, the creation of a runtime should always succeed")
        .block_on(run_twice())
});

/// The rows of one dataset, per source.
#[derive(Debug, Clone, PartialEq)]
struct BySource<R> {
    notes: Vec<R>,
    instance: Vec<R>,
}

/// What silver holds after one run, and one line per task of its transform jobs.
#[derive(Debug, Clone, PartialEq)]
struct Snapshot {
    filings: BySource<FilingRow>,
    as_is_facts: BySource<AsIsFactRow>,
    candidates: BySource<CandidateRow>,
    filing_templates: BySource<FilingTemplateRow>,
    findings: BySource<FindingRow>,
    standardized_facts: Vec<StandardizedFactRow>,
    series_findings: Vec<FindingRow>,
    /// The current units of the unit datasets, then the series units that a read takes.
    units: Vec<UnitManifestRow>,
    /// The path of each Parquet file below the folders of the datasets.
    parts: Vec<String>,
    /// One line per task of the transform jobs, as [`task_line`] gives it.
    tasks: Vec<String>,
}

/// Stores the fixture filing, runs the pipeline twice, and returns what silver holds after each
/// run.
async fn run_twice() -> (Snapshot, Snapshot) {
    let raw = temp_dir();
    store_fixture_filing(raw.path()).await;
    let datasets = temp_dir();
    let control = temp_dir();
    let stores = Stores {
        raw: raw.path(),
        datasets: WriteOnceFilesystemRepository::new(datasets.path()),
        control: WriteOnceFilesystemRepository::new(control.path()),
        leases: FilesystemLeaseRepository::new(control.path()),
    };
    let tasks = stores.run(1).await;
    let first = snapshot(&stores.datasets, datasets.path(), tasks).await;
    let tasks = stores.run(2).await;
    let second = snapshot(&stores.datasets, datasets.path(), tasks).await;
    (first, second)
}

/// Stores the Notes file, the daily index, the instance, and the `submissions` file of the fixture
/// filing under `root`.
async fn store_fixture_filing(root: &Path) {
    let notes = NotesZipBuilder::with_members(fixture_filing_members()).build();
    let period =
        NotesPeriod::new("2026q4").expect("Given a valid Notes period, parsing should succeed");
    let backfill = IngestionMode::Backfill;
    store_raw_file_in_mode::<RawNotesArchive>(root, notes_key(period), &notes, backfill).await;
    let filed = date(2026, 10, 29);
    store_raw_file::<RawDailyIndex>(root, daily_index_key(filed), DAILY_INDEX.as_bytes()).await;
    let cik = Cik::new("2082247").expect("Given a valid CIK, parsing should always succeed");
    let accession = AccessionNumber::new("0001628280-26-068246")
        .expect("Given a valid accession number, parsing should always succeed");
    let form = ParsedForm::new(Form::TenQ, false);
    let filing = FilingRef::new(cik.clone(), accession, form, filed);
    let instance = INSTANCE_DOCUMENT.as_bytes();
    store_raw_file::<RawXbrlInstance>(root, instance_key(&filing), instance).await;
    store_raw_document::<RawSubmissions>(root, submissions_key(&cik), SUBMISSIONS).await;
}

/// The raw store, the datasets, the plans, and the leases of the runs.
struct Stores<'r> {
    raw: &'r Path,
    datasets: WriteOnceFilesystemRepository,
    control: WriteOnceFilesystemRepository,
    leases: FilesystemLeaseRepository,
}

impl Stores<'_> {
    /// Runs `transform-notes`, `transform-daily`, and `series`. Each job of run `run` has its own
    /// execution, and each series task has its own, as in production. Returns one line per task of
    /// the transform jobs.
    async fn run(&self, run: u128) -> Vec<String> {
        let notes_store = raw_reader::<RawNotesArchive>(self.raw);
        let notes = NotesUnitWork {
            raw_store: &notes_store,
            datasets: &self.datasets,
            context: filing_context(execution(run, 1)),
            task_index: 0,
            attempt: attempt(),
            workers: NonZeroUsize::MIN,
            on_rejected: RejectionHook(&ignore_rejected),
        };
        let mut tasks = self
            .transform("transform-notes", Listing::NotesFiles, None, &notes)
            .await;
        let daily = FilingDayUnitWork {
            stores: FilingDayStores {
                daily_indexes: raw_reader(self.raw),
                instances: raw_reader(self.raw),
                labels: raw_reader(self.raw),
                calculations: raw_reader(self.raw),
                submissions: raw_reader(self.raw),
            },
            datasets: &self.datasets,
            context: filing_context(execution(run, 2)),
            ingestion_mode: IngestionMode::Backfill,
            task_index: 0,
            attempt: attempt(),
            workers: NonZeroUsize::MIN,
            on_rejected: RejectionHook(&ignore_rejected),
        };
        tasks.extend(
            self.transform(
                "transform-daily",
                Listing::AllFilings,
                Some(IngestionMode::Backfill),
                &daily,
            )
            .await,
        );
        self.series(run).await;
        tasks
    }

    /// Runs the plan step of the transform job `kind` with `ingestion_mode`, and each task of its
    /// plan with `work`. Then deletes the lease, as the workflow does after the worker step. Returns
    /// one line per task.
    async fn transform<W>(
        &self,
        kind: &str,
        listing: Listing,
        ingestion_mode: Option<IngestionMode>,
        work: &W,
    ) -> Vec<String>
    where
        W: UnitWork,
        W::Error: UnitFailure + std::fmt::Debug,
    {
        let kind = job_kind(kind);
        let source = RawStoreListing::new(RawStoreReaders::filesystem(self.raw), listing);
        let written = plan_transform(
            &source,
            &self.leases,
            &self.control,
            &kind,
            terms(),
            ingestion_mode,
            None,
        )
        .await
        .expect("Given no held lease, the plan step should always succeed")
        .expect("Given a raw store with the fixture filing, the plan should hold a unit");
        let mut tasks = Vec::new();
        for task_index in 0..written.plan.units.len() {
            let spec = TaskSpec {
                kind: kind.clone(),
                plan_id: written.plan_id,
                task_index,
                task_timeout: task_timeout(),
            };
            let outcome = run_task(&self.leases, &self.control, work, &spec)
                .await
                .expect("Given a held lease and a stored filing, the task should always succeed");
            let unit_key = &written.plan.units[task_index].unit_key;
            let done = is_unit_done(&self.control, &kind, written.plan_id, unit_key)
                .await
                .expect("Given a readable control store, the read should always succeed");
            tasks.push(task_line(&kind, &outcome, done));
        }
        self.leases
            .delete(&kind, written.generation)
            .await
            .expect("Given the generation of the held lease, the delete should always succeed");
        tasks
    }

    /// Runs the plan step of the series job of run `run` and each task of its plan. Then deletes the
    /// lease.
    async fn series(&self, run: u128) {
        let kind = job_kind("series");
        let written = plan_series(
            &self.control,
            &self.datasets,
            &self.leases,
            &kind,
            terms(),
            false,
        )
        .await
        .expect("Given no held lease, the series plan step should always succeed");
        for task_index in 0..written.plan.run_tasks {
            let spec = SeriesTaskSpec {
                kind: kind.clone(),
                plan_id: written.plan.plan_id,
                task_index,
                task_timeout: task_timeout(),
            };
            let context = SeriesTaskContext {
                data: self.datasets.clone(),
                run: RunColumns {
                    transform_version: TRANSFORM_VERSION,
                    execution_id: series_execution(run, task_index),
                    loaded_at: LOADED_AT,
                },
                attempt: 0,
                workers: NonZeroUsize::MIN,
                required: UsGaap::new().required_concepts(),
                registry: RegistryHandle::us_gaap(),
            };
            run_series_job_task(&self.leases, &self.control, &spec, context)
                .await
                .expect("Given a held lease and a written plan, the task should always succeed");
        }
        self.leases
            .delete(&kind, written.generation)
            .await
            .expect("Given the generation of the held lease, the delete should always succeed");
    }
}

/// Reads what the datasets under `root` hold, and keeps the lines of the transform tasks.
async fn snapshot(
    datasets: &WriteOnceFilesystemRepository,
    root: &Path,
    tasks: Vec<String>,
) -> Snapshot {
    let mut units = Vec::new();
    let filings = by_source(datasets, &mut units).await;
    let as_is_facts = by_source(datasets, &mut units).await;
    let candidates = by_source(datasets, &mut units).await;
    let filing_templates = by_source(datasets, &mut units).await;
    let findings = by_source(datasets, &mut units).await;
    let standardized_facts = series_rows(datasets, &mut units).await;
    let series_findings = series_rows(datasets, &mut units).await;
    let mut parts = Vec::new();
    parquet_files(root, root, &mut parts);
    parts.retain(|path| !path.starts_with(UnitManifestRow::DATASET));
    parts.sort();
    Snapshot {
        filings,
        as_is_facts,
        candidates,
        filing_templates,
        findings,
        standardized_facts,
        series_findings,
        units,
        parts,
        tasks,
    }
}

/// Returns the job kind, the unit key, how the task ended (`written`, `skipped`, or
/// `already_recorded`), and whether the control store holds the done object of the unit. For
/// example `transform-daily 2026-10-29 written done=true`.
fn task_line(kind: &JobKind, outcome: &TaskOutcome, done: bool) -> String {
    let (unit_key, end) = match outcome {
        TaskOutcome::Finished {
            unit_key,
            outcome: UnitOutcome::Written { .. },
        } => (unit_key, "written"),
        TaskOutcome::Finished {
            unit_key,
            outcome: UnitOutcome::Skipped,
        } => (unit_key, "skipped"),
        TaskOutcome::AlreadyRecorded { unit_key } => (unit_key, "already_recorded"),
    };
    format!("{kind} {unit_key} {end} done={done}")
}

/// Returns the rows of the current units of the dataset of `R`, per source, and adds the units to
/// `units`.
async fn by_source<R: ArrowRow>(
    datasets: &WriteOnceFilesystemRepository,
    units: &mut Vec<UnitManifestRow>,
) -> BySource<R> {
    let notes = current_rows(datasets, SourceKind::Notes, units).await;
    let instance = current_rows(datasets, SourceKind::Instance, units).await;
    BySource { notes, instance }
}

/// Returns the rows of the current units of the dataset of `R` and `source`, and adds the units
/// to `units`.
async fn current_rows<R: ArrowRow>(
    datasets: &WriteOnceFilesystemRepository,
    source: SourceKind,
    units: &mut Vec<UnitManifestRow>,
) -> Vec<R> {
    let current = current_units(datasets, R::DATASET, Some(source))
        .await
        .expect("Given list files on disk, the read of the units should always succeed");
    let mut rows = Vec::new();
    for unit in current.into_values() {
        rows.extend(read::<R>(datasets, &unit).await);
        units.push(unit);
    }
    rows
}

/// Returns the rows of the series units of the dataset of `R` that a read of the current values
/// takes, and adds the units to `units`.
async fn series_rows<R: ArrowRow>(
    datasets: &WriteOnceFilesystemRepository,
    units: &mut Vec<UnitManifestRow>,
) -> Vec<R> {
    let series = series_units(datasets, R::DATASET)
        .await
        .expect("Given list files on disk, the read of the units should always succeed");
    let mut rows = Vec::new();
    for unit in series {
        rows.extend(read::<R>(datasets, &unit).await);
        units.push(unit);
    }
    rows
}

async fn read<R: ArrowRow>(
    datasets: &WriteOnceFilesystemRepository,
    unit: &UnitManifestRow,
) -> Vec<R> {
    read_rows(datasets, unit, &RowFilter::All)
        .await
        .expect("Given a unit of a list file, the read of its parts should always succeed")
}

/// Adds the path of each Parquet file below `folder`, relative to `root`, to `paths`.
fn parquet_files(root: &Path, folder: &Path, paths: &mut Vec<String>) {
    let entries = fs::read_dir(folder).expect("Given a folder on disk, the listing should succeed");
    for entry in entries {
        let path = entry
            .expect("Given a folder on disk, each entry should be readable")
            .path();
        if path.is_dir() {
            parquet_files(root, &path, paths);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "parquet")
        {
            let relative = path
                .strip_prefix(root)
                .expect("Given a path below the root, the prefix should always strip");
            paths.push(relative.to_string_lossy().into_owned());
        }
    }
}

/// Returns the dataset, the source, the unit kind, the unit key, the row count, and the number of
/// files of a unit, as one line.
fn unit_line(unit: &UnitManifestRow) -> String {
    let source = unit.source.map_or("-", SourceKind::as_str);
    let (kind, key, rows) = (unit.unit_kind.as_str(), &unit.unit_key, unit.row_count);
    format!(
        "{} {source} {kind} {key} rows={rows} files={}",
        unit.dataset,
        unit.files.len()
    )
}

/// Returns the step, the kind, the change, and the periods of a finding, as one line.
fn finding_line(row: &FindingRow) -> String {
    let change = match row.step {
        FindingStep::Filing => "-",
        FindingStep::Series { change, .. } => change.as_str(),
    };
    let periods: Vec<String> = row
        .periods
        .iter()
        .map(|period| format!("{} {}q", period.period_end, period.quarters))
        .collect();
    let (step, kind) = (row.step.as_str(), row.kind);
    format!("{step} {kind} {change} {}", periods.join(", "))
}

/// Returns a numeric value as its digits, and any other value in its debug form.
fn value_text(value: &FactValue) -> String {
    match value {
        FactValue::Numeric(number) => number.to_string(),
        other => format!("{other:?}"),
    }
}

/// Returns the filing, the concept, the end, the quarters, and the copy rank of each input.
fn inputs_text(inputs: &[FactKey]) -> String {
    let texts: Vec<String> = inputs
        .iter()
        .map(|key| {
            let (filing, concept, end) = (&key.filing, &key.concept, key.period_end);
            format!(
                "{filing} {concept} {end} {}q rank {}",
                key.quarters, key.copy_rank
            )
        })
        .collect();
    texts.join(", ")
}

/// Returns the execution of job `job` in run `run`, for example `…0012` for job 2 of run 1.
const fn execution(run: u128, job: u128) -> Uuid {
    Uuid::from_u128(run << 4 | job)
}

/// Returns the execution of series task `task_index` in run `run`, for example `…130017` for task 23
/// of run 1.
const fn series_execution(run: u128, task_index: u16) -> Uuid {
    Uuid::from_u128((run << 4 | 3) << 16 | task_index as u128)
}

/// A hook that ignores each rejected filing.
const fn ignore_rejected(_unit_key: &str, _rejected: &RejectedFiling) {}

fn temp_dir() -> TempDir {
    TempDir::new().expect("Given a writable system temp directory, the creation should succeed")
}

fn raw_reader<S: RawSource>(root: &Path) -> FilesystemRepository<Read, RawDocument<S>> {
    FilesystemRepository::builder()
        .reader()
        .document_type::<RawDocument<S>>()
        .root(root)
        .build()
}

fn filing_context(execution_id: Uuid) -> FilingContext {
    FilingContext {
        registry: RegistryHandle::us_gaap(),
        transform_version: TRANSFORM_VERSION,
        execution_id,
        loaded_at: LOADED_AT,
    }
}

fn job_kind(kind: &str) -> JobKind {
    JobKind::new(kind).expect("Given a valid hardcoded job kind, the creation should succeed")
}

const fn attempt() -> TaskAttempt {
    TaskAttempt {
        number: 0,
        is_bucket_split: false,
    }
}

const fn task_timeout() -> SignedDuration {
    SignedDuration::from_mins(30)
}

const fn terms() -> LeaseTerms {
    LeaseTerms {
        parallel_tasks: NonZeroUsize::MIN,
        task_timeout: task_timeout(),
        attempts_per_task: NonZeroU32::MIN,
    }
}

#[test]
fn should_write_one_filing_row_per_source_for_the_fixture_filing() {
    let (first, _) = &*SILVER;
    let filings = &first.filings;

    // Each source writes the fiscal year end as the filing gives it.
    let expected_result = vec![
        "notes form=10-Q filed=2026-10-29 fiscal_year_end=1231",
        "instance form=10-Q filed=2026-10-29 fiscal_year_end=--12-31",
    ];

    let result: Vec<String> = filings
        .notes
        .iter()
        .chain(&filings.instance)
        .map(|row| {
            let filing = &row.filing;
            let fiscal_year_end = filing.company.fiscal_year_end.as_ref();
            let fiscal_year_end = fiscal_year_end.map_or_else(String::new, ToString::to_string);
            let (source, form, filed) = (row.provenance.source_kind, &filing.form, filing.filed);
            format!("{source} form={form} filed={filed} fiscal_year_end={fiscal_year_end}")
        })
        .collect();

    assert_eq!(result, expected_result);
}

#[test]
fn should_write_613_as_is_facts_per_source_for_the_fixture_filing() {
    let (first, _) = &*SILVER;
    let as_is_facts = &first.as_is_facts;

    let expected_result = (613, 613);

    let result = (as_is_facts.notes.len(), as_is_facts.instance.len());

    assert_eq!(result, expected_result);
}

#[test]
fn should_write_each_field_of_the_3_month_revenue_of_2026_for_the_instance_source() {
    let (first, _) = &*SILVER;

    // The instance path gives no accepted time. A read copies it from the Notes filing.
    let expected_result = vec![
        "filing: sec:0001628280-26-068246",
        "filed: 2026-10-29",
        "accepted: None",
        "entity: 0002082247",
        "period: 2026-07-01 to 2026-09-30",
        "concept: us-gaap:RevenueFromContractWithCustomerExcludingAssessedTax",
        "taxonomy_version: Some(TaxonomyVersion(\"us-gaap/2026\"))",
        "unit: USD",
        "value: 2442000000",
        "decimals: Some(Finite(-6))",
        "copy_rank: 0",
        "footnotes: 0",
        "source_key: sec/filings/CIK0002082247/0001628280-26-068246/instance.xml",
        "source_sha256: 016cb233bef42aed2a8ad574aeb797de7cde78fb89695ae076c15eb2c3f8cab6",
        "ingestion_mode: incremental",
        "run: 38 00000000-0000-0000-0000-000000000012 1970-01-01T00:00:00Z",
    ];

    let row = first
        .as_is_facts
        .instance
        .iter()
        .find(|row| {
            row.fact.concept.local_name() == "RevenueFromContractWithCustomerExcludingAssessedTax"
                && row.fact.context.period.to_string() == "2026-07-01 to 2026-09-30"
                && row.fact.context.dimensions.is_empty()
        })
        .expect("Given the instance of the fixture filing, it should report the revenue of Q3");
    let (fact, provenance, run) = (&row.fact, &row.provenance, &row.provenance.run);
    let unit = fact
        .unit
        .as_ref()
        .map_or_else(String::new, ToString::to_string);
    let result = vec![
        format!("filing: {}", fact.source.filing),
        format!("filed: {}", fact.source.filed),
        format!("accepted: {:?}", fact.source.accepted),
        format!("entity: {}", fact.context.entity.id()),
        format!("period: {}", fact.context.period),
        format!("concept: {}", fact.concept),
        format!("taxonomy_version: {:?}", fact.taxonomy_version),
        format!("unit: {unit}"),
        format!("value: {}", value_text(&fact.value)),
        format!("decimals: {:?}", fact.decimals),
        format!("copy_rank: {}", fact.copy_rank),
        format!("footnotes: {}", fact.footnotes.len()),
        format!("source_key: {}", provenance.source_key),
        format!("source_sha256: {}", provenance.source_sha256),
        format!("ingestion_mode: {}", provenance.ingestion_mode),
        format!(
            "run: {} {} {}",
            run.transform_version, run.execution_id, run.loaded_at
        ),
    ];

    assert_eq!(result, expected_result);
}

#[test]
fn should_write_the_candidates_and_none_blocked_per_source_for_the_fixture_filing() {
    let (first, _) = &*SILVER;
    let candidates = &first.candidates;
    let blocked = |rows: &[CandidateRow]| {
        let is_blocked = |row: &&CandidateRow| row.candidate.value == CandidateValue::Blocked;
        rows.iter().filter(is_blocked).count()
    };

    let expected_result = ((151, 0), (151, 0));

    let result = (
        (candidates.notes.len(), blocked(&candidates.notes)),
        (candidates.instance.len(), blocked(&candidates.instance)),
    );

    assert_eq!(result, expected_result);
}

#[test]
fn should_write_no_conflict_and_one_mixed_starts_finding_per_year_for_the_fixture_filing() {
    let (first, _) = &*SILVER;
    let findings = &first.findings;

    // The filing has no conflict, so neither step writes a `Conflict` row. The series step finds
    // the parts of the operating cash flow of each year to start on different days.
    let expected_result = vec![
        "series MixedStarts new 2025-09-30 1q",
        "series MixedStarts new 2026-09-30 1q",
    ];

    let result: Vec<String> = findings
        .notes
        .iter()
        .chain(&findings.instance)
        .chain(&first.series_findings)
        .map(finding_line)
        .collect();

    assert_eq!(result, expected_result);
}

#[test]
fn should_write_the_standardized_facts_for_the_fixture_filing() {
    let (first, _) = &*SILVER;

    let expected_result = 155;

    let result = first.standardized_facts.len();

    assert_eq!(result, expected_result);
}

#[test]
fn should_write_each_field_of_the_3_month_revenue_of_2026_for_the_standardized_facts() {
    let (first, _) = &*SILVER;

    // The value matches the revenue of Q3 2026 in `xbrl/tests/it/dedup_real_filing.rs`. The series
    // keeps the instance unit of the filing, so the input is the instance fact.
    let expected_result = vec![
        "entity: 0002082247",
        "concept: Revenue",
        "period: 2026-07-01 to 2026-09-30",
        "unit: USD",
        "dimensions: 0",
        "value: 2442000000",
        "confidence: Synonym",
        "rule: us-gaap/part/revenue@2",
        "release_id: us-gaap/2026",
        concat!(
            "inputs: sec:0001628280-26-068246 ",
            "us-gaap:RevenueFromContractWithCustomerExcludingAssessedTax 2026-09-30 1q rank 0",
        ),
        "restated: false",
        "scope: None",
        "change: New",
        "run: 38 00000000-0000-0000-0000-000000130017 1970-01-01T00:00:00Z",
    ];

    let row = first
        .standardized_facts
        .iter()
        .find(|row| {
            row.fact.concept == IncomeStatementConcept::Revenue.element()
                && row.fact.period.to_string() == "2026-07-01 to 2026-09-30"
                && row.fact.scope.is_none()
        })
        .expect("Given the fixture filing, the series should hold the revenue of Q3 2026");
    let (fact, run) = (&row.fact, &row.run);
    let result = vec![
        format!("entity: {}", fact.entity.id()),
        format!("concept: {}", fact.concept),
        format!("period: {}", fact.period),
        format!("unit: {}", fact.unit),
        format!("dimensions: {}", fact.dimensions.iter().count()),
        format!("value: {}", fact.value),
        format!("confidence: {}", fact.confidence),
        format!("rule: {}", fact.rule),
        format!("release_id: {}", fact.release.id),
        format!("inputs: {}", inputs_text(&fact.inputs)),
        format!("restated: {}", fact.restated),
        format!("scope: {:?}", fact.scope),
        format!("change: {:?}", row.change),
        format!(
            "run: {} {} {}",
            run.transform_version, run.execution_id, run.loaded_at
        ),
    ];

    assert_eq!(result, expected_result);
}

#[test]
fn should_assign_the_same_template_in_both_sources_for_the_fixture_filing() {
    let (first, _) = &*SILVER;
    let line = |row: &FilingTemplateRow| {
        let assignment = &row.assignment;
        format!(
            "{} {} {}",
            assignment.template.as_str(),
            assignment.rule,
            assignment.reason
        )
    };

    let expected_result = BySource {
        notes: vec!["industrial us-gaap/template/classified@1 AssetsCurrent reported".to_owned()],
        instance: vec![
            "industrial us-gaap/template/classified@1 AssetsCurrent reported".to_owned(),
        ],
    };

    let result = BySource {
        notes: first.filing_templates.notes.iter().map(line).collect(),
        instance: first.filing_templates.instance.iter().map(line).collect(),
    };

    assert_eq!(result, expected_result);
}

#[test]
fn should_list_each_unit_with_rows_in_the_unit_manifests_for_the_fixture_filing() {
    let (first, _) = &*SILVER;

    // The base run has 64 tasks, one per entity bucket. Only the task of the bucket of the filer
    // writes rows.
    let expected_result = vec![
        "filings notes notes_file 2026q4 rows=1 files=1",
        "filings instance filing_day 2026-10-29 rows=1 files=1",
        "as_is_facts notes notes_file 2026q4 rows=613 files=1",
        "as_is_facts instance filing_day 2026-10-29 rows=613 files=1",
        "candidates notes notes_file 2026q4 rows=151 files=1",
        "candidates instance filing_day 2026-10-29 rows=151 files=1",
        "filing_templates notes notes_file 2026q4 rows=1 files=1",
        "filing_templates instance filing_day 2026-10-29 rows=1 files=1",
        "standardized_facts - series_base base-t23 rows=155 files=1",
        "findings - series_base base-t23 rows=2 files=1",
    ];

    let result: Vec<String> = first
        .units
        .iter()
        .filter(|unit| unit.row_count > 0)
        .map(unit_line)
        .collect();

    assert_eq!(result, expected_result);
}

#[test]
fn should_write_exactly_the_parquet_files_that_the_unit_manifests_list_for_the_fixture_filing() {
    let (first, _) = &*SILVER;
    let mut listed: Vec<&String> = first
        .units
        .iter()
        .flat_map(|unit| &unit.files)
        .map(|file| &file.path)
        .collect();
    listed.sort();

    // After the first run, each unit is current or a series unit that a read takes, so the files
    // on disk are the files that the units list.
    let expected_result = listed;

    let result: Vec<&String> = first.parts.iter().collect();

    assert_eq!(result, expected_result);
}

#[test]
fn should_keep_the_units_of_the_first_run_current_when_the_transform_runs_again() {
    let (first, second) = &*SILVER;
    // Only a unit of the transform has a source.
    let is_transform = |unit: &&UnitManifestRow| unit.source.is_some();

    // The first run is the reference: a replay must leave its units current.
    let expected_result: Vec<&UnitManifestRow> = first.units.iter().filter(is_transform).collect();

    let result: Vec<&UnitManifestRow> = second.units.iter().filter(is_transform).collect();

    assert_eq!(result, expected_result);
}

#[test]
fn should_write_one_empty_delta_unit_per_task_when_the_series_runs_again() {
    let (_, second) = &*SILVER;

    // The run has no changed entity, so it plans one task. The unit key holds the plan time, so
    // the line leaves it out.
    let expected_result = vec![
        "standardized_facts run_tasks=Some(1) rows=0 files=0",
        "findings run_tasks=Some(1) rows=0 files=0",
    ];

    let result: Vec<String> = second
        .units
        .iter()
        .filter(|unit| unit.unit_kind == UnitKind::SeriesDelta)
        .map(|unit| {
            let (dataset, tasks, rows) = (&unit.dataset, unit.run_tasks, unit.row_count);
            format!(
                "{dataset} run_tasks={tasks:?} rows={rows} files={}",
                unit.files.len()
            )
        })
        .collect();

    assert_eq!(result, expected_result);
}

#[test]
fn should_read_the_current_values_of_the_first_run_when_the_series_runs_again() {
    let (first, second) = &*SILVER;

    // The first run is the reference: a run with no changed entity must leave its values current.
    let expected_result = (&first.standardized_facts, &first.series_findings);

    let result = (&second.standardized_facts, &second.series_findings);

    assert_eq!(result, expected_result);
}

#[test]
fn should_store_the_done_object_of_each_written_unit_when_its_task_ends() {
    let (first, _) = &*SILVER;

    let expected_result = vec![
        "transform-notes 2026q4 written done=true",
        "transform-daily 2026-10-29 written done=true",
    ];

    let result = &first.tasks;

    assert_eq!(result, &expected_result);
}

#[test]
fn should_store_the_done_object_of_each_skipped_unit_when_the_transform_runs_again() {
    let (_, second) = &*SILVER;

    // The second run has a new plan, so each task runs its unit again, and rule 2 skips it.
    let expected_result = vec![
        "transform-notes 2026q4 skipped done=true",
        "transform-daily 2026-10-29 skipped done=true",
    ];

    let result = &second.tasks;

    assert_eq!(result, &expected_result);
}

#[test]
fn should_give_each_series_task_its_own_execution_when_the_task_index_is_above_255() {
    let run = 1;
    let first_task = 0;
    let task_after_first_byte = 256;

    let expected_result = series_execution(run, first_task);

    let result = series_execution(run, task_after_first_byte);

    assert_ne!(result, expected_result);
}
