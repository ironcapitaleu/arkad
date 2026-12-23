//! # Series Machine
//!
//! Provides [`run_series_task`], which runs the four states of the series step on one task.
//!
//! The machine runs `ReadSeriesInputs`, `StandardizeSeries`, `CompareWithCurrent`, and
//! `WriteSeriesUnit`, and moves from one state to the next by the `TryFrom` transitions. It sends
//! no events, so no state data enters event JSON. Each error of a state or a transition fails the
//! task.

use std::fmt;
use std::hash::Hash;

use storage::implementations::repository::filesystem::{DocumentKey, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::{ListRepository, ReadRepository, WriteRepository};

use crate::error::StateMachine as StateMachineError;
use crate::implementations::states::series::compare_with_current::CompareWithCurrent;
use crate::implementations::states::series::read_series_inputs::ReadSeriesInputs;
use crate::implementations::states::series::standardize_series::StandardizeSeries;
use crate::implementations::states::series::write_series_unit::WriteSeriesUnit;
use crate::shared::series_task::{SeriesTask, SeriesTaskContext};
use crate::shared::written_series_task::WrittenSeriesTask;
use crate::traits::state_machine::state::State;

/// Runs the series step on one task: reads the rows of its entities, standardizes their series,
/// compares the rows with the current rows, and writes the units of the task.
///
/// # Errors
///
/// Returns the [`StateMachineError`] of the first state or transition that fails.
///
/// # Panics
///
/// Panics if `WriteSeriesUnit` returns `Ok` without an output. Its `compute_output_data_async`
/// sets the output on every `Ok`.
pub async fn run_series_task<D>(
    task: SeriesTask,
    context: SeriesTaskContext<D>,
) -> Result<WrittenSeriesTask, StateMachineError>
where
    D: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>
        + fmt::Debug
        + Clone
        + Ord
        + Hash
        + Unpin
        + 'static,
{
    let mut read = ReadSeriesInputs::new(task, context);
    read.compute_output_data_async().await?;
    let mut standardize = StandardizeSeries::try_from(read)?;
    standardize.compute_output_data_async().await?;
    let mut compare = CompareWithCurrent::try_from(standardize)?;
    compare.compute_output_data_async().await?;
    let mut write = WriteSeriesUnit::try_from(compare)?;
    write.compute_output_data_async().await?;
    let (_input, output, _context) = write.into_parts();
    Ok(output.expect("Given a computed state, the output should always be present"))
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use jiff::Timestamp;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use xbrl::tests::fixtures::data::notes::notes_fixture_rows;
    use xbrl::us_gaap::UsGaap;

    use super::*;
    use crate::datasets::implementations::UnitKind;
    use crate::datasets::implementations::provenance::sample_provenance;
    use crate::datasets::implementations::run_columns::sample_run_columns;
    use crate::datasets::series_plan::SeriesMode;
    use crate::datasets::unit_reader::fixtures::{notes_unit, store, unit_with_part};
    use crate::datasets::{
        ArrowRow, CandidateRow, FilingRow, FindingRow, StandardizedFactRow, UnitManifestRow,
        UnitReadError, current_units,
    };
    use crate::error::state_machine::state::{FailedSeriesInputRead, State as StateError};
    use crate::implementations::states::series::read_series_inputs::STATE_NAME as READ_STATE_NAME;
    use crate::implementations::states::transform::parse_notes_filing::ParseNotesFiling;
    use crate::implementations::states::transform::standardize_filing::StandardizeFiling;
    use crate::jobs::series::{InputUnit, PlannedEntity, SeriesPlan};
    use crate::shared::entity_bucket::entity_bucket;
    use crate::shared::filing_context::RegistryHandle;
    use crate::shared::filing_input::NotesFilingInput;
    use crate::shared::plan_id::PlanId;
    use crate::shared::standardized_filing::StandardizedFiling;
    use crate::tests::fixtures::sample_filing_context::us_gaap_context;
    use crate::tests::fixtures::sample_source_document::notes_source;

    /// Returns the Notes fixture filing after the parse and the standardize filing step.
    async fn fixture_filing() -> StandardizedFiling {
        let input = NotesFilingInput {
            rows: notes_fixture_rows(),
            source: notes_source(),
        };
        let mut parse = ParseNotesFiling::new(input, us_gaap_context());
        parse
            .compute_output_data_async()
            .await
            .expect("Given the valid sub row of a real filing, the parse should always succeed");
        let mut standardize = StandardizeFiling::try_from(parse)
            .expect("Given a computed parse state, the transition should always succeed");
        standardize
            .compute_output_data_async()
            .await
            .expect("Given a parsed filing, the standardize filing step should always succeed");
        standardize
            .into_parts()
            .1
            .expect("Given a computed state, the output should always be present")
    }

    /// Writes the candidates and the filing of the fixture filing as two Notes units, and returns
    /// a base plan of one task that computes its entity.
    async fn one_bucket_plan(store: &WriteOnceFilesystemRepository) -> SeriesPlan {
        let filing = fixture_filing().await;
        let entity = filing.parsed.filing.entity.clone();
        let candidates = filing
            .candidates
            .into_iter()
            .map(|candidate| CandidateRow {
                entity_bucket: entity_bucket(&candidate.entity),
                candidate,
                run: sample_run_columns(),
            })
            .collect();
        let filings = vec![FilingRow {
            filing: filing.parsed.filing,
            sic_source: None,
            provenance: sample_provenance(),
        }];
        let unit = |dataset: &str, execution| UnitManifestRow {
            dataset: dataset.to_owned(),
            ..notes_unit("2024q1", execution)
        };
        let candidates = unit_with_part(store, unit(CandidateRow::DATASET, 1), candidates).await;
        let filings = unit_with_part(store, unit(FilingRow::DATASET, 2), filings).await;
        let computed_at: Timestamp = "2026-11-29T11:02:08.713Z"
            .parse()
            .expect("Given a valid hardcoded time, the parse should always succeed");
        SeriesPlan {
            plan_id: PlanId::at(computed_at),
            computed_at,
            mode: SeriesMode::Base,
            run_tasks: 1,
            unit_keys: vec!["base-t0".to_owned()],
            transform_version: 1,
            inputs: vec![InputUnit::from(&candidates), InputUnit::from(&filings)],
            entities: vec![PlannedEntity::from(&entity)],
        }
    }

    /// Returns the task 0 of the plan.
    fn first_task(plan: SeriesPlan) -> SeriesTask {
        SeriesTask::new(plan, 0)
            .expect("Given task 0 of a plan of one task, the task should always build")
    }

    /// Returns a context of the store with one worker and the required concepts of US GAAP.
    fn context(
        store: WriteOnceFilesystemRepository,
    ) -> SeriesTaskContext<WriteOnceFilesystemRepository> {
        SeriesTaskContext {
            data: store,
            run: sample_run_columns(),
            attempt: 0,
            workers: NonZeroUsize::MIN,
            required: UsGaap::new().required_concepts(),
            registry: RegistryHandle::us_gaap(),
        }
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
    async fn should_write_both_units_of_the_task_for_one_bucket_of_the_fixture_filing() {
        let (_directory, store) = store();
        let task = first_task(one_bucket_plan(&store).await);
        run_series_task(task, context(store.clone()))
            .await
            .expect("Given the units of the fixture filing, the series task should succeed");

        // The fixture filing gives 131 standardized facts and 2 findings: the `MixedStarts` of
        // `operating-cash-flow` in each quarter, as `xbrl/tests/it/roll_up_real_filing.rs` checks.
        let expected_result = (
            vec![(UnitKind::SeriesBase, "base-t0".to_owned(), 131)],
            vec![(UnitKind::SeriesBase, "base-t0".to_owned(), 2)],
        );

        let result = (
            units_of(&store, StandardizedFactRow::DATASET).await,
            units_of(&store, FindingRow::DATASET).await,
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_read_error_when_an_input_part_is_missing() {
        let (_directory, empty_store) = store();
        let (_other_directory, other_store) = store();
        let plan = one_bucket_plan(&other_store).await;
        let path = plan.inputs[0].files[0].path.clone();
        let task = first_task(plan);

        let expected_result = Err(StateMachineError::State(StateError::FailedSeriesInputRead(
            Box::new(FailedSeriesInputRead {
                state_name: READ_STATE_NAME.to_owned(),
                unit_key: "2024q1".to_owned(),
                source: UnitReadError::MissingPartFile { path },
            }),
        )));

        let result = run_series_task(task, context(empty_store)).await;

        assert_eq!(result, expected_result);
    }
}
