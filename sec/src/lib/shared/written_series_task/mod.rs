//! # Written Series Task
//!
//! Provides [`WrittenSeriesTask`], what one series task wrote.

use std::cmp::Ordering;
use std::hash::{Hash, Hasher};

use state_maschine::prelude::StateData as SMStateData;

use crate::error::State as StateError;
use crate::shared::series_task::SeriesTask;
use crate::traits::state_machine::state::StateData;

/// What one series task wrote: the key of its units and the count of their rows.
///
/// Two values compare equal if they belong to the same task.
#[derive(Debug, Clone)]
pub struct WrittenSeriesTask {
    /// The task.
    pub task: SeriesTask,
    /// The key of the `standardized_facts` and `findings` units of the task.
    pub unit_key: String,
    /// The rows that the task wrote to `standardized_facts`.
    pub fact_rows: usize,
    /// The rows that the task wrote to `findings`.
    pub finding_rows: usize,
    /// The units that an earlier attempt of the task wrote, so this attempt skipped them.
    pub skipped_units: usize,
}

impl PartialEq for WrittenSeriesTask {
    fn eq(&self, other: &Self) -> bool {
        self.task == other.task
    }
}

impl Eq for WrittenSeriesTask {}

impl PartialOrd for WrittenSeriesTask {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for WrittenSeriesTask {
    fn cmp(&self, other: &Self) -> Ordering {
        self.task.cmp(&other.task)
    }
}

impl Hash for WrittenSeriesTask {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.task.hash(state);
    }
}

impl SMStateData for WrittenSeriesTask {
    type UpdateType = ();

    fn state(&self) -> &Self {
        self
    }

    fn update_state(&mut self, (): Self::UpdateType) {}
}

impl StateData for WrittenSeriesTask {
    fn update_state(&mut self, (): Self::UpdateType) -> Result<(), StateError> {
        Ok(())
    }
}
