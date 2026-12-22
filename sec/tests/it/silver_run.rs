//! # `silver_run` Integration Tests
//!
//! Stores the Notes file of the 10-Q `0001628280-26-068246` in a filesystem raw store. Then runs the
//! binaries `transform` and `series` as the workflow `leased-job` runs them: one process for the
//! plan step, one process per task of the worker step, all tasks at once, and a delete of the lease
//! with its generation at the end of each job. The jobs run twice on the same stores.
//!
//! Each test compares the events that the binaries log with the events that a run must log. The
//! tests on a local disk give the datasets and the control store as paths. The tests against a GCS
//! emulator give them as `gs://` locations, and expect the same events.
//!
//! ## External Dependencies
//!
//! The tests against a GCS emulator are ignored by default. They need an emulator at the base URL in
//! `ARKAD_GCS_STORAGE_URL` that honors `ifGenerationMatch` on an upload, such as `fake-gcs-server`
//! 1.56.1. `cargo test -p sec --test it -- silver_run:: --ignored` runs them.

use std::env;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::LazyLock;

use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use storage::implementations::repository::filesystem::IngestionMode;
use storage::implementations::repository::lease::FilesystemLeaseRepository;
use storage::{JobKind, LeaseDeletion, LeaseGeneration};
use tempfile::TempDir;
use uuid::Uuid;

use sec::implementations::states::extract::store_notes_archive::notes_key;
use sec::shared::notes_period::NotesPeriod;
use sec::shared::raw_source::RawNotesArchive;
use sec::tests::fixtures::sample_notes_archive::{NotesZipBuilder, fixture_filing_members};
use sec::tests::fixtures::sample_raw_store::store_raw_file_in_mode;

/// The variable that holds the base URL of the GCS emulator.
const STORAGE_URL_VARIABLE: &str = "ARKAD_GCS_STORAGE_URL";

/// The events of the first and of the second run on a local disk.
static DISK_RUNS: LazyLock<(Vec<String>, Vec<String>)> = LazyLock::new(|| {
    runtime().block_on(async {
        let raw = raw_store().await;
        let datasets = temp_dir();
        let control = temp_dir();
        let stores = RunStores {
            raw: raw.path(),
            datasets: datasets.path().display().to_string(),
            control: control.path().display().to_string(),
            leases: Leases::Disk(FilesystemLeaseRepository::new(control.path())),
        };
        (stores.run().await, stores.run().await)
    })
});

/// The events of the first and of the second run against the GCS emulator.
static EMULATOR_RUNS: LazyLock<(Vec<String>, Vec<String>)> = LazyLock::new(|| {
    runtime().block_on(async {
        let storage_url = env::var(STORAGE_URL_VARIABLE)
            .expect("Given a test that runs only against an emulator, the variable is set");
        let raw = raw_store().await;
        let emulator = Emulator::new(storage_url);
        let datasets = emulator.create_bucket().await;
        let control = emulator.create_bucket().await;
        let stores = RunStores {
            raw: raw.path(),
            datasets: format!("gs://{datasets}"),
            control: format!("gs://{control}"),
            leases: Leases::Emulator {
                emulator,
                bucket: control,
            },
        };
        (stores.run().await, stores.run().await)
    })
});

/// The events of a first run on empty datasets.
fn first_run_events() -> Vec<String> {
    vec![
        "transform_plan_written units=1".to_owned(),
        r#"unit_written unit_key=2026q4 rows_written={"as_is_facts":613,"candidates":109,"filing_templates":1,"filings":1,"findings":0,"member_labels":0}"#.to_owned(),
        "series_plan_written mode=base run_tasks=64 entities=1".to_owned(),
        "series_task_finished tasks=64 entities=1 fact_rows=113 finding_rows=2 skipped_units=0"
            .to_owned(),
    ]
}

/// The events of a second run with an unchanged raw store.
fn second_run_events() -> Vec<String> {
    vec![
        "transform_plan_written units=1".to_owned(),
        "unit_skipped unit_key=2026q4 reason=inputs_unchanged".to_owned(),
        "series_plan_written mode=delta run_tasks=1 entities=0".to_owned(),
        "series_task_finished tasks=1 entities=0 fact_rows=0 finding_rows=0 skipped_units=0"
            .to_owned(),
    ]
}

/// The locations of the stores of a run, and the leases that the test deletes as the workflow does.
struct RunStores<'a> {
    raw: &'a Path,
    datasets: String,
    control: String,
    leases: Leases,
}

