//! # Raw Document
//!
//! Provides [`RawDocument`], one SEC file as the store keeps it, with its metadata.
//!
//! A raw document holds the bytes exactly as the SEC returned them. A parse loses whitespace,
//! number formatting, and duplicate keys, so a parsed body is no longer what arrived.
//!
//! ## Modules
//!
//! - [`raw_document_metadata_context`]: The [`RawDocumentMetadataContext`] with the fields that
//!   only a raw document has.

use std::marker::PhantomData;

use bytes::Bytes;
use storage::implementations::repository::filesystem::{
    Document, DocumentKey, DocumentMetadata, InputDocument, MediaType,
};

use crate::shared::content_type::ContentType;
use crate::shared::raw_source::{RawFileSource, RawSource};
use crate::shared::response::SecResponse as SecResponseTrait;
use crate::shared::response::implementations::sec_response::{FileBody, SecResponse};
use crate::shared::run_fields::RunFields;
use crate::shared::url::Url;
use crate::shared::user_agent::UserAgent;

pub mod filing_fields;
pub mod raw_document_metadata_context;

pub use filing_fields::FilingFields;
pub use raw_document_metadata_context::RawDocumentMetadataContext;

/// One SEC file of the source `S`, the key naming it, and the metadata of the fetch that produced
/// it.
///
/// `S` sets the document type, so `RawDocument<RawCompanyFacts>` and a raw document of another file
/// are different types. A repository of one rejects the files of the other, as long as each
/// marker names its own document type.
///
/// # Examples
///
/// ```rust
/// use jiff::Timestamp;
/// use sec::shared::raw_document::{RawDocument, RawDocumentMetadataContext};
/// use sec::shared::raw_source::RawCompanyFacts;
/// use sec::shared::status_code::StatusCode;
/// use sec::shared::user_agent::UserAgent;
/// use storage::implementations::repository::filesystem::{
///     Document, DocumentKey, DocumentMetadata, IngestionMode, MediaType, Producer,
/// };
/// use uuid::Uuid;
///
/// let key = DocumentKey::new("sec/companyfacts/CIK0000320193.json")
///     .expect("Given a valid relative path, the key should always build");
/// let bytes = b"{}";
/// let metadata = DocumentMetadata::builder()
///     .document_type::<RawDocument<RawCompanyFacts>>()
///     .media_type(MediaType::new("application/json").expect("Given a hardcoded valid media type, creation should always succeed"))
///     .content(bytes)
///     .produced_at(Timestamp::UNIX_EPOCH)
///     .run(Uuid::nil(), Producer::new("Store Company Facts", "0.1.0", "63c1f59"))
///     .ingestion_mode(IngestionMode::Backfill)
///     .context(RawDocumentMetadataContext {
///         requested_url: "https://data.sec.gov/api/xbrl/companyfacts/CIK0000320193.json"
///             .parse()
///             .expect("A hardcoded valid URL string should always parse"),
///         final_url: "https://data.sec.gov/api/xbrl/companyfacts/CIK0000320193.json"
///             .parse()
///             .expect("A hardcoded valid URL string should always parse"),
///         http_status: StatusCode::Ok,
///         user_agent: UserAgent::new("arkad contact@example.com")
///             .expect("A hardcoded SEC-format string should always validate"),
///         filing: None,
///     })
///     .build();
///
/// let document = RawDocument::<RawCompanyFacts>::from_parts(key, bytes.to_vec(), metadata);
///
/// let expected_result = "raw_company_facts";
///
/// let result = document.metadata().document_type();
///
/// assert_eq!(result, expected_result);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RawDocument<S: RawSource> {
    key: DocumentKey,
    bytes: Bytes,
    metadata: DocumentMetadata<RawDocumentMetadataContext>,
    // `fn() -> S` instead of `S`: the document holds no `S`, so it stays `Send`, `Sync`, and
    // `Unpin` for every `S`.
    source: PhantomData<fn() -> S>,
}

