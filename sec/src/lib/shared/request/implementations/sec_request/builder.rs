//! # SEC Request Builder
//!
//! Provides the typestate [`SecRequestBuilder`] for constructing an [`SecRequest`] with
//! compile-time guarantees.
//!
//! Selecting a request kind transitions into a variant-specific builder (e.g.
//! [`AllCompanyFactsBuilder`]) that carries only that variant's fields, and `build()` only exists
//! once every required field is set. This encodes the request's required inputs in the type
//! system, so a missing or irrelevant field is a compile error rather than a runtime check.
//!
//! ## Usage
//!
//! ```
//! use sec::shared::cik::Cik;
//! use sec::shared::request::implementations::sec_request::SecRequest;
//!
//! let cik = Cik::new("1067983").expect("A hardcoded valid CIK should always parse");
//! let request = SecRequest::builder().all_company_facts().cik(cik).build();
//!
//! let expected_result = "https://data.sec.gov/api/xbrl/companyfacts/CIK0001067983.json";
//!
//! let result = request.inner.url().as_str();
//!
//! assert_eq!(result, expected_result);
//! ```
//!
//! A Notes file request needs a period before `build()` exists:
//!
//! ```compile_fail,E0599
//! use sec::shared::request::implementations::sec_request::builder::{NoPeriod, NotesFileBuilder};
//!
//! fn build_without_period(builder: NotesFileBuilder<NoPeriod>) {
//!     let _request = builder.build();
//! }
//! ```
//!
//! A daily-index request needs a date before `build()` exists:
//!
//! ```compile_fail,E0599
//! use sec::shared::request::implementations::sec_request::DailyIndex;
//! use sec::shared::request::implementations::sec_request::builder::{DailyIndexBuilder, NoDate};
//!
//! fn build_without_date(builder: DailyIndexBuilder<DailyIndex, NoDate>) {
//!     let _request = builder.build();
//! }
//! ```
//!
//! A full-index request needs a quarter before `build()` exists:
//!
//! ```compile_fail,E0599
//! use sec::shared::request::implementations::sec_request::builder::{FullIndexBuilder, NoQuarter};
//!
//! fn build_without_quarter(builder: FullIndexBuilder<NoQuarter>) {
//!     let _request = builder.build();
//! }
//! ```

use std::marker::PhantomData;

use jiff::civil::Date;

use crate::shared::cik::Cik;
use crate::shared::filing_documents::{FilingDocumentRef, FilingDocumentSetRef, FilingDocuments};
use crate::shared::filing_ref::FilingRef;
use crate::shared::index_date::IndexDate;
use crate::shared::notes_period::NotesPeriod;
use crate::shared::quarter::Quarter;
use crate::shared::request::SecRequest as SecRequestTrait;
use crate::shared::request::implementations::sec_request::{
    CompanyFacts, CompanyTickers, DailyIndex, DailyIndexListing, FilingDocument, FilingDocumentSet,
    FilingIndex, FullIndex, NotesFile, NotesFileProbe, RequestKind, SecRequest, Submissions,
};

/// Typestate marker: no CIK has been set yet.
///
/// While the builder is in this state, [`AllCompanyFactsBuilder::build`] and
/// [`SubmissionsBuilder::build`] are unavailable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoCik;

/// Typestate marker: no Notes period has been set yet.
///
/// While the builder is in this state, [`build`](NotesFileBuilder::build) is unavailable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoPeriod;

/// Typestate marker: no date has been set yet.
///
/// While the builder is in this state, [`DailyIndexBuilder::build`] and
/// [`CompanyTickersBuilder::build`] are unavailable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoDate;

/// Typestate marker: no quarter has been set yet.
///
/// While the builder is in this state, [`build`](FullIndexBuilder::build) is unavailable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoQuarter;

/// Typestate marker: no filing has been set yet.
///
/// While the builder is in this state, [`FilingIndexBuilder::build`],
/// [`FilingDocumentBuilder::build`], and [`FilingDocumentSetBuilder::build`] are unavailable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoFilingRef;

/// Typestate marker: no file name has been set yet.
///
/// While the builder is in this state, [`build`](FilingDocumentBuilder::build) is unavailable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoFileName;

/// Typestate marker: no filing documents have been set yet.
///
/// While the builder is in this state, [`build`](FilingDocumentSetBuilder::build) is unavailable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoDocuments;

/// Entry point for building an [`SecRequest`].
///
/// Dispatches to a variant-specific builder via a request-kind selector such as
/// [`all_company_facts`](Self::all_company_facts).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecRequestBuilder;

