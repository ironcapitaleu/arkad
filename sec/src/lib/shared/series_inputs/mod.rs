//! # Series Inputs
//!
//! Provides [`SeriesInputs`], the rows that one series task reads, with the [`EntityInputs`] of
//! each entity.

use std::cmp::Ordering;
use std::hash::{Hash, Hasher};

use state_maschine::prelude::StateData as SMStateData;
use xbrl::core::candidate::Candidate;
use xbrl::core::filing::{EntityId, Filing};
use xbrl::core::template::TemplateAssignment;

use crate::datasets::implementations::UnitInput;
use crate::datasets::{FindingRow, StandardizedFactRow};
use crate::error::State as StateError;
use crate::shared::series_task::SeriesTask;
use crate::traits::state_machine::state::StateData;

/// The rows that one series task reads, per entity of the task.
///
/// Two values compare equal if they belong to the same task.
#[derive(Debug, Clone)]
pub struct SeriesInputs {
    /// The task.
    pub task: SeriesTask,
    /// The inputs of each entity of the task, sorted by entity. An entity without rows has empty
    /// inputs.
    pub entities: Vec<EntityInputs>,
    /// The path and the SHA-256 of each part that the task read, for the `inputs` of its units.
    pub inputs: Vec<UnitInput>,
}

/// The rows of one entity that the series step reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityInputs {
    /// The entity.
    pub entity: EntityId,
    /// The candidates of the entity, of one unit per filing.
    pub candidates: Vec<Candidate>,
    /// The filings of the entity, of one unit per filing.
    pub filings: Vec<Filing>,
    /// The industry templates of the filings of the entity, one per filing and dimensions.
    pub templates: Vec<TemplateAssignment>,
    /// The `Conflict` rows of the entity with `step = filing`.
    pub conflicts: Vec<FindingRow>,
    /// The `standardized_facts` rows of the entity of the series runs that count.
    pub current_facts: Vec<StandardizedFactRow>,
    /// The `findings` rows of the entity with `step = series` of the series runs that count.
    pub current_findings: Vec<FindingRow>,
}

impl PartialEq for SeriesInputs {
    fn eq(&self, other: &Self) -> bool {
        self.task == other.task
    }
}

impl Eq for SeriesInputs {}

impl PartialOrd for SeriesInputs {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SeriesInputs {
    fn cmp(&self, other: &Self) -> Ordering {
        self.task.cmp(&other.task)
    }
}

impl Hash for SeriesInputs {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.task.hash(state);
    }
}

impl SMStateData for SeriesInputs {
    type UpdateType = ();

    fn state(&self) -> &Self {
        self
    }

    fn update_state(&mut self, (): Self::UpdateType) {}
}

impl StateData for SeriesInputs {
    fn update_state(&mut self, (): Self::UpdateType) -> Result<(), StateError> {
        Ok(())
    }
}
