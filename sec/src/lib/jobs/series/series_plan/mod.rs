//! # Series Plan
//!
//! Provides [`SeriesPlan`], the plan of one series run, [`InputUnit`], one unit that the run
//! reads, [`PlannedEntity`], one entity that the run computes, and [`InvalidSeriesPlan`], the error
//! when the JSON of a plan holds another count of unit keys than of tasks.
//!
//! The plan step stores the plan as JSON under `plans/series/<plan id>.json`, through
//! [`write_plan`](crate::jobs::plan::write_plan). Every task of the run reads the plan, and no
//! task reads `unit_manifests`. So every task of a run reads the same units.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use xbrl::core::filing::EntityId;

use crate::datasets::implementations::{UnitFile, UnitKind};
use crate::datasets::series_plan::SeriesMode;
use crate::datasets::{SourceKind, UnitManifestRow};
use crate::shared::entity_bucket::entity_bucket;
use crate::shared::plan_id::PlanId;

/// The plan of one series run.
///
/// The JSON form has one key per field, with the field name, in the order of the fields. A decode
/// fails with [`InvalidSeriesPlan`] if `unit_keys` does not hold `run_tasks` keys.
///
/// The workflow that starts the worker step reads `run_tasks` from the first KiB of the JSON, so
/// `run_tasks` stays after the three short fields `plan_id`, `computed_at`, and `mode`, and before
/// `unit_keys`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SeriesPlanFields")]
pub struct SeriesPlan {
    /// The ID of the run. It names the time of `computed_at`.
    pub plan_id: PlanId,
    /// The start time of the run, to the millisecond. Every task writes it into its rows and units.
    pub computed_at: Timestamp,
    /// Whether the run computes every entity or the entities of a delta.
    pub mode: SeriesMode,
    /// The task count of the worker step.
    pub run_tasks: u16,
    /// The unit key of each task: task `t` writes the units with the key at index `t`. Holds
    /// `run_tasks` keys.
    pub unit_keys: Vec<String>,
    /// The version of the binary that wrote the plan.
    pub transform_version: u32,
    /// The current `candidates`, `filings`, `filing_templates`, and `findings` units, and the units
    /// of the current series rows.
    pub inputs: Vec<InputUnit>,
    /// The entities that the run computes.
    pub entities: Vec<PlannedEntity>,
}

/// The fields of the JSON of a [`SeriesPlan`], before the check of the count of unit keys.
#[derive(Deserialize)]
struct SeriesPlanFields {
    plan_id: PlanId,
    computed_at: Timestamp,
    mode: SeriesMode,
    run_tasks: u16,
    unit_keys: Vec<String>,
    transform_version: u32,
    inputs: Vec<InputUnit>,
    entities: Vec<PlannedEntity>,
}

impl TryFrom<SeriesPlanFields> for SeriesPlan {
    type Error = InvalidSeriesPlan;

    fn try_from(fields: SeriesPlanFields) -> Result<Self, Self::Error> {
        if fields.unit_keys.len() != usize::from(fields.run_tasks) {
            return Err(InvalidSeriesPlan {
                unit_keys: fields.unit_keys.len(),
                run_tasks: fields.run_tasks,
            });
        }
        Ok(Self {
            plan_id: fields.plan_id,
            computed_at: fields.computed_at,
            mode: fields.mode,
            run_tasks: fields.run_tasks,
            unit_keys: fields.unit_keys,
            transform_version: fields.transform_version,
            inputs: fields.inputs,
            entities: fields.entities,
        })
    }
}

/// Error when the JSON of a plan holds another count of unit keys than of tasks.
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[error("[InvalidSeriesPlan] Count of unit keys {unit_keys} differs from task count {run_tasks}")]
pub struct InvalidSeriesPlan {
    /// The count of unit keys of the plan.
    pub unit_keys: usize,
    /// The task count of the plan.
    pub run_tasks: u16,
}

/// One unit that a series run reads: the fields of its `unit_manifests` row that a read of its
/// rows needs.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct InputUnit {
    /// The dataset of the unit, for example `candidates`.
    pub dataset: String,
    /// The source of the unit. `None` for a series unit.
    pub source: Option<SourceKind>,
    /// The kind of the unit.
    pub unit_kind: UnitKind,
    /// The key of the unit, for example `2024q1`.
    pub unit_key: String,
    /// The schema version of the files of the unit.
    pub schema_version: u16,
    /// The Parquet files of the unit, in the order of their part number.
    pub files: Vec<UnitFile>,
}

impl From<&UnitManifestRow> for InputUnit {
    fn from(unit: &UnitManifestRow) -> Self {
        Self {
            dataset: unit.dataset.clone(),
            source: unit.source,
            unit_kind: unit.unit_kind,
            unit_key: unit.unit_key.clone(),
            schema_version: unit.schema_version,
            files: unit.files.clone(),
        }
    }
}

