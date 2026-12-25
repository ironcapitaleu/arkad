//! # Series Task
//!
//! Provides [`SeriesTask`], one task of a series run, the [`SeriesTaskContext`] of the states of a
//! task, and the [`InvalidSeriesTask`] error of a task that the plan does not hold.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
use std::num::NonZeroUsize;

use state_maschine::prelude::{Context as SMContext, StateData as SMStateData};
use thiserror::Error;
use xbrl::core::elements::CanonicalElementKind;
use xbrl::core::filing::EntityId;
use xbrl::core::invalid_value::InvalidValue;

use crate::datasets::{ArrowRow, CandidateRow, FilingRow, FilingTemplateRow, RunColumns};
use crate::error::State as StateError;
use crate::jobs::series::SeriesPlan;
use crate::shared::filing_context::RegistryHandle;
use crate::traits::state_machine::state::{Context, StateData};

/// One task of a series run: the plan, the index of the task, and the entities of the task.
///
/// Task `t` of a plan with `n` tasks computes the planned entities whose bucket `b` gives
/// `b mod n = t`. Two tasks compare equal if they have the same plan ID and task index.
#[derive(Debug, Clone)]
pub struct SeriesTask {
    plan: SeriesPlan,
    task_index: u16,
    entities: BTreeMap<EntityId, u8>,
}

impl SeriesTask {
    /// Creates the task with the index `task_index` of the plan.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`InvalidSeriesTask::InvalidTaskIndex`] if the plan has no task of that index.
    /// - [`InvalidSeriesTask::InvalidPlannedEntity`] if an entity of the task is not a valid
    ///   entity ID.
    /// - [`InvalidSeriesTask::MissingInputSource`] if a `candidates`, `filings`, or
    ///   `filing_templates` unit of the plan has no source.
    pub fn new(plan: SeriesPlan, task_index: u16) -> Result<Self, InvalidSeriesTask> {
        if task_index >= plan.run_tasks {
            return Err(InvalidSeriesTask::InvalidTaskIndex {
                task_index,
                run_tasks: plan.run_tasks,
            });
        }
        if let Some(unit) = plan.inputs.iter().find(|unit| {
            unit.source.is_none()
                && [
                    CandidateRow::DATASET,
                    FilingRow::DATASET,
                    FilingTemplateRow::DATASET,
                ]
                .contains(&unit.dataset.as_str())
        }) {
            return Err(InvalidSeriesTask::MissingInputSource {
                dataset: unit.dataset.clone(),
                unit_key: unit.unit_key.clone(),
            });
        }
        let entities = plan
            .entities
            .iter()
            .filter(|entity| u16::from(entity.entity_bucket) % plan.run_tasks == task_index)
            .map(|entity| {
                EntityId::new(&entity.entity_scheme, &entity.entity_id)
                    .map(|id| (id, entity.entity_bucket))
                    .map_err(|source| InvalidSeriesTask::InvalidPlannedEntity {
                        entity_id: entity.entity_id.clone(),
                        source,
                    })
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            plan,
            task_index,
            entities,
        })
    }

    /// Returns the plan of the run.
    #[must_use]
    pub const fn plan(&self) -> &SeriesPlan {
        &self.plan
    }

    /// Returns the index of the task, from 0 to `run_tasks - 1`.
    #[must_use]
    pub const fn task_index(&self) -> u16 {
        self.task_index
    }

    /// Returns the entities of the task, with the bucket of each.
    #[must_use]
    pub const fn entities(&self) -> &BTreeMap<EntityId, u8> {
        &self.entities
    }

    /// Returns the buckets of the entities of the task.
    #[must_use]
    pub fn buckets(&self) -> BTreeSet<u8> {
        self.entities.values().copied().collect()
    }
}

impl PartialEq for SeriesTask {
    fn eq(&self, other: &Self) -> bool {
        (self.plan.plan_id, self.task_index) == (other.plan.plan_id, other.task_index)
    }
}

impl Eq for SeriesTask {}

impl PartialOrd for SeriesTask {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SeriesTask {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.plan.plan_id, self.task_index).cmp(&(other.plan.plan_id, other.task_index))
    }
}

impl Hash for SeriesTask {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.plan.plan_id, self.task_index).hash(state);
    }
}

impl SMStateData for SeriesTask {
    type UpdateType = ();

    fn state(&self) -> &Self {
        self
    }

    fn update_state(&mut self, (): Self::UpdateType) {}
}

