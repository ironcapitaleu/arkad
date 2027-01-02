//! # Tool Error
//!
//! Provides the [`ToolError`] that an AI client reads in the answer of a tool.

use thiserror::Error;

use super::searched_identifier::{IdentifierKind, SearchedIdentifier};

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

    /// The call names no company, or it names too many, or it uses both inputs for a company.
    #[error(
        "[InvalidCompanies] Give one company in company, or 1 to 10 companies in companies, but \
        not both"
    )]
    InvalidCompanies,

    /// The list has more companies than the quota counted for the call.
    #[error("[UncountedCompanies] The message is ambiguous, give the list of companies one time")]
    UncountedCompanies,

    /// The call asks for more figures than one answer can hold.
    #[error(
        "[TooManyFigures] The call asks for {figures} figures, which is companies times lines \
        times periods, ask for 600 at most"
    )]
    TooManyFigures {
        /// The number of figures of the call.
        figures: usize,
    },

    /// The number of periods is outside the limits.
    #[error("[InvalidPeriods] The number of periods must be from 1 to 12")]
    InvalidPeriods,

    /// The text has the form of an identifier of a kind that our list holds, and no company has it.
    #[error(
        "[UncoveredIdentifier] We do not cover the {identifier}, call find_company with the \
        name of the company, because it can have another identifier in our list, and if it finds \
        none, tell the user so"
    )]
    UncoveredIdentifier {
        /// The identifier of the call.
        identifier: SearchedIdentifier,
    },

    /// The same as [`ToolError::UncoveredIdentifier`], but the search finds similar companies.
    #[error(
        "[UncoveredIdentifierInNames] We do not cover the {identifier}, if the text is a name, \
        call again with the CIK of the right company: {candidates}, otherwise these are other \
        companies, so call find_company with the name of the company, and if it finds none, tell \
        the user so"
    )]
    UncoveredIdentifierInNames {
        /// The identifier of the call.
        identifier: SearchedIdentifier,
        /// The best matches by name, each with its CIK and its tickers, separated by commas.
        candidates: String,
    },

    /// The text has the form of an identifier of a kind that our list does not hold.
    #[error(
        "[UnlistedIdentifierKind] Our list holds no {kind}, so we can still have the company, \
        call again with its ticker, its full name, or its CIK"
    )]
    UnlistedIdentifierKind {
        /// The kind of the identifier of the call.
        kind: IdentifierKind,
    },

    /// No company matches the text, and the text does not have the form of an identifier.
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

impl From<SearchedIdentifier> for ToolError {
    /// Returns the error for an identifier that no company has.
    fn from(identifier: SearchedIdentifier) -> Self {
        let kind = identifier.kind();
        if kind.is_listed() {
            Self::UncoveredIdentifier { identifier }
        } else {
            Self::UnlistedIdentifierKind { kind }
        }
    }
}
