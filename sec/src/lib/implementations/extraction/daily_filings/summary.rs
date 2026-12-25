//! # Summary
//!
//! Provides [`DailyRunSummary`], the outcome of every date of one `daily_filings` run, and the rules
//! that sort an error into an outcome.
//!
//! A date is pending if its daily index, or the full index of its quarter, does not exist yet, and
//! a later run reads the date again.
//! A filing is unextractable if its folder holds no XBRL instance. Neither fails the run.

use jiff::ToSpan;
use jiff::civil::Date;
use serde_json::{Value, json};
use thiserror::Error;

use super::PENDING_DAYS;
use crate::error::{State as StateError, StateMachine};
use crate::implementations::extraction::notes::summary::is_absent_file;
use crate::prelude::StreamError;
use crate::shared::accession_number::AccessionNumber;
use crate::shared::cik::Cik;
use crate::shared::filing_documents::FilingDocumentsError;

/// The outcome of one date.
#[derive(Debug)]
pub(super) enum DateOutcome {
    /// Detection returned the selected filings, and the run tried to extract each one and its
    /// company.
    Processed {
        /// The outcome of each selected filing.
        filings: Vec<FilingOutcome>,
        /// The outcome of the `submissions` file of each company.
        companies: Vec<CompanyOutcome>,
    },
    /// The daily index, or the full index of the quarter of the date, does not exist yet, and a
    /// later run reads the date again.
    Pending(StreamError),
    /// Detection failed, and the run ran no filing of the date.
    Failed(StreamError),
    /// The full index selected the filings, and the run tried to extract each one and its
    /// company, but the daily index of the date failed. The date is pending or failed under the
    /// pending rule.
    Unlisted {
        /// The outcome of each selected filing.
        filings: Vec<FilingOutcome>,
        /// The outcome of the `submissions` file of each company.
        companies: Vec<CompanyOutcome>,
        /// The error of the daily index.
        daily_index: StreamError,
        /// `true` if the date is pending, `false` if it failed.
        pending: bool,
    },
}

/// How the run got the stored documents of a filing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fetch {
    /// The run downloaded and stored the documents.
    Downloaded,
    /// The store already held an intact copy of every file that the selection picks, so the run sent
    /// no request for the filing.
    AlreadyStored,
    /// The store held a folder index that lists no XBRL instance, so the run sent no request for
    /// the filing. The filing is unextractable, as an earlier run found.
    SkippedUnextractable,
}

/// The outcome of one filing: how the run got its documents, or the error of the state that
/// failed.
#[derive(Debug)]
pub(super) struct FilingOutcome {
    /// The accession number of the filing.
    pub(super) accession_number: AccessionNumber,
    /// `Ok` if the store holds the documents of the filing after the run.
    pub(super) result: Result<Fetch, StreamError>,
}

/// The outcome of the `submissions` file of one company.
#[derive(Debug)]
pub(super) struct CompanyOutcome {
    /// The CIK of the company.
    pub(super) cik: Cik,
    /// `Ok` if the run stored the `submissions` file.
    pub(super) result: Result<(), StreamError>,
}

/// The outcome of every date of one run, oldest date first.
#[derive(Debug)]
pub struct DailyRunSummary(pub(super) Vec<(Date, DateOutcome)>);

/// The error of a run in which at least one date, filing, or `submissions` file failed.
#[derive(Debug, Error, PartialEq, Eq)]
#[error(
    "[FailedDailyRun] A run of {dates} dates has {failures} failed dates, filings, or submissions files"
)]
pub struct FailedDailyRun {
    /// The number of failed dates, filings, and `submissions` files.
    pub failures: usize,
    /// The number of failed dates whose only error is a `MissingDailyIndex`. Each of them also
    /// counts in `failures`.
    pub missing_daily_indexes: usize,
    /// The number of dates in the run.
    pub dates: usize,
}

impl FailedDailyRun {
    /// Returns `true` if each failure of the run is a date that failed with `MissingDailyIndex`.
    #[must_use]
    pub const fn has_only_missing_daily_indexes(&self) -> bool {
        self.failures == self.missing_daily_indexes
    }
}

