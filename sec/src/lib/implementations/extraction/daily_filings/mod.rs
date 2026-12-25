//! # Daily Filings
//!
//! Provides [`IncrementalDailyFilings`], the new-filing path of an incremental run over many
//! dates, and the [`DailyRunSummary`] of that run.
//!
//! [`IncrementalDailyFilings::dates`] returns a [`DailyFilingsBuilder`], whose [`run`] runs the
//! dates in order, one date at a time. For each date, the run detects the filings, then extracts
//! each filing, then the `submissions` file of each company, unless [`SubmissionsMode::Skip`] is
//! set. Before it sends a request for a
//! filing, the run reads the store. It skips a filing whose stored XBRL instance passes the size
//! and SHA-256 check, if its label file and its calculation file each pass it or are not listed.
//! It also skips a filing whose stored folder index lists no XBRL instance.
//!
//! [`run`]: DailyFilingsBuilder::run

use std::time::Duration;

use futures_util::StreamExt;
use jiff::civil::Date;
use storage::implementations::repository::document_store::DocumentStore;
use storage::implementations::repository::filesystem::{
    Document, IngestionMode, InputDocument, Read, Write,
};
use storage::traits::repository::ReadRepository;
use uuid::Uuid;

use super::Incremental;
use super::retry::{DEFAULT_RETRY_DELAYS, with_retry};
use super::run_event::{ErrorKind, RunEvent, Unit};
use crate::error::StateMachine;
use crate::error::state_machine::state::MissingFullIndexDate;
use crate::implementations::states::extract::daily_index::builder::NoSecClient;
use crate::implementations::states::extract::daily_index::{
    DetectFilingsSuperState, DetectedFilings,
};
use crate::implementations::states::extract::filing::ExtractFilingSuperState;
use crate::implementations::states::extract::full_index::{
    DetectQuarterFilingsSuperState, DetectQuarterFilingsSuperStateContext,
};
use crate::implementations::states::extract::prepare_sec_request::PrepareSecRequest;
use crate::implementations::states::extract::select_full_index_filings::constants::STATE_NAME as SELECT_FULL_INDEX_FILINGS;
use crate::implementations::states::extract::submissions::ExtractSubmissionsSuperState;
use crate::implementations::states::extract::validate_cik_format::ValidateCikFormat;
use crate::implementations::states::extract::validate_index_date::ValidateIndexDate;
use crate::prelude::{
    IntoStateMachineStream, StateMachineStream, StreamError, StreamEvent, StreamItem,
};
use crate::shared::cik::Cik;
use crate::shared::filing_documents::FolderIndex;
use crate::shared::filing_documents_ref::{
    calculations_key, filing_index_key, instance_key, labels_key,
};
use crate::shared::filing_ref::FilingRef;
use crate::shared::http_client::Executes;
use crate::shared::http_client::SecClient as SecClientTrait;
use crate::shared::http_client::implementations::sec_client::error::FailedSecRequest;
use crate::shared::quarter::Quarter;
use crate::shared::raw_document::RawDocument;
use crate::shared::raw_source::{
    RawDailyIndex, RawFilingIndex, RawFullIndex, RawSubmissions, RawXbrlCalculations,
    RawXbrlInstance, RawXbrlLabels,
};
use crate::shared::request::implementations::sec_request::{
    FilingDocumentSet, FilingIndex, FullIndex,
};
use crate::shared::response::implementations::sec_response::{JsonBody, SecResponse, ZipBody};
use summary::{
    CompanyOutcome, DateOutcome, Fetch, FilingOutcome, is_missing_instance, is_pending,
    is_pending_quarter, is_unextractable,
};

mod summary;

pub use summary::{DailyRunSummary, FailedDailyRun};

/// The number of filing machines, and of `submissions` machines, that one date runs at once
/// without a call to [`DailyFilingsBuilder::in_flight`].
///
/// A machine also holds its slot while it writes to the store, so the cap is above the number of
/// machines that the rate limiter alone keeps busy. The rate limiter of the SEC client caps the
/// requests for any value.
pub const DEFAULT_MACHINES_IN_FLIGHT: usize = 16;

/// The number of days that the pending rule counts back from
/// [`as_of`](DailyFilingsBuilder::as_of), `as_of` included. A pending date does not fail the run,
/// because a later run reads it again.
pub const PENDING_DAYS: i64 = 3;

/// Whether a run fetches the `submissions` file of each company of a date.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SubmissionsMode {
    /// Fetches the `submissions` file of each distinct CIK of the selected filings of a date.
    #[default]
    Fetch,
    /// Sends no `submissions` request. The summary of each date holds no company.
    Skip,
}

