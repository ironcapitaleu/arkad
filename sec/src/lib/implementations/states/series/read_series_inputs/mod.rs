//! # Read Series Inputs State
//!
//! Provides the [`ReadSeriesInputs`] state, which reads the rows of the entities of one series
//! task from the units of its plan.
//!
//! ## Modules
//!
//! - [`constants`]: State metadata such as [`STATE_NAME`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::hash::Hash;

use async_trait::async_trait;
use serde::Serialize;
use serde::ser::{SerializeStruct, Serializer};
use state_maschine::prelude::State as SMState;
use storage::ReadRepository;
use storage::implementations::repository::filesystem::DocumentKey;
use storage::implementations::repository::write_once::Blob;
use xbrl::core::filing::EntityId;

use crate::datasets::implementations::UnitInput;
use crate::datasets::series_plan::SeriesMode;
use crate::datasets::{
    ArrowRow, CandidateRow, FilingRow, FilingTemplateRow, FindingKind, FindingRow, FindingStep,
    RowFilter, StandardizedFactRow, UnitPreference, UnitReadError, current_filings_and_candidates,
    current_templates, kept_units, read_files_with_inputs,
};
use crate::error::State as StateError;
use crate::error::state_machine::state::FailedSeriesInputRead;
use crate::jobs::series::InputUnit;
use crate::shared::series_inputs::{EntityInputs, SeriesInputs};
use crate::shared::series_task::{SeriesTask, SeriesTaskContext};
use crate::traits::state_machine::state::State;

pub mod constants;

pub use constants::STATE_NAME;

/// Reads the rows of the entities of one series task from the units of its plan.
///
/// - `candidates`, `filing_templates`, and `standardized_facts`: it decodes only the row groups of the buckets of the
///   task, and in them only the rows of the entities of the task.
/// - `filings` and `findings`: it decodes the other columns only for the rows of the entities of
///   the task.
/// - It keeps the `filings` and `candidates` rows of one unit per filing, by
///   [`current_filings_and_candidates`].
/// - It keeps one `filing_templates` row per filing and dimensions, by [`current_templates`].
/// - A base reads no unit of a series run, because it compares with no current row.
/// - It keeps the path and the SHA-256 of each part it reads, for the `inputs` of the units of the
///   task.
/// - It keeps the rows of the entities of the task.
/// - It keeps the `Conflict` rows with `step = filing` of the unit that holds the kept filing, by
///   [`kept_units`], and the rows with `step = series`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReadSeriesInputs<D> {
    input: SeriesTask,
    context: SeriesTaskContext<D>,
    output: Option<SeriesInputs>,
}

impl<D> ReadSeriesInputs<D> {
    /// Creates a new [`ReadSeriesInputs`] state, with no output computed yet.
    #[must_use]
    pub const fn new(input: SeriesTask, context: SeriesTaskContext<D>) -> Self {
        Self {
            input,
            context,
            output: None,
        }
    }

    /// Consumes the state and returns its input, optional output, and context.
    #[must_use]
    pub fn into_parts(self) -> (SeriesTask, Option<SeriesInputs>, SeriesTaskContext<D>) {
        (self.input, self.output, self.context)
    }
}

/// The rows of the task, by dataset, before the rows are grouped by entity.
#[derive(Default)]
struct TaskRows {
    filings: Vec<(UnitPreference, Vec<FilingRow>)>,
    candidates: Vec<(UnitPreference, Vec<CandidateRow>)>,
    templates: Vec<(UnitPreference, Vec<FilingTemplateRow>)>,
    findings: Vec<(Option<UnitPreference>, Vec<FindingRow>)>,
    facts: Vec<StandardizedFactRow>,
    inputs: Vec<UnitInput>,
}

