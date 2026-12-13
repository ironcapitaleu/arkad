//! # State Errors
//!
//! Provides the [`State`] error covering failures inside a state's own logic: CIK validation,
//! Notes period validation, index date validation, daily index and full index parsing, SEC request execution, a missing daily index,
//! the selection of filing documents, document writes, the Company Facts parse, the CIK of the Company Facts, data completeness, the Notes and instance parse, the rows of a filing, and input/context/output handling.
//!
//! The richer variants ([`InvalidCikFormat`], [`InvalidNotesPeriod`], [`InvalidIndexDate`], [`InvalidDailyIndex`], [`InvalidFullIndex`], [`FailedRequestExecution`],
//! [`FailedDocumentSelection`], [`FailedDocumentWrite`], [`FailedCompanyFactsParse`], [`FailedNotesParse`], [`FailedInstanceParse`], [`FailedRowBuild`], [`IncompleteCompanyFacts`]) wrap a domain error with the failing state's name.
//! [`UnexpectedCik`] carries the failing state's name, the CIK of the state, and the CIK of the body.
//! [`InvalidInstanceText`] carries the failing state's name, the filing, and the decode error.
//! [`MissingDailyIndex`] carries the failing state's name and the date.
//! [`UnexpectedDailyIndexFormat`] carries the failing state's name, the date, and the names of
//! the daily files of the date in the quarter listing. [`MissingFullIndexDate`]
//! carries the failing state's name, the date, and the last date of the full index.
//! [`InvalidFiledDateRange`]
//! carries the failing state's name, the quarter, and both dates. The rest are plain markers.
//! [`State`] is wrapped by [`StateMachine`](super::StateMachine) for propagation.
//!
//! ## Modules
//!
//! - [`invalid_cik_format`]: The [`InvalidCikFormat`] error wrapping a CIK validation failure.
//! - [`invalid_notes_period`]: The [`InvalidNotesPeriod`] error wrapping a Notes period validation failure.
//! - [`invalid_index_date`]: The [`InvalidIndexDate`] error wrapping an index date validation failure.
//! - [`invalid_daily_index`]: The [`InvalidDailyIndex`] error wrapping a daily index that does not parse.
//! - [`invalid_full_index`]: The [`InvalidFullIndex`] error wrapping a full index that does not parse.
//! - [`invalid_filed_date_range`]: The [`InvalidFiledDateRange`] error for dates filed out of order or outside the quarter of the full index.
//! - [`failed_request_execution`]: The [`FailedRequestExecution`] error wrapping a failed SEC request.
//! - [`failed_document_selection`]: The [`FailedDocumentSelection`] error for a folder index that names no single XBRL instance or label file.
//! - [`missing_daily_index`]: The [`MissingDailyIndex`] error for a daily index the SEC did not send.
//! - [`unexpected_daily_index_format`]: The [`UnexpectedDailyIndexFormat`] error for a date whose quarter listing names other daily files but not the daily index the job reads.
//! - [`missing_full_index_date`]: The [`MissingFullIndexDate`] error for a date that the full index does not cover yet.
//! - [`failed_document_write`]: The [`FailedDocumentWrite`] error wrapping a rejected store write.
//! - [`failed_company_facts_parse`]: The [`FailedCompanyFactsParse`] error wrapping a Company Facts body that does not parse.
//! - [`unexpected_cik`]: The [`UnexpectedCik`] error for a Company Facts body about another company.
//! - [`incomplete_company_facts`]: The [`IncompleteCompanyFacts`] error for a response missing required fields.
//! - [`failed_notes_parse`]: The [`FailedNotesParse`] error wrapping a Notes filing that does not parse.
//! - [`invalid_instance_text`]: The [`InvalidInstanceText`] error for a stored instance that is not UTF-8.
//! - [`failed_instance_parse`]: The [`FailedInstanceParse`] error wrapping an instance that does not parse.
//! - [`failed_row_build`]: The [`FailedRowBuild`] error wrapping rows of a filing that do not fit their dataset.

use thiserror::Error;

