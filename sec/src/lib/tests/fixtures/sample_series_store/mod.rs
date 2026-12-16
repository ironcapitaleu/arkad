//! # Sample Series Store
//!
//! Provides [`write_series_history`], which writes a data store and a control store in which a
//! series run counts, with the [`SeriesHistory`] of earlier runs.

use std::sync::Arc;

use arrow::array::{RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use bytes::Bytes;
use jiff::Timestamp;
use parquet::arrow::ArrowWriter;
use storage::implementations::repository::filesystem::{DocumentKey, IngestionMode};
use storage::implementations::repository::write_once::{Blob, WriteOnceFilesystemRepository};
use storage::shared::{Crc32c, Sha256Digest};
use storage::{JobKind, WriteRepository};
use uuid::Uuid;

use crate::datasets::implementations::{UnitFile, UnitInput, UnitKind};
use crate::datasets::series_plan::SeriesMode;
use crate::datasets::{
    ArrowRow, CandidateRow, SourceKind, StandardizedFactRow, TaskAttempt, TaskLocation,
    UnitManifestRow, WrittenUnit, write_task_manifest,
};
use crate::jobs::plan::{PlanId, write_plan};
use crate::jobs::series::{InputUnit, SeriesPlan};
use crate::shared::transform_version::TRANSFORM_VERSION;

/// The `computed_at` of the series run that counts.
pub const COUNTED_AT: &str = "2026-11-02T00:00:00Z";

/// The `computed_at` of each older series unit.
const OLDER_AT: &str = "2026-11-01T00:00:00Z";

/// The scheme of the entities of the `candidates` units.
const CIK: &str = "http://www.sec.gov/CIK";

/// The units that [`write_series_history`] writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeriesHistory {
    /// The `candidates` units of the source Notes, each with one part.
    pub candidates_units: u32,
    /// The entities of each `candidates` unit. Every unit holds the same entities, as the Notes
    /// files of many quarters hold the same companies.
    pub entities_per_unit: u32,
    /// The older `series_delta` units of `standardized_facts`, each in its own list file.
    pub older_series_units: u32,
    /// The parts that each older series unit names in its `inputs`, as a series task names every
    /// part that it read.
    pub inputs_per_unit: u32,
}

/// Writes the units of `history` to `data`, and a `series_base` run of one task at
/// [`COUNTED_AT`]. Writes the plan of that run to `control` under the job kind `kind`.
///
/// The run counts, and its plan names every `candidates` unit. So a plan step that runs next plans
/// a delta run with no entity. No series unit has files.
///
/// # Panics
///
/// Panics if a store rejects a write.
pub async fn write_series_history<C>(
    data: &WriteOnceFilesystemRepository,
    control: &C,
    kind: &JobKind,
    history: SeriesHistory,
) where
    C: WriteRepository<Record = Blob>,
{
    let mut execution = 0;
    let mut candidates = Vec::new();
    for unit in 0..history.candidates_units {
        let row = candidates_row(data, unit, history.entities_per_unit).await;
        execution += 1;
        write_list_file(data, execution, row.clone()).await;
        candidates.push(row);
    }
    for unit in 0..history.older_series_units {
        let inputs = (0..history.inputs_per_unit)
            .map(|index| input(unit, index))
            .collect();
        let key = format!("2026-11-01T000000.000Z-u{unit}");
        let older = series_row(UnitKind::SeriesDelta, &key, OLDER_AT, inputs);
        execution += 1;
        write_list_file(data, execution, older).await;
    }
    let counted = series_row(UnitKind::SeriesBase, "base-t0", COUNTED_AT, Vec::new());
    write_list_file(data, execution + 1, counted).await;

    let plan_id = PlanId::at(time(COUNTED_AT));
    let plan = SeriesPlan {
        plan_id,
        computed_at: time(COUNTED_AT),
        mode: SeriesMode::Base,
        run_tasks: 1,
        unit_keys: vec!["base-t0".to_owned()],
        transform_version: TRANSFORM_VERSION,
        inputs: candidates.iter().map(InputUnit::from).collect(),
        entities: Vec::new(),
    };
    write_plan(control, kind, plan_id, &plan)
        .await
        .expect("Given an empty control store, the write of the plan should always succeed");
}