impl RunStores<'_> {
    /// Runs `transform-notes`, then `series`, and returns one line per plan and per job of tasks.
    async fn run(&self) -> Vec<String> {
        let transform = Binary {
            name: "transform",
            path: env!("CARGO_BIN_EXE_transform"),
            job: Some(("ARKAD_JOB_KIND", "transform-notes")),
            task_count_key: "units",
        };
        let series = Binary {
            name: "series",
            path: env!("CARGO_BIN_EXE_series"),
            job: None,
            task_count_key: "run_tasks",
        };
        let mut lines = self.job(&transform).await;
        lines.extend(self.job(&series).await);
        lines
    }

    /// Runs the plan step of `binary`, then every task of its worker step at once, then deletes the
    /// lease with the generation of the plan.
    async fn job(&self, binary: &Binary) -> Vec<String> {
        let plan = ending_event(
            binary,
            &self.command(binary, &[("ARKAD_JOB_STEP", "plan")]).output(),
        );
        let context = &plan["context"];
        let plan_id = context["plan_id"]
            .as_str()
            .expect("Given a written plan, its event names it");
        let task_count = context[binary.task_count_key]
            .as_u64()
            .expect("Given a written plan, its event holds the number of tasks");
        let task_count_text = task_count.to_string();
        // Every task starts before the first wait, so the tasks run at once, as on Cloud Run.
        let mut tasks: Vec<Child> = Vec::new();
        for task_index in 0..task_count {
            let task_index = task_index.to_string();
            let work = [
                ("ARKAD_JOB_STEP", "work"),
                ("ARKAD_PLAN", plan_id),
                ("CLOUD_RUN_TASK_INDEX", task_index.as_str()),
                ("CLOUD_RUN_TASK_COUNT", task_count_text.as_str()),
                ("CLOUD_RUN_TASK_ATTEMPT", "0"),
            ];
            let task = self
                .command(binary, &work)
                .stdout(Stdio::piped())
                .spawn()
                .expect("Given a binary that Cargo built for the tests, it should always start");
            tasks.push(task);
        }
        // Every task ends before the first check, so no task outlives a failed one.
        let outputs: Vec<_> = tasks.into_iter().map(Child::wait_with_output).collect();
        let task_events: Vec<Value> = outputs
            .iter()
            .map(|output| ending_event(binary, output))
            .collect();
        let kind = context["job_kind"]
            .as_str()
            .expect("Given a written plan, its event names the job");
        let generation = context["lease_generation"]
            .as_u64()
            .expect("Given a written plan, its event holds the generation of the lease");
        self.leases.delete(kind, generation).await;
        let mut lines = vec![plan_line(&plan)];
        lines.extend(task_lines(&task_events));
        lines
    }

    /// Returns the command of one step of `binary` with the locations of the stores.
    fn command(&self, binary: &Binary, step: &[(&str, &str)]) -> Command {
        let mut command = Command::new(binary.path);
        command
            .env_clear()
            .env("ARKAD_STORAGE_ROOT", self.raw)
            .env("ARKAD_DATASET_ROOT", &self.datasets)
            .env("ARKAD_CONTROL_ROOT", &self.control)
            .envs(binary.job)
            .envs(step.iter().copied());
        if let Leases::Emulator { emulator, .. } = &self.leases {
            command.env(STORAGE_URL_VARIABLE, &emulator.storage_url);
        }
        command
    }
}

/// A binary of a job, and how the test reads its plan.
struct Binary {
    name: &'static str,
    /// The path of the binary that Cargo built for the integration tests.
    path: &'static str,
    /// The variable that names the job, for a binary that runs more than one job.
    job: Option<(&'static str, &'static str)>,
    /// The key of the plan event that holds the number of tasks.
    task_count_key: &'static str,
}

/// The leases of the control store.
enum Leases {
    Disk(FilesystemLeaseRepository),
    Emulator { emulator: Emulator, bucket: String },
}

impl Leases {
    /// Deletes the lease of the job kind `kind` if its generation is `generation`.
    async fn delete(&self, kind: &str, generation: u64) {
        match self {
            Self::Disk(leases) => {
                let kind = JobKind::new(kind).expect("Given a logged job kind, it should parse");
                leases
                    .delete(&kind, LeaseGeneration(generation))
                    .await
                    .expect("Given the generation of the plan, the delete should always succeed");
            }
            Self::Emulator { emulator, bucket } => {
                emulator.delete_lease(bucket, kind, generation).await;
            }
        }
    }
}

/// The GCS emulator, reached through its JSON API as the workflow reaches GCS.
struct Emulator {
    storage_url: String,
    http: reqwest::Client,
}

impl Emulator {
    fn new(storage_url: String) -> Self {
        let http = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("Given no TLS setting, the HTTP client should always build");
        Self { storage_url, http }
    }

    /// Creates a bucket with a new name, and returns the name.
    async fn create_bucket(&self) -> String {
        let name = format!("silver-run-{}", Uuid::new_v4().simple());
        let url = format!("{}/storage/v1/b", self.storage_url);
        self.http
            .post(url)
            .json(&json!({ "name": name }))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .expect("Given a running emulator, the creation of a new bucket should always succeed");
        name
    }

