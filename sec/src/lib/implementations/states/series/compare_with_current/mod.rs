//! # Compare With Current State
//!
//! Provides the [`CompareWithCurrent`] state, which turns the outcome of each entity of one series
//! task into the rows that the task writes.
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
use tokio::runtime::{Handle, RuntimeFlavor};

use crate::datasets::series_plan::SeriesMode;
use crate::datasets::{FactChange, FindingRow, RunColumns, StandardizedFactRow, compare_series};
use crate::error::State as StateError;
use crate::error::state_machine::state::FailedSeriesCompare;
use crate::shared::series_rows::{EntityRows, SeriesRows};
use crate::shared::series_task::SeriesTaskContext;
use crate::shared::standardized_series::{StandardizedEntity, StandardizedSeries};
use crate::traits::state_machine::state::State;

pub mod constants;

pub use constants::STATE_NAME;

/// Turns the outcome of each entity of one series task into the rows that the task writes.
///
/// For each entity, it turns the facts into `standardized_facts` rows, and the findings and the
/// `Conflict` rows into `findings` rows with `step = series`. It then calls `compare_series` per
/// dataset. A delta compares with the current rows. A base compares with no row, so it writes
/// every row with `change = new`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CompareWithCurrent<D> {
    input: StandardizedSeries,
    context: SeriesTaskContext<D>,
    output: Option<SeriesRows>,
}

impl<D> CompareWithCurrent<D> {
    /// Creates a new [`CompareWithCurrent`] state, with no output computed yet.
    #[must_use]
    pub const fn new(input: StandardizedSeries, context: SeriesTaskContext<D>) -> Self {
        Self {
            input,
            context,
            output: None,
        }
    }

    /// Consumes the state and returns its input, optional output, and context.
    #[must_use]
    pub fn into_parts(self) -> (StandardizedSeries, Option<SeriesRows>, SeriesTaskContext<D>) {
        (self.input, self.output, self.context)
    }
}

/// Returns the rows that the task writes for one entity.
///
/// # Errors
///
/// Returns [`StateError::FailedSeriesCompare`] if `compare_series` rejects the rows of the entity.
fn compare_entity(
    entity: &StandardizedEntity,
    mode: SeriesMode,
    computed_at: Timestamp,
    run: RunColumns,
) -> Result<EntityRows, StateError> {
    // `compare_series` sets the change, `computed_at`, the run columns, and the step of each row it
    // writes. So these values on a new row are placeholders.
    let new_facts = entity
        .outcome
        .series
        .facts
        .iter()
        .map(|fact| StandardizedFactRow {
            fact: fact.clone(),
            change: FactChange::New,
            computed_at,
            run,
        })
        .collect();
    let new_findings = entity
        .outcome
        .findings
        .iter()
        .filter_map(|finding| FindingRow::from_series_finding(finding, computed_at, run))
        .chain(entity.conflicts.iter().cloned())
        .collect();
    let (current_facts, current_findings) = match mode {
        SeriesMode::Base => (Vec::new(), Vec::new()),
        SeriesMode::Delta => (
            entity.current_facts.clone(),
            entity.current_findings.clone(),
        ),
    };
    let failed = |source| {
        StateError::from(FailedSeriesCompare {
            state_name: STATE_NAME.to_owned(),
            entity: entity.entity.clone(),
            source,
        })
    };
    Ok(EntityRows {
        facts: compare_series(current_facts, new_facts, computed_at, run).map_err(failed)?,
        findings: compare_series(current_findings, new_findings, computed_at, run)
            .map_err(failed)?,
        entity: entity.entity.clone(),
    })
}

#[async_trait]
impl<D> State for CompareWithCurrent<D>
where
    D: fmt::Debug + Clone + Ord + Hash + Send + Sync + Unpin + 'static,
{
    /// Compares the rows of each entity, and stores the [`SeriesRows`] as output.
    ///
    /// # Errors
    ///
    /// Returns [`StateError::FailedSeriesCompare`] if `compare_series` rejects the rows of an
    /// entity: two new rows share a key, or a current row is later than the run.
    async fn compute_output_data_async(&mut self) -> Result<(), StateError> {
        let plan = self.input.task.plan();
        let (mode, computed_at, run) = (plan.mode, plan.computed_at, self.context.run);
        let compare = || {
            self.input
                .entities
                .iter()
                .map(|entity| compare_entity(entity, mode, computed_at, run))
                .collect::<Result<Vec<_>, _>>()
        };
        // `block_in_place` frees the worker of a multi-thread runtime for other tasks. A
        // current-thread runtime has no other worker, so the state runs inline there.
        let compared = match Handle::try_current().map(|handle| handle.runtime_flavor()) {
            Ok(RuntimeFlavor::MultiThread) => tokio::task::block_in_place(compare),
            _ => compare(),
        }?;
        self.output = Some(SeriesRows {
            task: self.input.task.clone(),
            entities: compared,
            inputs: self.input.inputs.clone(),
        });
        Ok(())
    }
}