impl<D> ReadSeriesInputs<D>
where
    D: ReadRepository<Key = DocumentKey, Record = Blob>,
{
    /// Reads the rows of the entities of the task from each unit of the plan.
    async fn read_task_rows(&self) -> Result<TaskRows, FailedSeriesInputRead> {
        let entities: BTreeSet<EntityId> = self.input.entities().keys().cloned().collect();
        let mut rows = TaskRows::default();
        // A task without an entity has no row to read.
        if entities.is_empty() {
            return Ok(rows);
        }
        let in_buckets = RowFilter::EntitiesInBuckets {
            buckets: self.input.buckets(),
            entities: entities.clone(),
        };
        let by_entity = RowFilter::Entities(entities.clone());
        let plan = self.input.plan();
        for unit in &plan.inputs {
            // A base writes every row as new, so it reads no unit of a series run.
            if plan.mode == SeriesMode::Base && unit.source.is_none() {
                continue;
            }
            let preference = || {
                let source = unit.source.expect(
                    "Given a task that SeriesTask::new checked, a candidates, filings, or filing_templates unit should always have a source",
                );
                UnitPreference::of(source, &unit.unit_key)
            };
            match unit.dataset.as_str() {
                CandidateRow::DATASET => {
                    rows.candidates.push((
                        preference(),
                        self.read(unit, &in_buckets, &mut rows.inputs).await?,
                    ));
                }
                FilingRow::DATASET => {
                    rows.filings.push((
                        preference(),
                        self.read(unit, &by_entity, &mut rows.inputs).await?,
                    ));
                }
                FilingTemplateRow::DATASET => {
                    rows.templates.push((
                        preference(),
                        self.read(unit, &in_buckets, &mut rows.inputs).await?,
                    ));
                }
                FindingRow::DATASET => {
                    // A series unit has no source, and holds no `Conflict` row with
                    // `step = filing`.
                    let preference = unit
                        .source
                        .map(|source| UnitPreference::of(source, &unit.unit_key));
                    rows.findings.push((
                        preference,
                        self.read(unit, &by_entity, &mut rows.inputs).await?,
                    ));
                }
                StandardizedFactRow::DATASET => {
                    rows.facts
                        .extend(self.read(unit, &in_buckets, &mut rows.inputs).await?);
                }
                other => {
                    return Err(Self::failed(
                        unit,
                        UnitReadError::UnexpectedDataset {
                            dataset: other.to_owned(),
                            expected: "candidates, filings, filing_templates, findings, or \
                                       standardized_facts",
                        },
                    ));
                }
            }
        }
        Ok(rows)
    }

    /// Reads the rows of one unit that the filter keeps, and adds the input of each of its parts
    /// to `inputs`.
    async fn read<R: ArrowRow>(
        &self,
        unit: &InputUnit,
        filter: &RowFilter,
        inputs: &mut Vec<UnitInput>,
    ) -> Result<Vec<R>, FailedSeriesInputRead> {
        let (rows, read) = read_files_with_inputs(
            &self.context.data,
            &unit.dataset,
            unit.schema_version,
            &unit.files,
            filter,
        )
        .await
        .map_err(|source| Self::failed(unit, source))?;
        inputs.extend(read);
        Ok(rows)
    }

    fn failed(unit: &InputUnit, source: UnitReadError) -> FailedSeriesInputRead {
        FailedSeriesInputRead {
            state_name: STATE_NAME.to_owned(),
            unit_key: unit.unit_key.clone(),
            source,
        }
    }
}

/// Groups the rows of the task by entity, with empty inputs for an entity without rows.
fn group_by_entity(task: &SeriesTask, rows: TaskRows) -> Vec<EntityInputs> {
    let mut by_entity: BTreeMap<EntityId, EntityInputs> = task
        .entities()
        .keys()
        .map(|entity| {
            let inputs = EntityInputs {
                entity: entity.clone(),
                candidates: Vec::new(),
                filings: Vec::new(),
                templates: Vec::new(),
                conflicts: Vec::new(),
                current_facts: Vec::new(),
                current_findings: Vec::new(),
            };
            (entity.clone(), inputs)
        })
        .collect();
    let kept = kept_units(&rows.filings, &rows.candidates);
    let (filings, candidates) = current_filings_and_candidates(rows.filings, rows.candidates);
    for filing in filings {
        if let Some(inputs) = by_entity.get_mut(&filing.entity) {
            inputs.filings.push(filing);
        }
    }
    for candidate in candidates {
        if let Some(inputs) = by_entity.get_mut(&candidate.entity) {
            inputs.candidates.push(candidate);
        }
    }
    for template in current_templates(rows.templates) {
        if let Some(inputs) = by_entity.get_mut(&template.entity) {
            inputs.templates.push(template);
        }
    }
    for row in rows.facts {
        if let Some(inputs) = by_entity.get_mut(&row.fact.entity) {
            inputs.current_facts.push(row);
        }
    }
    for (preference, findings) in rows.findings {
        for row in findings {
            let Some(inputs) = by_entity.get_mut(&row.entity) else {
                continue;
            };
            // A `Conflict` row counts only from the unit that holds the kept filing.
            let of_kept_unit = preference.is_some()
                && row.filing.as_ref().and_then(|filing| kept.get(filing)) == preference.as_ref();
            match row.step {
                FindingStep::Filing if row.kind == FindingKind::Conflict && of_kept_unit => {
                    inputs.conflicts.push(row);
                }
                FindingStep::Series { .. } => inputs.current_findings.push(row),
                FindingStep::Filing => {}
            }
        }
    }
    by_entity.into_values().collect()
}