/// The SEC client that every machine of a run accepts.
pub trait DailyClient:
    SecClientTrait<
        Response<ZipBody> = SecResponse<ZipBody>,
        Response<JsonBody> = SecResponse<JsonBody>,
        Error = FailedSecRequest,
    > + Executes<FilingIndex>
    + Executes<FilingDocumentSet>
    + 'static
{
}

impl<C> DailyClient for C where
    C: SecClientTrait<
            Response<ZipBody> = SecResponse<ZipBody>,
            Response<JsonBody> = SecResponse<JsonBody>,
            Error = FailedSecRequest,
        > + Executes<FilingIndex>
        + Executes<FilingDocumentSet>
        + 'static
{
}

type DailyIndexRepository = DocumentStore<Write, RawDocument<RawDailyIndex>>;
type FullIndexRepository = DocumentStore<Write, RawDocument<RawFullIndex>>;
type FilingIndexRepository = DocumentStore<Write, RawDocument<RawFilingIndex>>;
type InstanceRepository = DocumentStore<Write, RawDocument<RawXbrlInstance>>;
type InstanceReader = DocumentStore<Read, RawDocument<RawXbrlInstance>>;
type FilingIndexReader = DocumentStore<Read, RawDocument<RawFilingIndex>>;
type LabelsRepository = DocumentStore<Write, RawDocument<RawXbrlLabels>>;
type CalculationsRepository = DocumentStore<Write, RawDocument<RawXbrlCalculations>>;
type LabelsReader = DocumentStore<Read, RawDocument<RawXbrlLabels>>;
type CalculationsReader = DocumentStore<Read, RawDocument<RawXbrlCalculations>>;
type SubmissionsRepository = DocumentStore<Write, RawDocument<RawSubmissions>>;

/// The stores that one run writes to.
#[derive(Debug, Clone)]
pub struct DailyFilingsRepositories {
    /// The store of the daily indexes.
    pub daily_index: DailyIndexRepository,
    /// The store of the folder indexes of the filings.
    pub filing_index: FilingIndexRepository,
    /// The store of the XBRL instances.
    pub instance: InstanceRepository,
    /// The store of the label files.
    pub labels: LabelsRepository,
    /// The store of the calculation files.
    pub calculations: CalculationsRepository,
    /// The store of the `submissions` files.
    pub submissions: SubmissionsRepository,
}

/// Marks a [`DailyFilingsBuilder`] that holds no `as_of` date yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NoAsOf;

/// Marks a [`DailyFilingsBuilder`] that holds no stores yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NoRepositories;

/// The new-filing path of an incremental run, before the choice of the dates.
///
/// Every super-state of the run carries the `execution_id` of its [`Incremental`] handle and
/// [`IngestionMode::Incremental`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IncrementalDailyFilings {
    incremental: Incremental,
}

impl IncrementalDailyFilings {
    /// Creates a new [`IncrementalDailyFilings`] for the run of `incremental`.
    pub(super) const fn new(incremental: Incremental) -> Self {
        Self { incremental }
    }

    /// Returns the builder of a run over `dates`. The run reads them oldest first, once each.
    ///
    /// The pending rule never applies to the oldest date. The builder still needs the `as_of`
    /// date, an SEC client, and the stores.
    #[must_use]
    pub fn dates(
        self,
        dates: impl IntoIterator<Item = Date>,
    ) -> DailyFilingsBuilder<NoAsOf, NoSecClient, NoRepositories> {
        let mut dates: Vec<Date> = dates.into_iter().collect();
        dates.sort_unstable();
        dates.dedup();
        DailyFilingsBuilder {
            incremental: self.incremental,
            dates,
            as_of: NoAsOf,
            sec_client: NoSecClient,
            repositories: NoRepositories,
            in_flight: DEFAULT_MACHINES_IN_FLIGHT,
            retry_delays: DEFAULT_RETRY_DELAYS.to_vec(),
            submissions: SubmissionsMode::Fetch,
        }
    }
}

