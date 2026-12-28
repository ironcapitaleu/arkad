//! # Live Test of `daily_filings`
//!
//! Runs the `Extraction` facade that the `daily_filings` binary calls for one past date against the
//! live SEC.
//!
//! ## External Dependencies
//!
//! - `www.sec.gov` and `data.sec.gov`: the daily index of [`DATE`], and the folders and the
//!   `submissions` files of its filings
//!
//! The test is `#[ignore]`. Run it with
//! `cargo test -p sec --test it -- daily_filings_live:: --ignored`.

use jiff::civil::Date;
use pretty_assertions::assert_eq;
use sec::implementations::extraction::{DailyFilingsRepositories, Extraction};
use sec::shared::http_client::implementations::reqwest_client::ReqwestClient;
use sec::shared::http_client::implementations::sec_client::SecClient;
use sec::shared::raw_document::RawDocument;
use sec::shared::raw_source::RawSource;
use sec::shared::user_agent::UserAgent;
use serde_json::json;
use storage::implementations::repository::filesystem::{FilesystemRepository, Write};
use tempfile::TempDir;

/// A past weekday with few filings, so the test stays short: the Friday after Thanksgiving
/// 2025. A run of it took 10 s on 2026-11-01.
const DATE: &str = "2025-11-28";

fn sec_client() -> SecClient {
    let user_agent = UserAgent::new("ArkadTest admin@example.com")
        .expect("A hardcoded SEC-format string should always validate");
    let http_client = ReqwestClient::new(user_agent)
        .expect("Given a validated user agent, building the HTTP client fails only if the TLS backend cannot initialize");
    SecClient::new(http_client)
}

fn writer<S: RawSource>(root: &TempDir) -> FilesystemRepository<Write, RawDocument<S>> {
    FilesystemRepository::builder()
        .writer()
        .document_type::<RawDocument<S>>()
        .root(root.path())
        .build()
}

fn repositories(root: &TempDir) -> DailyFilingsRepositories {
    DailyFilingsRepositories {
        daily_index: writer(root).into(),
        filing_index: writer(root).into(),
        instance: writer(root).into(),
        labels: writer(root).into(),
        calculations: writer(root).into(),
        submissions: writer(root).into(),
    }
}

#[tokio::test]
#[ignore = "Runs a date against the live SEC archive and API"]
async fn should_store_filings_and_submissions_files_when_a_past_weekday_runs_live() {
    let root = TempDir::new().expect(
        "Given a writable system temp directory, creating a directory in it should always succeed",
    );
    let date: Date = DATE
        .parse()
        .expect("Given a hardcoded valid date, parsing should always succeed");

    let expected_result = json!({
        "detection": "processed",
        "stored_a_filing": true,
        "stored_a_submissions_file": true,
    });

    let summary = Extraction::incremental()
        .daily_filings()
        .dates([date])
        // The first date of a run is never pending, so `as_of` does not change this run.
        .as_of(date)
        .sec_client(sec_client())
        .repositories(repositories(&root))
        .run(|_, _| {})
        .await;
    let entry = &summary.entries()[0];
    let result = json!({
        "detection": entry["detection"],
        "stored_a_filing": entry["filings"]["stored"].as_u64() > Some(0),
        "stored_a_submissions_file": entry["submissions"]["stored"].as_u64() > Some(0),
    });

    assert_eq!(result, expected_result);
}
