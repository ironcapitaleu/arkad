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

    /// The text names no company exactly, or more than one.
    #[error(
        "[AmbiguousCompany] The text does not name exactly one company, if this list lacks the \
        right one, call find_company with a longer name, otherwise call again with the CIK of the \
        right one: {candidates}"
    )]
    AmbiguousCompany {
        /// The best matches, each with its CIK and its tickers, separated by commas.
        candidates: String,
    },

    /// The number of periods is outside the limits.
    #[error("[InvalidPeriods] The number of periods must be from 1 to 12")]
    InvalidPeriods,

    /// No company has the CIK, or no company matches the text.
    #[error(
        "[UnknownCompany] No company in our list matches the text, call find_company with a ticker or a shorter name"
    )]
    UnknownCompany,

    /// The company has no figures for a fiscal year and none for a fiscal quarter.
    #[error("[MissingFinancials] We have no annual and no quarterly figures of this company")]
    MissingFinancials,

    /// The company has no figures for the kind of period of the call, but some for the other kind.
    #[error(
        "[MissingPeriods] We have no figures of this company for this kind of period, ask for the \
        other one: annual or quarterly"
    )]
    MissingPeriods,

    /// The call names no line, or too many.
    #[error("[InvalidLineCount] Name 1 to 15 lines, or leave lines out to get the main lines")]
    InvalidLineCount,

    /// The company has no line and no metric of the name.
    #[error("[UnknownLine] This company has no line '{name}' for these periods, it has: {known}")]
    UnknownLine {
        /// The name in the call.
        name: String,
        /// Every line and metric that the company has for the kind of period of the call, separated
        /// by commas.
        known: String,
    },

    /// The plan of the account holds no segments.
    #[error("[SegmentsNotInPlan] The plan of the account has no segments")]
    SegmentsNotInPlan,

    /// The company data cannot be read now. The log holds the cause.
    #[error("[UnavailableData] The company data is not available now, try again in a minute")]
    UnavailableData,
}
