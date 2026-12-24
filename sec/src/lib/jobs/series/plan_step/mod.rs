//! # Plan Step
//!
//! Provides [`plan_series`], the plan step of the series job. It reads the current units, decides
//! the mode, the entities, and the tasks of the run, takes the lease, and writes the
//! [`SeriesPlan`].
//!
//! ## Modules
//!
//! - [`plan_step_error`]: The [`SeriesPlanStepError`] of the step.

use std::collections::BTreeSet;

use jiff::Timestamp;
use storage::implementations::repository::filesystem::{DocumentKey, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::{
    JobKind, LeaseGeneration, LeaseRepository, ListRepository, ReadRepository, WriteRepository,
};
use xbrl::core::filing::EntityId;

use crate::datasets::implementations::UnitFile;
use crate::datasets::series_plan::{SeriesMode, changed_units, run_tasks, series_mode, unit_keys};
use crate::datasets::{
    ArrowRow, CandidateRow, CurrentUnits, FilingRow, FilingTemplateRow, FindingRow, PlanUnits,
    SourceKind, StandardizedFactRow, UnitManifestRow, read_entities, read_plan_units,
};
use crate::jobs::plan::{LeaseTerms, PlanId, latest_plan_id, read_plan, write_plan};
use crate::jobs::series::{InputUnit, PlannedEntity, SeriesPlan};
use crate::shared::transform_version::TRANSFORM_VERSION;

pub mod plan_step_error;

pub use plan_step_error::{AfterLeaseError, FailedAfterLease, SeriesPlanStepError};

/// The datasets whose current units of both sources the plan names in its `inputs`.
const INPUT_DATASETS: [&str; 4] = [
    CandidateRow::DATASET,
    FilingRow::DATASET,
    FilingTemplateRow::DATASET,
    FindingRow::DATASET,
];

/// The datasets that a series run writes.
const SERIES_DATASETS: [&str; 2] = [StandardizedFactRow::DATASET, FindingRow::DATASET];

/// A plan that [`plan_series`] wrote, and the lease it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenSeriesPlan {
    /// The generation of the lease, which the workflow needs to delete the lease.
    pub generation: LeaseGeneration,
    /// The written plan.
    pub plan: SeriesPlan,
}

/// The entities that decide a plan.
#[derive(Debug, Default)]
struct PlanEntities {
    /// The entities of the current `candidates` units.
    current: BTreeSet<EntityId>,
    /// The entities of the `candidates` units that [`changed_units`] marks, in "now" and in "then".
    delta: BTreeSet<EntityId>,
}