impl SecRequestBuilder {
    /// Creates a new [`SecRequestBuilder`].
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Selects the [`CompanyFacts`] request kind.
    #[must_use]
    pub const fn all_company_facts(self) -> AllCompanyFactsBuilder<NoCik> {
        AllCompanyFactsBuilder { cik: NoCik }
    }

    /// Selects the [`NotesFile`] request kind.
    #[must_use]
    pub const fn notes_file(self) -> NotesFileBuilder<NoPeriod> {
        NotesFileBuilder {
            kind: PhantomData,
            period: NoPeriod,
        }
    }

    /// Selects the [`NotesFileProbe`] request kind.
    #[must_use]
    pub const fn notes_file_probe(self) -> NotesFileBuilder<NoPeriod, NotesFileProbe> {
        NotesFileBuilder {
            kind: PhantomData,
            period: NoPeriod,
        }
    }

    /// Selects the [`DailyIndex`] request kind.
    #[must_use]
    pub const fn daily_index(self) -> DailyIndexBuilder<DailyIndex, NoDate> {
        DailyIndexBuilder::new()
    }

    /// Selects the [`DailyIndexListing`] request kind.
    #[must_use]
    pub const fn daily_index_listing(self) -> DailyIndexBuilder<DailyIndexListing, NoDate> {
        DailyIndexBuilder::new()
    }

    /// Selects the [`FullIndex`] request kind.
    #[must_use]
    pub const fn full_index(self) -> FullIndexBuilder<NoQuarter> {
        FullIndexBuilder { quarter: NoQuarter }
    }

    /// Selects the [`CompanyTickers`] request kind.
    #[must_use]
    pub const fn company_tickers(self) -> CompanyTickersBuilder<NoDate> {
        CompanyTickersBuilder { date: NoDate }
    }

    /// Selects the [`Submissions`] request kind.
    #[must_use]
    pub const fn submissions(self) -> SubmissionsBuilder<NoCik> {
        SubmissionsBuilder { cik: NoCik }
    }

    /// Selects the [`FilingIndex`] request kind.
    #[must_use]
    pub const fn filing_index(self) -> FilingIndexBuilder<NoFilingRef> {
        FilingIndexBuilder {
            filing: NoFilingRef,
        }
    }

    /// Selects the [`FilingDocument`] request kind.
    #[must_use]
    pub const fn filing_document(self) -> FilingDocumentBuilder<NoFilingRef, NoFileName> {
        FilingDocumentBuilder {
            filing: NoFilingRef,
            file_name: NoFileName,
        }
    }

    /// Selects the [`FilingDocumentSet`] request kind.
    #[must_use]
    pub const fn filing_documents(self) -> FilingDocumentSetBuilder<NoFilingRef, NoDocuments> {
        FilingDocumentSetBuilder {
            filing: NoFilingRef,
            documents: NoDocuments,
        }
    }
}

impl Default for SecRequestBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// Typestate builder for the [`FetchAllCompanyFacts`](super::SecRequestType::FetchAllCompanyFacts) request.
///
/// The `C` type parameter tracks the CIK. It starts as [`NoCik`]. [`cik`](Self::cik) changes it to
/// [`Cik`]. Only that type has [`build`](Self::build).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllCompanyFactsBuilder<C> {
    cik: C,
}

impl AllCompanyFactsBuilder<NoCik> {
    /// Sets the CIK, unlocking [`build`](AllCompanyFactsBuilder::build).
    #[must_use]
    pub const fn cik(self, cik: Cik) -> AllCompanyFactsBuilder<Cik> {
        AllCompanyFactsBuilder { cik }
    }
}

impl AllCompanyFactsBuilder<Cik> {
    /// Builds the [`SecRequest`]; available only once the CIK is set.
    ///
    /// # Examples
    ///
    /// ```
    /// use sec::shared::cik::Cik;
    /// use sec::shared::request::implementations::sec_request::SecRequest;
    ///
    /// let cik = Cik::new("1067983").expect("A hardcoded valid CIK should always parse");
    /// let request = SecRequest::builder().all_company_facts().cik(cik).build();
    ///
    /// let expected_result = "https://data.sec.gov/api/xbrl/companyfacts/CIK0001067983.json";
    ///
    /// let result = request.inner.url().as_str();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn build(self) -> SecRequest<CompanyFacts> {
        SecRequest::new(self.cik)
    }
}

/// Typestate builder for the [`FetchSubmissions`](super::SecRequestType::FetchSubmissions) request.
///
/// The `C` type parameter tracks the CIK. It starts as [`NoCik`]. [`cik`](Self::cik) changes it to
/// [`Cik`]. Only that type has [`build`](Self::build).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubmissionsBuilder<C> {
    cik: C,
}