pub mod failed_company_facts_parse;
pub use failed_company_facts_parse::FailedCompanyFactsParse;
pub mod failed_document_selection;
pub use failed_document_selection::FailedDocumentSelection;
pub mod failed_document_write;
pub use failed_document_write::FailedDocumentWrite;
pub mod failed_instance_parse;
pub use failed_instance_parse::FailedInstanceParse;
pub mod failed_notes_parse;
pub use failed_notes_parse::FailedNotesParse;
pub mod failed_request_execution;
pub use failed_request_execution::FailedRequestExecution;
pub mod failed_row_build;
pub use failed_row_build::FailedRowBuild;
pub mod failed_series_compare;
pub use failed_series_compare::FailedSeriesCompare;
pub mod failed_series_input_read;
pub use failed_series_input_read::FailedSeriesInputRead;
pub mod failed_series_unit_write;
pub use failed_series_unit_write::FailedSeriesUnitWrite;
pub mod incomplete_company_facts;
pub use incomplete_company_facts::IncompleteCompanyFacts;
pub mod invalid_cik_format;
pub use invalid_cik_format::InvalidCikFormat;
pub mod invalid_notes_period;
pub use invalid_notes_period::InvalidNotesPeriod;
pub mod invalid_index_date;
pub use invalid_index_date::InvalidIndexDate;
pub mod invalid_daily_index;
pub use invalid_daily_index::InvalidDailyIndex;
pub mod invalid_full_index;
pub use invalid_full_index::InvalidFullIndex;
pub mod invalid_instance_text;
pub use invalid_instance_text::InvalidInstanceText;
pub mod invalid_filed_date_range;
pub use invalid_filed_date_range::InvalidFiledDateRange;
pub mod missing_daily_index;
pub use missing_daily_index::MissingDailyIndex;
pub mod missing_full_index_date;
pub use missing_full_index_date::MissingFullIndexDate;
pub mod unexpected_cik;
pub use unexpected_cik::UnexpectedCik;
pub mod unexpected_daily_index_format;
pub use unexpected_daily_index_format::UnexpectedDailyIndexFormat;

#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, PartialOrd, Hash, Eq, Ord)]
/// Error occurring inside a state's own logic.
///
/// Spans the ways a state can fail while computing its output: a wrapped domain error (invalid
/// CIK, invalid Notes period, invalid index date, invalid daily index, invalid full index, failed request, failed document selection, rejected write, incomplete facts) or a plain marker for invalid input, context, or a
/// failed update/computation.
pub enum State {
    /// Invalid Cik format.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    InvalidCikFormat(InvalidCikFormat),

    /// Invalid Notes period.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    InvalidNotesPeriod(InvalidNotesPeriod),

    /// Invalid index date.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    InvalidIndexDate(InvalidIndexDate),

    /// Invalid daily index: the text of the index does not parse into rows.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    InvalidDailyIndex(InvalidDailyIndex),

    /// Invalid full index: the text of the full index of a quarter does not parse into rows.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    InvalidFullIndex(InvalidFullIndex),

    /// Invalid filed date range: the dates filed that a full index selection keeps are out of
    /// order or outside the quarter of the full index.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    InvalidFiledDateRange(InvalidFiledDateRange),

    /// Indicates that an SEC request execution has failed.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedRequestExecution(FailedRequestExecution),

    /// Indicates that the SEC sent no daily index of a date, and no quarter listing shows that
    /// the day had no filings.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    MissingDailyIndex(MissingDailyIndex),

    /// Indicates that the SEC sent no daily index of a date, but the quarter listing names other
    /// daily files of the date.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    UnexpectedDailyIndexFormat(UnexpectedDailyIndexFormat),

    /// Indicates that the full index of a quarter does not cover a date yet.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    MissingFullIndexDate(MissingFullIndexDate),

    /// Indicates that the folder index of a filing names no single XBRL instance or label file.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedDocumentSelection(FailedDocumentSelection),

    /// Indicates that the store rejected the write of a document.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedDocumentWrite(FailedDocumentWrite),

    /// Indicates that the SEC Company Facts response is missing expected data fields.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    IncompleteCompanyFacts(IncompleteCompanyFacts),

    #[error(transparent)]
    FailedCompanyFactsParse(FailedCompanyFactsParse),

    #[error(transparent)]
    UnexpectedCik(UnexpectedCik),

    /// Indicates that the Notes parser rejected the filing.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedNotesParse(FailedNotesParse),

    /// Indicates that the bytes of a stored instance are not UTF-8 text.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    InvalidInstanceText(InvalidInstanceText),

    /// Indicates that the instance parser rejected the filing.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedInstanceParse(FailedInstanceParse),

    /// Indicates that the rows of a filing do not fit the Arrow form of their dataset.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedRowBuild(FailedRowBuild),

    /// Indicates that a series task failed to read the rows of a unit of its plan. It is boxed,
    /// because it is larger than the other state errors.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedSeriesInputRead(Box<FailedSeriesInputRead>),

    /// Indicates that a series task failed to compare the new rows of an entity with its current
    /// rows. It is boxed, because it is larger than the other state errors.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedSeriesCompare(Box<FailedSeriesCompare>),

