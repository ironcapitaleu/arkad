//! # Benchmark
//!
//! Provides the [`AnswerKey`], the true figures that the benchmark compares the company files with.
//!
//! A plausibility check finds suspects in all companies and knows no true value. The benchmark
//! covers a few companies and knows the true value of each figure.
//!
//! ## Modules
//!
//! - [`answer_key`]: The [`AnswerKey`] and its entries.
//! - [`answer_key_error`]: The [`AnswerKeyError`] of a key that cannot be read.

pub mod answer_key;
pub mod answer_key_error;

pub use answer_key::{Answer, AnswerKey, KeyEntry};
pub use answer_key_error::AnswerKeyError;