impl StateData for SeriesTask {
    fn update_state(&mut self, (): Self::UpdateType) -> Result<(), StateError> {
        Ok(())
    }
}

/// Error of a task that the plan does not hold.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InvalidSeriesTask {
    /// The task index is not below the task count of the plan.
    #[error("[InvalidTaskIndex] Task '{task_index}' is not below the task count '{run_tasks}'")]
    InvalidTaskIndex {
        /// The index of the task.
        task_index: u16,
        /// The task count of the plan.
        run_tasks: u16,
    },
    /// An entity of the plan is not a valid entity ID.
    #[error(
        "[InvalidPlannedEntity] Planned entity '{entity_id}' is not a valid entity ID, Caused by: {source}"
    )]
    InvalidPlannedEntity {
        /// The ID of the entity, as the plan holds it.
        entity_id: String,
        /// Why the ID is not valid.
        #[source]
        source: InvalidValue,
    },
    /// A `candidates`, `filings`, or `filing_templates` unit of the plan has no source, so the
    /// current facts rule cannot rank the unit.
    #[error("[MissingInputSource] Unit '{unit_key}' of '{dataset}' in the plan has no source")]
    MissingInputSource {
        /// The dataset of the unit.
        dataset: String,
        /// The key of the unit.
        unit_key: String,
    },
}

/// The context of the states of one series task: the data store, the run columns, the attempt,
/// the worker count, the required standard concepts, and the taxonomy registry.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SeriesTaskContext<D> {
    /// The store of the datasets and their `unit_manifests`.
    pub data: D,
    /// The run columns that every row of the task carries.
    pub run: RunColumns,
    /// The attempt of the task, from 0.
    pub attempt: u32,
    /// The number of threads that standardize the entities.
    pub workers: NonZeroUsize,
    /// The required standard concepts of the plug-in, such as
    /// [`UsGaap::required_concepts`](xbrl::us_gaap::UsGaap::required_concepts).
    pub required: Vec<CanonicalElementKind>,
    /// The registry whose segment axes give the segment sums and mark the product totals, such as
    /// [`RegistryHandle::us_gaap`].
    pub registry: RegistryHandle,
}

impl<D> SMContext for SeriesTaskContext<D>
where
    D: std::fmt::Debug + Clone + Ord + Hash + Send + Sync + Unpin,
{
    type UpdateType = ();

    fn context(&self) -> &Self {
        self
    }

    fn update_context(&mut self, (): Self::UpdateType) {}
}

