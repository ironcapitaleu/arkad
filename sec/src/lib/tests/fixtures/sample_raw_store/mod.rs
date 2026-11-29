//! # Sample Raw Store
//!
//! Provides [`store_raw_file`] and [`store_raw_file_in_mode`], which store bytes in a raw store
//! under a temp root, as the extract jobs store a file, and [`store_raw_document`], which stores
//! bytes of any raw source, such as a JSON `submissions` file.

use std::collections::HashMap;
use std::path::Path;

use jiff::Timestamp;
use storage::WriteRepository;
use storage::implementations::repository::filesystem::{
    Document, DocumentKey, DocumentMetadata, FilesystemRepository, IngestionMode, MediaType,
    Producer,
};
use uuid::Uuid;

use crate::shared::content_type::ContentType;
use crate::shared::headers::Headers;
use crate::shared::raw_document::{RawDocument, RawDocumentMetadataContext};
use crate::shared::raw_source::{RawFileSource, RawSource};
use crate::shared::response::implementations::sec_response::{SecResponse, ZipBody};
use crate::shared::run_fields::RunFields;
use crate::shared::status_code::StatusCode;
use crate::shared::url::Url;
use crate::shared::user_agent::UserAgent;

/// The URL that [`store_raw_file`] names as the request of each file.
pub const SAMPLE_REQUESTED_URL: &str = "https://www.sec.gov/Archives/edgar/data/3545/sample.txt";

/// Stores `bytes` under `key` as a raw document of the source `S`, in the ingestion mode
/// `Incremental`, as [`store_raw_file_in_mode`] does.
///
/// # Panics
///
/// Panics if the store under `root` rejects the write.
pub async fn store_raw_file<S: RawFileSource + Send + Sync + 'static>(
    root: &Path,
    key: DocumentKey,
    bytes: &[u8],
) {
    store_raw_file_in_mode::<S>(root, key, bytes, IngestionMode::Incremental).await;
}

/// Stores `bytes` under `key` as a raw document of the source `S`, produced at the Unix epoch in
/// `ingestion_mode`, with the request [`SAMPLE_REQUESTED_URL`].
///
/// # Panics
///
/// Panics if the store under `root` rejects the write.
pub async fn store_raw_file_in_mode<S: RawFileSource + Send + Sync + 'static>(
    root: &Path,
    key: DocumentKey,
    bytes: &[u8],
    ingestion_mode: IngestionMode,
) {
    let url: Url = SAMPLE_REQUESTED_URL
        .parse()
        .expect("A hardcoded valid URL string should always parse");
    let file = SecResponse::<ZipBody>::from_parts(
        url.clone(),
        Headers::new(HashMap::from([(
            "content-type".to_owned(),
            "application/octet-stream".to_owned(),
        )])),
        ContentType::OctetStream,
        StatusCode::Ok,
        bytes.to_vec(),
    )
    .expect("Given status 200 and an octet stream, building the response should always succeed");
    let user_agent = UserAgent::new("arkad contact@example.com")
        .expect("A hardcoded SEC-format string should always validate");
    let run = RunFields {
        produced_at: Timestamp::UNIX_EPOCH,
        execution_id: Uuid::nil(),
        producer: Producer::new("Sample", "0.1.0", "63c1f59"),
        ingestion_mode,
    };
    FilesystemRepository::builder()
        .writer()
        .document_type::<RawDocument<S>>()
        .root(root)
        .build()
        .persist(RawDocument::<S>::from_file(
            key,
            &file,
            &url,
            &user_agent,
            run,
        ))
        .await
        .expect("Given a writable temporary root, the write should always succeed");
}

/// Stores `bytes` under `key` as a raw document of any source `S`, such as a JSON source.
///
/// The document is produced at the Unix epoch in the ingestion mode `Incremental`, with the
/// request [`SAMPLE_REQUESTED_URL`].
///
/// # Panics
///
/// Panics if the store under `root` rejects the write.
pub async fn store_raw_document<S: RawSource + Send + Sync + 'static>(
    root: &Path,
    key: DocumentKey,
    bytes: &[u8],
) {
    let url: Url = SAMPLE_REQUESTED_URL
        .parse()
        .expect("A hardcoded valid URL string should always parse");
    let metadata = DocumentMetadata::builder()
        .document_type::<RawDocument<S>>()
        .media_type(MediaType::octet_stream())
        .content(bytes)
        .produced_at(Timestamp::UNIX_EPOCH)
        .run(Uuid::nil(), Producer::new("Sample", "0.1.0", "63c1f59"))
        .ingestion_mode(IngestionMode::Incremental)
        .context(RawDocumentMetadataContext {
            requested_url: url.clone(),
            final_url: url,
            http_status: StatusCode::Ok,
            user_agent: UserAgent::new("arkad contact@example.com")
                .expect("A hardcoded SEC-format string should always validate"),
            filing: None,
        })
        .build();
    FilesystemRepository::builder()
        .writer()
        .document_type::<RawDocument<S>>()
        .root(root)
        .build()
        .persist(RawDocument::<S>::from_parts(key, bytes.to_vec(), metadata))
        .await
        .expect("Given a writable temporary root, the write should always succeed");
}
