//! # `ExtractFilingSuperState` Integration Tests
//!
//! Runs the filing machine against the live SEC archive for real filings, and checks the files it
//! stores and the reference it returns. Runs it against a fake SEC client for a filing that does
//! not exist, and checks the state and the error it ends with.
//!
//! ## External Dependencies
//!
//! - `www.sec.gov`: the folder index, the XBRL instance, the label file, and the calculation file of each
//!   filing below.
//!   The tests of a missing folder use a fake SEC client, except one live test.
//!
//! The tests against the live SEC archive are `#[ignore]`. Run them with
//! `cargo test -p sec --test it -- extract_filing:: --ignored`.

use std::path::Path;
use std::time::Duration;

use jiff::civil::date;
use pretty_assertions::assert_eq;
use storage::Sha256Digest;
use storage::implementations::repository::filesystem::{
    FilesystemRepository, IngestionMode, Write,
};
use tempfile::TempDir;
use uuid::Uuid;

use sec::implementations::states::extract::filing::ExtractFilingSuperState;
use sec::implementations::states::extract::prepare_sec_request::PrepareSecRequest;
use sec::shared::accession_number::AccessionNumber;
use sec::shared::cik::Cik;
use sec::shared::filing_documents_ref::FilingDocumentsRef;
use sec::shared::filing_ref::FilingRef;
use sec::shared::form::{Form, ParsedForm};
use sec::shared::http_client::implementations::reqwest_client::ReqwestClient;
use sec::shared::http_client::implementations::sec_client::SecClient;
use sec::shared::http_client::{Executes, RetryPolicy, SecClient as SecClientTrait};
use sec::shared::raw_document::RawDocument;
use sec::shared::raw_source::{
    RawFilingIndex, RawXbrlCalculations, RawXbrlInstance, RawXbrlLabels,
};
use sec::shared::request::implementations::sec_request::{FilingDocumentSet, FilingIndex};
use sec::shared::user_agent::UserAgent;
use sec::tests::fixtures::sample_http_client::sample_sec_client::routing::RoutingSecClient;

type FilingIndexRepository = FilesystemRepository<Write, RawDocument<RawFilingIndex>>;
type InstanceRepository = FilesystemRepository<Write, RawDocument<RawXbrlInstance>>;
type LabelsRepository = FilesystemRepository<Write, RawDocument<RawXbrlLabels>>;
type CalculationsRepository = FilesystemRepository<Write, RawDocument<RawXbrlCalculations>>;
type FilingSuperState<C = SecClient> = ExtractFilingSuperState<
    PrepareSecRequest<FilingIndex>,
    FilingIndexRepository,
    InstanceRepository,
    LabelsRepository,
    CalculationsRepository,
    C,
>;

/// The folder of the inline XBRL 10-Q of Alico (CIK 3545) for the quarter to 2026-06-30.
const INLINE_XBRL_FOLDER: &str = "sec/filings/CIK0000003545/0000003545-26-000043";

/// The folder of the 10-K of Apple (CIK 320193) for 2017, filed without inline XBRL.
const PLAIN_XBRL_FOLDER: &str = "sec/filings/CIK0000320193/0000320193-17-000070";

/// Creates an `SecClient` that sends real requests to the SEC.
fn sec_client() -> SecClient {
    let user_agent = UserAgent::new("ArkadTest admin@example.com")
        .expect("A hardcoded SEC-format string should always validate");
    let http_client = ReqwestClient::new(user_agent)
        .expect("Given a validated user agent, building the HTTP client fails only if the TLS backend cannot initialize");
    SecClient::new(http_client)
}

fn filing_ref(cik: &str, accession_number: &str, form: Form, filed: (i16, i8, i8)) -> FilingRef {
    FilingRef::new(
        Cik::new(cik).expect("Given a hardcoded valid CIK, parsing should always succeed"),
        AccessionNumber::new(accession_number).expect(
            "Given a hardcoded accession number of the right shape, creation should always succeed",
        ),
        ParsedForm::new(form, false),
        date(filed.0, filed.1, filed.2),
    )
}

fn inline_xbrl_10q() -> FilingRef {
    filing_ref("3545", "0000003545-26-000043", Form::TenQ, (2026, 8, 10))
}

fn plain_xbrl_10k() -> FilingRef {
    filing_ref("320193", "0000320193-17-000070", Form::TenK, (2017, 11, 3))
}

fn temporary_root() -> TempDir {
    TempDir::new().expect(
        "Given a writable system temp directory, creating a directory in it should always succeed",
    )
}