    /// Deletes `leases/<kind>` of the bucket if its generation is `generation`, as `leased-job`
    /// does.
    async fn delete_lease(&self, bucket: &str, kind: &str, generation: u64) {
        let url = format!(
            "{}/storage/v1/b/{bucket}/o/leases%2F{kind}?ifGenerationMatch={generation}",
            self.storage_url
        );
        self.http
            .delete(url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .expect("Given the generation of the plan, the delete should always succeed");
    }
}

/// Returns the event that ends a step: the last event that names a plan, a unit, or a series task.
fn ending_event(binary: &Binary, output: &std::io::Result<Output>) -> Value {
    let output = output
        .as_ref()
        .expect("Given a binary that Cargo built for the tests, it should always run");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{} failed:\n{stdout}", binary.name);
    stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .rfind(|event| ENDING_EVENTS.contains(&event["event"].as_str().unwrap_or_default()))
        .unwrap_or_else(|| panic!("{} logged no ending event:\n{stdout}", binary.name))
}

/// The events that end a step of `transform` or `series`.
const ENDING_EVENTS: [&str; 5] = [
    "transform_plan_written",
    "series_plan_written",
    "unit_written",
    "unit_skipped",
    "series_task_finished",
];

/// Returns the line of a plan event: the name, and the size of the plan.
fn plan_line(plan: &Value) -> String {
    let context = &plan["context"];
    match plan["event"].as_str() {
        Some("series_plan_written") => format!(
            "series_plan_written mode={} run_tasks={} entities={}",
            text(&context["mode"]),
            context["run_tasks"],
            context["entities"]
        ),
        _ => format!("{} units={}", text(&plan["event"]), context["units"]),
    }
}

/// Returns the lines of the tasks of a job. A transform task gives one line per unit. The tasks of a
/// series job give one line with the sum of their counts, because most of its tasks hold no entity.
fn task_lines(events: &[Value]) -> Vec<String> {
    let is_series = events
        .iter()
        .any(|event| event["event"] == "series_task_finished");
    if !is_series {
        return events.iter().map(unit_line).collect();
    }
    let sum = |key: &str| -> u64 {
        events
            .iter()
            .map(|event| event["context"][key].as_u64().unwrap_or_default())
            .sum()
    };
    vec![format!(
        "series_task_finished tasks={} entities={} fact_rows={} finding_rows={} skipped_units={}",
        events.len(),
        sum("entities"),
        sum("fact_rows"),
        sum("finding_rows"),
        sum("skipped_units")
    )]
}

/// Returns the line of a unit event: the name, the unit key, and the rows or the reason.
fn unit_line(event: &Value) -> String {
    let context = &event["context"];
    let outcome = context.get("rows_written").map_or_else(
        || format!("reason={}", text(&context["reason"])),
        |rows| format!("rows_written={rows}"),
    );
    format!(
        "{} unit_key={} {outcome}",
        text(&event["event"]),
        text(&context["unit_key"])
    )
}

/// Returns the text of a JSON string, or an empty text.
fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// Returns a raw store that holds the Notes file of the fixture filing.
async fn raw_store() -> TempDir {
    let raw = temp_dir();
    let notes = NotesZipBuilder::with_members(fixture_filing_members()).build();
    let period =
        NotesPeriod::new("2026q4").expect("Given a valid Notes period, parsing should succeed");
    let backfill = IngestionMode::Backfill;
    store_raw_file_in_mode::<RawNotesArchive>(raw.path(), notes_key(period), &notes, backfill)
        .await;
    raw
}

fn temp_dir() -> TempDir {
    TempDir::new().expect("Given a writable temp folder, the creation should always succeed")
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Runtime::new()
        .expect("Given a fresh test process, the creation of a runtime should always succeed")
}

#[test]
fn should_write_the_units_of_the_notes_file_when_the_jobs_run_on_disk() {
    let expected_result = first_run_events();

    let result = DISK_RUNS.0.clone();

    assert_eq!(result, expected_result);
}

#[test]
fn should_skip_the_unit_and_plan_a_delta_when_the_jobs_run_again_on_disk() {
    let expected_result = second_run_events();

    let result = DISK_RUNS.1.clone();

    assert_eq!(result, expected_result);
}

#[test]
#[ignore = "Needs a GCS emulator at the base URL in ARKAD_GCS_STORAGE_URL"]
fn should_write_the_units_of_the_notes_file_when_the_jobs_run_against_a_gcs_emulator() {
    let expected_result = first_run_events();

    let result = EMULATOR_RUNS.0.clone();

    assert_eq!(result, expected_result);
}

#[test]
#[ignore = "Needs a GCS emulator at the base URL in ARKAD_GCS_STORAGE_URL"]
fn should_skip_the_unit_and_plan_a_delta_when_the_jobs_run_again_against_a_gcs_emulator() {
    let expected_result = second_run_events();

    let result = EMULATOR_RUNS.1.clone();

    assert_eq!(result, expected_result);
}
