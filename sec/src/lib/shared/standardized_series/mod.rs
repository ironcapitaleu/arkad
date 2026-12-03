//! # Standardized Series
//!
//! Provides [`StandardizedSeries`], the outcome of `standardize_series` for each entity of one
//! series task, with the [`StandardizedEntity`] of each entity.

use std::cmp::Ordering;
use std::hash::{Hash, Hasher};

use state_maschine::prelude::StateData as SMStateData;
use xbrl::core::filing::EntityId;
use xbrl::core::series::SeriesOutcome;

use crate::datasets::implementations::UnitInput;
use crate::datasets::{FindingRow, StandardizedFactRow};
use crate::error::State as StateError;
use crate::shared::series_task::SeriesTask;
use crate::traits::state_machine::state::StateData;

/// The outcome of each entity of one series task.
///
/// Two values compare equal if they belong to the same task.
#[derive(Debug, Clone)]
pub struct StandardizedSeries {
    /// The task.
    pub task: SeriesTask,
    /// The outcome of each entity of the task, sorted by entity.
    pub entities: Vec<StandardizedEntity>,
    /// The path and the SHA-256 of each part that the task read, for the `inputs` of its units.
    pub inputs: Vec<UnitInput>,
}

/// The outcome of `standardize_series` for one entity, with the rows that the compare needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandardizedEntity {
    /// The entity.
    pub entity: EntityId,
    /// The standardized facts and the findings of the entity.
    pub outcome: SeriesOutcome,
    /// The `Conflict` rows of the entity with `step = filing`, which the series step writes again
    /// with `step = series`.
    pub conflicts: Vec<FindingRow>,
    /// The `standardized_facts` rows of the entity of the series runs that count.
    pub current_facts: Vec<StandardizedFactRow>,
    /// The `findings` rows of the entity with `step = series` of the series runs that count.
    pub current_findings: Vec<FindingRow>,
}

impl PartialEq for StandardizedSeries {
    fn eq(&self, other: &Self) -> bool {
        self.task == other.task
    }
}

impl Eq for StandardizedSeries {}

impl PartialOrd for StandardizedSeries {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for StandardizedSeries {
    fn cmp(&self, other: &Self) -> Ordering {
        self.task.cmp(&other.task)
    }
}

impl Hash for StandardizedSeries {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.task.hash(state);
    }
}

impl SMStateData for StandardizedSeries {
    type UpdateType = ();

    fn state(&self) -> &Self {
        self
    }

    fn update_state(&mut self, (): Self::UpdateType) {}
}

impl StateData for StandardizedSeries {
    fn update_state(&mut self, (): Self::UpdateType) -> Result<(), StateError> {
        Ok(())
    }
}