impl<D> SMState for CompareWithCurrent<D>
where
    D: fmt::Debug + Clone + Ord + Hash + Send + Sync + Unpin + 'static,
{
    type InputData = StandardizedSeries;
    type OutputData = SeriesRows;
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

/// Returns the number of fact rows and finding rows of the output.
fn row_counts(output: &SeriesRows) -> (usize, usize) {
    output
        .entities
        .iter()
        .fold((0, 0), |(facts, findings), rows| {
            (facts + rows.facts.len(), findings + rows.findings.len())
        })
}

impl<D> fmt::Display for CompareWithCurrent<D> {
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
                |output| {
                    let (facts, findings) = row_counts(output);
                    format!("Fact rows: {facts}, Finding rows: {findings}")
                }
            )
        )
    }
}

/// Writes the number of entities, fact rows, and finding rows. It writes no row.
impl<D> Serialize for CompareWithCurrent<D> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let counts = self.output.as_ref().map(row_counts);
        let mut state = serializer.serialize_struct("CompareWithCurrent", 3)?;
        state.serialize_field("entities_count", &self.input.entities.len())?;
        state.serialize_field("fact_rows_count", &counts.map(|(facts, _)| facts))?;
        state.serialize_field("finding_rows_count", &counts.map(|(_, findings)| findings))?;
        state.end()
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use xbrl::core::dedup::Series;
    use xbrl::core::fact::Dimensions;
    use xbrl::core::finding::Finding;
    use xbrl::core::fiscal_period::FiscalPeriod;
    use xbrl::core::period::Period;
    use xbrl::core::series::SeriesOutcome;
    use xbrl::core::standardized::StandardizedFact;
    use xbrl::tests::fixtures::sample_fact::builders::{apple, candidate, source, standardized};

    use super::*;
    use crate::datasets::implementations::run_columns::sample_run_columns;
    use crate::datasets::{FindingChange, FindingKind, FindingPeriod, FindingStep};
    use crate::jobs::series::{PlannedEntity, SeriesPlan};
    use crate::shared::filing_context::RegistryHandle;
    use crate::shared::plan_id::PlanId;
    use crate::shared::series_task::SeriesTask;

    const COMPUTED_AT: &str = "2026-11-29T11:02:08.713Z";
    const EARLIER: &str = "2026-11-02T00:00:00Z";

    fn time(text: &str) -> Timestamp {
        text.parse()
            .expect("Given a valid hardcoded time, the parse should always succeed")
    }

    fn period() -> Period {
        candidate(&source("0000320193-24-000123", date(2024, 11, 1)), "1").period
    }

    fn fact(value: &str) -> StandardizedFact {
        standardized(period(), value)
    }

    fn fact_row(value: &str, change: FactChange, computed_at: &str) -> StandardizedFactRow {
        StandardizedFactRow {
            fact: fact(value),
            change,
            computed_at: time(computed_at),
            run: sample_run_columns(),
        }
    }

    fn conflict(step: FindingStep) -> FindingRow {
        FindingRow {
            kind: FindingKind::Conflict,
            entity: apple(),
            concepts: vec!["Revenues".to_owned()],
            periods: Vec::new(),
            unit: None,
            dimensions: Dimensions::default(),
            subject: None,
            reason: None,
            filing: Some(source("0000320193-24-000123", date(2024, 11, 1)).filing),
            confirmed_by: None,
            confidence: None,
            step,
            run: sample_run_columns(),
        }
    }

    /// Returns the outcome of Apple with the facts, and no current row.
    fn entity(facts: Vec<StandardizedFact>) -> StandardizedEntity {
        StandardizedEntity {
            entity: apple(),
            outcome: SeriesOutcome {
                series: Series {
                    facts,
                    blocked: Vec::new(),
                },
                findings: Vec::new(),
            },
            conflicts: Vec::new(),
            current_facts: Vec::new(),
            current_findings: Vec::new(),
        }
    }

    async fn compared(
        mode: SeriesMode,
        entity: StandardizedEntity,
    ) -> Result<Vec<EntityRows>, StateError> {
        let computed_at = time(COMPUTED_AT);
        let plan = SeriesPlan {
            plan_id: PlanId::at(computed_at),
            computed_at,
            mode,
            run_tasks: 1,
            unit_keys: vec!["t0".to_owned()],
            transform_version: 1,
            inputs: Vec::new(),
            entities: vec![PlannedEntity::from(&apple())],
        };
        let task = SeriesTask::new(plan, 0)
            .expect("Given task 0 of a plan of one task, the task should always build");
        let context = SeriesTaskContext {
            data: (),
            run: sample_run_columns(),
            attempt: 0,
            workers: NonZeroUsize::MIN,
            required: Vec::new(),
            registry: RegistryHandle::us_gaap(),
        };
        let input = StandardizedSeries {
            task,
            entities: vec![entity],
            inputs: Vec::new(),
        };
        let mut state = CompareWithCurrent::new(input, context);
        state.compute_output_data_async().await?;
        Ok(state
            .into_parts()
            .1
            .expect("Given a computed state, the output should always be present")
            .entities)
    }

    async fn compared_facts(
        mode: SeriesMode,
        entity: StandardizedEntity,
    ) -> Vec<StandardizedFactRow> {
        compared(mode, entity)
            .await
            .expect("Given one fact per key, the compare should always succeed")
            .into_iter()
            .flat_map(|rows| rows.facts)
            .collect()
    }

    #[tokio::test]
    async fn should_write_the_fact_as_new_in_a_base_when_a_current_row_has_the_same_value() {
        let entity = StandardizedEntity {
            current_facts: vec![fact_row("1", FactChange::New, EARLIER)],
            ..entity(vec![fact("1")])
        };

        let expected_result = vec![fact_row("1", FactChange::New, COMPUTED_AT)];

        let result = compared_facts(SeriesMode::Base, entity).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn should_write_the_fact_as_new_in_a_base_when_the_runtime_has_many_threads() {
        let entity = entity(vec![fact("1")]);

        let expected_result = vec![fact_row("1", FactChange::New, COMPUTED_AT)];

        let result = compared_facts(SeriesMode::Base, entity).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_no_fact_in_a_delta_when_the_current_row_has_the_same_value() {
        let entity = StandardizedEntity {
            current_facts: vec![fact_row("1", FactChange::New, EARLIER)],
            ..entity(vec![fact("1")])
        };

        let expected_result: Vec<StandardizedFactRow> = Vec::new();

        let result = compared_facts(SeriesMode::Delta, entity).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_a_changed_fact_in_a_delta_when_the_value_differs() {
        let entity = StandardizedEntity {
            current_facts: vec![fact_row("1", FactChange::New, EARLIER)],
            ..entity(vec![fact("2")])
        };

        let expected_result = vec![fact_row("2", FactChange::Changed, COMPUTED_AT)];

        let result = compared_facts(SeriesMode::Delta, entity).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_a_removed_copy_in_a_delta_when_the_run_gives_no_value() {
        let entity = StandardizedEntity {
            current_facts: vec![fact_row("1", FactChange::New, EARLIER)],
            ..entity(Vec::new())
        };

        let expected_result = vec![fact_row("1", FactChange::Removed, COMPUTED_AT)];

        let result = compared_facts(SeriesMode::Delta, entity).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_conflict_rows_with_step_series_when_the_filing_step_wrote_them() {
        let entity = StandardizedEntity {
            conflicts: vec![conflict(FindingStep::Filing)],
            ..entity(Vec::new())
        };

        let expected_result = vec![conflict(FindingStep::Series {
            change: FindingChange::New,
            computed_at: time(COMPUTED_AT),
        })];

        let result: Vec<FindingRow> = compared(SeriesMode::Delta, entity)
            .await
            .expect("Given one conflict, the compare should always succeed")
            .into_iter()
            .flat_map(|rows| rows.findings)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_no_resolved_finding_in_a_base_when_the_run_drops_a_current_finding() {
        let current = conflict(FindingStep::Series {
            change: FindingChange::New,
            computed_at: time(EARLIER),
        });
        let entity = StandardizedEntity {
            current_findings: vec![current],
            ..entity(Vec::new())
        };

        let expected_result: Vec<FindingRow> = Vec::new();

        let result: Vec<FindingRow> = compared(SeriesMode::Base, entity)
            .await
            .expect("Given no new row, the compare should always succeed")
            .into_iter()
            .flat_map(|rows| rows.findings)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_a_series_finding_as_new_with_the_computed_at_of_the_run() {
        let entity = StandardizedEntity {
            outcome: SeriesOutcome {
                series: Series {
                    facts: Vec::new(),
                    blocked: Vec::new(),
                },
                findings: vec![Finding::MissingReport {
                    entity: apple(),
                    period_end: date(2026, 6, 27),
                    fiscal_period: FiscalPeriod::new("Q2")
                        .expect("Given a hardcoded fiscal period, the parse should always succeed"),
                    reason: None,
                }],
            },
            ..entity(Vec::new())
        };

        let expected_result = vec![FindingRow {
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
                computed_at: time(COMPUTED_AT),
            },
            run: sample_run_columns(),
        }];

        let result: Vec<FindingRow> = compared(SeriesMode::Delta, entity)
            .await
            .expect("Given one finding, the compare should always succeed")
            .into_iter()
            .flat_map(|rows| rows.findings)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_series_compare_with_the_entity_when_two_facts_share_a_key() {
        let entity = entity(vec![fact("1"), fact("2")]);

        let expected_result = Some(apple());

        let result = match compared(SeriesMode::Base, entity).await {
            Err(StateError::FailedSeriesCompare(failed)) => Some(failed.entity),
            _ => None,
        };

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_compare_with_current() {
        implements_auto_traits::<CompareWithCurrent<()>>();
    }
}
