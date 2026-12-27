//! Integration tests of `HttpCompanyDataSource`.
//!
//! Each test starts a file server on a free local port. No test needs an external service. The
//! company file and the list of companies hold real data of six companies.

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

/// Returns a client that ignores the proxy settings of the machine.
fn local_client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_proxy()
        .build()
        .expect("Given no TLS settings, building the client should succeed")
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
    HttpCompanyDataSource::new(local_client(), &format!("http://{address}/data/"))
}

/// A server that holds the list of companies only.
fn list_only() -> Router {
    Router::new().route("/data/companies.json", get(async || COMPANIES))
}

/// A server that holds the list of companies and the file of Apple, and answers every other path
/// with 404.
fn apple_only() -> Router {
    list_only().route("/data/companies/0000320193.json", get(|| async { APPLE }))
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
    let source = source_of(list_only()).await;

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
async fn should_fail_with_unknown_company_when_the_list_lacks_the_company() {
    let source = source_of(apple_only()).await;
    let unknown = cik("9999999999");

    let expected_result = Err(CompanyDataError::UnknownCompany {
        cik: cik("9999999999"),
    });

    let result = source.company(&unknown).await;

    assert_eq!(result, expected_result);
}

/// The error of a read of the file of Apple that failed for `reason`.
fn failed_read_of_apple(reason: &str) -> CompanyDataError {
    CompanyDataError::FailedCompanyDataRead {
        file: "companies/0000320193.json".to_owned(),
        reason: reason.to_owned(),
    }
}

#[tokio::test]
async fn should_fail_with_a_missing_file_when_the_server_answers_not_found() {
    let source = source_of(list_only()).await;
    let apple = cik("320193");

    let expected_result = Err(failed_read_of_apple("the server has no such file"));

    let result = source.company(&apple).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_fail_with_a_missing_file_when_the_server_answers_with_an_html_page() {
    let page = list_only().fallback(async || Html("<h1>Not here</h1>"));
    let source = source_of(page).await;
    let apple = cik("320193");

    let expected_result = Err(failed_read_of_apple("the server has no such file"));

    let result = source.company(&apple).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_fail_when_the_file_holds_another_company() {
    let source = source_of(list_only().fallback(async || APPLE)).await;
    let microsoft = cik("789019");

    let expected_result = Err(CompanyDataError::FailedCompanyDataRead {
        file: "companies/0000789019.json".to_owned(),
        reason: "the file holds another company".to_owned(),
    });

    let result = source.company(&microsoft).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_fail_without_the_address_when_the_server_answers_with_an_error() {
    let source = source_of(list_only().fallback(async || StatusCode::BAD_GATEWAY)).await;
    let apple = cik("320193");

    let expected_result = Err(failed_read_of_apple(
        "HTTP status server error (502 Bad Gateway)",
    ));

    let result = source.company(&apple).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_read_the_company_when_the_list_cannot_be_read() {
    let broken_list = Router::new()
        .route(
            "/data/companies.json",
            get(async || StatusCode::BAD_GATEWAY),
        )
        .route("/data/companies/0000320193.json", get(async || APPLE));
    let source = source_of(broken_list).await;
    let apple = cik("320193");

    let expected_result = Ok("Apple Inc.".to_owned());

    let result = source
        .company(&apple)
        .await
        .map(|file| file.company.name.clone());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_fail_when_the_server_has_neither_the_file_nor_the_list() {
    let source = source_of(Router::new()).await;
    let apple = cik("320193");

    let expected_result = Err(CompanyDataError::FailedCompanyDataRead {
        file: "companies.json".to_owned(),
        reason: "the server has no such file".to_owned(),
    });

    let result = source.company(&apple).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_fail_without_the_address_when_no_server_listens() {
    let address = {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("Given port 0, the system should always give a free port");
        listener
            .local_addr()
            .expect("Given a bound listener, its address should be known")
    };
    let source = HttpCompanyDataSource::new(local_client(), &format!("http://{address}"));

    let expected_result = Err(CompanyDataError::FailedCompanyDataRead {
        file: "companies.json".to_owned(),
        reason: "no connection to the server".to_owned(),
    });

    let result = source.companies().await;

    assert_eq!(result, expected_result);
}

/// Paused time skips the wait, so the test does not take the 10 seconds of the time limit.
#[tokio::test(start_paused = true)]
async fn should_fail_when_the_server_does_not_answer_in_time() {
    let silent = Router::new().fallback(std::future::pending::<StatusCode>);
    let source = source_of(silent).await;

    let expected_result = Err(CompanyDataError::FailedCompanyDataRead {
        file: "companies.json".to_owned(),
        reason: "the server did not answer in time".to_owned(),
    });

    let result = source.companies().await;

    assert_eq!(result, expected_result);
}

/// A server that counts the requests for the file of Apple, and gives each one `answer`.
fn counting_server(answer: (StatusCode, &'static str)) -> (Router, Arc<AtomicUsize>) {
    let requests = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&requests);
    let router = list_only().fallback(async move || {
        counter.fetch_add(1, Ordering::SeqCst);
        answer
    });
    (router, requests)
}

#[tokio::test]
async fn should_send_one_request_when_a_company_is_read_twice() {
    let (router, requests) = counting_server((StatusCode::OK, APPLE));
    let source = source_of(router).await;
    let apple = cik("320193");

    let expected_result = 1;

    let _ = source.company(&apple).await;
    let _ = source.company(&apple).await;
    let result = requests.load(Ordering::SeqCst);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_send_one_request_when_two_callers_read_a_company_at_the_same_time() {
    let (router, requests) = counting_server((StatusCode::OK, APPLE));
    let source = source_of(router).await;
    let apple = cik("320193");

    let expected_result = 1;

    let _ = tokio::join!(source.company(&apple), source.company(&apple));
    let result = requests.load(Ordering::SeqCst);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_send_a_second_request_when_the_first_read_failed() {
    let (router, requests) = counting_server((StatusCode::BAD_GATEWAY, ""));
    let source = source_of(router).await;
    let apple = cik("320193");

    let expected_result = 2;

    let _ = source.company(&apple).await;
    let _ = source.company(&apple).await;
    let result = requests.load(Ordering::SeqCst);

    assert_eq!(result, expected_result);
}