/// Builds the machine for `filing` with a live SEC client, with the repositories under `root`.
fn super_state(filing: FilingRef, root: &Path) -> FilingSuperState {
    super_state_with_client(filing, root, sec_client())
}

/// Builds the machine for `filing` with `sec_client`, with the repositories under `root`.
fn super_state_with_client<C>(filing: FilingRef, root: &Path, sec_client: C) -> FilingSuperState<C>
where
    C: SecClientTrait + Executes<FilingIndex> + Executes<FilingDocumentSet>,
{
    ExtractFilingSuperState::builder()
        .filing_ref(filing)
        .sec_client(sec_client)
        .execution_id(Uuid::new_v4())
        .ingestion_mode(IngestionMode::Incremental)
        .filing_index_repository(
            FilesystemRepository::builder()
                .writer()
                .document_type::<RawDocument<RawFilingIndex>>()
                .root(root)
                .build(),
        )
        .instance_repository(
            FilesystemRepository::builder()
                .writer()
                .document_type::<RawDocument<RawXbrlInstance>>()
                .root(root)
                .build(),
        )
        .labels_repository(
            FilesystemRepository::builder()
                .writer()
                .document_type::<RawDocument<RawXbrlLabels>>()
                .root(root)
                .build(),
        )
        .calculations_repository(
            FilesystemRepository::builder()
                .writer()
                .document_type::<RawDocument<RawXbrlCalculations>>()
                .root(root)
                .build(),
        )
        .build()
}

/// Returns the size and the SHA-256 of the stored file `file_name` in `folder` under `root`.
fn stored_size_and_sha256(root: &Path, folder: &str, file_name: &str) -> (usize, String) {
    let bytes = std::fs::read(root.join(folder).join(file_name))
        .expect("Given a run that stored the file, reading it back should always succeed");
    (bytes.len(), Sha256Digest::of(&bytes).to_string())
}

#[tokio::test]
#[ignore = "Extracts a real filing from the live SEC archive"]
async fn should_return_the_filing_documents_ref_when_extracting_an_inline_xbrl_10q() {
    let root = temporary_root();
    let filing = inline_xbrl_10q();

    let expected_result = Ok(FilingDocumentsRef::new(inline_xbrl_10q(), true));

    let result = super_state(filing, root.path())
        .run_to_documents(|_| {})
        .await
        .map_err(|error| error.to_string());

    assert_eq!(result, expected_result);
}

#[tokio::test]
#[ignore = "Extracts a real filing from the live SEC archive"]
async fn should_store_the_htm_xml_instance_when_extracting_an_inline_xbrl_10q() {
    let root = temporary_root();
    let filing = inline_xbrl_10q();

    let expected_result = (
        1_010_807,
        "6980d4f56c4e900804ead5bc8ef899a9989b032e902e44ddd6eaa397593a14b8".to_string(),
    );

    super_state(filing, root.path())
        .run_to_documents(|_| {})
        .await
        .expect("Given a published filing with an instance, the run should always succeed");
    let result = stored_size_and_sha256(root.path(), INLINE_XBRL_FOLDER, "instance.xml");

    assert_eq!(result, expected_result);
}

#[tokio::test]
#[ignore = "Extracts a real filing from the live SEC archive"]
async fn should_store_the_label_file_when_extracting_an_inline_xbrl_10q() {
    let root = temporary_root();
    let filing = inline_xbrl_10q();

    let expected_result = (
        639_124,
        "bce223dacc2c6c708574c281466a15e0bc020be9abef438d178a1285d56a74ed".to_string(),
    );

    super_state(filing, root.path())
        .run_to_documents(|_| {})
        .await
        .expect("Given a published filing with a label file, the run should always succeed");
    let result = stored_size_and_sha256(root.path(), INLINE_XBRL_FOLDER, "lab.xml");

    assert_eq!(result, expected_result);
}

#[tokio::test]
#[ignore = "Extracts a real filing from the live SEC archive"]
async fn should_store_the_plain_xml_instance_when_the_filing_has_no_inline_xbrl() {
    let root = temporary_root();
    let filing = plain_xbrl_10k();

    let expected_result = (
        3_842_300,
        "0f11014185252311803c6cf72e6841cfc543de6e4b35de51c8b2d7fd6d46496f".to_string(),
    );

    super_state(filing, root.path())
        .run_to_documents(|_| {})
        .await
        .expect(
            "Given a published filing with a plain XBRL instance, the run should always succeed",
        );
    let result = stored_size_and_sha256(root.path(), PLAIN_XBRL_FOLDER, "instance.xml");

    assert_eq!(result, expected_result);
}

