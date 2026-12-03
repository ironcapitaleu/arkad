//! # Series States
//!
//! Provides the states of one task of the series step.
//!
//! ## Modules
//!
//! - [`compare_with_current`]: The [`CompareWithCurrent`](compare_with_current::CompareWithCurrent)
//!   state, which turns the outcome of each entity into the rows that the task writes.
//! - [`read_series_inputs`]: The [`ReadSeriesInputs`](read_series_inputs::ReadSeriesInputs)
//!   state, which reads the rows of the entities of the task.
//! - [`standardize_series`]: The [`StandardizeSeries`](standardize_series::StandardizeSeries)
//!   state, which standardizes the series of each entity of the task.
//! - [`write_series_unit`]: The [`WriteSeriesUnit`](write_series_unit::WriteSeriesUnit) state,
//!   which writes the units of the task.

pub mod compare_with_current;
pub mod read_series_inputs;
pub mod standardize_series;
pub mod write_series_unit;