/// Returns `true` if `date` failed only because its daily index or its full index does not cover
/// it yet. A later run reads `date` again.
///
/// That holds if `error` is a `MissingDailyIndex` or a `MissingFullIndexDate`, `date` is not
/// `first_date`, and `date` is on or
/// after the date [`PENDING_DAYS`] - 1 days before `as_of`. The first date of a run can be its last
/// read, for example `yesterday-3` in the scheduled run, so a missing index there fails the run.
/// This keeps the rule safe whatever window the job sets.
pub(super) fn is_pending(error: &StreamError, date: Date, first_date: Date, as_of: Date) -> bool {
    date != first_date
        && is_recent(date, as_of)
        && matches!(
            &*error.source,
            StateMachine::State(
                StateError::MissingDailyIndex(_) | StateError::MissingFullIndexDate(_)
            )
        )
}

/// Returns `true` if the detection of a quarter failed only because the SEC has not published its
/// full index yet, and a later run reads the dates of the quarter again.
///
/// That holds if the SEC answered 403 or 404 for the full index, `quarter_first_date` is not
/// `first_date`, and `quarter_first_date` is on or after the date [`PENDING_DAYS`] - 1 days before
/// `as_of`. `quarter_first_date` is the first date of the run in the quarter. As in
/// [`is_pending`], the first date of a run can be its last read, so an absent index there fails
/// the run. Unlike [`is_pending`], no quarter listing confirms the absence, so a 403 from
/// throttling also counts.
pub(super) fn is_pending_quarter(
    error: &StreamError,
    quarter_first_date: Date,
    first_date: Date,
    as_of: Date,
) -> bool {
    quarter_first_date != first_date
        && is_recent(quarter_first_date, as_of)
        && is_absent_file(error)
}

/// Returns `true` if `error` is a `MissingDailyIndex`.
const fn is_missing_daily_index(error: &StreamError) -> bool {
    matches!(
        &*error.source,
        StateMachine::State(StateError::MissingDailyIndex(_))
    )
}

/// Returns `true` if `date` is on or after the date [`PENDING_DAYS`] - 1 days before `as_of`.
fn is_recent(date: Date, as_of: Date) -> bool {
    // An `as_of` near `Date::MIN` has no oldest pending date, so every date is recent.
    as_of
        .checked_sub((PENDING_DAYS - 1).days())
        .ok()
        .is_none_or(|oldest_pending| date >= oldest_pending)
}

/// Returns `true` if the folder of the filing holds no XBRL instance.
///
/// A filing like that fails the same way on every attempt, so it does not fail the run. A folder
/// with more than one candidate fails the run, because it shows a gap in the selection rules.
pub(super) const fn is_unextractable(error: &StreamError) -> bool {
    matches!(
        &*error.source,
        StateMachine::State(StateError::FailedDocumentSelection(failure))
            if is_missing_instance(&failure.filing_documents_error)
    )
}

/// Returns `true` if the selection failed because the folder holds no XBRL instance.
///
/// [`is_unextractable`] and the skip from a stored folder index share this rule, so a filing that
/// one run reports as unextractable is the one that a later run skips.
pub(super) const fn is_missing_instance(error: &FilingDocumentsError) -> bool {
    matches!(error, FilingDocumentsError::MissingXbrlInstance { .. })
}

impl DailyRunSummary {
    /// Returns `Ok` if no date, filing, or `submissions` file failed.
    ///
    /// # Errors
    ///
    /// Returns [`FailedDailyRun`] if at least one of them failed. A pending date and an
    /// unextractable filing do not count as failed.
    pub fn result(&self) -> Result<(), FailedDailyRun> {
        match self.failure_count() {
            0 => Ok(()),
            failures => Err(FailedDailyRun {
                failures,
                missing_daily_indexes: self.missing_daily_index_count(),
                dates: self.0.len(),
            }),
        }
    }

    /// Returns the number of failed dates, filings, and `submissions` files.
    fn failure_count(&self) -> usize {
        self.0
            .iter()
            .map(|(_, outcome)| match outcome {
                DateOutcome::Processed { filings, companies } => {
                    failed_extractions(filings, companies)
                }
                DateOutcome::Pending(_) => 0,
                DateOutcome::Failed(_) => 1,
                DateOutcome::Unlisted {
                    filings,
                    companies,
                    pending,
                    ..
                } => failed_extractions(filings, companies) + usize::from(!pending),
            })
            .sum()
    }

