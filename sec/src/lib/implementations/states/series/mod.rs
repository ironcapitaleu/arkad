//! # Series States
//!
//! Provides the states of one task of the series step.
//!
//! ## Modules
//!
//! - [`read_series_inputs`]: The [`ReadSeriesInputs`](read_series_inputs::ReadSeriesInputs)
//!   state, which reads the rows of the entities of the task.
//! - [`standardize_series`]: The [`StandardizeSeries`](standardize_series::StandardizeSeries)
//!   state, which standardizes the series of each entity of the task.

pub mod read_series_inputs;
pub mod standardize_series;
