//! # Benchmark
//!
//! Provides the [`AnswerKey`], the figures that a person or an agent read from the original reports.
//! The benchmark compares the company files of a few companies with it. A plausibility check knows
//! no true value and finds suspects in all companies.
//!
//! ## Modules
//!
//! - [`answer_key`]: The [`AnswerKey`] and its entries.
//! - [`answer_key_error`]: The [`AnswerKeyError`] of a key that cannot be read.

pub mod answer_key;
pub mod answer_key_error;

pub use answer_key::{Answer, AnswerKey, KeyEntry};
pub use answer_key_error::AnswerKeyError;