/// One entity that a series run computes, with its bucket.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlannedEntity {
    /// The scheme of the entity, for example `http://www.sec.gov/CIK`.
    pub entity_scheme: String,
    /// The ID of the entity within its scheme, for example `0000320193`.
    pub entity_id: String,
    /// The bucket of the entity, which decides the task that computes it.
    pub entity_bucket: u8,
}

impl From<&EntityId> for PlannedEntity {
    fn from(entity: &EntityId) -> Self {
        Self {
            entity_scheme: entity.scheme().to_owned(),
            entity_id: entity.id().to_owned(),
            entity_bucket: entity_bucket(entity),
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use storage::shared::Crc32c;

    use super::*;
    use crate::datasets::unit_reader::fixtures::{notes_unit, time};

    const COMPUTED_AT: &str = "2026-11-29T11:02:08.713Z";

    fn candidates_unit() -> InputUnit {
        InputUnit {
            dataset: "candidates".to_owned(),
            source: Some(SourceKind::Notes),
            unit_kind: UnitKind::NotesFile,
            unit_key: "2024q1".to_owned(),
            schema_version: 1,
            files: vec![UnitFile {
                path: "candidates/part-0.parquet".to_owned(),
                bytes: 9,
                crc32c: Crc32c::of(b"123456789"),
                row_count: 2,
            }],
        }
    }

    fn base_plan() -> SeriesPlan {
        let computed_at = time(COMPUTED_AT);
        SeriesPlan {
            plan_id: PlanId::at(computed_at),
            computed_at,
            mode: SeriesMode::Base,
            run_tasks: 2,
            unit_keys: vec!["base-t0".to_owned(), "base-t1".to_owned()],
            transform_version: 1,
            inputs: vec![candidates_unit()],
            entities: vec![PlannedEntity {
                entity_scheme: "http://www.sec.gov/CIK".to_owned(),
                entity_id: "0002082247".to_owned(),
                entity_bucket: 23,
            }],
        }
    }

    #[test]
    fn should_print_one_key_per_field_when_encoding_the_plan_as_json() {
        let plan = base_plan();

        let expected_result = concat!(
            r#"{"plan_id":"2026-11-29T110208.713Z","computed_at":"2026-11-29T11:02:08.713Z","#,
            r#""mode":"base","run_tasks":2,"unit_keys":["base-t0","base-t1"],"transform_version":1,"#,
            r#""inputs":[{"dataset":"candidates","source":"notes","unit_kind":"notes_file","#,
            r#""unit_key":"2024q1","schema_version":1,"files":[{"path":"candidates/part-0.parquet","#,
            r#""bytes":9,"crc32c":"4waSgw==","row_count":2}]}],"#,
            r#""entities":[{"entity_scheme":"http://www.sec.gov/CIK","entity_id":"0002082247","#,
            r#""entity_bucket":23}]}"#,
        );

        let result = serde_json::to_string(&plan).expect(
            "Given a plan of texts, numbers, and times, the encoding should always succeed",
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_same_plan_when_decoding_its_json() {
        let json = serde_json::to_vec(&base_plan()).expect(
            "Given a plan of texts, numbers, and times, the encoding should always succeed",
        );

        let expected_result = base_plan();

        let result: SeriesPlan = serde_json::from_slice(&json)
            .expect("Given the JSON of a plan, the decoding should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_the_json_when_the_plan_holds_fewer_unit_keys_than_tasks() {
        let mut fields = serde_json::to_value(base_plan()).expect(
            "Given a plan of texts, numbers, and times, the encoding should always succeed",
        );
        fields["unit_keys"] = serde_json::json!(["base-t0"]);

        let expected_result =
            Err("[InvalidSeriesPlan] Count of unit keys 1 differs from task count 2".to_owned());

        let result =
            serde_json::from_value::<SeriesPlan>(fields).map_err(|error| error.to_string());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_fields_that_a_read_needs_when_taking_a_manifest_row() {
        let row = UnitManifestRow {
            dataset: "candidates".to_owned(),
            files: candidates_unit().files,
            ..notes_unit("2024q1", 1)
        };

        let expected_result = candidates_unit();

        let result = InputUnit::from(&row);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_bucket_of_the_entity_when_taking_an_entity_id() {
        let entity = EntityId::new("http://www.sec.gov/CIK", "0002082247").expect(
            "Given a hardcoded scheme and ID, the creation of an entity ID should always succeed",
        );

        // `entity_bucket` gives 23 for this entity: its XXH3-64 hash 2481830158971776855 mod 64.
        let expected_result = PlannedEntity {
            entity_scheme: "http://www.sec.gov/CIK".to_owned(),
            entity_id: "0002082247".to_owned(),
            entity_bucket: 23,
        };

        let result = PlannedEntity::from(&entity);

        assert_eq!(result, expected_result);
    }
}
