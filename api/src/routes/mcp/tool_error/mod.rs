//! # Tool Error
//!
//! Provides the [`ToolError`] that an AI client reads in the answer of a tool.

use thiserror::Error;

/// Separates the reasons why a tool gives no figures.
///
/// The client reads the text and can correct its call, so the text says what to do. It names no
/// address of a file.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ToolError {
    /// The search text has no letter and no digit.
    #[error("[EmptySearch] The search is empty, give a name, a ticker, or a CIK")]
    EmptySearch,

    /// The company data cannot be read now. The log holds the cause.
    #[error("[UnavailableData] The company data is not available now, try again in a minute")]
    UnavailableData,
}