impl SubmissionsBuilder<NoCik> {
    /// Sets the CIK, unlocking [`build`](SubmissionsBuilder::build).
    #[must_use]
    pub const fn cik(self, cik: Cik) -> SubmissionsBuilder<Cik> {
        SubmissionsBuilder { cik }
    }
}

impl SubmissionsBuilder<Cik> {
    /// Builds the [`SecRequest`]; available only once the CIK is set.
    ///
    /// # Examples
    ///
    /// ```
    /// use sec::shared::cik::Cik;
    /// use sec::shared::request::implementations::sec_request::SecRequest;
    ///
    /// let cik = Cik::new("1067983").expect("A hardcoded valid CIK should always parse");
    /// let request = SecRequest::builder().submissions().cik(cik).build();
    ///
    /// let expected_result = "https://data.sec.gov/submissions/CIK0001067983.json";
    ///
    /// let result = request.inner.url().as_str();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn build(self) -> SecRequest<Submissions> {
        SecRequest::new(self.cik)
    }
}

/// Typestate builder for the [`FetchFilingIndex`](super::SecRequestType::FetchFilingIndex) request.
///
/// The `F` type parameter tracks the filing. It starts as [`NoFilingRef`].
/// [`filing_ref`](Self::filing_ref) changes it to [`FilingRef`]. Only that type has
/// [`build`](Self::build).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilingIndexBuilder<F> {
    filing: F,
}

impl FilingIndexBuilder<NoFilingRef> {
    /// Sets the filing, unlocking [`build`](FilingIndexBuilder::build).
    #[must_use]
    pub const fn filing_ref(self, filing: FilingRef) -> FilingIndexBuilder<FilingRef> {
        FilingIndexBuilder { filing }
    }
}

impl FilingIndexBuilder<FilingRef> {
    /// Builds the [`SecRequest`]; available only once the filing is set.
    ///
    /// # Examples
    ///
    /// ```
    /// use jiff::civil::date;
    /// use sec::shared::accession_number::AccessionNumber;
    /// use sec::shared::cik::Cik;
    /// use sec::shared::filing_ref::FilingRef;
    /// use sec::shared::form::{Form, ParsedForm};
    /// use sec::shared::request::implementations::sec_request::SecRequest;
    ///
    /// let cik = Cik::new("320193").expect("A hardcoded valid CIK should always parse");
    /// let filed_date = date(2017, 11, 3);
    /// let filing = FilingRef::new(
    ///     cik,
    ///     AccessionNumber::new("0000320193-17-000070")
    ///         .expect("Given a hardcoded accession number of the right shape, creation should always succeed"),
    ///     ParsedForm::new(Form::TenK, false),
    ///     filed_date,
    /// );
    /// let request = SecRequest::builder().filing_index().filing_ref(filing).build();
    ///
    /// let expected_result =
    ///     "https://www.sec.gov/Archives/edgar/data/320193/000032019317000070/index.json";
    ///
    /// let result = request.inner.url().as_str();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn build(self) -> SecRequest<FilingIndex> {
        SecRequest::new(self.filing)
    }
}

/// Typestate builder for the [`FetchFilingDocument`](super::SecRequestType::FetchFilingDocument)
/// request.
///
/// The `F` type parameter tracks the filing and `N` tracks the file name. They start as
/// [`NoFilingRef`] and [`NoFileName`]. [`filing_ref`](Self::filing_ref) and
/// [`file_name`](Self::file_name) change them to [`FilingRef`] and [`String`]. Only
/// `FilingDocumentBuilder<FilingRef, String>` has [`build`](Self::build).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilingDocumentBuilder<F, N> {
    filing: F,
    file_name: N,
}

impl<N> FilingDocumentBuilder<NoFilingRef, N> {
    /// Sets the filing.
    #[must_use]
    pub fn filing_ref(self, filing: FilingRef) -> FilingDocumentBuilder<FilingRef, N> {
        FilingDocumentBuilder {
            filing,
            file_name: self.file_name,
        }
    }
}

impl<F> FilingDocumentBuilder<F, NoFileName> {
    /// Sets the name of the file in the folder of the filing.
    #[must_use]
    pub fn file_name(self, file_name: impl Into<String>) -> FilingDocumentBuilder<F, String> {
        FilingDocumentBuilder {
            filing: self.filing,
            file_name: file_name.into(),
        }
    }
}