#[async_trait]
impl<D> State for ReadSeriesInputs<D>
where
    D: ReadRepository<Key = DocumentKey, Record = Blob> + fmt::Debug + Clone + Ord + Hash + Unpin,
{
    /// Reads the rows of the entities of the task, and stores the [`SeriesInputs`] as output.
    ///
    /// # Errors
    ///
    /// Returns [`StateError::FailedSeriesInputRead`] if a unit of the plan belongs to another
    /// dataset, or the store fails to read one of its parts.
    async fn compute_output_data_async(&mut self) -> Result<(), StateError> {
        let mut rows = self.read_task_rows().await?;
        let inputs = std::mem::take(&mut rows.inputs);
        self.output = Some(SeriesInputs {
            task: self.input.clone(),
            entities: group_by_entity(&self.input, rows),
            inputs,
        });
        Ok(())
    }
}

impl<D> SMState for ReadSeriesInputs<D>
where
    D: ReadRepository<Key = DocumentKey, Record = Blob> + fmt::Debug + Clone + Ord + Hash + Unpin,
{
    type InputData = SeriesTask;
    type OutputData = SeriesInputs;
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

impl<D> fmt::Display for ReadSeriesInputs<D> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "`{STATE_NAME}` State Summary\n\
             ---------------------------\n\
             Input Data:\n\tPlan: {}, Task: {}, Entities: {}\n\
             Output Data:\n\t{}",
            self.input.plan().plan_id,
            self.input.task_index(),
            self.input.entities().len(),
            self.output.as_ref().map_or_else(
                || "None".to_owned(),
                |output| format!("Entities read: {}", output.entities.len())
            )
        )
    }
}

