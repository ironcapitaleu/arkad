//! # Company Tickers Copy
//!
//! Provides [`copy_company_tickers`], which copies the SEC file `company_tickers.json` byte for
//! byte to the raw store, once as the copy of a date and once as the latest copy.
//!
//! The gold build loads the latest copy each day. The dated copies keep the history of the
//! tickers and the names.
//!
//! ## Usage
//!
//! ```no_run
//! # async fn example() {
//! use jiff::Timestamp;
//! use jiff::civil::date;
//! use sec::implementations::company_tickers_copy::{PRODUCER_NAME, copy_company_tickers};
//! use sec::shared::build_info::producer;
//! use sec::shared::http_client::implementations::sec_client::SecClient;
//! use sec::shared::raw_document::RawDocument;
//! use sec::shared::raw_source::RawCompanyTickers;
//! use sec::shared::run_fields::RunFields;
//! use storage::implementations::repository::filesystem::{FilesystemRepository, IngestionMode};
//! use uuid::Uuid;
//!
//! let repository = FilesystemRepository::builder()
//!     .writer()
//!     .document_type::<RawDocument<RawCompanyTickers>>()
//!     .root("data")
//!     .build();
//! let run = RunFields {
//!     produced_at: Timestamp::now(),
//!     execution_id: Uuid::new_v4(),
//!     producer: producer(PRODUCER_NAME),
//!     ingestion_mode: IngestionMode::Incremental,
//! };
//! let copy = copy_company_tickers(&SecClient::default(), &repository, date(2026, 12, 4), run)
//!     .await;
//! # }
//! ```

use jiff::civil::Date;
use storage::implementations::repository::filesystem::DocumentKey;
use storage::{WriteError, WriteRepository};
use thiserror::Error;

use crate::shared::http_client::SecClient as SecClientTrait;
use crate::shared::http_client::implementations::sec_client::error::FailedSecRequest;
use crate::shared::raw_document::RawDocument;
use crate::shared::raw_source::RawCompanyTickers;
use crate::shared::request::implementations::sec_request::SecRequest;
use crate::shared::response::implementations::sec_response::{JsonBody, SecResponse};
use crate::shared::run_fields::RunFields;
use crate::shared::url::Url;

/// The key of the latest copy of `company_tickers.json` in the raw store.
pub const LATEST_KEY: &str = "sec/company_tickers/latest.json";

/// The name of the producer that each copy records in its metadata.
pub const PRODUCER_NAME: &str = "Copy Company Tickers";

/// The keys and the size of the two copies that [`copy_company_tickers`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyTickersCopy {
    /// The key of the copy of the date, such as `sec/company_tickers/2026-12-04.json`.
    pub dated_key: DocumentKey,
    /// The key of the latest copy, [`LATEST_KEY`].
    pub latest_key: DocumentKey,
    /// The size of the file in bytes.
    pub bytes: usize,
}

/// The error of a copy of `company_tickers.json` that did not complete.
#[derive(Debug, Error)]
pub enum FailedCompanyTickersCopy {
    /// The SEC request failed. The copy wrote nothing.
    #[error("[FailedTickersFetch] Failed to fetch 'company_tickers.json', Caused by: {source}")]
    FailedTickersFetch {
        /// The error of the request.
        #[source]
        source: FailedSecRequest,
    },
    /// A write to the raw store failed. If the write of the dated copy failed, the copy did not
    /// write the latest copy.
    #[error("[FailedTickersWrite] Failed to store the copy '{key}', Caused by: {source}")]
    FailedTickersWrite {
        /// The key of the copy that the write did not store.
        key: String,
        /// The error of the write.
        #[source]
        source: WriteError,
    },
}

/// Returns the key of the copy of `company_tickers.json` of `date`, such as
/// `sec/company_tickers/2026-12-04.json`.
///
/// # Panics
///
/// Never panics: a date in ISO format holds no path separator, so the key path is always valid.
#[must_use]
pub fn dated_key(date: Date) -> DocumentKey {
    DocumentKey::new(format!("sec/company_tickers/{date}.json"))
        .expect("Given a date in ISO format, the relative key path should always be valid")
}

/// Returns the key of the latest copy of `company_tickers.json`, [`LATEST_KEY`].
///
/// # Panics
///
/// Never panics: [`LATEST_KEY`] is a valid relative key path.
#[must_use]
pub fn latest_key() -> DocumentKey {
    DocumentKey::new(LATEST_KEY)
        .expect("Given the hardcoded relative key path, the key should always build")
}