impl<S: RawSource> RawDocument<S> {
    /// Creates a new [`RawDocument`] from an SEC response and the fetch that produced it.
    ///
    /// The bytes, the size, and the SHA-256 digest all come from [`SecResponse::raw_body`], so the
    /// document holds the body exactly as the SEC sent it. The media type comes from the response.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use std::collections::HashMap;
    ///
    /// use jiff::Timestamp;
    /// use sec::shared::build_info::producer;
    /// use sec::shared::content_type::ContentType;
    /// use sec::shared::headers::Headers;
    /// use sec::shared::raw_document::RawDocument;
    /// use sec::shared::raw_source::RawCompanyFacts;
    /// use sec::shared::response::implementations::sec_response::SecResponse;
    /// use sec::shared::run_fields::RunFields;
    /// use sec::shared::status_code::StatusCode;
    /// use sec::shared::url::Url;
    /// use sec::shared::user_agent::UserAgent;
    /// use storage::implementations::repository::filesystem::{Document, DocumentKey, IngestionMode};
    /// use uuid::Uuid;
    ///
    /// let url: Url = "https://data.sec.gov/api/xbrl/companyfacts/CIK0000320193.json"
    ///     .parse()
    ///     .expect("A hardcoded valid URL string should always parse");
    /// let response = SecResponse::from_parts(
    ///     url.clone(),
    ///     Headers::new(HashMap::new()),
    ///     ContentType::Json,
    ///     StatusCode::Ok,
    ///     b"{ \"price\": 1.50 }".to_vec(),
    /// )
    /// .expect("Given a valid JSON body, building the response should always succeed");
    /// let key = DocumentKey::new("sec/companyfacts/CIK0000320193.json")
    ///     .expect("Given a valid relative path, the key should always build");
    /// let user_agent = UserAgent::new("arkad contact@example.com")
    ///     .expect("A hardcoded SEC-format string should always validate");
    ///
    /// let document = RawDocument::<RawCompanyFacts>::from_response(
    ///     key,
    ///     &response,
    ///     &url,
    ///     &user_agent,
    ///     RunFields {
    ///         produced_at: Timestamp::UNIX_EPOCH,
    ///         execution_id: Uuid::nil(),
    ///         producer: producer("Store Company Facts"),
    ///         ingestion_mode: IngestionMode::Backfill,
    ///     },
    /// );
    ///
    /// let expected_result = b"{ \"price\": 1.50 }";
    ///
    /// let result = document.bytes();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn from_response(
        key: DocumentKey,
        response: &SecResponse,
        requested_url: &Url,
        user_agent: &UserAgent,
        run: RunFields,
    ) -> Self {
        let context = RawDocumentMetadataContext::new(response, requested_url, user_agent);
        Self::from_response_with_context(key, response, context, run)
    }

    /// Creates a new [`RawDocument`] from an SEC response of one filing, such as its folder
    /// `index.json`, and the fetch that produced it.
    ///
    /// It works as [`RawDocument::from_response`], and the metadata context also names `filing`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use std::collections::HashMap;
    ///
    /// use jiff::civil::date;
    /// use jiff::Timestamp;
    /// use sec::shared::build_info::producer;
    /// use sec::shared::content_type::ContentType;
    /// use sec::shared::headers::Headers;
    /// use sec::shared::raw_document::{FilingFields, RawDocument};
    /// use sec::shared::raw_source::RawFilingIndex;
    /// use sec::shared::response::implementations::sec_response::SecResponse;
    /// use sec::shared::run_fields::RunFields;
    /// use sec::shared::status_code::StatusCode;
    /// use sec::shared::url::Url;
    /// use sec::shared::user_agent::UserAgent;
    /// use storage::implementations::repository::filesystem::{Document, DocumentKey, IngestionMode};
    /// use uuid::Uuid;
    ///
    /// let url: Url = "https://www.sec.gov/Archives/edgar/data/3545/000000354526000047/index.json"
    ///     .parse()
    ///     .expect("A hardcoded valid URL string should always parse");
    /// let response = SecResponse::from_parts(
    ///     url.clone(),
    ///     Headers::new(HashMap::new()),
    ///     ContentType::Json,
    ///     StatusCode::Ok,
    ///     br#"{"directory":{"item":[]}}"#.to_vec(),
    /// )
    /// .expect("Given a valid JSON body, building the response should always succeed");
    /// let key = DocumentKey::new("sec/filings/CIK0000003545/0000003545-26-000047/index.json")
    ///     .expect("Given a valid relative path, the key should always build");
    /// let user_agent = UserAgent::new("arkad contact@example.com")
    ///     .expect("A hardcoded SEC-format string should always validate");
    /// let filing = FilingFields {
    ///     filed_date: date(2026, 9, 9),
    ///     form: "10-Q".to_string(),
    ///     is_amendment: false,
    /// };
    ///
    /// let document = RawDocument::<RawFilingIndex>::from_filing_response(
    ///     key,
    ///     &response,
    ///     &url,
    ///     &user_agent,
    ///     RunFields {
    ///         produced_at: Timestamp::UNIX_EPOCH,
    ///         execution_id: Uuid::nil(),
    ///         producer: producer("Store Filing Index"),
    ///         ingestion_mode: IngestionMode::Incremental,
    ///     },
    ///     filing.clone(),
    /// );
    ///
    /// let expected_result = Some(filing);
    ///
    /// let result = document.metadata().context().filing.clone();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn from_filing_response(
        key: DocumentKey,
        response: &SecResponse,
        requested_url: &Url,
        user_agent: &UserAgent,
        run: RunFields,
        filing: FilingFields,
    ) -> Self {
        let context = RawDocumentMetadataContext::new(response, requested_url, user_agent)
            .with_filing(filing);
        Self::from_response_with_context(key, response, context, run)
    }

    /// Returns this document with `inputs` added to the inputs its metadata records.
    ///
    /// The key and the bytes stay as they are. If `inputs` is empty, the document is unchanged.
    #[must_use]
    pub fn with_added_inputs(self, inputs: Vec<InputDocument>) -> Self {
        Self {
            metadata: self.metadata.with_added_inputs(inputs),
            ..self
        }
    }

    /// Returns the bytes of this document, without a copy, and drops the key and the metadata.
    #[must_use]
    pub fn into_bytes(self) -> Bytes {
        self.bytes
    }

    /// Creates a [`RawDocument`] of the raw body of `response` with the metadata `context`.
    fn from_response_with_context(
        key: DocumentKey,
        response: &SecResponse,
        context: RawDocumentMetadataContext,
        run: RunFields,
    ) -> Self {
        let raw_body = response.raw_body();
        let metadata = DocumentMetadata::builder()
            .document_type::<Self>()
            .media_type(media_type_of(&response.content_type()))
            .content_hashed(raw_body, response.body_digest())
            .produced_at(run.produced_at)
            .run(run.execution_id, run.producer)
            .ingestion_mode(run.ingestion_mode)
            .context(context)
            .build();
        Self::from_parts(key, raw_body.to_vec(), metadata)
    }
}

