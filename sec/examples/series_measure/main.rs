//! Measures the series job on synthetic silver at production scale.
//!
//! The data copies the candidates and the filing of the Notes fixture filing to many entities and
//! quarterly Notes units. Each step runs in its own process, so its peak resident memory is its
//! own:
//!
//! ```text
//! series_measure generate <root> <entities> <units>
//! series_measure plan <root>
//! series_measure read <root>
//! series_measure task <root>
//! ```
//!
//! `plan` writes a base plan to `<root>/control`. `read` and `task` run task 0 of the latest plan.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;
use std::thread;
use std::time::Instant;

use bigdecimal::BigDecimal;
use jiff::{Timestamp, ToSpan};
use sec::datasets::implementations::UnitKind;
use sec::datasets::{
    CandidateRow, FilingRow, RunColumns, SourceKind, TaskAttempt, TaskLocation, UnitSpec,
    UnitStart, UnitWriter, write_task_manifest,
};
use sec::implementations::series_machine::run_series_task;
use sec::implementations::states::series::read_series_inputs::ReadSeriesInputs;
use sec::implementations::states::transform::parse_notes_filing::ParseNotesFiling;
use sec::implementations::states::transform::standardize_filing::StandardizeFiling;
use sec::jobs::plan::{LeaseTerms, latest_plan_id, read_plan};
use sec::jobs::series::{SeriesPlan, plan_series};
use sec::shared::entity_bucket::entity_bucket;
use sec::shared::filing_context::{FilingContext, RegistryHandle};
use sec::shared::filing_input::NotesFilingInput;
use sec::shared::series_task::{SeriesTask, SeriesTaskContext};
use sec::shared::standardized_filing::StandardizedFiling;
use sec::tests::fixtures::sample_source_document::notes_source;
use sec::traits::state_machine::state::State;
use storage::JobKind;
use storage::implementations::repository::filesystem::IngestionMode;
use storage::implementations::repository::lease::FilesystemLeaseRepository;
use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
use storage::shared::Sha256Digest;
use uuid::Uuid;
use xbrl::core::candidate::CandidateValue;
use xbrl::core::fact::FilingSource;
use xbrl::core::filing::{EntityId, FilingId};
use xbrl::core::period::{Duration, Period};
use xbrl::core::taxonomy::Taxonomy;
use xbrl::core::taxonomy::registry::Registry;
use xbrl::tests::fixtures::data::notes::notes_fixture_rows;
use xbrl::us_gaap::UsGaap;

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    let args: Vec<String> = env::args().collect();
    let root = Path::new(
        args.get(2)
            .expect("Given the usage, the second argument is the root"),
    );
    for folder in ["data", "control"] {
        fs::create_dir_all(root.join(folder)).expect("Given a writable root, the folder is made");
    }
    let data = WriteOnceFilesystemRepository::new(root.join("data"));
    let control = WriteOnceFilesystemRepository::new(root.join("control"));
    let started = Instant::now();
    let summary = match args[1].as_str() {
        "generate" => {
            let number = |index: usize| -> usize {
                args[index]
                    .parse()
                    .expect("Given the usage, the count is a number")
            };
            generate(&data, number(3), number(4)).await
        }
        "plan" => {
            let leases = FilesystemLeaseRepository::new(root.join("control"));
            let written = plan_series(&control, &data, &leases, &series(), terms(), true)
                .await
                .expect("Given generated units, the plan step should succeed");
            format!(
                "entities={} tasks={}",
                written.plan.entities.len(),
                written.plan.run_tasks
            )
        }
        "read" => {
            let task = first_task(&control).await;
            let sizes: BTreeMap<String, u64> = task
                .plan()
                .inputs
                .iter()
                .flat_map(|unit| &unit.files)
                .map(|file| (file.path.clone(), file.bytes))
                .collect();
            let mut read = ReadSeriesInputs::new(task, context(data));
            read.compute_output_data_async()
                .await
                .expect("Given generated units, the read should succeed");
            let inputs = read
                .into_parts()
                .1
                .expect("Given a read, the output is set");
            let rows: usize = inputs
                .entities
                .iter()
                .map(|entity| entity.candidates.len())
                .sum();
            let bytes: u64 = inputs.inputs.iter().map(|input| sizes[&input.key]).sum();
            format!(
                "parts={} bytes={bytes} entities={} candidates={rows}",
                inputs.inputs.len(),
                inputs.entities.len()
            )
        }
        "task" => {
            let written = run_series_task(first_task(&control).await, context(data))
                .await
                .expect("Given generated units, the task should succeed");
            format!(
                "facts={} findings={}",
                written.fact_rows, written.finding_rows
            )
        }
        step => panic!("Given the usage, the step '{step}' is unknown"),
    };
    let elapsed = started.elapsed().as_secs_f64();
    println!(
        "step={} seconds={elapsed:.2} peak_rss_mib={} {summary}",
        args[1],
        peak_rss_mib()
    );
}

