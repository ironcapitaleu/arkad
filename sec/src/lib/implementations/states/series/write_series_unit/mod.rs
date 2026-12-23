//! # Write Series Unit State
//!
//! Provides the [`WriteSeriesUnit`] state, which writes the `standardized_facts` and `findings`
//! units of one series task.
//!
//! ## Modules
//!
//! - [`constants`]: State metadata such as [`STATE_NAME`].

use std::fmt;
use std::hash::Hash;

use async_trait::async_trait;
use jiff::Timestamp;
use serde::Serialize;
use serde::ser::{SerializeStruct, Serializer};
use state_maschine::prelude::State as SMState;
use storage::implementations::repository::filesystem::{DocumentKey, IngestionMode, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::{ListRepository, ReadRepository, WriteRepository};

use crate::datasets::implementations::UnitKind;
use crate::datasets::series_plan::SeriesMode;
use crate::datasets::{
    ArrowRow, PartOrder, TaskAttempt, TaskLocation, UnitSnapshot, UnitSpec, UnitStart,
    UnitWriteError, UnitWriter, WrittenUnit, read_unit_snapshot, write_task_manifest,
};
use crate::error::State as StateError;
use crate::error::state_machine::state::FailedSeriesUnitWrite;
use crate::shared::row_digest::DigestRow;
use crate::shared::series_rows::SeriesRows;
use crate::shared::series_task::SeriesTaskContext;
use crate::shared::written_series_task::WrittenSeriesTask;
use crate::traits::state_machine::state::State;

pub mod constants;

pub use constants::STATE_NAME;

/// Writes the `standardized_facts` and `findings` units of one series task, and the list file of
/// the task in `unit_manifests`.
///
/// Both units have the unit key of the task in the plan, the kind `series_base` or `series_delta`
/// of the mode, the `computed_at` and `run_tasks` of the plan, and each part that the task read as
/// an input. The task writes both units also with no changed row, so each task of the run has its
/// units. A base has
/// the ingestion mode `backfill`, a delta `incremental`. A unit that an earlier attempt of the task
/// wrote with the same inputs is skipped, by rule 2 of a write.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WriteSeriesUnit<D> {
    input: SeriesRows,
    context: SeriesTaskContext<D>,
    output: Option<WrittenSeriesTask>,
}

impl<D> WriteSeriesUnit<D> {
    /// Creates a new [`WriteSeriesUnit`] state, with no output computed yet.
    #[must_use]
    pub const fn new(input: SeriesRows, context: SeriesTaskContext<D>) -> Self {
        Self {
            input,
            context,
            output: None,
        }
    }

    /// Consumes the state and returns its input, optional output, and context.
    #[must_use]
    pub fn into_parts(self) -> (SeriesRows, Option<WrittenSeriesTask>, SeriesTaskContext<D>) {
        (self.input, self.output, self.context)
    }
}

impl<D> WriteSeriesUnit<D>
where
    D: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    /// Returns the spec of a unit of the task.
    fn spec(&self) -> UnitSpec {
        let task = &self.input.task;
        let plan = task.plan();
        let (unit_kind, ingestion_mode) = match plan.mode {
            SeriesMode::Base => (UnitKind::SeriesBase, IngestionMode::Backfill),
            SeriesMode::Delta => (UnitKind::SeriesDelta, IngestionMode::Incremental),
        };
        UnitSpec {
            source: None,
            unit_kind,
            unit_key: plan.unit_keys[usize::from(task.task_index())].clone(),
            inputs: self.input.inputs.clone(),
            transform_version: self.context.run.transform_version,
            split: None,
            computed_at: Some(plan.computed_at),
            run_tasks: Some(plan.run_tasks),
            execution_id: self.context.run.execution_id,
            attempt: self.attempt(),
            ingestion_mode,
        }
    }

    const fn attempt(&self) -> TaskAttempt {
        TaskAttempt {
            number: self.context.attempt,
            is_bucket_split: false,
        }
    }

    /// Writes the rows of one dataset, one entity per group. Returns the row count of the unit, and
    /// the written unit or `None` if an earlier attempt wrote the unit.
    async fn write_unit<R>(
        &self,
        snapshot: &UnitSnapshot,
        groups: Vec<Vec<R>>,
    ) -> Result<(u64, Option<WrittenUnit>), UnitWriteError>
    where
        R: ArrowRow + PartOrder + DigestRow,
    {
        match UnitWriter::<R, D>::start_from(&self.context.data, self.spec(), snapshot) {
            UnitStart::Skipped(current) => Ok((current.row_count, None)),
            UnitStart::Write(mut writer) => {
                for group in groups.into_iter().filter(|group| !group.is_empty()) {
                    writer.push_groups(group).await?;
                }
                let unit = writer.finish(Vec::new(), Vec::new()).await?;
                Ok((unit.row.row_count, Some(unit)))
            }
        }
    }

    /// Writes both units and the list file of the task, from one read of the current units.
    ///
    /// Returns the row counts of the units and the count of skipped units.
    async fn write_units(&self) -> Result<(u64, u64, usize), UnitWriteError> {
        let entities = &self.input.entities;
        let spec = self.spec();
        let snapshot = read_unit_snapshot(&self.context.data, |row| spec.has_key_of(row)).await?;
        let (fact_rows, facts) = self
            .write_unit(
                &snapshot,
                entities.iter().map(|rows| rows.facts.clone()).collect(),
            )
            .await?;
        let (finding_rows, findings) = self
            .write_unit(
                &snapshot,
                entities.iter().map(|rows| rows.findings.clone()).collect(),
            )
            .await?;
        let skipped = usize::from(facts.is_none()) + usize::from(findings.is_none());
        let location = TaskLocation {
            execution_id: self.context.run.execution_id,
            task_index: u32::from(self.input.task.task_index()),
            attempt: self.attempt(),
        };
        let written = facts.into_iter().chain(findings).collect();
        write_task_manifest(&self.context.data, &location, written, Timestamp::now()).await?;
        Ok((fact_rows, finding_rows, skipped))
    }
}

