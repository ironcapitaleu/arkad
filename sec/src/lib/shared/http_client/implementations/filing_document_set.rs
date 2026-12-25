//! # Filing Document Set Execution
//!
//! Implements [`HasResponse`] and [`Executes`] for the [`FilingDocumentSet`] kind. A request of
//! this kind fetches the XBRL instance, and then the label file and the calculation file if the
//! filing has them.

use async_trait::async_trait;

use crate::shared::filing_documents::FilingDocumentResponses;
use crate::shared::filing_ref::FilingRef;
use crate::shared::http_client::implementations::sec_client::error::FailedSecRequest;
use crate::shared::http_client::{Executes, HasResponse, SecClient};
use crate::shared::request::implementations::sec_request::{FilingDocumentSet, SecRequest};
use crate::shared::response::implementations::sec_response::{SecResponse, XmlBody};

impl HasResponse for FilingDocumentSet {
    type Response = FilingDocumentResponses;
}

/// Fetches the instance, the label file, and the calculation file, in this order. A failed call for the
/// instance or the label file ends the request.
/// Each file goes through [`SecClient::execute_sec_request`], so it takes one rate-limiter turn.
#[async_trait]
impl<C> Executes<FilingDocumentSet> for C
where
    C: SecClient<Response<XmlBody> = SecResponse<XmlBody>, Error = FailedSecRequest>,
{
    /// Requests the instance, then the label file and the calculation file if the request names them. A
    /// calculation file that the SEC answers with a 404 or with no XML gives no response, because the
    /// other files are complete without it.
    ///
    /// # Errors
    ///
    /// Returns a [`FailedSecRequest`] with
    /// [`ErrorReason::FailedFilingDocument`](crate::shared::http_client::implementations::sec_client::error::ErrorReason::FailedFilingDocument)
    /// that names the file whose request failed. Every other failure of the calculation file is
    /// an error too, so that a later run can fetch the whole filing again.
    async fn execute(
        &self,
        request: SecRequest<FilingDocumentSet>,
    ) -> Result<FilingDocumentResponses, FailedSecRequest> {
        let filing = request.input().filing();
        let documents = request.input().documents();
        let instance = fetch_document(self, filing, documents.instance()).await?;
        let labels = match documents.label_file() {
            Some(label_file) => Some(fetch_document(self, filing, label_file).await?),
            None => None,
        };
        let calculations = match documents.calculation_file() {
            Some(calculation_file) => match fetch_document(self, filing, calculation_file).await {
                Ok(response) => Some(response),
                Err(error) if error.is_not_found() || error.has_invalid_content_type() => None,
                Err(error) => return Err(error),
            },
            None => None,
        };
        Ok(FilingDocumentResponses::new(instance, labels).with_calculations(calculations))
    }
}