/// Writes the plan of one run of the series job `kind`.
///
/// `data` holds the datasets and their `unit_manifests`. `control` holds the plans, and `leases`
/// the lease of `kind`. The step runs in this order:
///
/// 1. It reads the system clock once. The time is the plan ID, the `computed_at` of the run, and
///    the start of the lease.
/// 2. It reads the current `candidates`, `filings`, `filing_templates`, and `findings` units of
///    both sources, and the units of the series runs that count, from one read of the list files.
///    The `findings` units hold the `Conflict` rows that the tasks copy. It reads every unit with no
///    `inputs`, which the plan does not name.
/// 3. "Then" is the `candidates` and `filing_templates` units in the `inputs` of the plan of the
///    latest run that counts. The plan ID of that plan is the `computed_at` of the run.
/// 4. It reads the entities of each `candidates` unit of "now", and of each unit of "then" that is
///    not in "now". It keeps the entities of all current units, and those of the changed units.
///    It adds the entities of each `filing_templates` unit that is only in "now" or only in "then"
///    to those of the changed units.
/// 5. It decides the mode, the entities, and the task count through
///    [`series_plan`](crate::datasets::series_plan). `operator_asks_for_base` forces a base run.
/// 6. It takes the lease of `kind` for the new plan, until the expiry that `terms` give from the
///    clock read of step 1. The reads of steps 2 to 4 come before the lease, because the expiry
///    depends on the task count.
/// 7. It checks that the control store holds no plan at or after the new plan ID, and that the
///    series runs that count are those of step 2. One second read of the list files serves this
///    check and step 8.
/// 8. It takes the current series units, including those of runs that do not count, and decides
///    the unit keys. Under the lease no other series run writes units. Then it writes the
///    plan.
///
/// # Errors
///
/// Returns:
/// - [`SeriesPlanStepError::FailedUnitRead`] if the step fails to read the `unit_manifests` rows,
///   or the entities of a unit, before it takes the lease.
/// - [`SeriesPlanStepError::FailedPlanStorage`] if the control store fails to read the plan of the
///   latest run that counts.
/// - [`SeriesPlanStepError::MissingCountedPlan`] if the control store holds no plan of the latest
///   run that counts.
/// - [`SeriesPlanStepError::InvalidLeaseTerms`] if `terms` give no valid expiry.
/// - [`SeriesPlanStepError::FailedLeaseAcquisition`] if another plan holds the lease, or the lease
///   repository fails. The step then writes no plan.
/// - [`SeriesPlanStepError::StaleSeriesPlan`] if another run planned or finished during the reads.
///   The step then writes no plan, and the error holds the generation of the lease.
/// - [`SeriesPlanStepError::FailedAfterLease`] if the step fails to read the `unit_manifests` rows,
///   to list the plans, or to write the new plan, after it takes the lease. The error holds the
///   generation of the lease and the [`AfterLeaseError`] of the failure.
///
/// After `acquire`, every error leaves the lease held until it expires or the caller deletes it.
/// [`SeriesPlanStepError::lease_generation`] returns the generation of the lease from each of these
/// errors.
pub async fn plan_series<C, D, L>(
    control: &C,
    data: &D,
    leases: &L,
    kind: &JobKind,
    terms: LeaseTerms,
    operator_asks_for_base: bool,
) -> Result<WrittenSeriesPlan, SeriesPlanStepError>
where
    C: ReadRepository<Key = DocumentKey, Record = Blob>
        + WriteRepository<Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
    D: ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
    L: LeaseRepository,
{
    let plan_id = PlanId::at(Timestamp::now());
    let computed_at = plan_id.planned_at();
    let units = read_plan_units(data, is_input)
        .await
        .map_err(SeriesPlanStepError::FailedUnitRead)?;
    let candidates = current_of_both_sources(&units, CandidateRow::DATASET);
    let filings = current_of_both_sources(&units, FilingRow::DATASET);
    let templates = current_of_both_sources(&units, FilingTemplateRow::DATASET);
    let findings = current_of_both_sources(&units, FindingRow::DATASET);
    let counted = counted_series_units(&units);
    let then_inputs = then_units(control, kind, &counted).await?;

    let then_files = |dataset: &str| -> Vec<&[UnitFile]> {
        then_inputs
            .iter()
            .filter(|unit| unit.dataset == dataset)
            .map(|unit| &unit.files[..])
            .collect()
    };
    let PlanEntities { current, mut delta } = plan_entities(
        data,
        &unit_files(&candidates),
        &then_files(CandidateRow::DATASET),
    )
    .await?;
    // A new or replaced template marks its entities, also if no candidate changed.
    let now_templates = unit_files(&templates);
    let then_templates = then_files(FilingTemplateRow::DATASET);
    delta.extend(entities_only_in(data, &now_templates, &then_templates).await?);
    delta.extend(entities_only_in(data, &then_templates, &now_templates).await?);

    let mode = series_mode(
        &counted,
        TRANSFORM_VERSION,
        &delta,
        &current,
        operator_asks_for_base,
    );
    let entities = match mode {
        SeriesMode::Base => current,
        SeriesMode::Delta => delta,
    };
    let run_tasks = run_tasks(mode, entities.len());

    let expires_at = terms
        .expires_at(computed_at, usize::from(run_tasks))
        .map_err(SeriesPlanStepError::InvalidLeaseTerms)?;
    let generation = leases
        .acquire(kind, &plan_id.to_string(), expires_at)
        .await
        .map_err(SeriesPlanStepError::FailedLeaseAcquisition)?;
    // `None` means that the reads before the lease are stale.
    let under_lease = async {
        // Another run can plan, run, and free the lease between the reads and the acquire.
        let later_plan = latest_plan_id(control, kind)
            .await
            .map_err(AfterLeaseError::FailedPlanStorage)?
            .is_some_and(|latest| latest >= plan_id);
        let units_now = read_plan_units(data, |row| row.source.is_none())
            .await
            .map_err(AfterLeaseError::FailedUnitRead)?;
        if later_plan || counted_series_units(&units_now) != counted {
            return Ok(None);
        }

        let current = current_series_units(&units_now);
        let plan = SeriesPlan {
            plan_id,
            computed_at,
            mode,
            run_tasks,
            unit_keys: unit_keys(mode, &current, computed_at, run_tasks),
            transform_version: TRANSFORM_VERSION,
            inputs: candidates
                .into_iter()
                .chain(filings)
                .chain(templates)
                .chain(findings)
                .chain(&counted)
                .map(InputUnit::from)
                .collect(),
            entities: entities.iter().map(PlannedEntity::from).collect(),
        };
        write_plan(control, kind, plan_id, &plan)
            .await
            .map_err(AfterLeaseError::FailedPlanStorage)?;
        Ok(Some(plan))
    };
    match under_lease.await {
        Ok(Some(plan)) => Ok(WrittenSeriesPlan { generation, plan }),
        Ok(None) => Err(SeriesPlanStepError::StaleSeriesPlan {
            plan_id,
            generation,
        }),
        Err(error) => Err(SeriesPlanStepError::from(FailedAfterLease {
            generation,
            error,
        })),
    }
}