#[async_trait]
impl<D> State for WriteSeriesUnit<D>
where
    D: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>
        + fmt::Debug
        + Clone
        + Ord
        + Hash
        + Unpin,
{
    /// Writes the units of the task, and stores the [`WrittenSeriesTask`] as output.
    ///
    /// # Errors
    ///
    /// Returns [`StateError::FailedSeriesUnitWrite`] if the store fails to read the current units,
    /// or to write a part or the list file.
    async fn compute_output_data_async(&mut self) -> Result<(), StateError> {
        let unit_key = self.spec().unit_key;
        let (fact_rows, finding_rows, skipped_units) =
            self.write_units().await.map_err(|source| {
                StateError::from(FailedSeriesUnitWrite {
                    state_name: STATE_NAME.to_owned(),
                    unit_key: unit_key.clone(),
                    source,
                })
            })?;
        self.output = Some(WrittenSeriesTask {
            task: self.input.task.clone(),
            unit_key,
            fact_rows,
            finding_rows,
            skipped_units,
        });
        Ok(())
    }
}

impl<D> SMState for WriteSeriesUnit<D>
where
    D: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>
        + fmt::Debug
        + Clone
        + Ord
        + Hash
        + Unpin,
{
    type InputData = SeriesRows;
    type OutputData = WrittenSeriesTask;
    type Context = SeriesTaskContext<D>;

    fn state_name(&self) -> impl ToString {
        STATE_NAME
    }

    /// Blocking wrapper around [`compute_output_data_async`](crate::traits::state_machine::state::State::compute_output_data_async).
    ///
    /// # Panics
    ///
    /// - Panics if the async computation returns an error.
    /// - Panics if called inside a `current_thread` runtime, since `block_in_place` needs a
    ///   multi-thread runtime.
    fn compute_output_data(&mut self) {
        let result = if let Ok(handle) = tokio::runtime::Handle::try_current() {
            tokio::task::block_in_place(|| handle.block_on(self.compute_output_data_async()))
        } else {
            tokio::runtime::Runtime::new()
                .expect("Failed to create tokio runtime for blocking compute")
                .block_on(self.compute_output_data_async())
        };

        if let Err(e) = result {
            panic!("compute_output_data failed: {e}")
        }
    }

    fn context_data(&self) -> &Self::Context {
        &self.context
    }

    fn input_data(&self) -> &Self::InputData {
        &self.input
    }

    fn output_data(&self) -> Option<&Self::OutputData> {
        self.output.as_ref()
    }
}

impl<D> fmt::Display for WriteSeriesUnit<D> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "`{STATE_NAME}` State Summary\n\
             ---------------------------\n\
             Input Data:\n\tEntities: {}\n\
             Output Data:\n\t{}",
            self.input.entities.len(),
            self.output.as_ref().map_or_else(
                || "None".to_owned(),
                |output| format!(
                    "Unit: {}, Fact rows: {}, Finding rows: {}, Skipped units: {}",
                    output.unit_key, output.fact_rows, output.finding_rows, output.skipped_units
                )
            )
        )
    }
}