#[tokio::test]
#[ignore = "Extracts a real filing from the live SEC archive"]
async fn should_store_the_label_file_when_the_filing_has_no_inline_xbrl() {
    let root = temporary_root();
    let filing = plain_xbrl_10k();

    let expected_result = (
        930_710,
        "3cac6dd367351df21e2d48c02e23c654a5052696a65ade6ce893b26bb259cc8d".to_string(),
    );

    super_state(filing, root.path())
        .run_to_documents(|_| {})
        .await
        .expect("Given a published filing with a label file, the run should always succeed");
    let result = stored_size_and_sha256(root.path(), PLAIN_XBRL_FOLDER, "lab.xml");

    assert_eq!(result, expected_result);
}

/// The URL of the folder index of [`missing_filing`].
const MISSING_FOLDER_INDEX_URL: &str =
    "https://www.sec.gov/Archives/edgar/data/3545/000000354599999999/index.json";

/// A filing of Alico (CIK 3545) whose folder does not exist on the SEC.
fn missing_filing() -> FilingRef {
    filing_ref("3545", "0000003545-99-999999", Form::TenQ, (2026, 8, 10))
}

/// Returns a fake SEC client that answers the folder index of [`missing_filing`] with `status`.
///
/// The client retries as the live client does, with the attempts of [`RetryPolicy::default`] and
/// no waits.
fn missing_folder_client(status: u16) -> RoutingSecClient {
    let retry_policy = RetryPolicy {
        first_wait: Duration::ZERO,
        max_wait: Duration::ZERO,
        ..RetryPolicy::default()
    };
    // The fake answers 404 to a URL without a route, so the 503 test is the one that checks the URL.
    RoutingSecClient::new()
        .route(MISSING_FOLDER_INDEX_URL, status, "text/html", b"")
        .with_retry_policy(retry_policy)
}

/// Runs the machine for [`missing_filing`] with `sec_client`, and returns the name of the state it
/// ends in and the text of the error.
async fn missing_folder_failure<C>(sec_client: C) -> Option<(String, String)>
where
    C: SecClientTrait + Executes<FilingIndex> + Executes<FilingDocumentSet> + 'static,
{
    let root = temporary_root();
    super_state_with_client(missing_filing(), root.path(), sec_client)
        .run_to_documents(|_| {})
        .await
        .err()
        .map(|error| (error.state_name, error.source.to_string()))
}

#[tokio::test]
async fn should_end_with_a_404_of_the_folder_index_request_when_the_sec_answers_404() {
    let sec_client = missing_folder_client(404);

    let expected_result = Some((
        "Execute SEC Request".to_string(),
        "[FailedRequestExecution] Failed to execute the SEC request, Caused by: [InvalidSecResponse] Invalid SEC Response, Reason: 'Status code '404' is not accepted'".to_string(),
    ));

    let result = missing_folder_failure(sec_client).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_end_with_a_503_of_the_folder_index_request_when_the_sec_answers_503() {
    let sec_client = missing_folder_client(503);

    let expected_result = Some((
        "Execute SEC Request".to_string(),
        "[FailedRequestExecution] Failed to execute the SEC request, Caused by: [InvalidSecResponse] Invalid SEC Response, Reason: 'Status code '503' is not accepted'".to_string(),
    ));

    let result = missing_folder_failure(sec_client).await;

    assert_eq!(result, expected_result);
}

/// The status codes the SEC answers for a filing folder that does not exist. Observed on
/// 2026-11-01: the same URL answered 404, then 503, then 404 again.
const MISSING_FOLDER_STATUS_CODES: [&str; 2] = ["Status code '404'", "Status code '503'"];

#[tokio::test]
#[ignore = "Hits the live SEC archive, whose answer for a missing folder varies between 404 and 503"]
async fn should_end_with_a_missing_folder_status_of_the_folder_index_request_when_the_live_filing_does_not_exist()
 {
    let sec_client = sec_client();

    let expected_result = Some(("Execute SEC Request".to_string(), true));

    let result = missing_folder_failure(sec_client)
        .await
        .map(|(state_name, error_text)| {
            (
                state_name,
                error_text.contains("[InvalidSecResponse] Invalid SEC Response")
                    && MISSING_FOLDER_STATUS_CODES
                        .iter()
                        .any(|status| error_text.contains(status)),
            )
        });

    assert_eq!(result, expected_result);
}