impl FilingDocumentBuilder<FilingRef, String> {
    /// Builds the [`SecRequest`]; available only once the filing and the file name are set.
    ///
    /// # Examples
    ///
    /// ```
    /// use jiff::civil::date;
    /// use sec::shared::accession_number::AccessionNumber;
    /// use sec::shared::cik::Cik;
    /// use sec::shared::filing_ref::FilingRef;
    /// use sec::shared::form::{Form, ParsedForm};
    /// use sec::shared::request::implementations::sec_request::SecRequest;
    ///
    /// let cik = Cik::new("320193").expect("A hardcoded valid CIK should always parse");
    /// let filed_date = date(2017, 11, 3);
    /// let filing = FilingRef::new(
    ///     cik,
    ///     AccessionNumber::new("0000320193-17-000070")
    ///         .expect("Given a hardcoded accession number of the right shape, creation should always succeed"),
    ///     ParsedForm::new(Form::TenK, false),
    ///     filed_date,
    /// );
    /// let request = SecRequest::builder()
    ///     .filing_document()
    ///     .filing_ref(filing)
    ///     .file_name("aapl-20170930.xml")
    ///     .build();
    ///
    /// let expected_result =
    ///     "https://www.sec.gov/Archives/edgar/data/320193/000032019317000070/aapl-20170930.xml";
    ///
    /// let result = request.inner.url().as_str();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn build(self) -> SecRequest<FilingDocument> {
        SecRequest::new(FilingDocumentRef::new(self.filing, self.file_name))
    }
}

/// Typestate builder for the
/// [`FetchFilingDocumentSet`](super::SecRequestType::FetchFilingDocumentSet) request.
///
/// The `F` type parameter tracks the filing and `D` tracks the documents. They start as
/// [`NoFilingRef`] and [`NoDocuments`]. [`filing_ref`](Self::filing_ref) and
/// [`documents`](Self::documents) change them to [`FilingRef`] and [`FilingDocuments`]. Only
/// `FilingDocumentSetBuilder<FilingRef, FilingDocuments>` has [`build`](Self::build).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilingDocumentSetBuilder<F, D> {
    filing: F,
    documents: D,
}

impl<D> FilingDocumentSetBuilder<NoFilingRef, D> {
    /// Sets the filing.
    #[must_use]
    pub fn filing_ref(self, filing: FilingRef) -> FilingDocumentSetBuilder<FilingRef, D> {
        FilingDocumentSetBuilder {
            filing,
            documents: self.documents,
        }
    }
}

impl<F> FilingDocumentSetBuilder<F, NoDocuments> {
    /// Sets the instance, the label file, and the calculation file picked from the folder of the filing.
    #[must_use]
    pub fn documents(
        self,
        documents: FilingDocuments,
    ) -> FilingDocumentSetBuilder<F, FilingDocuments> {
        FilingDocumentSetBuilder {
            filing: self.filing,
            documents,
        }
    }
}

impl FilingDocumentSetBuilder<FilingRef, FilingDocuments> {
    /// Builds the [`SecRequest`]; available only once the filing and the documents are set.
    ///
    /// # Examples
    ///
    /// ```
    /// use jiff::civil::date;
    /// use sec::shared::accession_number::AccessionNumber;
    /// use sec::shared::cik::Cik;
    /// use sec::shared::filing_documents::FilingDocuments;
    /// use sec::shared::filing_ref::FilingRef;
    /// use sec::shared::form::{Form, ParsedForm};
    /// use sec::shared::request::implementations::sec_request::SecRequest;
    ///
    /// let cik = Cik::new("320193").expect("A hardcoded valid CIK should always parse");
    /// let filed_date = date(2017, 11, 3);
    /// let filing = FilingRef::new(
    ///     cik,
    ///     AccessionNumber::new("0000320193-17-000070")
    ///         .expect("Given a hardcoded accession number of the right shape, creation should always succeed"),
    ///     ParsedForm::new(Form::TenK, false),
    ///     filed_date,
    /// );
    /// let documents = FilingDocuments::new("aapl-20170930.xml", Some("aapl-20170930_lab.xml".to_string()));
    /// let request = SecRequest::builder()
    ///     .filing_documents()
    ///     .filing_ref(filing)
    ///     .documents(documents)
    ///     .build();
    ///
    /// let expected_result = "https://www.sec.gov/Archives/edgar/data/320193/000032019317000070/";
    ///
    /// let result = request.inner.url().as_str();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn build(self) -> SecRequest<FilingDocumentSet> {
        SecRequest::new(FilingDocumentSetRef::new(self.filing, self.documents))
    }
}