/// Builds and runs the new-filing path over many dates.
///
/// Set [`as_of`](Self::as_of), [`sec_client`](Self::sec_client), and
/// [`repositories`](Self::repositories), in any order. [`in_flight`](Self::in_flight),
/// [`retry_delays`](Self::retry_delays), and [`submissions`](Self::submissions) are optional. Then call [`run`](Self::run).
///
/// `run` needs the stores:
///
/// ```compile_fail,E0599
/// use jiff::civil::Date;
/// use sec::implementations::extraction::Extraction;
/// use sec::shared::http_client::implementations::sec_client::SecClient;
///
/// let as_of = Date::MIN;
/// let _run = Extraction::incremental()
///     .daily_filings()
///     .dates([as_of])
///     .as_of(as_of)
///     .sec_client(SecClient::default())
///     .run(|_, _| {});
/// ```
///
/// `run` needs the SEC client:
///
/// ```compile_fail,E0599
/// use jiff::civil::Date;
/// use sec::implementations::extraction::{DailyFilingsRepositories, Extraction};
///
/// fn run_without_sec_client(repositories: DailyFilingsRepositories) {
///     let _run = Extraction::incremental()
///         .daily_filings()
///         .dates([Date::MIN])
///         .as_of(Date::MIN)
///         .repositories(repositories)
///         .run(|_, _| {});
/// }
/// ```
///
/// And `run` needs the `as_of` date:
///
/// ```compile_fail,E0599
/// use jiff::civil::Date;
/// use sec::implementations::extraction::{DailyFilingsRepositories, Extraction};
/// use sec::shared::http_client::implementations::sec_client::SecClient;
///
/// fn run_without_as_of(repositories: DailyFilingsRepositories) {
///     let _run = Extraction::incremental()
///         .daily_filings()
///         .dates([Date::MIN])
///         .sec_client(SecClient::default())
///         .repositories(repositories)
///         .run(|_, _| {});
/// }
/// ```
#[derive(Debug, Clone)]
pub struct DailyFilingsBuilder<A, C, R> {
    incremental: Incremental,
    dates: Vec<Date>,
    as_of: A,
    sec_client: C,
    repositories: R,
    in_flight: usize,
    retry_delays: Vec<Duration>,
    submissions: SubmissionsMode,
}

impl<C, R> DailyFilingsBuilder<NoAsOf, C, R> {
    /// Sets `as_of`, the date that the pending rule counts back from.
    ///
    /// A missing daily index counts as pending if its date is not the first date of the run, and
    /// is on or after the date [`PENDING_DAYS`] - 1 days before `as_of`. A date after `as_of` also
    /// counts. A pending date does not fail the run. The binaries pass the day before today in New
    /// York.
    #[must_use]
    pub fn as_of(self, as_of: Date) -> DailyFilingsBuilder<Date, C, R> {
        DailyFilingsBuilder {
            incremental: self.incremental,
            dates: self.dates,
            as_of,
            sec_client: self.sec_client,
            repositories: self.repositories,
            in_flight: self.in_flight,
            retry_delays: self.retry_delays,
            submissions: self.submissions,
        }
    }
}

impl<A, R> DailyFilingsBuilder<A, NoSecClient, R> {
    /// Sets the SEC client of every machine of the run.
    #[must_use]
    pub fn sec_client<C: DailyClient>(self, sec_client: C) -> DailyFilingsBuilder<A, C, R> {
        DailyFilingsBuilder {
            incremental: self.incremental,
            dates: self.dates,
            as_of: self.as_of,
            sec_client,
            repositories: self.repositories,
            in_flight: self.in_flight,
            retry_delays: self.retry_delays,
            submissions: self.submissions,
        }
    }
}

impl<A, C> DailyFilingsBuilder<A, C, NoRepositories> {
    /// Sets the stores of the daily indexes, the folder indexes and the documents of the filings,
    /// and the `submissions` files.
    #[must_use]
    pub fn repositories(
        self,
        repositories: DailyFilingsRepositories,
    ) -> DailyFilingsBuilder<A, C, DailyFilingsRepositories> {
        DailyFilingsBuilder {
            incremental: self.incremental,
            dates: self.dates,
            as_of: self.as_of,
            sec_client: self.sec_client,
            repositories,
            in_flight: self.in_flight,
            retry_delays: self.retry_delays,
            submissions: self.submissions,
        }
    }
}

impl<A, C, R> DailyFilingsBuilder<A, C, R> {
    /// Sets the most filing machines, and the most `submissions` machines, that one date runs at
    /// once. The default is [`DEFAULT_MACHINES_IN_FLIGHT`], and `0` counts as `1`.
    #[must_use]
    pub fn in_flight(self, in_flight: usize) -> Self {
        Self {
            in_flight: in_flight.max(1),
            ..self
        }
    }

    /// Sets the waits before each new attempt of a machine that failed with a transient SEC
    /// failure. The default is [`DEFAULT_RETRY_DELAYS`].
    #[must_use]
    pub fn retry_delays(self, retry_delays: impl IntoIterator<Item = Duration>) -> Self {
        Self {
            retry_delays: retry_delays.into_iter().collect(),
            ..self
        }
    }