    /// Indicates that a series task failed to write its units. It is boxed, because it is larger
    /// than the other state errors.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedSeriesUnitWrite(Box<FailedSeriesUnitWrite>),

    /// Indicates that input data of a `State` is invalid and cannot be used to compute the output data.
    #[error(
        "[StateError] A state level error occurred, Reason: 'Invalid input data provided to state'"
    )]
    InvalidInput,

    /// Indicates that context of a `State` is invalid and cannot be used to compute the output data.
    #[error(
        "[StateError] A state level error occurred, Reason: 'Invalid context data provided to state'"
    )]
    InvalidContext,

    /// Indicates that the output computation of a `State` has failed.
    #[error("[StateError] A state level error occurred, Reason: 'Failed to compute output data'")]
    FailedOutputComputation,

    /// Indicates a failure during the update of the internal `StateData` of the `State`.
    #[error("[StateError] A state level error occurred, Reason: 'Failed to update state data'")]
    StateDataUpdateFailed,

    /// Indicates a failure during the update of the `ContextData` of the `State`.
    #[error("[StateError] A state level error occurred, Reason: 'Failed to update context data'")]
    ContextUpdateFailed,
}

#[cfg(test)]
mod tests {
    use std::{fmt::Debug, hash::Hash};

    use pretty_assertions::assert_eq;

    use super::*;
    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_state_error() {
        implements_auto_traits::<State>();
    }

    const fn implements_send<T: Send>() {}
    const fn implements_sync<T: Sync>() {}

    #[test]
    const fn should_implement_send_for_state_error() {
        implements_send::<State>();
    }

    #[test]
    const fn should_implement_sync_for_state_error() {
        implements_sync::<State>();
    }

    #[test]
    const fn should_be_thread_safe_for_state_error() {
        implements_send::<State>();
        implements_sync::<State>();
    }

    const fn implements_sized<T: Sized>() {}
    #[test]
    const fn should_be_able_to_rely_on_error_being_sized_for_state_error() {
        implements_sized::<State>();
    }

    const fn implements_hash<T: Hash>() {}
    #[test]
    const fn should_be_able_to_rely_on_hash_implementation_for_state_error() {
        implements_hash::<State>();
    }

    const fn implements_partial_eq<T: PartialEq>() {}
    #[test]
    const fn should_be_able_to_rely_on_partial_eq_implementation_for_state_error() {
        implements_partial_eq::<State>();
    }

    const fn implements_eq<T: Eq>() {}
    #[test]
    const fn should_be_able_to_rely_on_eq_implementation_for_state_error() {
        implements_eq::<State>();
    }

    const fn implements_partial_ord<T: PartialOrd>() {}
    #[test]
    const fn should_be_able_to_rely_on_partial_ord_implementation_for_state_error() {
        implements_partial_ord::<State>();
    }

    const fn implements_ord<T: Ord>() {}
    #[test]
    const fn should_be_able_to_rely_on_ord_implementation_for_state_error() {
        implements_ord::<State>();
    }

    const fn implements_debug<T: Debug>() {}
    #[test]
    const fn should_be_able_to_rely_on_debug_implementation_for_state_error() {
        implements_debug::<State>();
    }

    const fn implements_clone<T: Clone>() {}
    #[test]
    const fn should_be_able_to_rely_on_clone_implementation_for_state_error() {
        implements_clone::<State>();
    }

    const fn implements_unpin<T: Unpin>() {}
    #[test]
    const fn should_be_able_to_rely_on_unpin_implementation_for_state_error() {
        implements_unpin::<State>();
    }

    #[test]
    fn should_be_able_to_create_state_invalidinput_error_when_using_enum_directly() {
        let expected_result = State::InvalidInput;

        let result = State::InvalidInput;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_quote_the_reason_when_state_error_is_invalid_context() {
        let error = State::InvalidContext;

        let expected_result = "[StateError] A state level error occurred, Reason: 'Invalid context data provided to state'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_quote_the_reason_when_state_error_is_failed_output_computation() {
        let error = State::FailedOutputComputation;

        let expected_result =
            "[StateError] A state level error occurred, Reason: 'Failed to compute output data'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_quote_the_reason_when_state_error_is_state_data_update_failed() {
        let error = State::StateDataUpdateFailed;

        let expected_result =
            "[StateError] A state level error occurred, Reason: 'Failed to update state data'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_quote_the_reason_when_state_error_is_context_update_failed() {
        let error = State::ContextUpdateFailed;

        let expected_result =
            "[StateError] A state level error occurred, Reason: 'Failed to update context data'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}