impl<S: RawFileSource> RawDocument<S> {
    /// Creates a new [`RawDocument`] from a raw-bytes response, such as a Notes file, a daily
    /// index, or an XML file of a filing, and the fetch that produced it.
    ///
    /// The document shares the body buffer of `file`, so the bytes are not copied. The size comes
    /// from the body, and the SHA-256 digest is the body digest of `file`, so the body is not
    /// hashed again. The media type is the [`ContentType`] of `file`, so `text/xml` is recorded as
    /// `application/xml`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use std::collections::HashMap;
    ///
    /// use jiff::Timestamp;
    /// use sec::shared::build_info::producer;
    /// use sec::shared::content_type::ContentType;
    /// use sec::shared::headers::Headers;
    /// use sec::shared::raw_document::RawDocument;
    /// use sec::shared::raw_source::RawNotesArchive;
    /// use sec::shared::response::implementations::sec_response::{SecResponse, ZipBody};
    /// use sec::shared::run_fields::RunFields;
    /// use sec::shared::status_code::StatusCode;
    /// use sec::shared::url::Url;
    /// use sec::shared::user_agent::UserAgent;
    /// use storage::implementations::repository::filesystem::{Document, DocumentKey, IngestionMode};
    /// use uuid::Uuid;
    ///
    /// let url: Url = "https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/2024q1_notes.zip"
    ///     .parse()
    ///     .expect("A hardcoded valid URL string should always parse");
    /// let headers = Headers::new(HashMap::from([(
    ///     "content-type".to_string(),
    ///     "application/zip".to_string(),
    /// )]));
    /// let file = SecResponse::<ZipBody>::from_parts(
    ///     url.clone(),
    ///     headers,
    ///     ContentType::Zip,
    ///     StatusCode::Ok,
    ///     b"PK".to_vec(),
    /// )
    ///     .expect("Given status 200 and a ZIP, building the response should always succeed");
    /// let key = DocumentKey::new("sec/notes/2024q1_notes.zip")
    ///     .expect("Given a valid relative path, the key should always build");
    /// let user_agent = UserAgent::new("arkad contact@example.com")
    ///     .expect("A hardcoded SEC-format string should always validate");
    ///
    /// let document = RawDocument::<RawNotesArchive>::from_file(
    ///     key,
    ///     &file,
    ///     &url,
    ///     &user_agent,
    ///     RunFields {
    ///         produced_at: Timestamp::UNIX_EPOCH,
    ///         execution_id: Uuid::nil(),
    ///         producer: producer("Store Notes Archive"),
    ///         ingestion_mode: IngestionMode::Backfill,
    ///     },
    /// );
    ///
    /// let expected_result = b"PK";
    ///
    /// let result = document.bytes();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    ///
    /// A JSON source such as [`RawCompanyFacts`](crate::shared::raw_source::RawCompanyFacts) has no
    /// `from_file`:
    ///
    /// ```compile_fail,E0599
    /// use sec::shared::raw_document::RawDocument;
    /// use sec::shared::raw_source::RawCompanyFacts;
    ///
    /// let _ = RawDocument::<RawCompanyFacts>::from_file;
    /// ```
    #[must_use]
    pub fn from_file<B: FileBody>(
        key: DocumentKey,
        file: &SecResponse<B>,
        requested_url: &Url,
        user_agent: &UserAgent,
        run: RunFields,
    ) -> Self {
        let context = RawDocumentMetadataContext::from_file(file, requested_url, user_agent);
        Self::from_file_with_context(key, file, context, run, Vec::new())
    }

