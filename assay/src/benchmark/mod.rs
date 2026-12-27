//! # Benchmark
//!
//! Provides the [`BenchmarkReport`], which compares the company files of a few companies with an
//! [`AnswerKey`] and gives two scores. The key holds the figures that a person or an agent read from
//! the original reports. A plausibility check knows
//! no true value and finds suspects in all companies.
//!
//! ## Modules
//!
//! - [`answer_key`]: The [`AnswerKey`] and its entries.
//! - [`answer_key_error`]: The [`AnswerKeyError`] of a key that cannot be read.
//! - [`benchmark_report`]: The [`BenchmarkReport`] with the result of each figure.

pub mod answer_key;
pub mod answer_key_error;
pub mod benchmark_report;

pub use answer_key::{Answer, AnswerKey, KeyEntry};
pub use answer_key_error::AnswerKeyError;
pub use benchmark_report::{BenchmarkReport, FigureResult, Outcome, Scores};