/// Writes one `candidates` and one `filings` unit per quarter. Each unit holds one filing per
/// entity, with the candidates of the fixture filing moved back by the quarter.
async fn generate(data: &WriteOnceFilesystemRepository, entities: usize, units: usize) -> String {
    let template = fixture_filing().await;
    let mut candidate_rows = 0;
    for quarter in 0..units {
        let unit_key = format!("q{quarter:03}");
        let execution_id = Uuid::from_u128(quarter as u128 + 1);
        let mut candidates = writer::<CandidateRow>(data, &unit_key, execution_id).await;
        let mut filings = writer::<FilingRow>(data, &unit_key, execution_id).await;
        // A unit has one run, so its rows share one `loaded_at` and one `execution_id`.
        let run = run(execution_id);
        let shift =
            (3 * i64::try_from(quarter).expect("Given a few units, the count fits")).months();
        for number in 0..entities {
            let entity = EntityId::new("cik", format!("{:010}", 1_000_000 + number))
                .expect("Given a ten-digit number, the CIK is valid");
            let id = FilingId::new("sec", format!("{:010}-00-{quarter:06}", 1_000_000 + number))
                .expect("Given an accession of digits, the filing ID is valid");
            let variation = 1_000 * number + quarter;
            let mut filing = template.parsed.filing.clone();
            filing.id = id.clone();
            filing.entity = entity.clone();
            filing.filed = filing
                .filed
                .checked_sub(shift)
                .expect("Given a recent date, it shifts");
            let source = FilingSource {
                filing: id,
                filed: filing.filed,
                accepted: None,
            };
            let rows: Vec<CandidateRow> = template
                .candidates
                .iter()
                .map(|candidate| {
                    let mut candidate = candidate.clone();
                    candidate.entity = entity.clone();
                    candidate.source = source.clone();
                    candidate.period = shifted(&candidate.period, shift);
                    // Each filing gets its own values, so the parts do not compress to one
                    // repeated filing.
                    if let CandidateValue::Reported { value, .. } = &mut candidate.value {
                        *value += BigDecimal::from(
                            u64::try_from(variation)
                                .expect("Given a few entities, the number fits"),
                        );
                    }
                    CandidateRow {
                        entity_bucket: entity_bucket(&entity),
                        candidate,
                        run,
                    }
                })
                .collect();
            candidate_rows += rows.len();
            candidates
                .push_groups(rows)
                .await
                .expect("Given new filings, the push succeeds");
            let filing_row = FilingRow {
                filing,
                sic_source: None,
                provenance: provenance(run),
            };
            filings
                .push_groups(vec![filing_row])
                .await
                .expect("Given new filings, the push succeeds");
        }
        let written = vec![
            candidates
                .finish(Vec::new(), Vec::new())
                .await
                .expect("Given rows, the unit is written"),
            filings
                .finish(Vec::new(), Vec::new())
                .await
                .expect("Given rows, the unit is written"),
        ];
        let task = TaskLocation {
            execution_id,
            task_index: 0,
            attempt: attempt(),
        };
        write_task_manifest(data, &task, written, Timestamp::now())
            .await
            .expect("Given a new execution, the list file is new");
    }
    format!("units={units} entities={entities} candidate_rows={candidate_rows}")
}

/// Returns a writer of the Notes unit of the key in the dataset of `R`.
async fn writer<'s, R>(
    data: &'s WriteOnceFilesystemRepository,
    unit_key: &str,
    execution_id: Uuid,
) -> UnitWriter<'s, R, WriteOnceFilesystemRepository>
where
    R: sec::datasets::ArrowRow + sec::datasets::PartOrder + sec::shared::row_digest::DigestRow,
{
    let spec = UnitSpec {
        source: Some(SourceKind::Notes),
        unit_kind: UnitKind::NotesFile,
        unit_key: unit_key.to_owned(),
        inputs: Vec::new(),
        transform_version: 1,
        split: None,
        computed_at: None,
        run_tasks: None,
        execution_id,
        attempt: attempt(),
        ingestion_mode: IngestionMode::Backfill,
    };
    match UnitWriter::start(data, spec)
        .await
        .expect("Given a store on disk, the start succeeds")
    {
        UnitStart::Write(writer) => writer,
        UnitStart::Skipped(_) => panic!("Given an empty root, no unit is skipped"),
    }
}

