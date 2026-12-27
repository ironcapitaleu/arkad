//! Integration tests of `HttpCompanyDataSource`.
//!
//! Each test starts a file server on a free local port. No test needs an external service. The
//! company file is one of the fixtures of the crate `gold`, a copy of a published file.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use api::implementations::HttpCompanyDataSource;
use api::shared::cik::Cik;
use api::traits::company_data_source::{CompanyDataError, CompanyDataSource};
use axum::Router;
use axum::http::StatusCode;
use axum::response::Html;
use axum::routing::get;
use pretty_assertions::assert_eq;
use serde_json::Number;
use tokio::net::TcpListener;

const APPLE: &str = include_str!("../../../gold/fixtures/companies/0000320193.json");
const COMPANIES: &str = include_str!("../../../gold/fixtures/companies.json");

fn cik(value: &str) -> Cik {
    Cik::parse(value).expect("Given a hardcoded CIK of digits, parsing it should succeed")
}

/// Serves `router` on a free local port, and returns a source that reads from it.
async fn source_of(router: Router) -> HttpCompanyDataSource {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("Given port 0, the system should always give a free port");
    let address = listener
        .local_addr()
        .expect("Given a bound listener, its address should be known");
    tokio::spawn(async move { axum::serve(listener, router).await });
    let client = reqwest::Client::builder()
        .no_proxy()
        .build()
        .expect("Given no TLS settings, building the client should succeed");
    HttpCompanyDataSource::new(client, &format!("http://{address}/data/"))
}

/// A server that holds the file of Apple only, and answers every other path with 404.
fn apple_only() -> Router {
    Router::new().route("/data/companies/0000320193.json", get(|| async { APPLE }))
}

#[tokio::test]
async fn should_return_the_filed_revenue_for_a_real_company_file() {
    let source = source_of(apple_only()).await;
    let apple = cik("320193");

    let expected_result = Some(Number::from(416_161_000_000_u64));

    let file = source
        .company(&apple)
        .await
        .expect("Given a server that holds the file, the read should succeed");
    let result = file.financials.annual.lines["Revenue"]
        .iter()
        .zip(&file.financials.annual.period_ends)
        .find(|(_, end)| end.to_string() == "2025-09-27")
        .and_then(|(revenue, _)| revenue.clone());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_return_every_company_for_a_real_list_of_companies() {
    let source =
        source_of(Router::new().route("/data/companies.json", get(|| async { COMPANIES }))).await;

    let expected_result = [
        "Apple Inc.",
        "MICROSOFT CORP",
        "AMAZON COM INC",
        "NVIDIA CORP",
        "Meta Platforms, Inc.",
        "Alphabet Inc.",
    ];

    let companies = source
        .companies()
        .await
        .expect("Given a server that holds the list, the read should succeed");
    let result: Vec<&str> = companies
        .iter()
        .map(|company| company.name.as_str())
        .collect();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_fail_with_unknown_company_when_the_server_answers_not_found() {
    let source = source_of(apple_only()).await;
    let unknown = cik("9999999999");

    let expected_result = Err(CompanyDataError::UnknownCompany {
        cik: cik("9999999999"),
    });

    let result = source.company(&unknown).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_fail_with_unknown_company_when_the_server_answers_with_an_html_page() {
    let page = Router::new().fallback(|| async { Html("<h1>Not here</h1>") });
    let source = source_of(page).await;
    let unknown = cik("9999999999");

    let expected_result = Err(CompanyDataError::UnknownCompany {
        cik: cik("9999999999"),
    });

    let result = source.company(&unknown).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_fail_without_the_address_when_the_server_answers_with_an_error() {
    let source = source_of(Router::new().fallback(|| async { StatusCode::BAD_GATEWAY })).await;
    let apple = cik("320193");

    let expected_result = Err(CompanyDataError::FailedCompanyDataRead {
        file: "companies/0000320193.json".to_owned(),
        reason: "HTTP status server error (502 Bad Gateway)".to_owned(),
    });

    let result = source.company(&apple).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_send_one_request_when_a_company_is_read_twice() {
    let requests = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&requests);
    let router = Router::new().fallback(move || {
        counter.fetch_add(1, Ordering::SeqCst);
        async { APPLE }
    });
    let source = source_of(router).await;
    let apple = cik("320193");

    let expected_result = 1;

    let _ = source.company(&apple).await;
    let _ = source.company(&apple).await;
    let result = requests.load(Ordering::SeqCst);

    assert_eq!(result, expected_result);
}
