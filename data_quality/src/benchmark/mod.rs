//! # Benchmark
//!
//! Provides the [`BenchmarkReport`], which compares the company files of a few companies with an
//! [`AnswerKey`] and gives two scores. The key holds the figures that a person or an agent read from
//! the original reports.
//!
//! ## Modules
//!
//! - [`answer_key`]: The [`AnswerKey`] and its entries.
//! - [`answer_key_error`]: The [`AnswerKeyError`] of a key that cannot be read.
//! - [`benchmark_report`]: The [`BenchmarkReport`] with the result of each figure.
//! - [`figure_source`]: The [`FigureSource`], the filed facts and the rules behind a figure.
//! - `page`: The HTML page of a report.

pub mod answer_key;
pub mod answer_key_error;
pub mod benchmark_report;
pub mod figure_source;
mod page;

pub use answer_key::{Answer, AnswerKey, KeyEntry, PeriodType};
pub use answer_key_error::AnswerKeyError;
pub use benchmark_report::{BenchmarkReport, FigureResult, Outcome, Scores};
pub use figure_source::{AppliedRule, FigureSource, FiledFact};