/// Stores the part of the `candidates` unit `unit`, and returns the row of the unit.
async fn candidates_row(
    data: &WriteOnceFilesystemRepository,
    unit: u32,
    entities: u32,
) -> UnitManifestRow {
    let unit_key = format!("q{unit:04}");
    let path = format!("candidates/source=notes/unit_key={unit_key}/part-0.parquet");
    let bytes = entity_part(entities);
    let file = UnitFile {
        path: path.clone(),
        bytes: bytes.len() as u64,
        crc32c: Crc32c::of(&bytes),
        row_count: u64::from(entities),
    };
    let key = DocumentKey::new(&path)
        .expect("Given a relative path of ASCII letters and digits, the key should always build");
    data.persist(Blob::new(key, bytes))
        .await
        .expect("Given a new path in the store, the write should always succeed");
    UnitManifestRow {
        dataset: CandidateRow::DATASET.to_owned(),
        source: Some(SourceKind::Notes),
        unit_kind: UnitKind::NotesFile,
        computed_at: None,
        run_tasks: None,
        files: vec![file],
        row_count: u64::from(entities),
        ..series_row(UnitKind::NotesFile, &unit_key, OLDER_AT, Vec::new())
    }
}

/// Returns a Parquet file with the columns `entity_scheme` and `entity_id`, one row per entity.
fn entity_part(entities: u32) -> Bytes {
    let schema = Arc::new(Schema::new(vec![
        Field::new("entity_scheme", DataType::Utf8, false),
        Field::new("entity_id", DataType::Utf8, false),
    ]));
    let ids: Vec<String> = (0..entities).map(|id| format!("{id:010}")).collect();
    let rows = ids.len();
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![
            Arc::new(StringArray::from(vec![CIK; rows])),
            Arc::new(StringArray::from(ids)),
        ],
    )
    .expect("Given one array per field of the schema, the batch should always build");
    let mut writer = ArrowWriter::try_new(Vec::new(), schema, None)
        .expect("Given a schema, the writer should always build");
    writer
        .write(&batch)
        .expect("Given a batch of the schema, the write should always succeed");
    Bytes::from(
        writer
            .into_inner()
            .expect("Given a written batch, the file should always close"),
    )
}

/// Returns the row of a series unit of one task of `standardized_facts`.
fn series_row(
    unit_kind: UnitKind,
    unit_key: &str,
    computed_at: &str,
    inputs: Vec<UnitInput>,
) -> UnitManifestRow {
    UnitManifestRow {
        dataset: StandardizedFactRow::DATASET.to_owned(),
        schema_version: 1,
        source: None,
        unit_kind,
        unit_key: unit_key.to_owned(),
        input_digest: Sha256Digest::of(unit_key),
        inputs,
        transform_version: TRANSFORM_VERSION,
        files: Vec::new(),
        row_count: 0,
        source_rows: Vec::new(),
        split: None,
        dropped_rows: Vec::new(),
        content_digest: Sha256Digest::of(""),
        computed_at: Some(time(computed_at)),
        run_tasks: Some(1),
        execution_id: Uuid::nil(),
        ingestion_mode: IngestionMode::Incremental,
        // The list file sets the time of the write.
        written_at: Timestamp::UNIX_EPOCH,
    }
}

/// Returns an input of a series unit: a `candidates` part with a path as long as a real one.
fn input(unit: u32, index: u32) -> UnitInput {
    let key = format!(
        "candidates/source=notes/unit_key=2019q2/0f1ce1b3d1b0af4a-v6/{unit:08}-{index:08}/part-0.parquet"
    );
    UnitInput {
        sha256: Sha256Digest::of(&key),
        key,
        requested_url: None,
        produced_at: None,
    }
}

/// Writes the row in the list file of the execution `execution`.
async fn write_list_file(
    data: &WriteOnceFilesystemRepository,
    execution: u128,
    row: UnitManifestRow,
) {
    let attempt = TaskAttempt {
        number: 0,
        is_bucket_split: false,
    };
    let task = TaskLocation {
        execution_id: Uuid::from_u128(execution),
        task_index: 0,
        attempt,
    };
    let unit = WrittenUnit {
        row: UnitManifestRow {
            execution_id: task.execution_id,
            ..row
        },
        current_written_at: None,
        attempt,
    };
    write_task_manifest(data, &task, vec![unit], time(COUNTED_AT))
        .await
        .expect("Given a new task location, the list file should always be new");
}

/// Returns the time of an RFC 3339 text.
fn time(text: &str) -> Timestamp {
    text.parse()
        .expect("Given a valid RFC 3339 text, the time should always parse")
}
