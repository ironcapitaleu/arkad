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

    /// The text is not a CIK.
    #[error("[InvalidCik] A CIK has 1 to 10 digits, call find_company to get it")]
    InvalidCik,

    /// The number of periods is outside the limits.
    #[error("[InvalidPeriods] The number of periods must be from 1 to 12")]
    InvalidPeriods,

    /// No company has the CIK.
    #[error("[UnknownCompany] We have no company with this CIK, call find_company to get one")]
    UnknownCompany,

    /// The plan of the account holds no segments.
    #[error("[SegmentsNotInPlan] The plan of this API key has no segments")]
    SegmentsNotInPlan,

    /// The company data cannot be read now. The log holds the cause.
    #[error("[UnavailableData] The company data is not available now, try again in a minute")]
    UnavailableData,
}