/// Writes the unit key and the counts of the rows and of the skipped units. It writes no row.
impl<D> Serialize for WriteSeriesUnit<D> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let output = self.output.as_ref();
        let mut state = serializer.serialize_struct("WriteSeriesUnit", 4)?;
        state.serialize_field("unit_key", &output.map(|output| output.unit_key.as_str()))?;
        state.serialize_field("fact_rows_count", &output.map(|output| output.fact_rows))?;
        state.serialize_field(
            "finding_rows_count",
            &output.map(|output| output.finding_rows),
        )?;
        state.serialize_field(
            "skipped_units_count",
            &output.map(|output| output.skipped_units),
        )?;
        state.end()
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use xbrl::core::fact::Dimensions;
    use xbrl::core::filing::EntityId;
    use xbrl::core::standardized::StandardizedFact;
    use xbrl::tests::fixtures::sample_fact::builders::{apple, candidate, source, standardized};

    use super::*;
    use crate::datasets::implementations::run_columns::sample_run_columns;
    use crate::datasets::unit_reader::fixtures::store;
    use crate::datasets::{
        FactChange, FindingChange, FindingKind, FindingPeriod, FindingRow, FindingStep,
        StandardizedFactRow, current_units,
    };
    use crate::jobs::series::{PlannedEntity, SeriesPlan};
    use crate::shared::filing_context::RegistryHandle;
    use crate::shared::plan_id::PlanId;
    use crate::shared::series_rows::EntityRows;
    use crate::shared::series_task::SeriesTask;
    use crate::tests::fixtures::sample_counting_store::CountingStore;

    const COMPUTED_AT: &str = "2026-11-29T11:02:08.713Z";

    fn computed_at() -> Timestamp {
        COMPUTED_AT
            .parse()
            .expect("Given a valid hardcoded time, the parse should always succeed")
    }

    fn task(mode: SeriesMode) -> SeriesTask {
        let plan = SeriesPlan {
            plan_id: PlanId::at(computed_at()),
            computed_at: computed_at(),
            mode,
            run_tasks: 1,
            unit_keys: vec!["base-t0".to_owned()],
            transform_version: 1,
            inputs: Vec::new(),
            entities: vec![PlannedEntity::from(&apple())],
        };
        SeriesTask::new(plan, 0)
            .expect("Given task 0 of a plan of one task, the task should always build")
    }

    fn fact_row(value: &str) -> StandardizedFactRow {
        let period = candidate(&source("0000320193-24-000123", date(2024, 11, 1)), "1").period;
        StandardizedFactRow {
            fact: standardized(period, value),
            change: FactChange::New,
            computed_at: computed_at(),
            run: sample_run_columns(),
        }
    }

    /// Returns a series `MissingReport` row of Apple.
    fn finding_row() -> FindingRow {
        FindingRow {
            kind: FindingKind::MissingReport,
            entity: apple(),
            concepts: Vec::new(),
            periods: vec![FindingPeriod {
                period_end: date(2026, 6, 27),
                quarters: 0,
                period_start: None,
            }],
            unit: None,
            dimensions: Dimensions::default(),
            subject: Some("Q2".to_owned()),
            reason: None,
            filing: None,
            confirmed_by: None,
            confidence: None,
            step: FindingStep::Series {
                change: FindingChange::New,
                computed_at: computed_at(),
            },
            run: sample_run_columns(),
        }
    }

    fn state(
        store: WriteOnceFilesystemRepository,
        entities: Vec<EntityRows>,
        attempt: u32,
    ) -> WriteSeriesUnit<WriteOnceFilesystemRepository> {
        state_in(SeriesMode::Base, store, entities, attempt)
    }

    fn state_in<D>(
        mode: SeriesMode,
        store: D,
        entities: Vec<EntityRows>,
        attempt: u32,
    ) -> WriteSeriesUnit<D> {
        let context = SeriesTaskContext {
            data: store,
            run: sample_run_columns(),
            attempt,
            workers: NonZeroUsize::MIN,
            required: Vec::new(),
            registry: RegistryHandle::us_gaap(),
        };
        let input = SeriesRows {
            task: task(mode),
            entities,
            inputs: Vec::new(),
        };
        WriteSeriesUnit::new(input, context)
    }

    async fn written(state: &mut WriteSeriesUnit<WriteOnceFilesystemRepository>) {
        state
            .compute_output_data_async()
            .await
            .expect("Given a writable store, the write should always succeed");
    }

    /// Returns the kind, key, and row count of each current unit of the dataset.
    async fn units_of(
        store: &WriteOnceFilesystemRepository,
        dataset: &str,
    ) -> Vec<(UnitKind, String, u64)> {
        current_units(store, dataset, None)
            .await
            .expect("Given a store with list files, the read should always succeed")
            .into_values()
            .map(|unit| (unit.unit_kind, unit.unit_key, unit.row_count))
            .collect()
    }

    #[tokio::test]
    async fn should_write_both_units_when_the_task_has_no_changed_row() {
        let (_directory, store) = store();
        let mut state = state(store.clone(), Vec::new(), 0);
        written(&mut state).await;

        let expected_result = (
            vec![(UnitKind::SeriesBase, "base-t0".to_owned(), 0)],
            vec![(UnitKind::SeriesBase, "base-t0".to_owned(), 0)],
        );

        let result = (
            units_of(&store, StandardizedFactRow::DATASET).await,
            units_of(&store, FindingRow::DATASET).await,
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_rows_of_each_entity_in_both_units() {
        let (_directory, store) = store();
        let microsoft = EntityId::new("cik", "0000789019")
            .expect("Given a hardcoded scheme and ID, the creation should always succeed");
        let entities = vec![
            EntityRows {
                entity: apple(),
                facts: vec![fact_row("1")],
                findings: vec![finding_row()],
            },
            EntityRows {
                entity: microsoft.clone(),
                facts: vec![StandardizedFactRow {
                    fact: StandardizedFact {
                        entity: microsoft,
                        ..fact_row("2").fact
                    },
                    ..fact_row("2")
                }],
                findings: Vec::new(),
            },
        ];
        let mut state = state(store.clone(), entities, 0);
        written(&mut state).await;

        let expected_result = (
            vec![(UnitKind::SeriesBase, "base-t0".to_owned(), 2)],
            vec![(UnitKind::SeriesBase, "base-t0".to_owned(), 1)],
        );

        let result = (
            units_of(&store, StandardizedFactRow::DATASET).await,
            units_of(&store, FindingRow::DATASET).await,
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_a_series_delta_unit_with_the_incremental_mode_when_the_task_is_a_delta() {
        let (_directory, store) = store();
        let mut state = state_in(SeriesMode::Delta, store.clone(), Vec::new(), 0);
        written(&mut state).await;

        let expected_result = vec![(UnitKind::SeriesDelta, IngestionMode::Incremental)];

        let result: Vec<(UnitKind, IngestionMode)> =
            current_units(&store, StandardizedFactRow::DATASET, None)
                .await
                .expect("Given a store with list files, the read should always succeed")
                .into_values()
                .map(|unit| (unit.unit_kind, unit.ingestion_mode))
                .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_report_the_row_counts_of_the_units_when_an_earlier_attempt_wrote_them() {
        let (_directory, store) = store();
        let entities = vec![EntityRows {
            entity: apple(),
            facts: vec![fact_row("1")],
            findings: Vec::new(),
        }];
        let mut first = state(store.clone(), entities, 0);
        written(&mut first).await;
        let mut second = state(store, Vec::new(), 1);
        written(&mut second).await;

        let expected_result = Some((1, 0));

        let result = second
            .into_parts()
            .1
            .map(|output| (output.fact_rows, output.finding_rows));

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_list_files_once_when_the_task_writes_both_units() {
        let (_directory, store) = store();
        let mut first = state(store.clone(), Vec::new(), 0);
        written(&mut first).await;
        // Another unit kind, so the second task writes its units.
        let second = state_in(SeriesMode::Delta, CountingStore::new(store), Vec::new(), 1);

        // One listing, and one read of the one list file.
        let expected_result = (1, 1);

        second
            .write_units()
            .await
            .expect("Given a writable store, the write should always succeed");
        let result = second.context.data.counts();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_skip_both_units_when_an_earlier_attempt_wrote_them() {
        let (_directory, store) = store();
        let mut first = state(store.clone(), Vec::new(), 0);
        written(&mut first).await;
        let mut second = state(store, Vec::new(), 1);
        written(&mut second).await;

        let expected_result = Some(2);

        let result = second.into_parts().1.map(|output| output.skipped_units);

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_write_series_unit() {
        implements_auto_traits::<WriteSeriesUnit<WriteOnceFilesystemRepository>>();
    }
}