/// Fetches `company_tickers.json` with `client` and writes its bytes to `repository`, first at
/// [`dated_key`] of `date`, then at [`LATEST_KEY`].
///
/// The client sends its `User-Agent` and waits for its rate limiter. Each copy holds the bytes
/// exactly as the SEC sent them. Its metadata records `run`.
///
/// # Errors
///
/// Returns [`FailedCompanyTickersCopy::FailedTickersFetch`] if the request fails. Then the copy
/// writes nothing. Returns [`FailedCompanyTickersCopy::FailedTickersWrite`] if a write fails. A
/// failed write of the dated copy leaves the latest copy as it was.
pub async fn copy_company_tickers<C, R>(
    client: &C,
    repository: &R,
    date: Date,
    run: RunFields,
) -> Result<CompanyTickersCopy, FailedCompanyTickersCopy>
where
    C: SecClientTrait<Response<JsonBody> = SecResponse<JsonBody>, Error = FailedSecRequest>,
    R: WriteRepository<Record = RawDocument<RawCompanyTickers>>,
{
    let request = SecRequest::builder().company_tickers().date(date).build();
    let requested_url = Url::from(request.inner.url().clone());
    let response = client
        .execute_sec_request(request)
        .await
        .map_err(|source| FailedCompanyTickersCopy::FailedTickersFetch { source })?;
    let copy = CompanyTickersCopy {
        dated_key: dated_key(date),
        latest_key: latest_key(),
        bytes: response.raw_body().len(),
    };
    for key in [&copy.dated_key, &copy.latest_key] {
        let document = RawDocument::<RawCompanyTickers>::from_response(
            key.clone(),
            &response,
            &requested_url,
            client.user_agent(),
            run.clone(),
        );
        repository.persist(document).await.map_err(|source| {
            FailedCompanyTickersCopy::FailedTickersWrite {
                key: key.as_path().display().to_string(),
                source,
            }
        })?;
    }
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use jiff::Timestamp;
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::{Document, IngestionMode};
    use uuid::Uuid;

    use super::*;
    use crate::shared::build_info::producer;
    use crate::shared::user_agent::UserAgent;
    use crate::tests::fixtures::sample_http_client::sample_sec_client::always_responding::AlwaysRespondingSecClient;
    use crate::tests::fixtures::sample_rate_limiter::counting::CountingRateLimiter;
    use crate::tests::fixtures::sample_write_repository::FakeRawRepository;

    /// A short body in the form of the SEC file, with a space and a key order that a parse would
    /// not keep.
    const TICKERS_BODY: &[u8] = br#"{"0":{"cik_str":320193,"ticker":"AAPL","title":"Apple Inc."}, "1":{"title":"NVIDIA CORP","cik_str":1045810,"ticker":"NVDA"}}"#;

    fn json_client() -> AlwaysRespondingSecClient {
        AlwaysRespondingSecClient::new(
            200,
            vec![("content-type", "application/json".to_string())],
            TICKERS_BODY.to_vec(),
        )
    }

    fn run() -> RunFields {
        RunFields {
            produced_at: Timestamp::UNIX_EPOCH,
            execution_id: Uuid::nil(),
            producer: producer(PRODUCER_NAME),
            ingestion_mode: IngestionMode::Incremental,
        }
    }

    fn persisted_keys(repository: &FakeRawRepository<RawCompanyTickers>) -> Vec<String> {
        repository
            .persisted()
            .iter()
            .map(|document| document.key().as_path().display().to_string())
            .collect()
    }

    #[test]
    fn should_name_the_date_in_the_key_when_the_copy_is_of_a_date() {
        let copy_date = date(2026, 12, 4);

        let expected_result = DocumentKey::new("sec/company_tickers/2026-12-04.json")
            .expect("Given a valid hardcoded relative path, the key should always build");

        let result = dated_key(copy_date);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_dated_copy_and_then_the_latest_copy_when_the_fetch_succeeds() {
        let client = json_client();
        let repository = FakeRawRepository::<RawCompanyTickers>::new();
        let copy_date = date(2026, 12, 4);

        let expected_result = vec![
            "sec/company_tickers/2026-12-04.json".to_string(),
            "sec/company_tickers/latest.json".to_string(),
        ];

        copy_company_tickers(&client, &repository, copy_date, run())
            .await
            .expect("Given status 200 and a JSON body, the copy should always succeed");
        let result = persisted_keys(&repository);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_store_the_bytes_as_the_sec_sent_them_when_the_fetch_succeeds() {
        let client = json_client();
        let repository = FakeRawRepository::<RawCompanyTickers>::new();
        let copy_date = date(2026, 12, 4);

        let expected_result = vec![TICKERS_BODY.to_vec(), TICKERS_BODY.to_vec()];

        copy_company_tickers(&client, &repository, copy_date, run())
            .await
            .expect("Given status 200 and a JSON body, the copy should always succeed");
        let result: Vec<Vec<u8>> = repository
            .persisted()
            .iter()
            .map(|document| document.bytes().to_vec())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_keys_and_the_size_when_the_fetch_succeeds() {
        let client = json_client();
        let repository = FakeRawRepository::<RawCompanyTickers>::new();
        let copy_date = date(2026, 12, 4);

        let expected_result = CompanyTickersCopy {
            dated_key: DocumentKey::new("sec/company_tickers/2026-12-04.json")
                .expect("Given a valid hardcoded relative path, the key should always build"),
            latest_key: DocumentKey::new("sec/company_tickers/latest.json")
                .expect("Given a valid hardcoded relative path, the key should always build"),
            bytes: TICKERS_BODY.len(),
        };

        let result = copy_company_tickers(&client, &repository, copy_date, run())
            .await
            .expect("Given status 200 and a JSON body, the copy should always succeed");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_record_the_user_agent_of_the_client_when_the_fetch_succeeds() {
        let client = json_client();
        let repository = FakeRawRepository::<RawCompanyTickers>::new();
        let copy_date = date(2026, 12, 4);

        let expected_result = vec![client.user_agent.clone(), client.user_agent.clone()];

        copy_company_tickers(&client, &repository, copy_date, run())
            .await
            .expect("Given status 200 and a JSON body, the copy should always succeed");
        let result: Vec<UserAgent> = repository
            .persisted()
            .iter()
            .map(|document| document.metadata().context().user_agent.clone())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_wait_on_the_rate_limiter_once_when_the_copy_runs() {
        let client = json_client().with_rate_limiter(CountingRateLimiter::default());
        let repository = FakeRawRepository::<RawCompanyTickers>::new();
        let copy_date = date(2026, 12, 4);

        let expected_result = 1;

        let _ = copy_company_tickers(&client, &repository, copy_date, run()).await;
        let result = client.rate_limiter.turns.load(Ordering::SeqCst);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_nothing_when_the_sec_answers_an_error_status() {
        let client = AlwaysRespondingSecClient::new(
            503,
            vec![("content-type", "text/html".to_string())],
            b"<html></html>".to_vec(),
        );
        let repository = FakeRawRepository::<RawCompanyTickers>::new();
        let copy_date = date(2026, 12, 4);

        let expected_result: Vec<String> = Vec::new();

        let _ = copy_company_tickers(&client, &repository, copy_date, run()).await;
        let result = persisted_keys(&repository);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_tickers_fetch_when_the_sec_answers_an_error_status() {
        let client = AlwaysRespondingSecClient::new(
            503,
            vec![("content-type", "text/html".to_string())],
            b"<html></html>".to_vec(),
        );
        let repository = FakeRawRepository::<RawCompanyTickers>::new();
        let copy_date = date(2026, 12, 4);

        let expected_result = true;

        let result = matches!(
            copy_company_tickers(&client, &repository, copy_date, run()).await,
            Err(FailedCompanyTickersCopy::FailedTickersFetch { .. })
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_dated_key_when_the_first_write_fails() {
        let client = json_client();
        let repository = FakeRawRepository::<RawCompanyTickers>::rejecting(
            WriteError::conflicting_write("disk full"),
        );
        let copy_date = date(2026, 12, 4);

        let expected_result = "[FailedTickersWrite] Failed to store the copy 'sec/company_tickers/2026-12-04.json', Caused by: [ConflictingWrite] Write conflicts with existing data, Reason: 'disk full'".to_string();

        let result = copy_company_tickers(&client, &repository, copy_date, run())
            .await
            .expect_err("Given a repository that rejects each write, the copy should always fail")
            .to_string();

        assert_eq!(result, expected_result);
    }
}