/// Typestate builder for the [`NotesFile`] and [`NotesFileProbe`] requests.
///
/// `K` is the request kind, [`NotesFile`] by default. The `P` type parameter tracks the period. It
/// starts as [`NoPeriod`]. [`period`](Self::period) changes it to [`NotesPeriod`]. Only that type
/// has [`build`](Self::build).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotesFileBuilder<P, K = NotesFile> {
    kind: PhantomData<K>,
    period: P,
}

impl<K> NotesFileBuilder<NoPeriod, K> {
    /// Sets the Notes period, unlocking [`build`](NotesFileBuilder::build).
    #[must_use]
    pub const fn period(self, period: NotesPeriod) -> NotesFileBuilder<NotesPeriod, K> {
        NotesFileBuilder {
            kind: PhantomData,
            period,
        }
    }
}

impl<K: RequestKind<Input = NotesPeriod>> NotesFileBuilder<NotesPeriod, K> {
    /// Builds the [`SecRequest`]; available only once the Notes period is set.
    ///
    /// # Examples
    ///
    /// ```
    /// use sec::shared::notes_period::NotesPeriod;
    /// use sec::shared::request::implementations::sec_request::SecRequest;
    ///
    /// let period = NotesPeriod::new("2024q1").expect("A hardcoded valid period should always parse");
    /// let request = SecRequest::builder().notes_file().period(period).build();
    ///
    /// let expected_result = "https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/2024q1_notes.zip";
    ///
    /// let result = request.inner.url().as_str();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn build(self) -> SecRequest<K> {
        SecRequest::new(self.period)
    }
}

/// Typestate builder for the [`DailyIndex`] and [`DailyIndexListing`] requests.
///
/// `K` is the request kind. The `D` type parameter tracks the date. It starts as [`NoDate`].
/// [`date`](Self::date) changes it to [`IndexDate`]. Only that type has [`build`](Self::build).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailyIndexBuilder<K, D> {
    kind: PhantomData<K>,
    date: D,
}

impl<K> DailyIndexBuilder<K, NoDate> {
    const fn new() -> Self {
        Self {
            kind: PhantomData,
            date: NoDate,
        }
    }

    /// Sets the index date, unlocking [`build`](DailyIndexBuilder::build).
    #[must_use]
    pub const fn date(self, date: IndexDate) -> DailyIndexBuilder<K, IndexDate> {
        DailyIndexBuilder {
            kind: PhantomData,
            date,
        }
    }
}

impl<K: RequestKind<Input = IndexDate>> DailyIndexBuilder<K, IndexDate> {
    /// Builds the [`SecRequest`]; available only once the index date is set.
    ///
    /// # Examples
    ///
    /// ```
    /// use sec::shared::index_date::IndexDate;
    /// use sec::shared::request::implementations::sec_request::SecRequest;
    ///
    /// let date = IndexDate::new("2026-10-27").expect("A hardcoded past date should always parse");
    /// let request = SecRequest::builder().daily_index().date(date).build();
    ///
    /// let expected_result = "https://www.sec.gov/Archives/edgar/daily-index/2026/QTR4/index.20261027.json";
    ///
    /// let result = request.inner.url().as_str();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn build(self) -> SecRequest<K> {
        SecRequest::new(self.date)
    }
}

/// Typestate builder for the [`FullIndex`] request.
///
/// The `Q` type parameter tracks the quarter. It starts as [`NoQuarter`].
/// [`quarter`](Self::quarter) changes it to [`Quarter`]. Only that type has [`build`](Self::build).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullIndexBuilder<Q> {
    quarter: Q,
}

impl FullIndexBuilder<NoQuarter> {
    /// Sets the quarter, unlocking [`build`](FullIndexBuilder::build).
    #[must_use]
    pub const fn quarter(self, quarter: Quarter) -> FullIndexBuilder<Quarter> {
        FullIndexBuilder { quarter }
    }
}

impl FullIndexBuilder<Quarter> {
    /// Builds the [`SecRequest`]; available only once the quarter is set.
    ///
    /// # Examples
    ///
    /// ```
    /// use jiff::civil::date;
    /// use sec::shared::quarter::Quarter;
    /// use sec::shared::request::implementations::sec_request::SecRequest;
    ///
    /// let date = date(2026, 10, 27);
    /// let request = SecRequest::builder()
    ///     .full_index()
    ///     .quarter(Quarter::of(date))
    ///     .build();
    ///
    /// let expected_result = "https://www.sec.gov/Archives/edgar/full-index/2026/QTR4/form.idx";
    ///
    /// let result = request.inner.url().as_str();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn build(self) -> SecRequest<FullIndex> {
        SecRequest::new(self.quarter)
    }
}

