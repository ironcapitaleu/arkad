//! # Series Rows
//!
//! Provides [`SeriesRows`], the rows that one series task writes, with the [`EntityRows`] of each
//! entity.

use std::cmp::Ordering;
use std::hash::{Hash, Hasher};

use state_maschine::prelude::StateData as SMStateData;
use xbrl::core::filing::EntityId;

use crate::datasets::implementations::UnitInput;
use crate::datasets::{FindingRow, StandardizedFactRow};
use crate::error::State as StateError;
use crate::shared::series_task::SeriesTask;
use crate::traits::state_machine::state::StateData;

/// The rows that one series task writes, per entity of the task.
///
/// Two values compare equal if they belong to the same task.
#[derive(Debug, Clone)]
pub struct SeriesRows {
    /// The task.
    pub task: SeriesTask,
    /// The rows of each entity of the task, sorted by entity. An entity with no changed row has an
    /// [`EntityRows`] with empty `facts` and `findings`.
    pub entities: Vec<EntityRows>,
    /// The path and the SHA-256 of each part that the task read, for the `inputs` of its units.
    pub inputs: Vec<UnitInput>,
}

/// The rows of one entity that a series task writes, each with `change` and `computed_at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityRows {
    /// The entity.
    pub entity: EntityId,
    /// The rows of `standardized_facts`, sorted by row key.
    pub facts: Vec<StandardizedFactRow>,
    /// The rows of `findings` with `step = series`, sorted by row key.
    pub findings: Vec<FindingRow>,
}

impl PartialEq for SeriesRows {
    fn eq(&self, other: &Self) -> bool {
        self.task == other.task
    }
}

impl Eq for SeriesRows {}

impl PartialOrd for SeriesRows {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SeriesRows {
    fn cmp(&self, other: &Self) -> Ordering {
        self.task.cmp(&other.task)
    }
}

impl Hash for SeriesRows {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.task.hash(state);
    }
}

impl SMStateData for SeriesRows {
    type UpdateType = ();

    fn state(&self) -> &Self {
        self
    }

    fn update_state(&mut self, (): Self::UpdateType) {}
}

impl StateData for SeriesRows {
    fn update_state(&mut self, (): Self::UpdateType) -> Result<(), StateError> {
        Ok(())
    }
}