impl<D> Context for SeriesTaskContext<D>
where
    D: std::fmt::Debug + Clone + Ord + Hash + Send + Sync + Unpin,
{
    /// Returns 0: a task that fails runs again as a new attempt of the platform.
    fn max_retries(&self) -> u32 {
        0
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use xbrl::core::invalid_value::InvalidValueReason;

    use super::*;
    use crate::datasets::implementations::UnitKind;
    use crate::datasets::series_plan::SeriesMode;
    use crate::datasets::unit_reader::fixtures::time;
    use crate::jobs::series::{InputUnit, PlannedEntity};
    use crate::shared::plan_id::PlanId;

    fn planned(entity_id: &str, entity_bucket: u8) -> PlannedEntity {
        PlannedEntity {
            entity_scheme: "http://www.sec.gov/CIK".to_owned(),
            entity_id: entity_id.to_owned(),
            entity_bucket,
        }
    }

    /// Returns a plan of two tasks that computes entities in the buckets 4, 5, and 6.
    fn plan() -> SeriesPlan {
        let computed_at = time("2026-11-29T11:02:08.713Z");
        SeriesPlan {
            plan_id: PlanId::at(computed_at),
            computed_at,
            mode: SeriesMode::Base,
            run_tasks: 2,
            unit_keys: vec!["base-t0".to_owned(), "base-t1".to_owned()],
            transform_version: 1,
            inputs: Vec::new(),
            entities: vec![
                planned("0000000004", 4),
                planned("0000000005", 5),
                planned("0000000006", 6),
            ],
        }
    }

    #[test]
    fn should_take_the_entities_whose_bucket_gives_the_task_index() {
        let task_index = 1;

        let expected_result = Ok(BTreeMap::from([(
            EntityId::new("http://www.sec.gov/CIK", "0000000005")
                .expect("Given a hardcoded scheme and ID, the creation should always succeed"),
            5,
        )]));

        let result = SeriesTask::new(plan(), task_index).map(|task| task.entities().clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_task_index_when_the_plan_has_fewer_tasks() {
        let task_index = 2;

        let expected_result = Err(InvalidSeriesTask::InvalidTaskIndex {
            task_index: 2,
            run_tasks: 2,
        });

        let result = SeriesTask::new(plan(), task_index).map(|task| task.task_index());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_missing_input_source_when_a_candidates_unit_has_no_source() {
        let unit = InputUnit {
            dataset: "candidates".to_owned(),
            source: None,
            unit_kind: UnitKind::NotesFile,
            unit_key: "2024q1".to_owned(),
            schema_version: 1,
            files: Vec::new(),
        };
        let plan = SeriesPlan {
            inputs: vec![unit],
            ..plan()
        };

        let expected_result = Err(InvalidSeriesTask::MissingInputSource {
            dataset: "candidates".to_owned(),
            unit_key: "2024q1".to_owned(),
        });

        let result = SeriesTask::new(plan, 0).map(|task| task.task_index());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_missing_input_source_when_a_filings_unit_has_no_source() {
        let unit = InputUnit {
            dataset: "filings".to_owned(),
            source: None,
            unit_kind: UnitKind::NotesFile,
            unit_key: "2024q1".to_owned(),
            schema_version: 1,
            files: Vec::new(),
        };
        let plan = SeriesPlan {
            inputs: vec![unit],
            ..plan()
        };

        let expected_result = Err(InvalidSeriesTask::MissingInputSource {
            dataset: "filings".to_owned(),
            unit_key: "2024q1".to_owned(),
        });

        let result = SeriesTask::new(plan, 0).map(|task| task.task_index());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_missing_input_source_when_a_filing_templates_unit_has_no_source() {
        let unit = InputUnit {
            dataset: "filing_templates".to_owned(),
            source: None,
            unit_kind: UnitKind::NotesFile,
            unit_key: "2024q1".to_owned(),
            schema_version: 1,
            files: Vec::new(),
        };
        let plan = SeriesPlan {
            inputs: vec![unit],
            ..plan()
        };

        let expected_result = Err(InvalidSeriesTask::MissingInputSource {
            dataset: "filing_templates".to_owned(),
            unit_key: "2024q1".to_owned(),
        });

        let result = SeriesTask::new(plan, 0).map(|task| task.task_index());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_planned_entity_when_the_id_is_empty() {
        let plan = SeriesPlan {
            entities: vec![planned("", 4)],
            ..plan()
        };

        let expected_result = Err(InvalidSeriesTask::InvalidPlannedEntity {
            entity_id: String::new(),
            source: InvalidValue::new("EntityId", InvalidValueReason::Empty, ""),
        });

        let result = SeriesTask::new(plan, 0).map(|task| task.task_index());

        assert_eq!(result, expected_result);
    }
}

/// A series task and a context for the tests of the series states and transitions.
#[cfg(test)]
pub(crate) mod fixtures {
    use std::num::NonZeroUsize;

    use super::{RegistryHandle, SeriesTask, SeriesTaskContext};
    use crate::datasets::implementations::run_columns::sample_run_columns;
    use crate::datasets::series_plan::SeriesMode;
    use crate::jobs::series::SeriesPlan;
    use crate::shared::plan_id::PlanId;

    /// Returns the task 0 of [`empty_plan`].
    pub fn empty_task() -> SeriesTask {
        SeriesTask::new(empty_plan(), 0)
            .expect("Given task 0 of a plan of one task, the task should always build")
    }

    /// Returns a base plan of one task with no entity and no input, planned at
    /// 2026-11-29T11:02:08.713Z.
    pub fn empty_plan() -> SeriesPlan {
        let computed_at = "2026-11-29T11:02:08.713Z"
            .parse()
            .expect("Given a valid hardcoded time, the parse should always succeed");
        SeriesPlan {
            plan_id: PlanId::at(computed_at),
            computed_at,
            mode: SeriesMode::Base,
            run_tasks: 1,
            unit_keys: vec!["base-t0".to_owned()],
            transform_version: 1,
            inputs: Vec::new(),
            entities: Vec::new(),
        }
    }

    /// Returns a context with no store, one worker, and no required concept.
    pub fn context() -> SeriesTaskContext<()> {
        SeriesTaskContext {
            data: (),
            run: sample_run_columns(),
            attempt: 0,
            workers: NonZeroUsize::MIN,
            required: Vec::new(),
            registry: RegistryHandle::us_gaap(),
        }
    }
}
