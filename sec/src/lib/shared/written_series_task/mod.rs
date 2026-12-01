//! # Written Series Task
//!
//! Provides [`WrittenSeriesTask`], what one series task wrote.

use std::cmp::Ordering;
use std::hash::{Hash, Hasher};

use state_maschine::prelude::StateData as SMStateData;

use crate::error::State as StateError;
use crate::shared::series_task::SeriesTask;
use crate::traits::state_machine::state::StateData;

/// What one series task wrote: the key of its units, the row count of each unit, and the units
/// that an earlier attempt wrote.
///
/// Two values compare equal if they belong to the same task.
#[derive(Debug, Clone)]
pub struct WrittenSeriesTask {
    /// The task.
    pub task: SeriesTask,
    /// The key of the `standardized_facts` and `findings` units of the task.
    pub unit_key: String,
    /// The rows of the `standardized_facts` unit of the task, written now or by an earlier
    /// attempt.
    pub fact_rows: u64,
    /// The rows of the `findings` unit of the task, written now or by an earlier attempt.
    pub finding_rows: u64,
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