    /// Returns the number of failed dates whose only error is a `MissingDailyIndex`.
    ///
    /// The failed filings and `submissions` files of an unlisted date do not count here.
    fn missing_daily_index_count(&self) -> usize {
        self.0
            .iter()
            .filter(|(_, outcome)| match outcome {
                DateOutcome::Failed(error) => is_missing_daily_index(error),
                DateOutcome::Unlisted {
                    daily_index,
                    pending,
                    ..
                } => !pending && is_missing_daily_index(daily_index),
                DateOutcome::Processed { .. } | DateOutcome::Pending(_) => false,
            })
            .count()
    }

    /// Returns one JSON entry per date.
    ///
    /// Each entry names the date and the outcome of detection: `processed`, `empty` (no filing
    /// selected), `pending`, or `failed`. A pending or failed date whose filings ran also lists
    /// them, as a processed date does. A processed date lists the counts of selected, stored,
    /// and already stored filings, the counts of `submissions` files, and each unextractable or
    /// failed one with its error. A stored filing is one the run downloaded. An already stored
    /// filing is one the store held before the run, so the run sent no request for it. A skipped
    /// unextractable filing is one whose stored folder index lists no XBRL instance.
    #[must_use]
    pub fn entries(&self) -> Vec<Value> {
        self.0
            .iter()
            .map(|(date, outcome)| match outcome {
                DateOutcome::Processed { filings, companies } => json!({
                    "date": date.to_string(),
                    "detection": if filings.is_empty() { "empty" } else { "processed" },
                    "filings": filing_entries(filings),
                    "submissions": company_entries(companies),
                }),
                DateOutcome::Pending(error) => json!({
                    "date": date.to_string(),
                    "detection": "pending",
                    "error": error.to_string(),
                }),
                DateOutcome::Failed(error) => json!({
                    "date": date.to_string(),
                    "detection": "failed",
                    "failed_state": error.state_name,
                    "error": error.to_string(),
                }),
                DateOutcome::Unlisted {
                    filings,
                    companies,
                    daily_index,
                    pending,
                } => json!({
                    "date": date.to_string(),
                    "detection": if *pending { "pending" } else { "failed" },
                    "failed_state": daily_index.state_name,
                    "error": daily_index.to_string(),
                    "filings": filing_entries(filings),
                    "submissions": company_entries(companies),
                }),
            })
            .collect()
    }
}

/// Returns the number of failed filings, without the unextractable ones, and of failed
/// `submissions` files.
fn failed_extractions(filings: &[FilingOutcome], companies: &[CompanyOutcome]) -> usize {
    let failed_filings = filings
        .iter()
        .filter(|filing| {
            filing
                .result
                .as_ref()
                .is_err_and(|error| !is_unextractable(error))
        })
        .count();
    let failed_companies = companies
        .iter()
        .filter(|company| company.result.is_err())
        .count();
    failed_filings + failed_companies
}

/// Returns the counts of the filings of one date, and each unextractable or failed filing.
fn filing_entries(filings: &[FilingOutcome]) -> Value {
    let errors = |unextractable: bool| -> Vec<Value> {
        filings
            .iter()
            .filter_map(|filing| filing.result.as_ref().err().map(|error| (filing, error)))
            .filter(|(_, error)| is_unextractable(error) == unextractable)
            .map(|(filing, error)| {
                json!({
                    "accession_number": filing.accession_number.to_string(),
                    "failed_state": error.state_name,
                    "error": error.to_string(),
                })
            })
            .collect()
    };
    let fetched_by = |fetch: Fetch| {
        filings
            .iter()
            .filter(|filing| filing.result.as_ref().is_ok_and(|found| *found == fetch))
            .count()
    };
    json!({
        "selected": filings.len(),
        "stored": fetched_by(Fetch::Downloaded),
        "already_stored": fetched_by(Fetch::AlreadyStored),
        "skipped_unextractable": fetched_by(Fetch::SkippedUnextractable),
        "unextractable": errors(true),
        "failed": errors(false),
    })
}