/// Fetches the file `file_name` of `filing` as one
/// [`FilingDocument`](crate::shared::request::implementations::sec_request::FilingDocument)
/// request.
///
/// # Errors
///
/// Returns a [`FailedSecRequest`] that names `file_name` if the request fails.
async fn fetch_document<C>(
    client: &C,
    filing: &FilingRef,
    file_name: &str,
) -> Result<SecResponse<XmlBody>, FailedSecRequest>
where
    C: SecClient<Response<XmlBody> = SecResponse<XmlBody>, Error = FailedSecRequest>,
{
    let request = SecRequest::builder()
        .filing_document()
        .filing_ref(filing.clone())
        .file_name(file_name)
        .build();
    client
        .execute_sec_request(request)
        .await
        .map_err(|error| error.for_file(file_name))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use jiff::civil::date;
    use pretty_assertions::assert_eq;

    use crate::implementations::states::extract::execute_sec_request::ExecuteSecRequest;
    use crate::implementations::states::extract::prepare_sec_request::PrepareSecRequest;
    use crate::shared::accession_number::AccessionNumber;
    use crate::shared::cik::Cik;
    use crate::shared::filing_documents::FilingDocuments;
    use crate::shared::filing_ref::FilingRef;
    use crate::shared::form::{Form, ParsedForm};
    use crate::shared::http_client::Executes;
    use crate::shared::http_client::RetryPolicy;
    use crate::shared::http_client::implementations::sec_client::SecClient;
    use crate::shared::http_client::implementations::sec_client::error::FailedSecRequest;
    use crate::shared::request::implementations::sec_request::{FilingDocumentSet, SecRequest};
    use crate::shared::response::SecResponse as SecResponseTrait;
    use crate::shared::response::implementations::sec_response::error::{
        ErrorReason, InvalidSecResponse,
    };
    use crate::shared::status_code::StatusCode;
    use crate::tests::fixtures::sample_http_client::sample_sec_client::always_responding::AlwaysRespondingSecClient;
    use crate::tests::fixtures::sample_http_client::sample_sec_client::routing::RoutingSecClient;
    use crate::tests::fixtures::sample_rate_limiter::counting::CountingRateLimiter;
    use crate::traits::state_machine::state::State;

    const INSTANCE: &str = "alco-20260908_htm.xml";
    const LABEL_FILE: &str = "alco-20260908_lab.xml";
    const INSTANCE_URL: &str =
        "https://www.sec.gov/Archives/edgar/data/3545/000000354526000047/alco-20260908_htm.xml";
    const LABEL_FILE_URL: &str =
        "https://www.sec.gov/Archives/edgar/data/3545/000000354526000047/alco-20260908_lab.xml";
    const CALCULATION_FILE: &str = "alco-20260908_cal.xml";
    const CALCULATION_FILE_URL: &str =
        "https://www.sec.gov/Archives/edgar/data/3545/000000354526000047/alco-20260908_cal.xml";
    const CALCULATION_FILE_BODY: &[u8] = b"<link:linkbase>calculations</link:linkbase>";
    const INSTANCE_BODY: &[u8] = b"<xbrl>instance</xbrl>";
    const LABEL_FILE_BODY: &[u8] = b"<link:linkbase>labels</link:linkbase>";

    fn document_set_request(label_file: Option<&str>) -> SecRequest<FilingDocumentSet> {
        let filing = FilingRef::new(
            Cik::new("3545").expect("Given a hardcoded valid CIK, parsing should always succeed"),
            AccessionNumber::new("0000003545-26-000047").expect(
                "Given a hardcoded accession number of the right shape, creation should always succeed",
            ),
            ParsedForm::new(Form::TenQ, false),
            date(2026, 9, 9),
        );
        let documents = FilingDocuments::new(INSTANCE, label_file.map(str::to_string));
        SecRequest::builder()
            .filing_documents()
            .filing_ref(filing)
            .documents(documents)
            .build()
    }

    fn client_with_both_files() -> RoutingSecClient {
        RoutingSecClient::new()
            .route(INSTANCE_URL, 200, "text/xml", INSTANCE_BODY)
            .route(LABEL_FILE_URL, 200, "text/xml", LABEL_FILE_BODY)
    }

    #[tokio::test]
    async fn should_send_only_the_label_file_again_when_the_label_file_gets_a_503_once() {
        let no_wait_policy = RetryPolicy {
            first_wait: Duration::ZERO,
            max_wait: Duration::ZERO,
            ..RetryPolicy::default()
        };
        let client = RoutingSecClient::new()
            .route(INSTANCE_URL, 200, "text/xml", INSTANCE_BODY)
            .route_sequence(
                LABEL_FILE_URL,
                &[(503, "text/html", b""), (200, "text/xml", LABEL_FILE_BODY)],
            )
            .with_retry_policy(no_wait_policy);
        let request = document_set_request(Some(LABEL_FILE));

        let expected_result = BTreeMap::from([
            (INSTANCE_URL.to_string(), 1),
            (LABEL_FILE_URL.to_string(), 2),
        ]);

        let _ = client.execute(request).await;
        let result = client.inner.request_counts.per_key();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_instance_body_when_the_filing_has_both_files() {
        let client = client_with_both_files();
        let request = document_set_request(Some(LABEL_FILE));

        let expected_result = INSTANCE_BODY.to_vec();

        let result = client
            .execute(request)
            .await
            .expect("Given both files served as text/xml, the request should always succeed")
            .instance()
            .body()
            .to_vec();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_label_file_body_when_the_filing_has_both_files() {
        let client = client_with_both_files();
        let request = document_set_request(Some(LABEL_FILE));

        let expected_result = Some(LABEL_FILE_BODY.to_vec());

        let result = client
            .execute(request)
            .await
            .expect("Given both files served as text/xml, the request should always succeed")
            .labels()
            .map(|labels| labels.body().to_vec());

        assert_eq!(result, expected_result);
    }

    /// Returns a request for the instance and the calculation file.
    fn calculation_file_request() -> SecRequest<FilingDocumentSet> {
        let request = document_set_request(None);
        let documents = FilingDocuments::new(INSTANCE, None)
            .with_calculation_file(Some(CALCULATION_FILE.to_string()));
        SecRequest::builder()
            .filing_documents()
            .filing_ref(request.input().filing().clone())
            .documents(documents)
            .build()
    }

    #[tokio::test]
    async fn should_return_the_calculation_file_body_when_the_request_names_one() {
        let client = client_with_both_files().route(
            CALCULATION_FILE_URL,
            200,
            "text/xml",
            CALCULATION_FILE_BODY,
        );
        let request = calculation_file_request();

        let expected_result = Some(CALCULATION_FILE_BODY.to_vec());

        let result = client
            .execute(request)
            .await
            .expect("Given both files served as text/xml, the request should always succeed")
            .calculations()
            .map(|calculations| calculations.body().to_vec());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_filing_document_naming_the_calculation_file_when_the_sec_is_unavailable()
     {
        let client = client_with_both_files().route(CALCULATION_FILE_URL, 503, "text/html", b"");
        let request = calculation_file_request();

        let expected_result = Some(
            FailedSecRequest::from(InvalidSecResponse::new(ErrorReason::InvalidStatusCode {
                status_code: StatusCode::ServiceUnavailable,
            }))
            .for_file(CALCULATION_FILE),
        );

        let result = client.execute(request).await.err();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_filing_document_naming_the_calculation_file_when_the_sec_refuses_it()
     {
        let client = client_with_both_files().route(CALCULATION_FILE_URL, 403, "text/html", b"");
        let request = calculation_file_request();

        let expected_result = Some(
            FailedSecRequest::from(InvalidSecResponse::new(ErrorReason::InvalidStatusCode {
                status_code: StatusCode::Forbidden,
            }))
            .for_file(CALCULATION_FILE),
        );

        let result = client.execute(request).await.err();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_filing_document_naming_the_calculation_file_when_the_sec_answers_500()
     {
        let client = client_with_both_files().route(CALCULATION_FILE_URL, 500, "text/html", b"");
        let request = calculation_file_request();

        let expected_result = Some(
            FailedSecRequest::from(InvalidSecResponse::new(ErrorReason::InvalidStatusCode {
                status_code: StatusCode::InternalServerError,
            }))
            .for_file(CALCULATION_FILE),
        );

        let result = client.execute(request).await.err();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_no_calculation_response_when_the_calculation_file_is_not_found() {
        let client = client_with_both_files();
        let request = calculation_file_request();

        let expected_result = Ok(None);

        let result = client.execute(request).await.map(|responses| {
            responses
                .calculations()
                .map(|calculations| calculations.body().to_vec())
        });

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_no_calculation_response_when_the_calculation_file_is_not_xml() {
        let client = client_with_both_files().route(CALCULATION_FILE_URL, 200, "text/html", b"");
        let request = calculation_file_request();

        let expected_result = Ok(None);

        let result = client.execute(request).await.map(|responses| {
            responses
                .calculations()
                .map(|calculations| calculations.body().to_vec())
        });

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_no_label_response_when_the_filing_has_no_label_file() {
        let client = client_with_both_files();
        let request = document_set_request(None);

        let expected_result = None;

        let result = client
            .execute(request)
            .await
            .expect("Given the instance served as text/xml, the request should always succeed")
            .labels()
            .map(|labels| labels.body().to_vec());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_filing_document_naming_the_instance_when_the_instance_is_not_found()
     {
        let client =
            RoutingSecClient::new().route(LABEL_FILE_URL, 200, "text/xml", LABEL_FILE_BODY);
        let request = document_set_request(Some(LABEL_FILE));

        let expected_result = Some(
            FailedSecRequest::from(InvalidSecResponse::new(ErrorReason::InvalidStatusCode {
                status_code: StatusCode::NotFound,
            }))
            .for_file(INSTANCE),
        );

        let result = client.execute(request).await.err();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_filing_document_naming_the_label_file_when_the_label_file_is_not_found()
     {
        let client = RoutingSecClient::new().route(INSTANCE_URL, 200, "text/xml", INSTANCE_BODY);
        let request = document_set_request(Some(LABEL_FILE));

        let expected_result = Some(
            FailedSecRequest::from(InvalidSecResponse::new(ErrorReason::InvalidStatusCode {
                status_code: StatusCode::NotFound,
            }))
            .for_file(LABEL_FILE),
        );

        let result = client.execute(request).await.err();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_skip_the_label_call_when_the_instance_call_fails() {
        let client = AlwaysRespondingSecClient::new(404, vec![], Vec::new())
            .with_rate_limiter(CountingRateLimiter::default());
        let request = document_set_request(Some(LABEL_FILE));

        let expected_result = 1;

        let _ = client.execute(request).await;
        let result = client.rate_limiter.turns.load(Ordering::SeqCst);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_wait_on_the_rate_limiter_once_for_each_file_when_the_filing_has_both_files() {
        let client = AlwaysRespondingSecClient::new(
            200,
            vec![("content-type", "text/xml".to_string())],
            INSTANCE_BODY.to_vec(),
        )
        .with_rate_limiter(CountingRateLimiter::default());
        let request = document_set_request(Some(LABEL_FILE));

        let expected_result = 2;

        let _ = client.execute(request).await;
        let result = client.rate_limiter.turns.load(Ordering::SeqCst);

        assert_eq!(result, expected_result);
    }

    const fn implements_state<S: State>() {}

    #[test]
    const fn should_implement_state_for_prepare_sec_request_of_filing_document_set() {
        implements_state::<PrepareSecRequest<FilingDocumentSet>>();
    }

    #[test]
    const fn should_implement_state_for_execute_sec_request_of_filing_document_set() {
        implements_state::<ExecuteSecRequest<FilingDocumentSet, SecClient>>();
    }
}
