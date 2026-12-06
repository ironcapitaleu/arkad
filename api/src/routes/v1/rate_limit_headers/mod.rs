//! # Rate-Limit Headers
//!
//! Provides [`RateLimitHeaders`], which declares in the spec the headers that the quota step sets.

use utoipa::Modify;
use utoipa::openapi::header::HeaderBuilder;
use utoipa::openapi::schema::{KnownFormat, Object, ObjectBuilder, SchemaFormat, Type};
use utoipa::openapi::{OpenApi, RefOr};

/// The statuses that the access check answers before the quota step counts the call. Their
/// responses carry no rate-limit header.
const STATUSES_BEFORE_THE_COUNT: [&str; 2] = ["401", "403"];

/// Declares `RateLimit-Policy` and `RateLimit` on each response that the quota step counts, and
/// `Retry-After` on each `429`.
///
/// The router runs it on the spec of the routes that run the quota step, before it merges them
/// with the other routes. So the spec and the router name the same routes. The declarations live
/// here once, so every route shows the same headers. A `500` or a `501`
/// of the access check or of the quota step carries no header, so the spec marks none as
/// required.
pub struct RateLimitHeaders;

impl Modify for RateLimitHeaders {
    fn modify(&self, openapi: &mut OpenApi) {
        for item in openapi.paths.paths.values_mut() {
            let operations = [
                &mut item.get,
                &mut item.post,
                &mut item.put,
                &mut item.patch,
                &mut item.delete,
            ];
            let responses = operations
                .into_iter()
                .flatten()
                .flat_map(|operation| operation.responses.responses.iter_mut())
                .filter(|(status, _)| !STATUSES_BEFORE_THE_COUNT.contains(&status.as_str()));
            for (status, response) in responses {
                let RefOr::T(response) = response else {
                    continue;
                };
                response.headers.insert(
                    "RateLimit-Policy".to_owned(),
                    string_header(
                        "The daily and the per-minute limit, such as `\"day\";q=1000;w=86400, \"minute\";q=60;w=60`",
                    ),
                );
                response.headers.insert(
                    "RateLimit".to_owned(),
                    string_header(
                        "The calls left and the seconds until each window resets, such as `\"day\";r=876;t=40213, \"minute\";r=57;t=21`",
                    ),
                );
                if status == "429" {
                    response.headers.insert(
                        "Retry-After".to_owned(),
                        RefOr::T(
                            HeaderBuilder::new()
                                .schema(Some(
                                    ObjectBuilder::new()
                                        .schema_type(Type::Integer)
                                        .format(Some(SchemaFormat::KnownFormat(KnownFormat::Int32)))
                                        .minimum(Some(0)),
                                ))
                                .description(Some(
                                    "The seconds until the window that rejected the call resets",
                                ))
                                .build(),
                        ),
                    );
                }
            }
        }
    }
}

/// Returns a header of the type string with `description`.
fn string_header(description: &str) -> RefOr<utoipa::openapi::header::Header> {
    RefOr::T(
        HeaderBuilder::new()
            .schema(Some(Object::with_type(Type::String)))
            .description(Some(description))
            .build(),
    )
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use utoipa::openapi::HttpMethod;

    use super::*;
    use crate::routes::v1::spec;

    /// Returns the header names of the response `status` of `method` on `path`.
    fn header_names(path: &str, method: &HttpMethod, status: &str) -> Vec<String> {
        let spec = spec();
        let item = spec
            .paths
            .paths
            .get(path)
            .expect("Given a path of the router, the spec should always hold it");
        let operation = match method {
            HttpMethod::Get => &item.get,
            HttpMethod::Post => &item.post,
            HttpMethod::Delete => &item.delete,
            _ => unreachable!("The tests read only GET, POST, and DELETE"),
        }
        .as_ref()
        .expect("Given a method of the route, the spec should always hold it");
        let response = operation
            .responses
            .responses
            .get(status)
            .expect("Given a status that the route declares, the spec should always hold it");
        match response {
            RefOr::T(response) => response.headers.keys().cloned().collect(),
            RefOr::Ref(_) => Vec::new(),
        }
    }

    #[test]
    fn should_declare_both_rate_limit_headers_for_a_counted_response() {
        let path = "/v1/account/api-keys";

        let expected_result = vec!["RateLimit".to_owned(), "RateLimit-Policy".to_owned()];

        let result = header_names(path, &HttpMethod::Get, "200");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_declare_retry_after_for_a_429() {
        let path = "/v1/account/api-keys";

        let expected_result = vec![
            "RateLimit".to_owned(),
            "RateLimit-Policy".to_owned(),
            "Retry-After".to_owned(),
        ];

        let result = header_names(path, &HttpMethod::Post, "429");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_declare_no_header_for_a_401_of_the_access_check() {
        let path = "/v1/account/api-keys";

        let expected_result: Vec<String> = Vec::new();

        let result = header_names(path, &HttpMethod::Get, "401");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_declare_no_header_for_a_route_without_the_quota_step() {
        let path = "/v1/concepts";

        let expected_result: Vec<String> = Vec::new();

        let result = header_names(path, &HttpMethod::Get, "200");

        assert_eq!(result, expected_result);
    }
}