    /// Creates a [`RawDocument`] of one file of a filing, as [`from_file`](Self::from_file)
    /// does, records `filing` in the metadata context, and records `inputs` as the documents the
    /// filing came from.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use std::collections::HashMap;
    ///
    /// use jiff::civil::date;
    /// use jiff::Timestamp;
    /// use sec::shared::build_info::producer;
    /// use sec::shared::content_type::ContentType;
    /// use sec::shared::headers::Headers;
    /// use sec::shared::raw_document::{FilingFields, RawDocument};
    /// use sec::shared::raw_source::RawXbrlInstance;
    /// use sec::shared::response::implementations::sec_response::{SecResponse, XmlBody};
    /// use sec::shared::run_fields::RunFields;
    /// use sec::shared::status_code::StatusCode;
    /// use sec::shared::url::Url;
    /// use sec::shared::user_agent::UserAgent;
    /// use storage::implementations::repository::filesystem::{Document, DocumentKey, IngestionMode};
    /// use uuid::Uuid;
    ///
    /// let url: Url = "https://www.sec.gov/Archives/edgar/data/3545/000000354526000047/alco-20260908_htm.xml"
    ///     .parse()
    ///     .expect("A hardcoded valid URL string should always parse");
    /// let headers = Headers::new(HashMap::from([(
    ///     "content-type".to_string(),
    ///     "text/xml".to_string(),
    /// )]));
    /// let file = SecResponse::<XmlBody>::from_parts(
    ///     url.clone(),
    ///     headers,
    ///     ContentType::Xml,
    ///     StatusCode::Ok,
    ///     b"<xbrl/>".to_vec(),
    /// )
    ///     .expect("Given status 200 and an XML body, building the response should always succeed");
    /// let key = DocumentKey::new("sec/filings/CIK0000003545/0000003545-26-000047/instance.xml")
    ///     .expect("Given a valid relative path, the key should always build");
    /// let user_agent = UserAgent::new("arkad contact@example.com")
    ///     .expect("A hardcoded SEC-format string should always validate");
    /// let filing = FilingFields {
    ///     filed_date: date(2026, 9, 9),
    ///     form: "10-Q".to_string(),
    ///     is_amendment: false,
    /// };
    ///
    /// let document = RawDocument::<RawXbrlInstance>::from_filing_file(
    ///     key,
    ///     &file,
    ///     &url,
    ///     &user_agent,
    ///     RunFields {
    ///         produced_at: Timestamp::UNIX_EPOCH,
    ///         execution_id: Uuid::nil(),
    ///         producer: producer("Store Filing Documents"),
    ///         ingestion_mode: IngestionMode::Incremental,
    ///     },
    ///     filing.clone(),
    ///     Vec::new(),
    /// );
    ///
    /// let expected_result = Some(filing);
    ///
    /// let result = document.metadata().context().filing.clone();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn from_filing_file<B: FileBody>(
        key: DocumentKey,
        file: &SecResponse<B>,
        requested_url: &Url,
        user_agent: &UserAgent,
        run: RunFields,
        filing: FilingFields,
        inputs: Vec<InputDocument>,
    ) -> Self {
        let context = RawDocumentMetadataContext::from_file(file, requested_url, user_agent)
            .with_filing(filing);
        Self::from_file_with_context(key, file, context, run, inputs)
    }

    /// Creates a [`RawDocument`] of `file` with the metadata `context` and `inputs`.
    fn from_file_with_context<B: FileBody>(
        key: DocumentKey,
        file: &SecResponse<B>,
        context: RawDocumentMetadataContext,
        run: RunFields,
        inputs: Vec<InputDocument>,
    ) -> Self {
        let metadata = DocumentMetadata::builder()
            .document_type::<Self>()
            .media_type(media_type_of(&file.content_type()))
            .content_hashed(file.body(), file.body_digest())
            .produced_at(run.produced_at)
            .run(run.execution_id, run.producer)
            .ingestion_mode(run.ingestion_mode)
            .context(context)
            .inputs(inputs)
            .build();
        Self::from_parts(key, file.body_bytes(), metadata)
    }
}