/// Returns the counts of the `submissions` files of one date, and each failed one.
fn company_entries(companies: &[CompanyOutcome]) -> Value {
    let failed: Vec<Value> = companies
        .iter()
        .filter_map(|company| {
            company.result.as_ref().err().map(|error| {
                json!({
                    "cik": company.cik.to_string(),
                    "failed_state": error.state_name,
                    "error": error.to_string(),
                })
            })
        })
        .collect();
    json!({
        "companies": companies.len(),
        "stored": companies.iter().filter(|company| company.result.is_ok()).count(),
        "failed": failed,
    })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use uuid::Uuid;

    use crate::error::state_machine::state::{
        FailedDocumentSelection, FailedRequestExecution, MissingDailyIndex, MissingFullIndexDate,
        UnexpectedDailyIndexFormat,
    };
    use crate::prelude::StreamEvent;
    use crate::shared::filing_documents::FilingDocumentRole;
    use crate::shared::http_client::implementations::sec_client::error::FailedSecRequest;
    use crate::shared::index_date::IndexDate;
    use crate::shared::response::implementations::sec_response::error::{
        ErrorReason, InvalidSecResponse,
    };
    use crate::shared::status_code::StatusCode;

    use super::*;

    const ACCESSION_NUMBER: &str = "0000003545-26-000047";

    fn date(value: &str) -> Date {
        value
            .parse()
            .expect("Given a hardcoded valid date, parsing should always succeed")
    }

    fn accession_number() -> AccessionNumber {
        AccessionNumber::new(ACCESSION_NUMBER).expect(
            "Given a hardcoded accession number of the right shape, creation should always succeed",
        )
    }

    fn cik() -> Cik {
        Cik::new("3545").expect("Given a hardcoded valid CIK, parsing should always succeed")
    }

    fn stream_error(state_name: &str, source: StateMachine) -> StreamError {
        StreamError {
            event: StreamEvent::StateFailed,
            execution_id: Uuid::nil(),
            state_name: state_name.to_string(),
            data: Value::Null,
            source: Box::new(source),
        }
    }

    /// Returns the error of a full index request that the SEC answered with `status_code`.
    fn answered(status_code: StatusCode) -> StreamError {
        let response_error =
            InvalidSecResponse::new(ErrorReason::InvalidStatusCode { status_code });
        let failure = FailedRequestExecution::new(
            "Execute SEC Request",
            FailedSecRequest::from(response_error),
        );
        stream_error(
            "Execute SEC Request",
            StateMachine::State(StateError::FailedRequestExecution(failure)),
        )
    }

    fn missing_daily_index(index_date: &str) -> StreamError {
        let index_date = IndexDate::new(index_date)
            .expect("Given a hardcoded valid date, the index date should always build");
        stream_error(
            "Download Daily Index",
            StateMachine::State(StateError::MissingDailyIndex(MissingDailyIndex::new(
                "Download Daily Index",
                index_date,
            ))),
        )
    }

    fn failed_selection(filing_documents_error: FilingDocumentsError) -> StreamError {
        stream_error(
            "Select Filing Documents",
            StateMachine::State(StateError::FailedDocumentSelection(
                FailedDocumentSelection::new("Select Filing Documents", filing_documents_error),
            )),
        )
    }

    fn missing_instance() -> StreamError {
        failed_selection(FilingDocumentsError::MissingXbrlInstance {
            accession_number: accession_number(),
        })
    }

    fn ambiguous_instance() -> StreamError {
        failed_selection(FilingDocumentsError::AmbiguousFilingDocument {
            accession_number: accession_number(),
            role: FilingDocumentRole::XbrlInstance,
            candidate_count: 2,
        })
    }

    fn configuration_error() -> StreamError {
        stream_error("Validate CIK Format", StateMachine::InvalidConfiguration)
    }

    fn processed(
        filing_results: Vec<Result<Fetch, StreamError>>,
        company_results: Vec<Result<(), StreamError>>,
    ) -> DateOutcome {
        DateOutcome::Processed {
            filings: filing_results
                .into_iter()
                .map(|result| FilingOutcome {
                    accession_number: accession_number(),
                    result,
                })
                .collect(),
            companies: company_results
                .into_iter()
                .map(|result| CompanyOutcome { cik: cik(), result })
                .collect(),
        }
    }

    /// Returns the outcome of a date whose filings ran, as [`processed`] builds it, after its daily
    /// index failed with `daily_index`.
    fn unlisted(
        filing_results: Vec<Result<Fetch, StreamError>>,
        company_results: Vec<Result<(), StreamError>>,
        daily_index: StreamError,
        pending: bool,
    ) -> DateOutcome {
        let DateOutcome::Processed { filings, companies } =
            processed(filing_results, company_results)
        else {
            unreachable!("`processed` always returns `DateOutcome::Processed`")
        };
        DateOutcome::Unlisted {
            filings,
            companies,
            daily_index,
            pending,
        }
    }

    #[test]
    fn should_count_an_unlisted_date_as_one_failure_when_its_daily_index_failed_on_an_old_date() {
        let summary = DailyRunSummary(vec![(
            date("2026-09-30"),
            unlisted(
                vec![Ok(Fetch::Downloaded)],
                vec![Ok(())],
                missing_daily_index("2026-09-30"),
                false,
            ),
        )]);

        let expected_result = Err(FailedDailyRun {
            failures: 1,
            missing_daily_indexes: 1,
            dates: 1,
        });

        let result = summary.result();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_the_filings_and_the_daily_index_error_when_an_unlisted_date_is_pending() {
        let summary = DailyRunSummary(vec![(
            date("2026-10-30"),
            unlisted(
                vec![Ok(Fetch::Downloaded)],
                vec![Ok(())],
                configuration_error(),
                true,
            ),
        )]);

        let expected_result = vec![json!({
            "date": "2026-10-30",
            "detection": "pending",
            "failed_state": "Validate CIK Format",
            "error": "[StreamError][00000000-0000-0000-0000-000000000000] 'state_failed' in 'Validate CIK Format', Caused by: [InvalidConfiguration] Invalid configuration of the state machine",
            "filings": {
                "selected": 1,
                "stored": 1,
                "already_stored": 0,
                "skipped_unextractable": 0,
                "unextractable": [],
                "failed": [],
            },
            "submissions": {
                "companies": 1,
                "stored": 1,
                "failed": [],
            },
        })];

        let result = summary.entries();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_missing_index_as_pending_when_the_date_is_two_days_before_as_of() {
        let run_date = date("2026-10-29");
        let error = missing_daily_index("2026-10-29");
        let first_date = date("2026-10-28");
        let as_of = date("2026-10-31");

        let expected_result = true;

        let result = is_pending(&error, run_date, first_date, as_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_an_unexpected_daily_index_format_as_pending_when_the_date_is_two_days_before_as_of()
     {
        let index_date = IndexDate::new("2026-12-07")
            .expect("Given a hardcoded valid date, the index date should always build");
        let error = stream_error(
            "Download Daily Index",
            StateMachine::State(StateError::UnexpectedDailyIndexFormat(
                UnexpectedDailyIndexFormat::new(
                    "Download Daily Index",
                    index_date,
                    vec!["company.20261207.idx".to_string()],
                ),
            )),
        );
        let run_date = date("2026-12-07");
        let first_date = date("2026-12-06");
        let as_of = date("2026-12-09");

        let expected_result = false;

        let result = is_pending(&error, run_date, first_date, as_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_missing_full_index_date_as_pending_when_the_date_is_one_day_before_as_of() {
        let run_date = date("2026-11-13");
        let error = stream_error(
            "Select Full Index Filings",
            StateMachine::State(
                MissingFullIndexDate::new(
                    "Select Full Index Filings",
                    date("2026-11-13"),
                    date("2026-11-12"),
                )
                .into(),
            ),
        );
        let first_date = date("2026-11-06");
        let as_of = date("2026-11-14");

        let expected_result = true;

        let result = is_pending(&error, run_date, first_date, as_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_a_missing_index_as_pending_when_the_date_is_three_days_before_as_of() {
        let run_date = date("2026-10-28");
        let error = missing_daily_index("2026-10-28");
        let first_date = date("2026-10-27");
        let as_of = date("2026-10-31");

        let expected_result = false;

        let result = is_pending(&error, run_date, first_date, as_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_a_missing_index_as_pending_when_the_date_is_the_first_date() {
        let run_date = date("2026-10-31");
        let error = missing_daily_index("2026-10-31");
        let first_date = date("2026-10-31");
        let as_of = date("2026-10-31");

        let expected_result = false;

        let result = is_pending(&error, run_date, first_date, as_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_another_detection_error_as_pending_when_the_date_is_as_of() {
        let run_date = date("2026-10-31");
        let error = configuration_error();
        let first_date = date("2026-10-28");
        let as_of = date("2026-10-31");

        let expected_result = false;

        let result = is_pending(&error, run_date, first_date, as_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_missing_index_as_pending_when_the_date_is_after_as_of() {
        let run_date = date("2026-11-05");
        let error = missing_daily_index("2026-11-05");
        let first_date = date("2026-10-28");
        let as_of = date("2026-10-31");

        let expected_result = true;

        let result = is_pending(&error, run_date, first_date, as_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_missing_index_as_pending_when_as_of_is_the_minimum_date() {
        let run_date = Date::MIN;
        let error = missing_daily_index("2026-10-31");
        let first_date = date("2026-10-28");
        let as_of = Date::MIN;

        let expected_result = true;

        let result = is_pending(&error, run_date, first_date, as_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_an_absent_full_index_as_pending_when_the_quarter_starts_two_days_before_as_of()
    {
        let error = answered(StatusCode::NotFound);
        let quarter_first_date = date("2026-10-01");
        let first_date = date("2026-09-24");
        let as_of = date("2026-10-03");

        let expected_result = true;

        let result = is_pending_quarter(&error, quarter_first_date, first_date, as_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_full_index_answer_of_403_as_pending_when_the_quarter_starts_on_as_of() {
        let error = answered(StatusCode::Forbidden);
        let quarter_first_date = date("2026-10-01");
        let first_date = date("2026-09-24");
        let as_of = date("2026-10-01");

        let expected_result = true;

        let result = is_pending_quarter(&error, quarter_first_date, first_date, as_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_an_absent_full_index_as_pending_when_the_quarter_starts_three_days_before_as_of()
     {
        let error = answered(StatusCode::NotFound);
        let quarter_first_date = date("2026-10-01");
        let first_date = date("2026-09-24");
        let as_of = date("2026-10-04");

        let expected_result = false;

        let result = is_pending_quarter(&error, quarter_first_date, first_date, as_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_an_absent_full_index_as_pending_when_the_quarter_starts_on_the_first_date()
    {
        let error = answered(StatusCode::NotFound);
        let quarter_first_date = date("2026-10-01");
        let first_date = date("2026-10-01");
        let as_of = date("2026-10-01");

        let expected_result = false;

        let result = is_pending_quarter(&error, quarter_first_date, first_date, as_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_a_full_index_answer_of_500_as_pending_when_the_quarter_starts_on_as_of() {
        let error = answered(StatusCode::InternalServerError);
        let quarter_first_date = date("2026-10-01");
        let first_date = date("2026-09-24");
        let as_of = date("2026-10-01");

        let expected_result = false;

        let result = is_pending_quarter(&error, quarter_first_date, first_date, as_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_filing_as_unextractable_when_its_folder_holds_no_instance() {
        let error = missing_instance();

        let expected_result = true;

        let result = is_unextractable(&error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_a_filing_as_unextractable_when_its_folder_holds_two_instances() {
        let error = ambiguous_instance();

        let expected_result = false;

        let result = is_unextractable(&error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_a_filing_as_unextractable_when_another_error_failed_it() {
        let error = configuration_error();

        let expected_result = false;

        let result = is_unextractable(&error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_each_failed_filing_and_submissions_file_when_a_date_is_processed() {
        let summary = DailyRunSummary(vec![(
            date("2026-10-30"),
            processed(
                vec![Err(ambiguous_instance())],
                vec![Err(configuration_error())],
            ),
        )]);

        let expected_result = vec![json!({
            "date": "2026-10-30",
            "detection": "processed",
            "filings": {
                "selected": 1,
                "stored": 0,
                "already_stored": 0,
                "skipped_unextractable": 0,
                "unextractable": [],
                "failed": [{
                    "accession_number": "0000003545-26-000047",
                    "failed_state": "Select Filing Documents",
                    "error": "[StreamError][00000000-0000-0000-0000-000000000000] 'state_failed' in 'Select Filing Documents', Caused by: [FailedDocumentSelection] Failed to select the filing documents, Caused by: [AmbiguousFilingDocument] The folder of filing '0000003545-26-000047' holds 2 candidates for the XBRL instance",
                }],
            },
            "submissions": {
                "companies": 1,
                "stored": 0,
                "failed": [{
                    "cik": "0000003545",
                    "failed_state": "Validate CIK Format",
                    "error": "[StreamError][00000000-0000-0000-0000-000000000000] 'state_failed' in 'Validate CIK Format', Caused by: [InvalidConfiguration] Invalid configuration of the state machine",
                }],
            },
        })];

        let result = summary.entries();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_ok_when_only_pending_dates_and_unextractable_filings_did_not_store() {
        let summary = DailyRunSummary(vec![
            (
                date("2026-10-30"),
                processed(
                    vec![Ok(Fetch::Downloaded), Err(missing_instance())],
                    vec![Ok(())],
                ),
            ),
            (
                date("2026-10-31"),
                DateOutcome::Pending(missing_daily_index("2026-10-31")),
            ),
        ]);

        let expected_result = Ok(());

        let result = summary.result();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_each_failed_date_filing_and_submissions_file_when_the_run_has_failures() {
        let summary = DailyRunSummary(vec![
            (
                date("2026-10-29"),
                DateOutcome::Failed(configuration_error()),
            ),
            (
                date("2026-10-30"),
                processed(
                    vec![Err(ambiguous_instance())],
                    vec![Err(configuration_error())],
                ),
            ),
        ]);

        let expected_result = Err(FailedDailyRun {
            failures: 3,
            missing_daily_indexes: 0,
            dates: 2,
        });

        let result = summary.result();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_failed_date_as_a_missing_daily_index_when_its_daily_index_does_not_exist() {
        let summary = DailyRunSummary(vec![
            (
                date("2026-12-05"),
                DateOutcome::Failed(missing_daily_index("2026-12-05")),
            ),
            (
                date("2026-12-06"),
                DateOutcome::Pending(missing_daily_index("2026-12-06")),
            ),
        ]);

        let expected_result = Err(FailedDailyRun {
            failures: 1,
            missing_daily_indexes: 1,
            dates: 2,
        });

        let result = summary.result();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_a_failed_date_as_a_missing_daily_index_when_the_full_index_misses_the_date()
    {
        let summary = DailyRunSummary(vec![(
            date("2026-11-13"),
            DateOutcome::Failed(stream_error(
                "Select Full Index Filings",
                StateMachine::State(
                    MissingFullIndexDate::new(
                        "Select Full Index Filings",
                        date("2026-11-13"),
                        date("2026-11-12"),
                    )
                    .into(),
                ),
            )),
        )]);

        let expected_result = Err(FailedDailyRun {
            failures: 1,
            missing_daily_indexes: 0,
            dates: 1,
        });

        let result = summary.result();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_the_failed_filings_of_an_unlisted_date_as_missing_daily_indexes() {
        let summary = DailyRunSummary(vec![(
            date("2026-09-30"),
            unlisted(
                vec![Err(ambiguous_instance())],
                vec![Ok(())],
                missing_daily_index("2026-09-30"),
                false,
            ),
        )]);

        let expected_result = Err(FailedDailyRun {
            failures: 2,
            missing_daily_indexes: 1,
            dates: 1,
        });

        let result = summary.result();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_a_pending_unlisted_date_as_a_missing_daily_index_when_a_filing_failed() {
        let summary = DailyRunSummary(vec![(
            date("2026-10-30"),
            unlisted(
                vec![Err(ambiguous_instance())],
                vec![Ok(())],
                missing_daily_index("2026-10-30"),
                true,
            ),
        )]);

        let expected_result = Err(FailedDailyRun {
            failures: 1,
            missing_daily_indexes: 0,
            dates: 1,
        });

        let result = summary.result();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_have_only_missing_daily_indexes_when_each_failure_is_a_missing_daily_index() {
        let error = FailedDailyRun {
            failures: 1,
            missing_daily_indexes: 1,
            dates: 4,
        };

        let expected_result = true;

        let result = error.has_only_missing_daily_indexes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_have_only_missing_daily_indexes_when_another_failure_is_in_the_run() {
        let error = FailedDailyRun {
            failures: 2,
            missing_daily_indexes: 1,
            dates: 4,
        };

        let expected_result = false;

        let result = error.has_only_missing_daily_indexes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_failures_and_the_dates_when_displaying_a_failed_run() {
        let error = FailedDailyRun {
            failures: 3,
            missing_daily_indexes: 0,
            dates: 2,
        };

        let expected_result =
            "[FailedDailyRun] A run of 2 dates has 3 failed dates, filings, or submissions files";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_empty_when_detection_selected_no_filing() {
        let summary = DailyRunSummary(vec![(date("2026-10-31"), processed(vec![], vec![]))]);

        let expected_result = vec![json!({
            "date": "2026-10-31",
            "detection": "empty",
            "filings": {
                "selected": 0,
                "stored": 0,
                "already_stored": 0,
                "skipped_unextractable": 0,
                "unextractable": [],
                "failed": [],
            },
            "submissions": { "companies": 0, "stored": 0, "failed": [] },
        })];

        let result = summary.entries();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_an_unextractable_filing_apart_from_the_failed_ones_when_a_date_is_processed() {
        let summary = DailyRunSummary(vec![(
            date("2026-10-30"),
            processed(
                vec![Ok(Fetch::Downloaded), Err(missing_instance())],
                vec![Ok(())],
            ),
        )]);

        let expected_result = vec![json!({
            "date": "2026-10-30",
            "detection": "processed",
            "filings": {
                "selected": 2,
                "stored": 1,
                "already_stored": 0,
                "skipped_unextractable": 0,
                "unextractable": [{
                    "accession_number": "0000003545-26-000047",
                    "failed_state": "Select Filing Documents",
                    "error": "[StreamError][00000000-0000-0000-0000-000000000000] 'state_failed' in 'Select Filing Documents', Caused by: [FailedDocumentSelection] Failed to select the filing documents, Caused by: [MissingXbrlInstance] The folder of filing '0000003545-26-000047' holds no XBRL instance",
                }],
                "failed": [],
            },
            "submissions": { "companies": 1, "stored": 1, "failed": [] },
        })];

        let result = summary.entries();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_an_already_stored_filing_apart_from_a_downloaded_one_when_a_date_is_processed()
    {
        let summary = DailyRunSummary(vec![(
            date("2026-10-30"),
            processed(
                vec![Ok(Fetch::AlreadyStored), Ok(Fetch::Downloaded)],
                vec![Ok(())],
            ),
        )]);

        let expected_result = json!({
            "selected": 2,
            "stored": 1,
            "already_stored": 1,
            "skipped_unextractable": 0,
            "unextractable": [],
            "failed": [],
        });

        let result = summary.entries()[0]["filings"].clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_skipped_unextractable_filing_apart_from_a_downloaded_one_when_a_date_is_processed()
     {
        let summary = DailyRunSummary(vec![(
            date("2026-10-30"),
            processed(
                vec![Ok(Fetch::SkippedUnextractable), Ok(Fetch::Downloaded)],
                vec![Ok(())],
            ),
        )]);

        let expected_result = json!({
            "selected": 2,
            "stored": 1,
            "already_stored": 0,
            "skipped_unextractable": 1,
            "unextractable": [],
            "failed": [],
        });

        let result = summary.entries()[0]["filings"].clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_pending_with_its_error_when_the_index_does_not_exist_yet() {
        let summary = DailyRunSummary(vec![(
            date("2026-10-31"),
            DateOutcome::Pending(missing_daily_index("2026-10-31")),
        )]);

        let expected_result = vec![json!({
            "date": "2026-10-31",
            "detection": "pending",
            "error": "[StreamError][00000000-0000-0000-0000-000000000000] 'state_failed' in 'Download Daily Index', Caused by: [MissingDailyIndex] Daily index is missing, Reason: 'The SEC sent no daily index of 2026-10-31, and no quarter listing shows that the day had no filings'",
        })];

        let result = summary.entries();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_failed_state_when_detection_failed() {
        let summary = DailyRunSummary(vec![(
            date("2026-10-29"),
            DateOutcome::Failed(configuration_error()),
        )]);

        let expected_result = vec![json!({
            "date": "2026-10-29",
            "detection": "failed",
            "failed_state": "Validate CIK Format",
            "error": "[StreamError][00000000-0000-0000-0000-000000000000] 'state_failed' in 'Validate CIK Format', Caused by: [InvalidConfiguration] Invalid configuration of the state machine",
        })];

        let result = summary.entries();

        assert_eq!(result, expected_result);
    }
}