/// Typestate builder for the [`CompanyTickers`] request.
///
/// The `D` type parameter tracks the date of the copy. It starts as [`NoDate`].
/// [`date`](Self::date) changes it to [`Date`]. Only that type has [`build`](Self::build).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyTickersBuilder<D> {
    date: D,
}

impl CompanyTickersBuilder<NoDate> {
    /// Sets the date of the copy, unlocking [`build`](CompanyTickersBuilder::build).
    #[must_use]
    pub const fn date(self, date: Date) -> CompanyTickersBuilder<Date> {
        CompanyTickersBuilder { date }
    }
}

impl CompanyTickersBuilder<Date> {
    /// Builds the [`SecRequest`]; available only once the date is set.
    ///
    /// # Examples
    ///
    /// ```
    /// use jiff::civil::date;
    /// use sec::shared::request::implementations::sec_request::SecRequest;
    ///
    /// let request = SecRequest::builder()
    ///     .company_tickers()
    ///     .date(date(2026, 12, 4))
    ///     .build();
    ///
    /// let expected_result = "https://www.sec.gov/files/company_tickers.json";
    ///
    /// let result = request.inner.url().as_str();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn build(self) -> SecRequest<CompanyTickers> {
        SecRequest::new(self.date)
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use reqwest::{Method, Url};

    use crate::shared::accession_number::AccessionNumber;
    use crate::shared::cik::Cik;
    use crate::shared::filing_documents::FilingDocuments;
    use crate::shared::filing_ref::FilingRef;
    use crate::shared::form::{Form, ParsedForm};
    use crate::shared::index_date::IndexDate;
    use crate::shared::notes_period::NotesPeriod;
    use crate::shared::quarter::Quarter;
    use crate::shared::request::SecRequest as SecRequestTrait;
    use crate::shared::request::implementations::sec_request::SecRequest;

    fn index_date(date: &str) -> IndexDate {
        IndexDate::new(date).expect(
            "Given a hardcoded past date after 1998-05-18, validation should always succeed",
        )
    }