    /// Sets whether the run fetches the `submissions` files. The default is
    /// [`SubmissionsMode::Fetch`].
    #[must_use]
    pub fn submissions(self, submissions: SubmissionsMode) -> Self {
        Self {
            submissions,
            ..self
        }
    }
}

impl<C> DailyFilingsBuilder<Date, C, DailyFilingsRepositories>
where
    C: DailyClient,
    DetectFilingsSuperState<ValidateIndexDate, DailyIndexRepository, C>: IntoStateMachineStream,
    DetectQuarterFilingsSuperState<PrepareSecRequest<FullIndex>, FullIndexRepository, C>:
        IntoStateMachineStream,
    ExtractFilingSuperState<
        PrepareSecRequest<FilingIndex>,
        FilingIndexRepository,
        InstanceRepository,
        LabelsRepository,
        CalculationsRepository,
        C,
    >: IntoStateMachineStream,
    ExtractSubmissionsSuperState<ValidateCikFormat, SubmissionsRepository, C>:
        IntoStateMachineStream,
{
    /// Runs the new-filing path for each date, in order, and returns the summary.
    ///
    /// The dates run one after another, never at once. For each date, the run runs detection,
    /// then one filing machine per selected filing that the store cannot skip, then one
    /// `submissions` machine per distinct CIK of the selected filings, unless
    /// [`SubmissionsMode::Skip`] is set. At most
    /// [`in_flight`](Self::in_flight) filing machines run at once, and the same for `submissions`
    /// machines. The detection of a date, a filing machine, and a `submissions` machine that fail
    /// with a transient SEC failure run again after each retry delay. A failure does not stop the
    /// other machines or the other dates.
    ///
    /// Calls `observer` with the unit and each successful stream item, and with the unit, each
    /// error, and its [`ErrorKind`]. The unit is the date, the filing, or the company. A skipped
    /// filing sends no event to the observer.
    pub async fn run(
        self,
        observer: impl Fn(&Unit, RunEvent<'_>) + Send + Sync + 'static,
    ) -> DailyRunSummary {
        let Some(&first_date) = self.dates.first() else {
            return DailyRunSummary(Vec::new());
        };
        let mut outcomes = Vec::with_capacity(self.dates.len());
        for &date in &self.dates {
            let outcome = match self.detect_daily_filings(date, &observer).await {
                Ok(detected) => DateOutcome::Processed {
                    filings: self.extract_filings(date, &detected, &observer).await,
                    companies: self
                        .extract_companies(date, &detected.filings, &observer)
                        .await,
                },
                Err(error) => self.unprocessed(error, date, first_date, &observer),
            };
            outcomes.push((date, outcome));
        }
        DailyRunSummary(outcomes)
    }

    /// Runs the new-filing path for the dates of the builder, as [`run`](Self::run) does, but
    /// detects their filings in the full index of each quarter that the dates touch, not in one
    /// daily index per date.
    ///
    /// For each quarter, oldest first, the run runs one [`DetectQuarterFilingsSuperState`] for the
    /// dates of the run in that quarter, and stores the full index in `full_index`. Then, for each
    /// of those dates, it detects and stores the daily index of the date, and runs the filings
    /// with that date filed in the full index and their companies, as [`run`](Self::run) does.
    /// Each filing records the stored full index as the input of its
    /// files. A date up to the header line `Last Data Received` without a filing in the full index
    /// counts as a day without filings.
    ///
    /// The run stores the daily index of a date, but does not run the filings that the daily index
    /// lists. The full index selects the filings. A date whose daily index fails still runs the
    /// filings of the full index, then fails or is pending as in [`run`](Self::run). Its failed
    /// filings count in the summary.
    ///
    /// A date after that header line without a filing has no rows yet, so it fails with a
    /// [`MissingFullIndexDate`]. It is pending instead under the rule of a missing
    /// daily index: the date is recent and is not the first date of the run. Its unit is
    /// [`Unit::Date`].
    ///
    /// The detection of a quarter that fails with a transient SEC failure runs again after each
    /// retry delay. If it still fails, each date of the quarter fails. A quarter whose full index
    /// answers 403 or 404 is pending instead, if its first date in the run is recent and is not
    /// the first date of the run.
    ///
    /// Calls `observer` as [`run`](Self::run) does. The unit of the detection of a quarter is
    /// [`Unit::Quarter`].
    pub async fn run_from_full_index(
        self,
        full_index: FullIndexRepository,
        observer: impl Fn(&Unit, RunEvent<'_>) + Send + Sync + 'static,
    ) -> DailyRunSummary {
        let Some(&first_date) = self.dates.first() else {
            return DailyRunSummary(Vec::new());
        };
        let mut outcomes = Vec::with_capacity(self.dates.len());
        for quarter_dates in self
            .dates
            .chunk_by(|a, b| Quarter::of(*a) == Quarter::of(*b))
        {
            let (Some(&quarter_first_date), Some(&quarter_last_date)) =
                (quarter_dates.first(), quarter_dates.last())
            else {
                continue;
            };
            let quarter = Quarter::of(quarter_first_date);
            let unit = Unit::Quarter(quarter);
            let detection = with_retry(
                &self.retry_delays,
                || {
                    let context = DetectQuarterFilingsSuperStateContext::new(
                        self.sec_client.clone(),
                        self.incremental.id(),
                        IngestionMode::Incremental,
                        full_index.clone(),
                        quarter_first_date,
                        quarter_last_date,
                    );
                    DetectQuarterFilingsSuperState::new(context)
                        .run_to_quarter_filings(|item| observer(&unit, RunEvent::Item(item)))
                },
                |error| observer(&unit, RunEvent::Error(error, ErrorKind::Retried)),
            )
            .await;
            let quarter_filings = match detection {
                Ok(detected) => detected,
                Err(error) => {
                    let pending =
                        is_pending_quarter(&error, quarter_first_date, first_date, self.as_of);
                    let kind = if pending {
                        ErrorKind::Pending
                    } else {
                        ErrorKind::Failed
                    };
                    observer(&unit, RunEvent::Error(&error, kind));
                    outcomes.extend(quarter_dates.iter().map(|&date| {
                        let outcome = if pending {
                            DateOutcome::Pending(error.clone())
                        } else {
                            DateOutcome::Failed(error.clone())
                        };
                        (date, outcome)
                    }));
                    continue;
                }
            };
            let detected = &quarter_filings.detected;
            for &date in quarter_dates {
                let day = DetectedFilings {
                    filings: detected
                        .filings
                        .iter()
                        .filter(|filing| filing.filed_date() == date)
                        .cloned()
                        .collect(),
                    index: detected.index.clone(),
                };
                let daily_index = self.detect_daily_filings(date, &observer).await;
                if day.filings.is_empty()
                    && let Some(error) = missing_full_index_date(
                        date,
                        quarter_filings.last_data_received,
                        self.incremental.id(),
                    )
                {
                    outcomes.push((date, self.unprocessed(error, date, first_date, &observer)));
                    continue;
                }
                let filings = self.extract_filings(date, &day, &observer).await;
                let companies = self.extract_companies(date, &day.filings, &observer).await;
                let outcome = match daily_index {
                    Ok(_) => DateOutcome::Processed { filings, companies },
                    Err(error) => DateOutcome::Unlisted {
                        filings,
                        companies,
                        pending: self.observe_date_error(&error, date, first_date, &observer),
                        daily_index: error,
                    },
                };
                outcomes.push((date, outcome));
            }
        }
        DailyRunSummary(outcomes)
    }

    /// Returns the outcome of `date` when `error` stops it before its filings run: pending under
    /// the pending rule, failed otherwise. Calls `observer` with [`Unit::Date`] and the error.
    fn unprocessed(
        &self,
        error: StreamError,
        date: Date,
        first_date: Date,
        observer: &(impl Fn(&Unit, RunEvent<'_>) + Sync),
    ) -> DateOutcome {
        if self.observe_date_error(&error, date, first_date, observer) {
            DateOutcome::Pending(error)
        } else {
            DateOutcome::Failed(error)
        }
    }

    /// Calls `observer` with [`Unit::Date`], `error`, and its [`ErrorKind`], and returns `true` if
    /// `date` is pending under the pending rule.
    fn observe_date_error(
        &self,
        error: &StreamError,
        date: Date,
        first_date: Date,
        observer: &(impl Fn(&Unit, RunEvent<'_>) + Sync),
    ) -> bool {
        let pending = is_pending(error, date, first_date, self.as_of);
        let kind = if pending {
            ErrorKind::Pending
        } else {
            ErrorKind::Failed
        };
        observer(&Unit::Date(date), RunEvent::Error(error, kind));
        pending
    }

    /// Detects the filings of `date` in its daily index, and stores the daily index. A
    /// detection that fails with a transient SEC failure runs again after each retry delay.
    ///
    /// Calls `observer` with [`Unit::Date`], each stream item, and each retried error.
    ///
    /// # Errors
    ///
    /// Returns the [`StreamError`] of the last attempt.
    async fn detect_daily_filings(
        &self,
        date: Date,
        observer: &(impl Fn(&Unit, RunEvent<'_>) + Sync),
    ) -> Result<DetectedFilings, StreamError> {
        let unit = Unit::Date(date);
        with_retry(
            &self.retry_delays,
            || {
                self.incremental
                    .daily_index()
                    .date(date.to_string())
                    .sec_client(self.sec_client.clone())
                    .repository(self.repositories.daily_index.clone())
                    .build()
                    .run_to_detected_filings(|item| observer(&unit, RunEvent::Item(item)))
            },
            |error| observer(&unit, RunEvent::Error(error, ErrorKind::Retried)),
        )
        .await
    }

    /// Runs one filing machine per detected filing, at most [`in_flight`](Self::in_flight) at
    /// once, and returns the outcomes in the order of the filings. Each machine records the index of `detected`, daily or full, as
    /// the input of its files.
    ///
    /// A filing runs no machine if its stored instance passes the size and SHA-256 check and its
    /// label file and calculation file pass it or are not listed, or if its stored folder index lists no XBRL instance
    /// (see [`StoreReaders::skip`]).
    async fn extract_filings(
        &self,
        date: Date,
        detected: &DetectedFilings,
        observer: &(impl Fn(&Unit, RunEvent<'_>) + Sync),
    ) -> Vec<FilingOutcome> {
        let inputs: Vec<InputDocument> = detected.index.iter().cloned().collect();
        let inputs = &inputs;
        let readers = &StoreReaders {
            instance: self.repositories.instance.reader(),
            labels: self.repositories.labels.reader(),
            calculations: self.repositories.calculations.reader(),
            filing_index: self.repositories.filing_index.reader(),
        };
        let extractions = detected.filings.iter().map(|filing| async move {
            if let Some(skip) = readers.skip(filing).await {
                return FilingOutcome {
                    accession_number: filing.accession_number().clone(),
                    result: Ok(skip),
                };
            }
            let unit = Unit::Filing {
                date,
                accession_number: filing.accession_number().clone(),
            };
            let result = with_retry(
                &self.retry_delays,
                || {
                    self.incremental
                        .filing()
                        .filing_ref(filing.clone())
                        .sec_client(self.sec_client.clone())
                        .filing_index_repository(self.repositories.filing_index.clone())
                        .instance_repository(self.repositories.instance.clone())
                        .labels_repository(self.repositories.labels.clone())
                        .calculations_repository(self.repositories.calculations.clone())
                        .inputs(inputs.clone())
                        .build()
                        .run_to_documents(|item| observer(&unit, RunEvent::Item(item)))
                },
                |error| observer(&unit, RunEvent::Error(error, ErrorKind::Retried)),
            )
            .await
            .map(|_| Fetch::Downloaded)
            .inspect_err(|error| {
                let kind = if is_unextractable(error) {
                    ErrorKind::Unextractable
                } else {
                    ErrorKind::Failed
                };
                observer(&unit, RunEvent::Error(error, kind));
            });
            FilingOutcome {
                accession_number: filing.accession_number().clone(),
                result,
            }
        });
        in_input_order(extractions, self.in_flight).await
    }

    /// Runs one `submissions` machine per distinct CIK of `filings`, at most
    /// [`in_flight`](Self::in_flight) at once, and returns the outcomes in the order in which each
    /// CIK first appears.
    /// Returns no outcome with [`SubmissionsMode::Skip`].
    async fn extract_companies(
        &self,
        date: Date,
        filings: &[FilingRef],
        observer: &(impl Fn(&Unit, RunEvent<'_>) + Sync),
    ) -> Vec<CompanyOutcome> {
        if self.submissions == SubmissionsMode::Skip {
            return Vec::new();
        }
        let mut ciks: Vec<&Cik> = Vec::new();
        for filing in filings {
            if !ciks.contains(&filing.cik()) {
                ciks.push(filing.cik());
            }
        }
        let extractions = ciks.into_iter().map(|cik| async move {
            let unit = Unit::Company {
                date,
                cik: cik.clone(),
            };
            let result = with_retry(
                &self.retry_delays,
                || {
                    let stream = self
                        .incremental
                        .submissions()
                        .cik(cik.to_string())
                        .sec_client(self.sec_client.clone())
                        .repository(self.repositories.submissions.clone())
                        .build()
                        .into_run_stream();
                    run_to_end(stream, |item| observer(&unit, RunEvent::Item(item)))
                },
                |error| observer(&unit, RunEvent::Error(error, ErrorKind::Retried)),
            )
            .await
            .inspect_err(|error| observer(&unit, RunEvent::Error(error, ErrorKind::Failed)));
            CompanyOutcome {
                cik: cik.clone(),
                result,
            }
        });
        in_input_order(extractions, self.in_flight).await
    }
}

/// Runs `machines`, at most `in_flight` at once, and returns their outputs in the order of
/// `machines`.
///
/// A machine starts as soon as any running machine ends. A slow machine holds only its own slot,
/// so it does not stop the machines after it.
async fn in_input_order<T>(
    machines: impl Iterator<Item = impl Future<Output = T>>,
    in_flight: usize,
) -> Vec<T> {
    let mut outputs: Vec<(usize, T)> = futures_util::stream::iter(
        machines
            .enumerate()
            .map(|(index, machine)| async move { (index, machine.await) }),
    )
    .buffer_unordered(in_flight)
    .collect()
    .await;
    outputs.sort_unstable_by_key(|(index, _)| *index);
    outputs.into_iter().map(|(_, output)| output).collect()
}

/// Returns the error of `date` if the full index of its quarter does not cover it yet: if `date`
/// comes after `last_data_received`. Returns `None` if the full index covers `date`, or if its
/// header names no date.
///
/// The run builds this error after [`SelectFullIndexFilings`](crate::implementations::states::extract::select_full_index_filings::SelectFullIndexFilings)
/// succeeds, so it can take the path of a detection error through [`is_pending`]. The state name
/// names the state that read the header.
fn missing_full_index_date(
    date: Date,
    last_data_received: Option<Date>,
    execution_id: Uuid,
) -> Option<StreamError> {
    let last_data_received = last_data_received.filter(|last| date > *last)?;
    let error = MissingFullIndexDate::new(SELECT_FULL_INDEX_FILINGS, date, last_data_received);
    Some(StreamError {
        event: StreamEvent::StateFailed,
        execution_id,
        state_name: SELECT_FULL_INDEX_FILINGS.to_string(),
        data: serde_json::Value::Null,
        source: Box::new(StateMachine::State(error.into())),
    })
}

/// The readers of the stored files that let the run skip a filing before any request.
struct StoreReaders {
    instance: InstanceReader,
    labels: LabelsReader,
    calculations: CalculationsReader,
    filing_index: FilingIndexReader,
}

impl StoreReaders {
    /// Returns how the run skips `filing`, or `None` if the run must fetch it.
    ///
    /// The run skips a filing if its stored instance passes the size and SHA-256 check. The label file and
    /// the calculation file must each pass it too, or the stored folder index must not list them.
    /// It also skips a filing whose stored folder index lists no XBRL instance. The folder rules
    /// are those of [`FolderIndex::select_documents`]. A read error counts as not stored, so the
    /// run fetches the filing again.
    async fn skip(&self, filing: &FilingRef) -> Option<Fetch> {
        if matches!(self.instance.get(instance_key(filing)).await, Ok(Some(_))) {
            return (self.has_intact_labels(filing).await
                && self.has_intact_calculations(filing).await)
                .then_some(Fetch::AlreadyStored);
        }
        let folder_index = self.folder_index(filing).await?;
        lists_no_instance(folder_index.bytes(), filing).then_some(Fetch::SkippedUnextractable)
    }

    /// Returns `true` if the stored label file of `filing` passes the size and SHA-256 check, or
    /// if its stored folder index lists no label file.
    async fn has_intact_labels(&self, filing: &FilingRef) -> bool {
        if matches!(self.labels.get(labels_key(filing)).await, Ok(Some(_))) {
            return true;
        }
        self.folder_index(filing)
            .await
            .is_some_and(|folder_index| lists_no_label_file(folder_index.bytes(), filing))
    }

    /// Returns `true` if the stored calculation file of `filing` passes the size and SHA-256 check,
    /// or if its stored folder index lists no calculation file.
    async fn has_intact_calculations(&self, filing: &FilingRef) -> bool {
        if matches!(
            self.calculations.get(calculations_key(filing)).await,
            Ok(Some(_))
        ) {
            return true;
        }
        self.folder_index(filing)
            .await
            .is_some_and(|folder_index| lists_no_calculation_file(folder_index.bytes(), filing))
    }

    /// Returns the stored folder index of `filing`, or `None` if the store holds none or the
    /// read fails.
    async fn folder_index(&self, filing: &FilingRef) -> Option<RawDocument<RawFilingIndex>> {
        self.filing_index
            .get(filing_index_key(filing))
            .await
            .ok()
            .flatten()
    }
}

/// Returns `true` if `folder_index` parses, and the selection of `filing` succeeds with no label
/// file.
fn lists_no_label_file(folder_index: &[u8], filing: &FilingRef) -> bool {
    FolderIndex::from_json(folder_index).is_ok_and(|index| {
        index
            .select_documents(filing.accession_number())
            .is_ok_and(|documents| documents.label_file().is_none())
    })
}

/// Returns `true` if `folder_index` parses, and the selection of `filing` succeeds with no
/// calculation file.
fn lists_no_calculation_file(folder_index: &[u8], filing: &FilingRef) -> bool {
    FolderIndex::from_json(folder_index).is_ok_and(|index| {
        index
            .select_documents(filing.accession_number())
            .is_ok_and(|documents| documents.calculation_file().is_none())
    })
}

/// Returns `true` if `folder_index` parses and the selection of `filing` fails because the folder
/// holds no XBRL instance.
///
/// A folder index that lists an instance means an earlier run failed after the folder request,
/// so the run fetches the filing. A folder index that does not parse also returns `false`.
fn lists_no_instance(folder_index: &[u8], filing: &FilingRef) -> bool {
    FolderIndex::from_json(folder_index).is_ok_and(|index| {
        index
            .select_documents(filing.accession_number())
            .is_err_and(|error| is_missing_instance(&error))
    })
}

/// Runs `stream` to its end, and returns the first error.
async fn run_to_end(
    mut stream: StateMachineStream,
    on_item: impl Fn(&StreamItem),
) -> Result<(), StreamError> {
    while let Some(item) = stream.next().await {
        on_item(&item?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::implementations::extraction::Extraction;
    use crate::shared::accession_number::AccessionNumber;
    use crate::shared::form::{Form, ParsedForm};

    fn sample_filing() -> FilingRef {
        FilingRef::new(
            Cik::new("3545").expect("Given a hardcoded valid CIK, parsing should always succeed"),
            AccessionNumber::new("0000003545-26-000047").expect(
                "Given a hardcoded accession number of the right shape, creation should always succeed",
            ),
            ParsedForm::new(Form::TenQ, false),
            date(2026, 9, 8),
        )
    }

    #[test]
    fn should_return_no_error_when_the_date_is_the_last_data_received() {
        let day = date(2026, 11, 12);
        let last_data_received = Some(date(2026, 11, 12));

        let expected_result = None;

        let result = missing_full_index_date(day, last_data_received, Uuid::nil())
            .map(|error| error.to_string());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_error_when_the_header_names_no_date() {
        let day = date(2026, 11, 13);
        let last_data_received = None;

        let expected_result = None;

        let result = missing_full_index_date(day, last_data_received, Uuid::nil())
            .map(|error| error.to_string());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_date_and_the_last_data_received_when_the_date_comes_after_it() {
        let day = date(2026, 11, 13);
        let last_data_received = Some(date(2026, 11, 12));

        let expected_result = Some(
            "[StreamError][00000000-0000-0000-0000-000000000000] 'state_failed' in 'Select Full Index Filings', Caused by: [MissingFullIndexDate] The full index does not cover the date yet, Date: '2026-11-13', Last Data Received: '2026-11-12'"
                .to_string(),
        );

        let result = missing_full_index_date(day, last_data_received, Uuid::nil())
            .map(|error| error.to_string());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_no_instance_when_the_stored_folder_index_holds_only_a_label_file() {
        let folder_index = br#"{"directory":{"item":[{"name":"alco-20260908_lab.xml"}]}}"#;

        let expected_result = true;

        let result = lists_no_instance(folder_index, &sample_filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_list_no_instance_when_the_stored_folder_index_is_not_json() {
        let folder_index = b"<html>";

        let expected_result = false;

        let result = lists_no_instance(folder_index, &sample_filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_list_no_instance_when_the_stored_folder_index_holds_two_instances() {
        let folder_index = br#"{"directory":{"item":[{"name":"a-20260908_htm.xml"},{"name":"b-20260908_htm.xml"}]}}"#;

        let expected_result = false;

        let result = lists_no_instance(folder_index, &sample_filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_list_no_instance_when_the_stored_folder_index_holds_an_instance() {
        let folder_index = br#"{"directory":{"item":[{"name":"alco-20260908_htm.xml"}]}}"#;

        let expected_result = false;

        let result = lists_no_instance(folder_index, &sample_filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_zero_as_one_when_setting_in_flight() {
        let in_flight = 0;

        let expected_result = 1;

        let result = Extraction::incremental()
            .daily_filings()
            .dates([Date::MIN])
            .in_flight(in_flight)
            .in_flight;

        assert_eq!(result, expected_result);
    }
}