impl<S: RawSource> Document for RawDocument<S> {
    type DocumentType = &'static str;
    const DOCUMENT_TYPE: &'static str = S::DOCUMENT_TYPE;
    const DOCUMENT_TYPE_VERSION: u32 = S::DOCUMENT_TYPE_VERSION;
    type Context = RawDocumentMetadataContext;

    fn key(&self) -> &DocumentKey {
        &self.key
    }

    fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    fn metadata(&self) -> &DocumentMetadata<RawDocumentMetadataContext> {
        &self.metadata
    }

    fn from_parts(
        key: DocumentKey,
        bytes: impl Into<Bytes>,
        metadata: DocumentMetadata<RawDocumentMetadataContext>,
    ) -> Self {
        Self {
            key,
            bytes: bytes.into(),
            metadata,
            source: PhantomData,
        }
    }
}

/// Returns the [`MediaType`] that the metadata records for a response of `content_type`.
///
/// Returns `application/octet-stream` if `content_type` is not a media type, such as
/// [`ContentType::Unknown`] or a malformed [`ContentType::Other`]. Today every body kind of an
/// [`SecResponse`] rejects both variants, so the fallback applies only to a body kind that accepts
/// them.
fn media_type_of(content_type: &ContentType) -> MediaType {
    MediaType::new(&content_type.to_string()).unwrap_or_else(|_| MediaType::octet_stream())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fmt::Debug;
    use std::hash::Hash;

    use jiff::Timestamp;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::{
        FilesystemRepository, IngestionMode, Producer, ReadWrite,
    };
    use storage::{ReadRepository, ReadWriteRepository, WriteRepository};
    use uuid::Uuid;

    use super::*;
    use crate::shared::headers::Headers;
    use crate::shared::raw_source::{
        RawCompanyFacts, RawDailyIndex, RawNotesArchive, RawXbrlInstance,
    };
    use crate::shared::response::implementations::sec_response::{XmlBody, ZipBody};
    use crate::shared::status_code::StatusCode;
    use crate::tests::fixtures::data::notes_archive::SAMPLE_NOTES_ZIP;

    // Whitespace and a trailing zero that a parse and a reserialization drop.
    const SAMPLE_RAW_BODY: &[u8] = b"{ \"price\": 1.50 }";

    fn sample_redirected_url() -> Url {
        "https://data.sec.gov/api/xbrl/companyfacts/redirected/CIK0000320193.json"
            .parse()
            .expect("A hardcoded valid URL string should always parse")
    }

    fn sample_response() -> SecResponse {
        SecResponse::from_parts(
            sample_redirected_url(),
            Headers::new(HashMap::new()),
            ContentType::Json,
            StatusCode::Ok,
            SAMPLE_RAW_BODY.to_vec(),
        )
        .expect("Given a hardcoded valid JSON body, building the response should always succeed")
    }

    fn sample_document_from_response() -> RawDocument<RawCompanyFacts> {
        let key = DocumentKey::new("sec/companyfacts/CIK0000320193.json")
            .expect("Given a valid relative path, the key should always build");
        RawDocument::from_response(
            key,
            &sample_response(),
            &sample_url(),
            &sample_user_agent(),
            RunFields {
                produced_at: Timestamp::UNIX_EPOCH,
                execution_id: Uuid::nil(),
                producer: Producer::new("Store Company Facts", "0.1.0", "63c1f59"),
                ingestion_mode: IngestionMode::Backfill,
            },
        )
    }

    fn sample_url() -> Url {
        "https://data.sec.gov/api/xbrl/companyfacts/CIK0000320193.json"
            .parse()
            .expect("A hardcoded valid URL string should always parse")
    }

    fn sample_user_agent() -> UserAgent {
        UserAgent::new("arkad contact@example.com")
            .expect("A hardcoded SEC-format string should always validate")
    }

    fn sample_raw_document() -> RawDocument<RawCompanyFacts> {
        let key = DocumentKey::new("sec/companyfacts/CIK0000320193.json")
            .expect("Given a valid relative path, the key should always build");
        let metadata = DocumentMetadata::builder()
            .document_type::<RawDocument<RawCompanyFacts>>()
            .media_type(
                MediaType::new("application/json")
                    .expect("Given a hardcoded valid media type, creation should always succeed"),
            )
            .content(b"{}")
            .produced_at(Timestamp::UNIX_EPOCH)
            .run(
                Uuid::nil(),
                Producer::new("Store Company Facts", "0.1.0", "63c1f59"),
            )
            .ingestion_mode(IngestionMode::Backfill)
            .context(RawDocumentMetadataContext {
                requested_url: sample_url(),
                final_url: sample_url(),
                http_status: StatusCode::Ok,
                user_agent: sample_user_agent(),
                filing: None,
            })
            .build();
        RawDocument::from_parts(key, b"{}".to_vec(), metadata)
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_raw_document_of_raw_company_facts() {
        implements_auto_traits::<RawDocument<RawCompanyFacts>>();
    }

    const fn implements_value_traits<
        T: Debug + Clone + PartialEq + Eq + PartialOrd + Ord + Hash,
    >() {
    }
    #[test]
    const fn should_implement_value_traits_for_raw_document_of_raw_company_facts() {
        implements_value_traits::<RawDocument<RawCompanyFacts>>();
    }

    const fn implements_document<T: Document>() {}
    #[test]
    const fn should_implement_document_for_raw_document_of_raw_company_facts() {
        implements_document::<RawDocument<RawCompanyFacts>>();
    }

    const fn implements_read_write_repository<T: ReadWriteRepository>() {}
    #[test]
    const fn should_implement_read_write_repository_for_a_filesystem_repository_of_raw_document() {
        implements_read_write_repository::<
            FilesystemRepository<ReadWrite, RawDocument<RawCompanyFacts>>,
        >();
    }

    #[test]
    fn should_store_the_raw_company_facts_document_type_when_building_its_metadata() {
        let document = sample_raw_document();

        let expected_result = "raw_company_facts";

        let result = document.metadata().document_type();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_bytes_when_building_a_raw_document_from_its_parts() {
        let document = sample_raw_document();

        let expected_result: &[u8] = b"{}";

        let result = document.bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_key_when_building_a_raw_document_from_its_parts() {
        let document = sample_raw_document();

        let expected_result = DocumentKey::new("sec/companyfacts/CIK0000320193.json")
            .expect("Given a valid relative path, the key should always build");

        let result = document.key().clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_context_when_building_a_raw_document_from_its_parts() {
        let document = sample_raw_document();

        let expected_result = RawDocumentMetadataContext {
            requested_url: sample_url(),
            final_url: sample_url(),
            http_status: StatusCode::Ok,
            user_agent: sample_user_agent(),
            filing: None,
        };

        let result = document.metadata().context().clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_serialize_the_metadata_in_the_stored_format_for_raw_company_facts() {
        let produced_at = "2026-09-22T20:05:30Z"
            .parse::<Timestamp>()
            .expect("Given a hardcoded RFC 3339 timestamp, parsing it should always succeed");
        let metadata = DocumentMetadata::builder()
            .document_type::<RawDocument<RawCompanyFacts>>()
            .media_type(
                MediaType::new("application/json")
                    .expect("Given a hardcoded valid media type, creation should always succeed"),
            )
            .content(b"{}")
            .produced_at(produced_at)
            .run(
                Uuid::from_u128(0x0b6f_3c1e_5d2a_4f7b_9c3e_8a1d_2b4c_6e8f),
                Producer::new("Store Company Facts", "0.1.0", "63c1f59"),
            )
            .ingestion_mode(IngestionMode::Backfill)
            .context(RawDocumentMetadataContext {
                requested_url: sample_url(),
                final_url: sample_url(),
                http_status: StatusCode::Ok,
                user_agent: sample_user_agent(),
                filing: None,
            })
            .build();

        let expected_result = serde_json::json!({
            "metadata_version": 1,
            "document_type": "raw_company_facts",
            "document_type_version": 1,
            "media_type": "application/json",
            "bytes": 2,
            "sha256": "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a",
            "produced_at": "2026-09-22T20:05:30Z",
            "execution_id": "0b6f3c1e-5d2a-4f7b-9c3e-8a1d2b4c6e8f",
            "ingestion_mode": "backfill",
            "producer": {
                "name": "Store Company Facts",
                "crate_version": "0.1.0",
                "commit": "63c1f59",
            },
            "inputs": [],
            "context": {
                "requested_url": "https://data.sec.gov/api/xbrl/companyfacts/CIK0000320193.json",
                "final_url": "https://data.sec.gov/api/xbrl/companyfacts/CIK0000320193.json",
                "http_status": 200,
                "user_agent": "arkad contact@example.com",
            },
        });

        let result = serde_json::to_value(metadata)
            .expect("Given metadata of domain types, serialization should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_raw_body_unchanged_when_building_a_document_from_a_response() {
        let document = sample_document_from_response();

        let expected_result = SAMPLE_RAW_BODY;

        let result = document.bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_size_from_the_raw_body_when_building_a_document_from_a_response() {
        let document = sample_document_from_response();

        let expected_result = SAMPLE_RAW_BODY.len() as u64;

        let result = document.metadata().size_in_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_digest_from_the_raw_body_when_building_a_document_from_a_response() {
        let document = sample_document_from_response();

        let expected_result = storage::Sha256Digest::of(SAMPLE_RAW_BODY);

        let result = document.metadata().sha256().clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_media_type_from_the_response_when_building_a_document_from_a_response() {
        let document = sample_document_from_response();

        let expected_result = "application/json";

        let result = document.metadata().media_type().as_str();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_record_application_octet_stream_when_the_content_type_is_unknown() {
        let content_type = ContentType::Unknown;

        let expected_result = MediaType::octet_stream();

        let result = media_type_of(&content_type);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_record_application_octet_stream_when_the_other_content_type_is_malformed() {
        let content_type = ContentType::Other("not a media type".to_owned());

        let expected_result = MediaType::octet_stream();

        let result = media_type_of(&content_type);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_drop_the_parameters_when_the_other_content_type_has_parameters() {
        let content_type = ContentType::Other("text/CSV; charset=utf-8".to_owned());

        let expected_result = "text/csv";

        let result = media_type_of(&content_type).to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_record_both_urls_and_the_user_agent_when_building_a_document_from_a_response() {
        let document = sample_document_from_response();

        let expected_result = RawDocumentMetadataContext {
            requested_url: sample_url(),
            final_url: sample_redirected_url(),
            http_status: StatusCode::Ok,
            user_agent: sample_user_agent(),
            filing: None,
        };

        let result = document.metadata().context().clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_record_the_producer_when_building_a_document_from_a_response() {
        let document = sample_document_from_response();

        let expected_result = Producer::new("Store Company Facts", "0.1.0", "63c1f59");

        let result = document.metadata().producer().clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_record_the_execution_id_when_building_a_document_from_a_response() {
        let document = sample_document_from_response();

        let expected_result = Uuid::nil();

        let result = document.metadata().execution_id();

        assert_eq!(result, expected_result);
    }

    fn sample_notes_url() -> Url {
        "https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/2024q1_notes.zip"
            .parse()
            .expect("A hardcoded valid URL string should always parse")
    }

    fn sample_notes_key() -> DocumentKey {
        DocumentKey::new("sec/notes/2024q1_notes.zip")
            .expect("Given a valid relative path, the key should always build")
    }

    fn sample_notes_file() -> SecResponse<ZipBody> {
        SecResponse::<ZipBody>::from_parts(
            sample_notes_url(),
            Headers::new(HashMap::from([(
                "content-type".to_string(),
                "application/octet-stream".to_string(),
            )])),
            ContentType::OctetStream,
            StatusCode::Ok,
            SAMPLE_NOTES_ZIP.to_vec(),
        )
        .expect("Given status 200 and an octet stream, building the response should always succeed")
    }

    fn sample_document_from_file() -> RawDocument<RawNotesArchive> {
        document_from_file(&sample_notes_file())
    }

    fn document_from_file(file: &SecResponse<ZipBody>) -> RawDocument<RawNotesArchive> {
        RawDocument::from_file(
            sample_notes_key(),
            file,
            &sample_notes_url(),
            &sample_user_agent(),
            RunFields {
                produced_at: Timestamp::UNIX_EPOCH,
                execution_id: Uuid::nil(),
                producer: Producer::new("Store Notes Archive", "0.1.0", "63c1f59"),
                ingestion_mode: IngestionMode::Incremental,
            },
        )
    }

    #[test]
    fn should_hold_the_body_unchanged_when_building_a_document_from_a_file() {
        let document = sample_document_from_file();

        let expected_result = SAMPLE_NOTES_ZIP;

        let result = document.bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_body_without_a_copy_when_taking_the_bytes_of_a_document() {
        let document = sample_document_from_file();
        let body = document.bytes().as_ptr();

        let expected_result = body;

        let result = document.into_bytes().as_ptr();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_share_the_body_of_the_file_when_building_a_document_from_a_file() {
        let file = sample_notes_file();
        let document = document_from_file(&file);

        let expected_result = file.body().as_ptr();

        let result = document.bytes().as_ptr();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_share_the_body_when_cloning_a_raw_document() {
        let document = sample_document_from_file();
        let clone = document.clone();

        let expected_result = document.bytes().as_ptr();

        let result = clone.bytes().as_ptr();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_size_from_the_body_when_building_a_document_from_a_file() {
        let document = sample_document_from_file();

        let expected_result = 150;

        let result = document.metadata().size_in_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_sha256_of_the_body_when_building_a_document_from_a_file() {
        let document = sample_document_from_file();

        let expected_result = "c1109f90f92dfdd7e398132e45586b893814810ceb7b858090c846e031c0a1b9"
            .parse::<storage::Sha256Digest>()
            .expect(
                "Given a hardcoded lowercase SHA-256 hex digest, the parse should always succeed",
            );

        let result = document.metadata().sha256().clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_digest_from_the_file_without_hashing_the_body_when_building_a_document_from_a_file()
     {
        let digest_of_other_bytes = storage::Sha256Digest::of(b"[]");
        let file = sample_notes_file().with_body_digest(digest_of_other_bytes);
        let document = document_from_file(&file);

        let expected_result = storage::Sha256Digest::of(b"[]");

        let result = document.metadata().sha256().clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_record_the_content_type_the_sec_sent_when_building_a_document_from_a_file() {
        let document = sample_document_from_file();

        let expected_result = "application/octet-stream";

        let result = document.metadata().media_type().as_str();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_record_the_ingestion_mode_of_the_run_when_building_a_document_from_a_file() {
        let document = sample_document_from_file();

        let expected_result = IngestionMode::Incremental;

        let result = document.metadata().ingestion_mode();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_store_the_raw_notes_archive_document_type_when_building_a_document_from_a_file() {
        let document = sample_document_from_file();

        let expected_result = "raw_notes_archive";

        let result = document.metadata().document_type();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_store_the_raw_daily_index_document_type_when_building_a_daily_index_from_a_file() {
        let key = DocumentKey::new("sec/daily-index/index.20261027.json")
            .expect("Given a hardcoded valid relative path, the key should always build");
        let document = RawDocument::<RawDailyIndex>::from_file(
            key,
            &sample_notes_file(),
            &sample_notes_url(),
            &sample_user_agent(),
            RunFields {
                produced_at: Timestamp::UNIX_EPOCH,
                execution_id: Uuid::nil(),
                producer: Producer::new("Store Daily Index", "0.1.0", "63c1f59"),
                ingestion_mode: IngestionMode::Incremental,
            },
        );

        let expected_result = "raw_daily_index";

        let result = document.metadata().document_type();

        assert_eq!(result, expected_result);
    }

    fn sample_instance_url() -> Url {
        "https://www.sec.gov/Archives/edgar/data/3545/000000354526000047/alco-20260908_htm.xml"
            .parse()
            .expect("A hardcoded valid URL string should always parse")
    }

    fn sample_instance_file() -> SecResponse<XmlBody> {
        SecResponse::<XmlBody>::from_parts(
            sample_instance_url(),
            Headers::new(HashMap::from([(
                "content-type".to_string(),
                "text/xml".to_string(),
            )])),
            ContentType::Xml,
            StatusCode::Ok,
            SAMPLE_INSTANCE_XML.to_vec(),
        )
        .expect("Given status 200 and text/xml, building the response should always succeed")
    }

    // Bytes a parse would change, so a shared buffer proves the store does not reserialize.
    const SAMPLE_INSTANCE_XML: &[u8] = b"<xbrl  b=\"2\" a=\"1\"></xbrl>";

    fn instance_document_from_file(file: &SecResponse<XmlBody>) -> RawDocument<RawXbrlInstance> {
        let key = DocumentKey::new("sec/filings/CIK0000003545/0000003545-26-000047/instance.xml")
            .expect("Given a hardcoded valid relative path, the key should always build");
        RawDocument::from_file(
            key,
            file,
            &sample_instance_url(),
            &sample_user_agent(),
            RunFields {
                produced_at: Timestamp::UNIX_EPOCH,
                execution_id: Uuid::nil(),
                producer: Producer::new("Store Filing Documents", "0.1.0", "63c1f59"),
                ingestion_mode: IngestionMode::Incremental,
            },
        )
    }

    #[test]
    fn should_share_the_body_of_the_file_when_building_a_document_from_an_xml_file() {
        let file = sample_instance_file();
        let document = instance_document_from_file(&file);

        let expected_result = file.body().as_ptr();

        let result = document.bytes().as_ptr();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_record_application_xml_as_the_media_type_when_building_a_document_from_an_xml_file() {
        let file = sample_instance_file();
        let document = instance_document_from_file(&file);

        let expected_result = "application/xml";

        let result = document.metadata().media_type().as_str();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_back_the_same_document_when_storing_a_notes_zip_on_the_filesystem() {
        let root = tempfile::TempDir::new().expect(
            "Given a writable system temp directory, creating a directory in it should always succeed",
        );
        let repository = FilesystemRepository::builder()
            .read_write()
            .document_type::<RawDocument<RawNotesArchive>>()
            .root(root.path())
            .build();
        let document = sample_document_from_file();
        repository
            .persist(document.clone())
            .await
            .expect("Given a fresh temp directory, persisting the document should always succeed");
        let key = sample_notes_key();

        let expected_result = Some(document);

        let result = repository
            .get(key)
            .await
            .expect("Given a document this test just stored, reading it should always succeed");

        assert_eq!(result, expected_result);
    }
}