    #[test]
    fn should_produce_qtr1_url_for_a_daily_index_request_in_march() {
        let date = index_date("2026-03-02");

        let expected_result =
            "https://www.sec.gov/Archives/edgar/daily-index/2026/QTR1/index.20260302.json";

        let result = SecRequest::builder()
            .daily_index()
            .date(date)
            .build()
            .inner()
            .url()
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_produce_qtr2_url_for_a_daily_index_request_in_april() {
        let date = index_date("2026-04-01");

        let expected_result =
            "https://www.sec.gov/Archives/edgar/daily-index/2026/QTR2/index.20260401.json";

        let result = SecRequest::builder()
            .daily_index()
            .date(date)
            .build()
            .inner()
            .url()
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_produce_qtr3_url_for_a_daily_index_request_in_september() {
        let date = index_date("2026-09-30");

        let expected_result =
            "https://www.sec.gov/Archives/edgar/daily-index/2026/QTR3/index.20260930.json";

        let result = SecRequest::builder()
            .daily_index()
            .date(date)
            .build()
            .inner()
            .url()
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_produce_qtr4_url_for_a_daily_index_request_in_october() {
        let date = index_date("2026-10-27");

        let expected_result =
            "https://www.sec.gov/Archives/edgar/daily-index/2026/QTR4/index.20261027.json";

        let result = SecRequest::builder()
            .daily_index()
            .date(date)
            .build()
            .inner()
            .url()
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_produce_the_quarter_listing_url_for_a_daily_index_listing_request() {
        let date = index_date("2026-10-27");

        let expected_result = "https://www.sec.gov/Archives/edgar/daily-index/2026/QTR4/index.json";

        let result = SecRequest::builder()
            .daily_index_listing()
            .date(date)
            .build()
            .inner()
            .url()
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_produce_the_form_idx_url_of_the_quarter_for_a_full_index_request() {
        let quarter = Quarter::of(date(2026, 9, 30));

        let expected_result = "https://www.sec.gov/Archives/edgar/full-index/2026/QTR3/form.idx";

        let result = SecRequest::builder()
            .full_index()
            .quarter(quarter)
            .build()
            .inner()
            .url()
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_produce_correct_url_when_building_fetch_all_company_facts_request() {
        let cik = Cik::new("0001234567").expect("Hardcoded CIK should be valid");

        let expected_result =
            Url::parse("https://data.sec.gov/api/xbrl/companyfacts/CIK0001234567.json")
                .expect("Hardcoded URL should always be valid");

        let result = SecRequest::builder()
            .all_company_facts()
            .cik(cik)
            .build()
            .inner()
            .url()
            .clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_produce_get_method_when_building_fetch_all_company_facts_request() {
        let cik = Cik::new("0001234567").expect("Hardcoded CIK should be valid");

        let expected_result = Method::GET;

        let result = SecRequest::builder()
            .all_company_facts()
            .cik(cik)
            .build()
            .inner()
            .method()
            .clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_produce_unpadded_cik_and_undashed_accession_number_in_url_for_filing_index_request() {
        let filing = FilingRef::new(
            Cik::new("0000003545")
                .expect("Given a hardcoded valid CIK, parsing should always succeed"),
            AccessionNumber::new("0000003545-26-000047").expect("Given a hardcoded accession number of the right shape, creation should always succeed"),
            ParsedForm::new(Form::TenQ, false),
            date(2026, 9, 9),
        );

        let expected_result = Url::parse(
            "https://www.sec.gov/Archives/edgar/data/3545/000000354526000047/index.json",
        )
        .expect("Hardcoded URL should always be valid");

        let result = SecRequest::builder()
            .filing_index()
            .filing_ref(filing)
            .build()
            .inner()
            .url()
            .clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_filer_cik_not_the_accession_prefix_in_url_for_filing_index_request() {
        let filing = FilingRef::new(
            Cik::new("2113605")
                .expect("Given a hardcoded valid CIK, parsing should always succeed"),
            AccessionNumber::new("0001213900-26-112626").expect("Given a hardcoded accession number of the right shape, creation should always succeed"),
            ParsedForm::new(Form::TwentyF, false),
            date(2026, 10, 27),
        );

        let expected_result = Url::parse(
            "https://www.sec.gov/Archives/edgar/data/2113605/000121390026112626/index.json",
        )
        .expect("Hardcoded URL should always be valid");

        let result = SecRequest::builder()
            .filing_index()
            .filing_ref(filing)
            .build()
            .inner()
            .url()
            .clone();

        assert_eq!(result, expected_result);
    }

    fn alco_filing_ref() -> FilingRef {
        FilingRef::new(
            Cik::new("0000003545")
                .expect("Given a hardcoded valid CIK, parsing should always succeed"),
            AccessionNumber::new("0000003545-26-000047").expect("Given a hardcoded accession number of the right shape, creation should always succeed"),
            ParsedForm::new(Form::TenQ, false),
            date(2026, 9, 9),
        )
    }

    #[test]
    fn should_produce_unpadded_cik_and_undashed_accession_number_in_url_for_filing_document_request()
     {
        let filing = alco_filing_ref();

        let expected_result = Url::parse(
            "https://www.sec.gov/Archives/edgar/data/3545/000000354526000047/alco-20260908_htm.xml",
        )
        .expect("Hardcoded URL should always be valid");

        let result = SecRequest::builder()
            .filing_document()
            .filing_ref(filing)
            .file_name("alco-20260908_htm.xml")
            .build()
            .inner()
            .url()
            .clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_percent_encode_slash_question_mark_hash_and_percent_when_in_the_file_name() {
        let filing = alco_filing_ref();
        let file_name = "../a?b#c%d";

        let expected_result = Url::parse(
            "https://www.sec.gov/Archives/edgar/data/3545/000000354526000047/..%2Fa%3Fb%23c%25d",
        )
        .expect("Hardcoded URL should always be valid");

        let result = SecRequest::builder()
            .filing_document()
            .filing_ref(filing)
            .file_name(file_name)
            .build()
            .inner()
            .url()
            .clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_filing_folder_when_the_file_name_is_dot_dot() {
        let filing = alco_filing_ref();
        let file_name = "..";

        let expected_result =
            Url::parse("https://www.sec.gov/Archives/edgar/data/3545/000000354526000047")
                .expect("Hardcoded URL should always be valid");

        let result = SecRequest::builder()
            .filing_document()
            .filing_ref(filing)
            .file_name(file_name)
            .build()
            .inner()
            .url()
            .clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_produce_the_folder_url_with_the_unpadded_cik_for_filing_document_set_request() {
        let filing = alco_filing_ref();
        let documents = FilingDocuments::new("alco-20260908_htm.xml", None);

        let expected_result =
            Url::parse("https://www.sec.gov/Archives/edgar/data/3545/000000354526000047/")
                .expect("Hardcoded URL should always be valid");

        let result = SecRequest::builder()
            .filing_documents()
            .filing_ref(filing)
            .documents(documents)
            .build()
            .inner()
            .url()
            .clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_produce_correct_url_when_building_fetch_submissions_request() {
        let cik = Cik::new("0001234567")
            .expect("Given a hardcoded 10-digit CIK, Cik creation should always succeed");

        let expected_result = Url::parse("https://data.sec.gov/submissions/CIK0001234567.json")
            .expect("Hardcoded URL should always be valid");

        let result = SecRequest::builder()
            .submissions()
            .cik(cik)
            .build()
            .inner()
            .url()
            .clone();

        assert_eq!(result, expected_result);
    }

    fn notes_period(period: &str) -> NotesPeriod {
        NotesPeriod::new(period)
            .expect("Given a published period, NotesPeriod creation should always succeed")
    }

    #[test]
    fn should_produce_quarterly_url_for_notes_file_request() {
        let period = notes_period("2024q1");

        let expected_result = Url::parse(
            "https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/2024q1_notes.zip",
        )
        .expect("Hardcoded URL should always be valid");

        let result = SecRequest::builder()
            .notes_file()
            .period(period)
            .build()
            .inner()
            .url()
            .clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_produce_monthly_url_for_notes_file_request() {
        let period = notes_period("2025_10");

        let expected_result = Url::parse(
            "https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/2025_10_notes.zip",
        )
        .expect("Hardcoded URL should always be valid");

        let result = SecRequest::builder()
            .notes_file()
            .period(period)
            .build()
            .inner()
            .url()
            .clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_use_overridden_file_name_for_2010q1_notes_file_request() {
        let period = notes_period("2010q1");

        let expected_result = Url::parse(
            "https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/2010q1_notes_1.zip",
        )
        .expect("Hardcoded URL should always be valid");

        let result = SecRequest::builder()
            .notes_file()
            .period(period)
            .build()
            .inner()
            .url()
            .clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_produce_head_method_for_notes_file_probe_request() {
        let period = notes_period("2025q3");

        let expected_result = Method::HEAD;

        let result = SecRequest::builder()
            .notes_file_probe()
            .period(period)
            .build()
            .inner()
            .method()
            .clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_use_the_notes_file_url_for_notes_file_probe_request() {
        let period = notes_period("2010q1");

        let expected_result = "https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/2010q1_notes_1.zip";

        let request = SecRequest::builder()
            .notes_file_probe()
            .period(period)
            .build();
        let result = request.inner().url().as_str();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_produce_get_method_for_notes_file_request() {
        let period = notes_period("2024q1");

        let expected_result = Method::GET;

        let result = SecRequest::builder()
            .notes_file()
            .period(period)
            .build()
            .inner()
            .method()
            .clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_create_default_builder_when_new_is_used_with_no_fields_set() {
        let expected_result = SecRequest::builder();

        let result = super::SecRequestBuilder::new();

        assert_eq!(result, expected_result);
    }

    const fn implements_send<T: Send>() {}
    const fn implements_sync<T: Sync>() {}

    #[test]
    const fn should_be_send_for_sec_request_builder() {
        implements_send::<super::SecRequestBuilder>();
    }

    #[test]
    const fn should_be_sync_for_sec_request_builder() {
        implements_sync::<super::SecRequestBuilder>();
    }

    #[test]
    const fn should_be_send_for_all_company_facts_builder_without_cik() {
        implements_send::<super::AllCompanyFactsBuilder<super::NoCik>>();
    }

    #[test]
    const fn should_be_sync_for_all_company_facts_builder_without_cik() {
        implements_sync::<super::AllCompanyFactsBuilder<super::NoCik>>();
    }

    #[test]
    const fn should_be_send_for_all_company_facts_builder_with_cik() {
        implements_send::<super::AllCompanyFactsBuilder<Cik>>();
    }

    #[test]
    const fn should_be_sync_for_all_company_facts_builder_with_cik() {
        implements_sync::<super::AllCompanyFactsBuilder<Cik>>();
    }

    #[test]
    const fn should_be_send_for_notes_file_builder_without_period() {
        implements_send::<super::NotesFileBuilder<super::NoPeriod>>();
    }

    #[test]
    const fn should_be_sync_for_notes_file_builder_without_period() {
        implements_sync::<super::NotesFileBuilder<super::NoPeriod>>();
    }

    #[test]
    const fn should_be_send_for_notes_file_builder_with_period() {
        implements_send::<super::NotesFileBuilder<NotesPeriod>>();
    }

    #[test]
    const fn should_be_sync_for_notes_file_builder_with_period() {
        implements_sync::<super::NotesFileBuilder<NotesPeriod>>();
    }
}