/// Returns whether the row is a unit of one of the [`INPUT_DATASETS`] with a source.
fn is_input(row: &UnitManifestRow) -> bool {
    row.source.is_some() && INPUT_DATASETS.contains(&row.dataset.as_str())
}

/// Returns the current units of the dataset, of the source Notes and then of the source instance.
fn current_of_both_sources<'a>(units: &'a PlanUnits, dataset: &str) -> Vec<&'a UnitManifestRow> {
    [SourceKind::Notes, SourceKind::Instance]
        .into_iter()
        .filter_map(|source| units.current_units(dataset, Some(source)))
        .flat_map(CurrentUnits::values)
        .collect()
}

/// Returns the units of the series runs that count, of `standardized_facts` and then of
/// `findings`.
fn counted_series_units(units: &PlanUnits) -> Vec<UnitManifestRow> {
    SERIES_DATASETS
        .into_iter()
        .flat_map(|dataset| units.series_units(dataset))
        .cloned()
        .collect()
}

/// Returns the current units of `standardized_facts` and `findings`, including those of runs that
/// do not count.
fn current_series_units(units: &PlanUnits) -> CurrentUnits {
    SERIES_DATASETS
        .into_iter()
        .filter_map(|dataset| units.current_units(dataset, None))
        .flat_map(CurrentUnits::clone)
        .collect()
}

/// Returns the units in the `inputs` of the plan of the latest run that counts, or no unit if no
/// run counts.
async fn then_units<C>(
    control: &C,
    kind: &JobKind,
    counted: &[UnitManifestRow],
) -> Result<Vec<InputUnit>, SeriesPlanStepError>
where
    C: ReadRepository<Key = DocumentKey, Record = Blob>,
{
    let Some(latest) = counted.iter().filter_map(|unit| unit.computed_at).max() else {
        return Ok(Vec::new());
    };
    let plan_id = PlanId::at(latest);
    let plan: SeriesPlan = read_plan(control, kind, plan_id)
        .await
        .map_err(SeriesPlanStepError::FailedPlanStorage)?
        .ok_or(SeriesPlanStepError::MissingCountedPlan { plan_id })?;
    Ok(plan.inputs)
}

/// Returns the entities of the current `candidates` units `now`, and the entities of the delta
/// between `now` and `then`.
///
/// Reads each unit of `now` once, and each unit of `then` that is not in `now`. Between two reads it
/// holds the two sets of [`PlanEntities`], so its memory grows with the count of entities, not with
/// the count of units.
async fn plan_entities<D>(
    data: &D,
    now: &[&[UnitFile]],
    then: &[&[UnitFile]],
) -> Result<PlanEntities, SeriesPlanStepError>
where
    D: ReadRepository<Key = DocumentKey, Record = Blob>,
{
    let now_paths: Vec<Vec<String>> = now.iter().map(|files| file_paths(files)).collect();
    let then_paths: Vec<Vec<String>> = then.iter().map(|files| file_paths(files)).collect();
    let mut entities = PlanEntities::default();
    for (files, changed) in now.iter().zip(changed_units(&now_paths, &then_paths)) {
        let unit = read_entities(data, files)
            .await
            .map_err(SeriesPlanStepError::FailedUnitRead)?;
        if changed {
            entities.delta.extend(unit.iter().cloned());
        }
        entities.current.extend(unit);
    }
    entities
        .delta
        .extend(entities_only_in(data, then, now).await?);
    Ok(entities)
}

/// Returns the entities of each unit of `units` that is not in `other`. Reads no other unit.
async fn entities_only_in<D>(
    data: &D,
    units: &[&[UnitFile]],
    other: &[&[UnitFile]],
) -> Result<BTreeSet<EntityId>, SeriesPlanStepError>
where
    D: ReadRepository<Key = DocumentKey, Record = Blob>,
{
    let unit_paths: Vec<Vec<String>> = units.iter().map(|files| file_paths(files)).collect();
    let other_paths: Vec<Vec<String>> = other.iter().map(|files| file_paths(files)).collect();
    let mut entities = BTreeSet::new();
    for (files, changed) in units.iter().zip(changed_units(&unit_paths, &other_paths)) {
        if changed {
            let unit = read_entities(data, files)
                .await
                .map_err(SeriesPlanStepError::FailedUnitRead)?;
            entities.extend(unit);
        }
    }
    Ok(entities)
}

/// Returns the files of each unit.
fn unit_files<'a>(units: &[&'a UnitManifestRow]) -> Vec<&'a [UnitFile]> {
    units.iter().map(|unit| &unit.files[..]).collect()
}