/// Writes the plan ID, the task index, and the number of entities of the task. It writes no row.
impl<D> Serialize for ReadSeriesInputs<D> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("ReadSeriesInputs", 3)?;
        state.serialize_field("plan_id", &self.input.plan().plan_id.to_string())?;
        state.serialize_field("task_index", &self.input.task_index())?;
        state.serialize_field("entities_count", &self.input.entities().len())?;
        state.end()
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use storage::shared::Sha256Digest;
    use xbrl::core::candidate::Candidate;
    use xbrl::core::fact::{Dimensions, FilingSource};
    use xbrl::core::filing::Filing;
    use xbrl::core::standardized::StandardizedFact;
    use xbrl::core::template::{Template, TemplateAssignment};
    use xbrl::tests::fixtures::sample_fact::builders::{
        apple, candidate, filing, source, standardized,
    };
    use xbrl::tests::fixtures::sample_template::assignment;

    use super::*;
    use crate::datasets::implementations::UnitKind;
    use crate::datasets::implementations::run_columns::sample_run_columns;
    use crate::datasets::series_plan::SeriesMode;
    use crate::datasets::unit_reader::fixtures::{notes_unit, store, time, unit_with_part};
    use crate::datasets::{FactChange, FindingChange, SourceKind, UnitManifestRow};
    use crate::jobs::series::{PlannedEntity, SeriesPlan};
    use crate::shared::entity_bucket::entity_bucket;
    use crate::shared::filing_context::RegistryHandle;
    use crate::shared::plan_id::PlanId;

    const COMPUTED_AT: &str = "2026-11-29T11:02:08.713Z";

    fn apple_source() -> FilingSource {
        source("0000320193-24-000123", date(2024, 11, 1))
    }

    /// Returns an entity other than Apple in the bucket of Apple, so the bucket filter keeps its
    /// rows, and only the filter by entity drops them.
    fn other_entity() -> EntityId {
        (0_u64..10_000)
            .map(|number| {
                EntityId::new("cik", format!("{number:010}"))
                    .expect("Given a ten-digit ID, the creation should always succeed")
            })
            .find(|entity| *entity != apple() && entity_bucket(entity) == entity_bucket(&apple()))
            .expect("Given 64 buckets, another entity of the bucket should always exist")
    }

    fn candidate_row(candidate: Candidate) -> CandidateRow {
        CandidateRow {
            entity_bucket: entity_bucket(&candidate.entity),
            candidate,
            run: sample_run_columns(),
        }
    }

    /// Returns the template of the filing of [`apple_source`], as a filing of `entity`.
    fn bank_template(entity: EntityId) -> TemplateAssignment {
        let filing = Filing {
            id: apple_source().filing,
            entity,
            ..filing("10-K", date(2024, 9, 28), "0928")
        };
        assignment(&filing, Template::Bank, false)
    }

    fn template_row(assignment: TemplateAssignment) -> FilingTemplateRow {
        FilingTemplateRow {
            assignment,
            run: sample_run_columns(),
        }
    }

    fn finding(kind: FindingKind, step: FindingStep) -> FindingRow {
        FindingRow {
            kind,
            entity: apple(),
            concepts: vec!["Revenues".to_owned()],
            periods: Vec::new(),
            unit: None,
            dimensions: Dimensions::default(),
            subject: None,
            reason: None,
            filing: Some(apple_source().filing),
            confirmed_by: None,
            confidence: None,
            step,
            run: sample_run_columns(),
        }
    }

    fn fact_row(fact: StandardizedFact) -> StandardizedFactRow {
        StandardizedFactRow {
            fact,
            change: FactChange::New,
            computed_at: time("2026-11-02T00:00:00Z"),
            run: sample_run_columns(),
        }
    }

    fn series_step() -> FindingStep {
        FindingStep::Series {
            change: FindingChange::New,
            computed_at: time("2026-11-02T00:00:00Z"),
        }
    }

    /// Writes the rows as a Notes unit of the dataset of `R`, and returns its input of the plan.
    async fn input<R: ArrowRow + crate::datasets::PartOrder>(
        store: &WriteOnceFilesystemRepository,
        execution: u128,
        rows: Vec<R>,
    ) -> InputUnit {
        unit_input(store, notes_unit("2024q4", execution), rows).await
    }

    /// Writes the rows as a `filing_day` unit of the dataset of `R`, and returns its input.
    async fn instance_input<R: ArrowRow + crate::datasets::PartOrder>(
        store: &WriteOnceFilesystemRepository,
        execution: u128,
        rows: Vec<R>,
    ) -> InputUnit {
        let unit = UnitManifestRow {
            source: Some(SourceKind::Instance),
            unit_kind: UnitKind::FilingDay,
            unit_key: "2024-11-01".to_owned(),
            ..notes_unit("2024-11-01", execution)
        };
        unit_input(store, unit, rows).await
    }

    /// Writes the rows as a `series_base` unit of the dataset of `R`, and returns its input.
    async fn series_input<R: ArrowRow + crate::datasets::PartOrder>(
        store: &WriteOnceFilesystemRepository,
        execution: u128,
        rows: Vec<R>,
    ) -> InputUnit {
        let unit = UnitManifestRow {
            source: None,
            unit_kind: UnitKind::SeriesBase,
            unit_key: "base-t0".to_owned(),
            ..notes_unit("base-t0", execution)
        };
        unit_input(store, unit, rows).await
    }

    async fn unit_input<R: ArrowRow + crate::datasets::PartOrder>(
        store: &WriteOnceFilesystemRepository,
        unit: UnitManifestRow,
        rows: Vec<R>,
    ) -> InputUnit {
        let unit = UnitManifestRow {
            dataset: R::DATASET.to_owned(),
            ..unit
        };
        InputUnit::from(&unit_with_part(store, unit, rows).await)
    }

    /// Returns the task 0 of a delta plan of one task that computes Apple and reads `inputs`.
    fn apple_task(inputs: Vec<InputUnit>) -> SeriesTask {
        apple_task_in(SeriesMode::Delta, inputs)
    }

    fn apple_task_in(mode: SeriesMode, inputs: Vec<InputUnit>) -> SeriesTask {
        let computed_at = time(COMPUTED_AT);
        let plan = SeriesPlan {
            plan_id: PlanId::at(computed_at),
            computed_at,
            mode,
            run_tasks: 1,
            unit_keys: vec!["base-t0".to_owned()],
            transform_version: 1,
            inputs,
            entities: vec![PlannedEntity::from(&apple())],
        };
        SeriesTask::new(plan, 0)
            .expect("Given task 0 of a plan of one task, the task should always build")
    }

    fn context(
        store: WriteOnceFilesystemRepository,
    ) -> SeriesTaskContext<WriteOnceFilesystemRepository> {
        SeriesTaskContext {
            data: store,
            run: sample_run_columns(),
            attempt: 0,
            workers: NonZeroUsize::MIN,
            required: Vec::new(),
            registry: RegistryHandle::us_gaap(),
        }
    }

    async fn read(
        task: SeriesTask,
        store: WriteOnceFilesystemRepository,
    ) -> Result<Vec<EntityInputs>, StateError> {
        let mut state = ReadSeriesInputs::new(task, context(store));
        state.compute_output_data_async().await?;
        Ok(state
            .into_parts()
            .1
            .expect("Given a computed state, the output should always be present")
            .entities)
    }

    #[tokio::test]
    async fn should_keep_only_the_candidates_of_the_entities_of_the_task() {
        let (_directory, store) = store();
        let other = Candidate {
            entity: other_entity(),
            ..candidate(&apple_source(), "2")
        };
        let rows = vec![
            candidate_row(candidate(&apple_source(), "1")),
            candidate_row(other),
        ];
        let task = apple_task(vec![input(&store, 1, rows).await]);

        let expected_result = vec![vec![candidate(&apple_source(), "1")]];

        let result: Vec<Vec<Candidate>> = read(task, store)
            .await
            .expect("Given a stored candidates unit, the read should always succeed")
            .into_iter()
            .map(|inputs| inputs.candidates)
            .collect();

        assert_eq!(result, expected_result);
    }

    /// Returns the count of `candidates` and `standardized_facts` rows that the read holds before
    /// it groups the rows by entity.
    async fn held_rows(
        task: SeriesTask,
        store: WriteOnceFilesystemRepository,
    ) -> Result<(usize, usize), FailedSeriesInputRead> {
        let state = ReadSeriesInputs::new(task, context(store));
        let rows = state.read_task_rows().await?;
        let candidates = rows.candidates.iter().map(|(_, rows)| rows.len()).sum();
        Ok((candidates, rows.facts.len()))
    }

    #[tokio::test]
    async fn should_hold_no_candidate_of_another_entity_of_the_bucket_when_the_task_reads() {
        let (_directory, store) = store();
        let other = Candidate {
            entity: other_entity(),
            ..candidate(&apple_source(), "2")
        };
        let rows = vec![
            candidate_row(candidate(&apple_source(), "1")),
            candidate_row(other),
        ];
        let task = apple_task(vec![input(&store, 1, rows).await]);

        let expected_result = Ok((1, 0));

        let result = held_rows(task, store).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_hold_no_fact_of_another_entity_of_the_bucket_when_the_task_reads() {
        let (_directory, store) = store();
        let period = candidate(&apple_source(), "1").period;
        let apple_fact = fact_row(standardized(period, "1"));
        let other_fact = fact_row(StandardizedFact {
            entity: other_entity(),
            ..standardized(period, "2")
        });
        let task = apple_task(vec![
            series_input(&store, 1, vec![apple_fact, other_fact]).await,
        ]);

        let expected_result = Ok((0, 1));

        let result = held_rows(task, store).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_split_the_findings_into_conflicts_and_current_findings() {
        let (_directory, store) = store();
        let candidates = vec![candidate_row(candidate(&apple_source(), "1"))];
        let rows = vec![
            finding(FindingKind::Conflict, FindingStep::Filing),
            finding(FindingKind::UnmappedRow, FindingStep::Filing),
            finding(FindingKind::MissingReport, series_step()),
        ];
        let task = apple_task(vec![
            input(&store, 1, candidates).await,
            input(&store, 2, rows).await,
        ]);

        let expected_result = vec![(
            vec![finding(FindingKind::Conflict, FindingStep::Filing)],
            vec![finding(FindingKind::MissingReport, series_step())],
        )];

        let result: Vec<(Vec<FindingRow>, Vec<FindingRow>)> = read(task, store)
            .await
            .expect("Given a stored findings unit, the read should always succeed")
            .into_iter()
            .map(|inputs| (inputs.conflicts, inputs.current_findings))
            .collect();

        assert_eq!(result, expected_result);
    }

    /// Returns the inputs of a filing in an instance unit and a Notes unit, with one `Conflict`
    /// row in the `findings` unit of each. The Notes row names the concept `NotesOnly`.
    async fn filing_in_two_units(store: &WriteOnceFilesystemRepository) -> Vec<InputUnit> {
        let notes_conflict = FindingRow {
            concepts: vec!["NotesOnly".to_owned()],
            ..finding(FindingKind::Conflict, FindingStep::Filing)
        };
        vec![
            input(
                store,
                1,
                vec![candidate_row(candidate(&apple_source(), "1"))],
            )
            .await,
            instance_input(
                store,
                2,
                vec![candidate_row(candidate(&apple_source(), "2"))],
            )
            .await,
            input(store, 3, vec![notes_conflict]).await,
            instance_input(
                store,
                4,
                vec![finding(FindingKind::Conflict, FindingStep::Filing)],
            )
            .await,
        ]
    }

    #[tokio::test]
    async fn should_keep_the_conflict_of_the_kept_unit_when_two_units_hold_the_filing() {
        let (_directory, store) = store();
        let task = apple_task(filing_in_two_units(&store).await);

        let expected_result = vec![vec![finding(FindingKind::Conflict, FindingStep::Filing)]];

        let result: Vec<Vec<FindingRow>> = read(task, store)
            .await
            .expect("Given stored units, the read should always succeed")
            .into_iter()
            .map(|inputs| inputs.conflicts)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_candidates_of_the_kept_unit_when_two_units_hold_the_filing() {
        let (_directory, store) = store();
        let task = apple_task(filing_in_two_units(&store).await);

        let expected_result = vec![vec![candidate(&apple_source(), "2")]];

        let result: Vec<Vec<Candidate>> = read(task, store)
            .await
            .expect("Given stored units, the read should always succeed")
            .into_iter()
            .map(|inputs| inputs.candidates)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_notes_template_when_the_instance_unit_of_the_filing_has_none() {
        let (_directory, store) = store();
        let task = apple_task(vec![
            instance_input(
                &store,
                1,
                vec![candidate_row(candidate(&apple_source(), "2"))],
            )
            .await,
            input(&store, 2, vec![template_row(bank_template(apple()))]).await,
        ]);

        let expected_result = vec![vec![bank_template(apple())]];

        let result: Vec<Vec<TemplateAssignment>> = read(task, store)
            .await
            .expect("Given stored units, the read should always succeed")
            .into_iter()
            .map(|inputs| inputs.templates)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_no_template_of_an_entity_outside_the_task() {
        let (_directory, store) = store();
        let rows = vec![template_row(bank_template(other_entity()))];
        let task = apple_task(vec![input(&store, 1, rows).await]);

        let expected_result: Vec<Vec<TemplateAssignment>> = vec![Vec::new()];

        let result: Vec<Vec<TemplateAssignment>> = read(task, store)
            .await
            .expect("Given a stored templates unit, the read should always succeed")
            .into_iter()
            .map(|inputs| inputs.templates)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_only_the_current_facts_of_the_entities_of_the_task() {
        let (_directory, store) = store();
        let period = candidate(&apple_source(), "1").period;
        let apple_fact = fact_row(standardized(period, "1"));
        let other_fact = fact_row(StandardizedFact {
            entity: other_entity(),
            ..standardized(period, "2")
        });
        let task = apple_task(vec![
            series_input(&store, 1, vec![apple_fact, other_fact]).await,
        ]);

        let expected_result = vec![vec![fact_row(standardized(period, "1"))]];

        let result: Vec<Vec<StandardizedFactRow>> = read(task, store)
            .await
            .expect("Given a stored series unit, the read should always succeed")
            .into_iter()
            .map(|inputs| inputs.current_facts)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_no_series_unit_in_a_base() {
        let (_directory, store) = store();
        let period = candidate(&apple_source(), "1").period;
        let facts = vec![fact_row(standardized(period, "1"))];
        let task = apple_task_in(SeriesMode::Base, vec![series_input(&store, 1, facts).await]);

        let expected_result = vec![Vec::new()];

        let result: Vec<Vec<StandardizedFactRow>> = read(task, store)
            .await
            .expect("Given a stored series unit, the read should always succeed")
            .into_iter()
            .map(|inputs| inputs.current_facts)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_path_and_the_sha256_of_each_part_that_the_task_read() {
        let (_directory, store) = store();
        let unit = input(
            &store,
            1,
            vec![candidate_row(candidate(&apple_source(), "1"))],
        )
        .await;
        let path = unit.files[0].path.clone();
        let key = DocumentKey::new(&path)
            .expect("Given a path that the writer built, the key should always form");
        let bytes = store
            .get(key)
            .await
            .expect("Given a part that the writer wrote, the read should always succeed")
            .expect("Given a part that the writer wrote, the part should always exist")
            .bytes;
        let task = apple_task(vec![unit]);
        let mut state = ReadSeriesInputs::new(task, context(store));

        let expected_result = vec![UnitInput {
            key: path,
            sha256: Sha256Digest::of(&bytes),
            requested_url: None,
            produced_at: None,
        }];

        state
            .compute_output_data_async()
            .await
            .expect("Given a stored candidates unit, the read should always succeed");
        let result = state
            .into_parts()
            .1
            .expect("Given a computed state, the output should always be present")
            .inputs;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_unexpected_dataset_when_the_plan_names_another_dataset() {
        let (_directory, store) = store();
        let unit = InputUnit {
            dataset: "as_is_facts".to_owned(),
            ..input(
                &store,
                1,
                vec![candidate_row(candidate(&apple_source(), "1"))],
            )
            .await
        };
        let task = apple_task(vec![unit]);

        let expected_result = Err(StateError::FailedSeriesInputRead(Box::new(
            FailedSeriesInputRead {
                state_name: STATE_NAME.to_owned(),
                unit_key: "2024q4".to_owned(),
                source: UnitReadError::UnexpectedDataset {
                    dataset: "as_is_facts".to_owned(),
                    expected: "candidates, filings, filing_templates, findings, or \
                               standardized_facts",
                },
            },
        )));

        let result = read(task, store).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_empty_inputs_to_an_entity_without_rows() {
        let (_directory, store) = store();
        let task = apple_task(Vec::new());

        let expected_result = Ok(vec![EntityInputs {
            entity: apple(),
            candidates: Vec::new(),
            filings: Vec::new(),
            templates: Vec::new(),
            conflicts: Vec::new(),
            current_facts: Vec::new(),
            current_findings: Vec::new(),
        }]);

        let result = read(task, store).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_series_input_read_when_a_part_is_missing() {
        let (_directory, store) = store();
        let (_other_directory, other_store) = crate::datasets::unit_reader::fixtures::store();
        let rows = vec![candidate_row(candidate(&apple_source(), "1"))];
        let unit = input(&other_store, 1, rows).await;
        let path = unit.files[0].path.clone();
        let task = apple_task(vec![unit]);

        let expected_result = Err(StateError::FailedSeriesInputRead(Box::new(
            FailedSeriesInputRead {
                state_name: STATE_NAME.to_owned(),
                unit_key: "2024q4".to_owned(),
                source: UnitReadError::MissingPartFile { path },
            },
        )));

        let result = read(task, store).await;

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_read_series_inputs() {
        implements_auto_traits::<ReadSeriesInputs<WriteOnceFilesystemRepository>>();
    }
}