/// Returns the period moved back by the span.
fn shifted(period: &Period, shift: jiff::Span) -> Period {
    let back = |date: jiff::civil::Date| {
        date.checked_sub(shift)
            .expect("Given a recent date, it shifts")
    };
    match period {
        Period::Instant { end } => Period::Instant { end: back(*end) },
        Period::Duration(duration) => Period::Duration(
            Duration::from_dates(back(duration.start()), back(duration.end()))
                .expect("Given a valid duration moved back, the duration stays valid"),
        ),
        other => *other,
    }
}

/// Returns the Notes fixture filing after the parse and the standardize filing step.
async fn fixture_filing() -> StandardizedFiling {
    let input = NotesFilingInput {
        rows: notes_fixture_rows(),
        source: notes_source(),
    };
    let plugin: &'static dyn Taxonomy = Box::leak(Box::new(UsGaap::new()));
    let registry = Registry::new(vec![plugin]).expect("Given one plug-in, the registry builds");
    let context = FilingContext {
        registry: RegistryHandle::new(Box::leak(Box::new(registry))),
        transform_version: 1,
        execution_id: Uuid::nil(),
        loaded_at: Timestamp::UNIX_EPOCH,
    };
    let mut parse = ParseNotesFiling::new(input, context);
    parse
        .compute_output_data_async()
        .await
        .expect("Given the fixture filing, the parse succeeds");
    let mut standardize = StandardizeFiling::try_from(parse).expect("Given a parse, it moves on");
    standardize
        .compute_output_data_async()
        .await
        .expect("Given a parse, it standardizes");
    standardize
        .into_parts()
        .1
        .expect("Given a computed state, the output is set")
}

/// Returns task 0 of the latest plan.
async fn first_task(control: &WriteOnceFilesystemRepository) -> SeriesTask {
    let plan_id = latest_plan_id(control, &series())
        .await
        .expect("Given a control store on disk, the listing succeeds")
        .expect("Given a run of `plan` first, a plan is stored");
    let plan: SeriesPlan = read_plan(control, &series(), plan_id)
        .await
        .expect("Given a stored plan, the read succeeds")
        .expect("Given the latest plan ID, the plan is stored");
    SeriesTask::new(plan, 0).expect("Given a plan of at least one task, task 0 exists")
}

fn context(
    data: WriteOnceFilesystemRepository,
) -> SeriesTaskContext<WriteOnceFilesystemRepository> {
    SeriesTaskContext {
        data,
        run: run(Uuid::new_v4()),
        attempt: 0,
        workers: thread::available_parallelism().unwrap_or(NonZeroUsize::MIN),
        required: UsGaap::new().required_concepts(),
    }
}

fn series() -> JobKind {
    JobKind::new("series").expect("Given a valid hardcoded job kind, the creation succeeds")
}

const fn terms() -> LeaseTerms {
    LeaseTerms {
        parallel_tasks: NonZeroUsize::new(16).expect("Given sixteen, the value is not zero"),
        task_timeout: jiff::SignedDuration::from_mins(30),
        attempts_per_task: std::num::NonZeroU32::new(2).expect("Given two, the value is not zero"),
    }
}

fn run(execution_id: Uuid) -> RunColumns {
    RunColumns {
        transform_version: 1,
        execution_id,
        loaded_at: Timestamp::now(),
    }
}

const fn attempt() -> TaskAttempt {
    TaskAttempt {
        number: 0,
        is_bucket_split: false,
    }
}

fn provenance(run: RunColumns) -> sec::datasets::Provenance {
    sec::datasets::Provenance {
        source_kind: SourceKind::Notes,
        source_key: "sec/notes/synthetic.zip".to_owned(),
        source_sha256: Sha256Digest::of(b"synthetic"),
        ingestion_mode: IngestionMode::Backfill,
        run,
    }
}

/// Returns the peak resident memory of this process in MiB, from `VmHWM`.
fn peak_rss_mib() -> u64 {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            let line = status
                .lines()
                .find(|line| line.starts_with("VmHWM:"))?
                .to_owned();
            line.split_whitespace().nth(1)?.parse::<u64>().ok()
        })
        .map_or(0, |kib| kib / 1024)
}