/// Returns the paths of the files of a unit, in their order.
fn file_paths(files: &[UnitFile]) -> Vec<String> {
    files.iter().map(|file| file.path.clone()).collect()
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU32, NonZeroUsize};
    use std::sync::atomic::{AtomicBool, Ordering};

    use async_trait::async_trait;
    use futures_core::stream::BoxStream;
    use futures_util::stream;
    use jiff::SignedDuration;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::lease::FilesystemLeaseRepository;
    use storage::implementations::repository::write_once::{
        ListedBlob, WriteOnceFilesystemRepository,
    };
    use storage::{BackendError, Lease, LeaseError, ReadError, WriteError};
    use tempfile::TempDir;

    use super::*;
    use crate::datasets::implementations::UnitKind;
    use crate::datasets::unit_reader::fixtures::{
        cik, entity_part, notes_unit, series_unit, stored_part, time, write_units,
    };
    use crate::tests::fixtures::sample_counting_store::CountingStore;

    /// The `computed_at` of the series run that counts in the tests.
    const COUNTED_AT: &str = "2026-11-02T00:00:00Z";

    struct Stores {
        _control_root: TempDir,
        _data_root: TempDir,
        control: WriteOnceFilesystemRepository,
        data: WriteOnceFilesystemRepository,
        leases: FilesystemLeaseRepository,
    }

    fn stores() -> Stores {
        let control_root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let data_root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        Stores {
            control: WriteOnceFilesystemRepository::new(control_root.path()),
            data: WriteOnceFilesystemRepository::new(data_root.path()),
            leases: FilesystemLeaseRepository::new(control_root.path()),
            _control_root: control_root,
            _data_root: data_root,
        }
    }

    fn series() -> JobKind {
        JobKind::new("series")
            .expect("Given a valid hardcoded job kind, the creation should always succeed")
    }

    fn terms() -> LeaseTerms {
        LeaseTerms {
            parallel_tasks: NonZeroUsize::new(64).expect("Given 64, the value is not zero"),
            task_timeout: SignedDuration::from_hours(1),
            attempts_per_task: NonZeroU32::new(2).expect("Given two, the value is not zero"),
        }
    }

    /// Writes a `candidates` unit of the source Notes with one part that holds the entities of
    /// `ids`, and returns its row. Each call needs its own `execution`.
    async fn write_candidates(
        data: &WriteOnceFilesystemRepository,
        unit_key: &str,
        execution: u128,
        ids: &[&str],
    ) -> UnitManifestRow {
        write_unit(data, CandidateRow::DATASET, unit_key, execution, ids).await
    }

    /// Writes a `filing_templates` unit as [`write_candidates`] writes a `candidates` unit.
    async fn write_templates(
        data: &WriteOnceFilesystemRepository,
        unit_key: &str,
        execution: u128,
        ids: &[&str],
    ) -> UnitManifestRow {
        write_unit(data, FilingTemplateRow::DATASET, unit_key, execution, ids).await
    }

    async fn write_unit(
        data: &WriteOnceFilesystemRepository,
        dataset: &str,
        unit_key: &str,
        execution: u128,
        ids: &[&str],
    ) -> UnitManifestRow {
        let path = format!("{dataset}/{unit_key}/{execution}/part-0.parquet");
        let unit = UnitManifestRow {
            dataset: dataset.to_owned(),
            files: vec![stored_part(data, &path, entity_part(ids)).await],
            ..notes_unit(unit_key, execution)
        };
        write_units(data, 0, 0, vec![unit.clone()], "2026-11-01T00:00:00Z").await;
        unit
    }

    /// Returns the unit of a `series_base` run of one task at [`COUNTED_AT`]. The run counts.
    fn counted_base() -> UnitManifestRow {
        UnitManifestRow {
            dataset: StandardizedFactRow::DATASET.to_owned(),
            transform_version: TRANSFORM_VERSION,
            ..series_unit(UnitKind::SeriesBase, "base-t0", 90, COUNTED_AT, 1)
        }
    }

    /// Returns one unit of a `series_base` run of two tasks. The run does not count.
    fn failed_base() -> UnitManifestRow {
        UnitManifestRow {
            dataset: StandardizedFactRow::DATASET.to_owned(),
            ..series_unit(UnitKind::SeriesBase, "base-t0", 91, COUNTED_AT, 2)
        }
    }

    /// Writes the run of [`counted_base`].
    async fn write_counted_run(data: &WriteOnceFilesystemRepository) {
        write_units(data, 0, 0, vec![counted_base()], "2026-11-02T01:00:00Z").await;
    }

    /// Writes the plan of the run of [`write_counted_run`], whose inputs are `inputs`.
    async fn write_counted_plan(
        control: &WriteOnceFilesystemRepository,
        inputs: &[UnitManifestRow],
    ) {
        let plan_id = PlanId::at(time(COUNTED_AT));
        let plan = SeriesPlan {
            plan_id,
            computed_at: time(COUNTED_AT),
            mode: SeriesMode::Base,
            run_tasks: 1,
            unit_keys: vec!["base-t0".to_owned()],
            transform_version: TRANSFORM_VERSION,
            inputs: inputs.iter().map(InputUnit::from).collect(),
            entities: Vec::new(),
        };
        write_plan(control, &series(), plan_id, &plan)
            .await
            .expect("Given an empty control store, the write of the plan should always succeed");
    }

    async fn run(stores: &Stores) -> Result<WrittenSeriesPlan, SeriesPlanStepError> {
        plan_series(
            &stores.control,
            &stores.data,
            &stores.leases,
            &series(),
            terms(),
            false,
        )
        .await
    }

    async fn planned(stores: &Stores) -> SeriesPlan {
        run(stores)
            .await
            .expect("Given a free lease and readable stores, the step should always succeed")
            .plan
    }

    #[tokio::test]
    async fn should_store_a_base_plan_when_the_stores_are_empty() {
        let stores = stores();
        let plan_id = planned(&stores).await.plan_id;

        let expected_result = Some((SeriesMode::Base, 64, Vec::new(), Vec::new()));

        let result = read_plan::<_, SeriesPlan>(&stores.control, &series(), plan_id)
            .await
            .expect("Given a plan the step wrote, the read should always succeed")
            .map(|plan| (plan.mode, plan.run_tasks, plan.inputs, plan.entities));

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_list_files_twice_when_a_run_counts() {
        let stores = stores();
        let candidates = write_candidates(&stores.data, "2024q1", 1, &["1"]).await;
        write_counted_run(&stores.data).await;
        write_counted_plan(&stores.control, &[candidates]).await;
        let data = CountingStore::new(stores.data.clone());

        // Two listings, and two reads of each of the two list files.
        let expected_result = (2, 4);

        plan_series(
            &stores.control,
            &data,
            &stores.leases,
            &series(),
            terms(),
            false,
        )
        .await
        .expect("Given a free lease and readable stores, the step should always succeed");
        let result = data.counts();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_series_units_of_both_datasets_when_a_run_counts() {
        let stores = stores();
        let facts = counted_base();
        let findings = UnitManifestRow {
            dataset: FindingRow::DATASET.to_owned(),
            ..counted_base()
        };
        let units = vec![facts.clone(), findings.clone()];
        write_units(&stores.data, 0, 0, units, "2026-11-02T01:00:00Z").await;
        write_counted_plan(&stores.control, &[]).await;

        let expected_result = vec![InputUnit::from(&facts), InputUnit::from(&findings)];

        let result = planned(&stores).await.inputs;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_templates_units_between_the_filings_and_the_findings_units() {
        let stores = stores();
        let findings = UnitManifestRow {
            dataset: FindingRow::DATASET.to_owned(),
            ..notes_unit("2024q1", 3)
        };
        let filings = UnitManifestRow {
            dataset: FilingRow::DATASET.to_owned(),
            ..notes_unit("2024q1", 3)
        };
        let templates = UnitManifestRow {
            dataset: FilingTemplateRow::DATASET.to_owned(),
            ..notes_unit("2024q1", 3)
        };
        write_units(
            &stores.data,
            0,
            0,
            vec![findings.clone(), templates.clone(), filings.clone()],
            "2026-11-01T00:00:00Z",
        )
        .await;

        let expected_result = vec![
            InputUnit::from(&filings),
            InputUnit::from(&templates),
            InputUnit::from(&findings),
        ];

        let result = planned(&stores).await.inputs;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_plan_the_entities_of_a_new_unit_when_a_run_counts() {
        let stores = stores();
        let known = write_candidates(&stores.data, "2024q1", 1, &["0000000001"]).await;
        write_counted_run(&stores.data).await;
        write_counted_plan(&stores.control, &[known]).await;
        write_candidates(&stores.data, "2024q2", 2, &["0000000002"]).await;

        let expected_result = (
            SeriesMode::Delta,
            vec![PlannedEntity::from(&cik("0000000002"))],
        );

        let plan = planned(&stores).await;
        let result = (plan.mode, plan.entities);

        assert_eq!(result, expected_result);
    }

    /// Writes a run that counts, whose plan names one `candidates` unit of three entities and one
    /// `filing_templates` unit of the first of them.
    async fn write_counted_run_with_templates(stores: &Stores) {
        let ids = ["0000000001", "0000000002", "0000000003"];
        let candidates = write_candidates(&stores.data, "2024q1", 1, &ids).await;
        let templates = write_templates(&stores.data, "2024q1", 2, &ids[..1]).await;
        write_counted_run(&stores.data).await;
        write_counted_plan(&stores.control, &[candidates, templates]).await;
    }

    #[tokio::test]
    async fn should_plan_the_entities_of_a_new_templates_unit_when_no_candidates_unit_changed() {
        let stores = stores();
        write_counted_run_with_templates(&stores).await;
        write_templates(&stores.data, "2024q2", 3, &["0000000002"]).await;

        let expected_result = (
            SeriesMode::Delta,
            vec![PlannedEntity::from(&cik("0000000002"))],
        );

        let plan = planned(&stores).await;
        let result = (plan.mode, plan.entities);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_plan_no_entity_when_the_templates_units_are_those_of_the_counted_run() {
        let stores = stores();
        write_counted_run_with_templates(&stores).await;

        let expected_result = (SeriesMode::Delta, Vec::new());

        let plan = planned(&stores).await;
        let result = (plan.mode, plan.entities);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_plan_the_entity_that_a_replaced_candidates_unit_drops() {
        let stores = stores();
        let ids = ["0000000001", "0000000002", "0000000003"];
        let current = write_candidates(&stores.data, "2024q1", 1, &ids).await;
        // The unit is in the plan of the counted run, and no longer current.
        let path = "candidates/old/part-0.parquet";
        let dropped = UnitManifestRow {
            dataset: CandidateRow::DATASET.to_owned(),
            files: vec![stored_part(&stores.data, path, entity_part(&ids[2..])).await],
            ..notes_unit("2024q2", 2)
        };
        write_counted_run(&stores.data).await;
        write_counted_plan(&stores.control, &[current, dropped]).await;

        let expected_result = (
            SeriesMode::Delta,
            vec![PlannedEntity::from(&cik("0000000003"))],
        );

        let plan = planned(&stores).await;
        let result = (plan.mode, plan.entities);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_plan_the_entity_that_a_replaced_templates_unit_drops() {
        let stores = stores();
        let ids = ["0000000001", "0000000002", "0000000003"];
        let candidates = write_candidates(&stores.data, "2024q1", 1, &ids).await;
        // The unit is in the plan of the counted run, and no longer current.
        let path = "filing_templates/old/part-0.parquet";
        let dropped = UnitManifestRow {
            dataset: FilingTemplateRow::DATASET.to_owned(),
            files: vec![stored_part(&stores.data, path, entity_part(&ids[2..])).await],
            ..notes_unit("2024q1", 2)
        };
        write_counted_run(&stores.data).await;
        write_counted_plan(&stores.control, &[candidates, dropped]).await;

        let expected_result = (
            SeriesMode::Delta,
            vec![PlannedEntity::from(&cik("0000000003"))],
        );

        let plan = planned(&stores).await;
        let result = (plan.mode, plan.entities);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_missing_counted_plan_when_a_run_counts_without_a_plan() {
        let stores = stores();
        write_counted_run(&stores.data).await;

        let expected_result = Err(SeriesPlanStepError::MissingCountedPlan {
            plan_id: PlanId::at(time(COUNTED_AT)),
        });

        let result = run(&stores).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_new_unit_keys_when_a_base_follows_a_failed_base() {
        let stores = stores();
        write_units(
            &stores.data,
            0,
            0,
            vec![failed_base()],
            "2026-11-02T01:00:00Z",
        )
        .await;
        let plan = planned(&stores).await;

        let expected_result = Some("t0");

        let prefix = format!("base-{}-", plan.plan_id);
        let result = plan.unit_keys[0].strip_prefix(&prefix);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_plan_by_its_computed_at() {
        let stores = stores();
        let plan = planned(&stores).await;

        // Deviation: the step reads the system clock, so the expected time comes from the plan.
        let expected_result = plan.computed_at;

        let result = plan.plan_id.planned_at();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_stale_series_plan_when_a_later_plan_is_stored() {
        let stores = stores();
        let later = PlanId::at(Timestamp::now() + SignedDuration::from_hours(1));
        write_plan(&stores.control, &series(), later, &"a plan of another run")
            .await
            .expect("Given an empty control store, the write of the plan should always succeed");

        let expected_result = true;

        let result = matches!(
            run(&stores).await,
            Err(SeriesPlanStepError::StaleSeriesPlan { .. })
        );

        assert_eq!(result, expected_result);
    }

    /// A lease repository that stores a plan at the plan ID of the acquire, as another plan step
    /// that read the clock in the same millisecond does.
    struct PlanAtTheSameId<'a> {
        control: &'a WriteOnceFilesystemRepository,
        leases: &'a FilesystemLeaseRepository,
    }

    #[async_trait]
    impl LeaseRepository for PlanAtTheSameId<'_> {
        async fn acquire(
            &self,
            kind: &JobKind,
            plan_id: &str,
            expires_at: Timestamp,
        ) -> Result<LeaseGeneration, LeaseError> {
            let same_id = PlanId::new(plan_id)
                .expect("Given the plan ID that the step printed, parsing should always succeed");
            write_plan(self.control, kind, same_id, &"a plan of another run")
                .await
                .expect(
                    "Given an empty control store, the write of the plan should always succeed",
                );
            self.leases.acquire(kind, plan_id, expires_at).await
        }

        async fn current(
            &self,
            kind: &JobKind,
        ) -> Result<Option<(Lease, LeaseGeneration)>, LeaseError> {
            self.leases.current(kind).await
        }
    }

    #[tokio::test]
    async fn should_return_stale_series_plan_when_a_plan_has_the_same_plan_id() {
        let stores = stores();
        let leases = PlanAtTheSameId {
            control: &stores.control,
            leases: &stores.leases,
        };

        let expected_result = true;

        let result = matches!(
            plan_series(
                &stores.control,
                &stores.data,
                &leases,
                &series(),
                terms(),
                false
            )
            .await,
            Err(SeriesPlanStepError::StaleSeriesPlan { .. })
        );

        assert_eq!(result, expected_result);
    }

    /// A lease repository that writes `unit` to the data store before the acquire, as another
    /// run that ends during the reads of the step does.
    struct RunEndsDuringReads<'a> {
        data: &'a WriteOnceFilesystemRepository,
        leases: &'a FilesystemLeaseRepository,
        unit: UnitManifestRow,
    }

    #[async_trait]
    impl LeaseRepository for RunEndsDuringReads<'_> {
        async fn acquire(
            &self,
            kind: &JobKind,
            plan_id: &str,
            expires_at: Timestamp,
        ) -> Result<LeaseGeneration, LeaseError> {
            let unit = vec![self.unit.clone()];
            write_units(self.data, 0, 0, unit, "2026-11-02T01:00:00Z").await;
            self.leases.acquire(kind, plan_id, expires_at).await
        }

        async fn current(
            &self,
            kind: &JobKind,
        ) -> Result<Option<(Lease, LeaseGeneration)>, LeaseError> {
            self.leases.current(kind).await
        }
    }

    #[tokio::test]
    async fn should_return_stale_series_plan_when_a_run_finishes_during_the_reads() {
        let stores = stores();
        let leases = RunEndsDuringReads {
            data: &stores.data,
            leases: &stores.leases,
            unit: counted_base(),
        };

        let expected_result = true;

        let result = matches!(
            plan_series(
                &stores.control,
                &stores.data,
                &leases,
                &series(),
                terms(),
                false
            )
            .await,
            Err(SeriesPlanStepError::StaleSeriesPlan { .. })
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_no_plan_when_another_plan_holds_the_lease() {
        let stores = stores();
        let held_until = Timestamp::now() + SignedDuration::from_hours(1);
        stores
            .leases
            .acquire(&series(), "2026-11-29T080000.000Z", held_until)
            .await
            .expect("Given a job kind without a lease, the acquire should always succeed");
        let step = run(&stores).await;

        let expected_result = (true, Ok(None));

        let result = (
            matches!(
                step,
                Err(SeriesPlanStepError::FailedLeaseAcquisition(
                    LeaseError::LeaseHeld { .. }
                ))
            ),
            latest_plan_id(&stores.control, &series()).await,
        );

        assert_eq!(result, expected_result);
    }

    /// A store that reads, lists, and writes through `inner` until `broken` is set, and then fails
    /// each read and listing.
    struct BreaksAtLease<'a> {
        inner: &'a WriteOnceFilesystemRepository,
        broken: &'a AtomicBool,
    }

    fn offline() -> ReadError {
        ReadError::Backend(BackendError::unreachable_storage("bucket offline"))
    }

    #[async_trait]
    impl ReadRepository for BreaksAtLease<'_> {
        type Record = Blob;
        type Key = DocumentKey;

        async fn get(&self, key: DocumentKey) -> Result<Option<Blob>, ReadError> {
            if self.broken.load(Ordering::SeqCst) {
                return Err(offline());
            }
            self.inner.get(key).await
        }
    }

    impl ListRepository for BreaksAtLease<'_> {
        type Key = DocumentKey;
        type Entry = ListedBlob;
        type Filter = KeyPrefix;

        fn list_keys(&self, filter: KeyPrefix) -> BoxStream<'_, Result<DocumentKey, ReadError>> {
            if self.broken.load(Ordering::SeqCst) {
                return Box::pin(stream::iter([Err(offline())]));
            }
            self.inner.list_keys(filter)
        }

        fn list(&self, filter: KeyPrefix) -> BoxStream<'_, Result<ListedBlob, ReadError>> {
            if self.broken.load(Ordering::SeqCst) {
                return Box::pin(stream::iter([Err(offline())]));
            }
            self.inner.list(filter)
        }
    }

    #[async_trait]
    impl WriteRepository for BreaksAtLease<'_> {
        type Record = Blob;

        async fn persist(&self, record: Blob) -> Result<(), WriteError> {
            self.inner.persist(record).await
        }
    }

    /// A lease repository that sets `broken` when it takes the lease.
    struct BreakOnAcquire<'a> {
        leases: &'a FilesystemLeaseRepository,
        broken: &'a AtomicBool,
    }

    #[async_trait]
    impl LeaseRepository for BreakOnAcquire<'_> {
        async fn acquire(
            &self,
            kind: &JobKind,
            plan_id: &str,
            expires_at: Timestamp,
        ) -> Result<LeaseGeneration, LeaseError> {
            let generation = self.leases.acquire(kind, plan_id, expires_at).await;
            self.broken.store(true, Ordering::SeqCst);
            generation
        }

        async fn current(
            &self,
            kind: &JobKind,
        ) -> Result<Option<(Lease, LeaseGeneration)>, LeaseError> {
            self.leases.current(kind).await
        }
    }

    #[tokio::test]
    async fn should_return_the_lease_generation_when_a_read_fails_after_the_lease() {
        let stores = stores();
        let broken = AtomicBool::new(false);
        let data = BreaksAtLease {
            inner: &stores.data,
            broken: &broken,
        };
        let leases = BreakOnAcquire {
            leases: &stores.leases,
            broken: &broken,
        };

        let expected_result = Some(LeaseGeneration(1));

        let result =
            match plan_series(&stores.control, &data, &leases, &series(), terms(), false).await {
                Err(SeriesPlanStepError::FailedAfterLease(failed)) => Some(failed.generation),
                _ => None,
            };

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_lease_generation_when_the_plan_listing_fails_after_the_lease() {
        let stores = stores();
        let broken = AtomicBool::new(false);
        let control = BreaksAtLease {
            inner: &stores.control,
            broken: &broken,
        };
        let leases = BreakOnAcquire {
            leases: &stores.leases,
            broken: &broken,
        };

        let expected_result = Some(LeaseGeneration(1));

        let result =
            match plan_series(&control, &stores.data, &leases, &series(), terms(), false).await {
                Err(SeriesPlanStepError::FailedAfterLease(failed)) => Some(failed.generation),
                _ => None,
            };

        assert_eq!(result, expected_result);
    }

    /// A control store that reads and lists through `inner`, and fails each write.
    struct FailsEveryWrite<'a> {
        inner: &'a WriteOnceFilesystemRepository,
    }

    #[async_trait]
    impl ReadRepository for FailsEveryWrite<'_> {
        type Record = Blob;
        type Key = DocumentKey;

        async fn get(&self, key: DocumentKey) -> Result<Option<Blob>, ReadError> {
            self.inner.get(key).await
        }
    }

    impl ListRepository for FailsEveryWrite<'_> {
        type Key = DocumentKey;
        type Entry = ListedBlob;
        type Filter = KeyPrefix;

        fn list_keys(&self, filter: KeyPrefix) -> BoxStream<'_, Result<DocumentKey, ReadError>> {
            self.inner.list_keys(filter)
        }

        fn list(&self, filter: KeyPrefix) -> BoxStream<'_, Result<ListedBlob, ReadError>> {
            self.inner.list(filter)
        }
    }

    #[async_trait]
    impl WriteRepository for FailsEveryWrite<'_> {
        type Record = Blob;

        async fn persist(&self, _record: Blob) -> Result<(), WriteError> {
            Err(WriteError::Backend(BackendError::unreachable_storage(
                "bucket offline",
            )))
        }
    }

    #[tokio::test]
    async fn should_return_the_lease_generation_when_the_plan_write_fails() {
        let stores = stores();
        let control = FailsEveryWrite {
            inner: &stores.control,
        };

        let expected_result = Some(LeaseGeneration(1));

        let result = match plan_series(
            &control,
            &stores.data,
            &stores.leases,
            &series(),
            terms(),
            false,
        )
        .await
        {
            Err(SeriesPlanStepError::FailedAfterLease(failed)) => Some(failed.generation),
            _ => None,
        };

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_new_unit_keys_when_a_base_fails_during_the_reads() {
        let stores = stores();
        let leases = RunEndsDuringReads {
            data: &stores.data,
            leases: &stores.leases,
            unit: failed_base(),
        };
        let plan = plan_series(
            &stores.control,
            &stores.data,
            &leases,
            &series(),
            terms(),
            false,
        )
        .await
        .expect("Given a run that does not count, the step should always write a plan")
        .plan;

        let expected_result = Some("t0");

        let prefix = format!("base-{}-", plan.plan_id);
        let result = plan.unit_keys[0].strip_prefix(&prefix);

        assert_eq!(result, expected_result);
    }
}
