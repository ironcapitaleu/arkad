//! # Call Count
//!
//! Provides [`count_tool_calls`], the middleware that decides which messages to `/mcp` count toward
//! the quota, and how much each one counts.

use std::num::NonZeroU32;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::Response;
use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::config::PlanLimits;
use crate::error::ApiError;
use crate::middleware::quota::{CALL_WEIGHT, CallWeight, enforce_quota};
use crate::traits::quota_store::QuotaStore;
use crate::traits::source_usage_store::SourceUsageStore;

use super::bulk_financials::MAX_COMPANIES;

/// The most bytes that the body of a message can have: 64 KB. A tool call has less than 1 KB.
pub const MAX_BODY_BYTES: usize = 64 * 1024;

/// The methods that a client calls on its own to connect and to learn the tools.
const FREE_METHODS: [&str; 4] = ["initialize", "ping", "server/discover", "tools/list"];

/// The tool that takes a list of companies.
const BULK_TOOL: &str = "get_financials";

/// The start of the method of every notification.
const NOTIFICATION_PREFIX: &str = "notifications/";

/// Counts a message with [`enforce_quota`], unless it is one that a client sends on its own.
///
/// The free messages are `initialize`, `ping`, `server/discover`, `tools/list`, and the
/// notifications. Every other message counts, including one whose body is not a single message, so
/// a new method is never free by accident.
///
/// A message counts once, or once for each company in the input `companies` of
/// `get_financials`. The [`CallWeight`] of the request tells the tool how many companies the quota counted.
///
/// Only a `POST` holds a message. A request with another HTTP method goes on without a count.
///
/// # Errors
///
/// Returns [`ApiError::InvalidParameter`] if the body cannot be read or has more than
/// [`MAX_BODY_BYTES`]. Returns the errors of [`enforce_quota`] for a message that counts.
pub async fn count_tool_calls(
    quota_store: State<Option<Arc<dyn QuotaStore>>>,
    source_usage_store: State<Option<Arc<dyn SourceUsageStore>>>,
    plan_limits: State<Arc<PlanLimits>>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    if request.method() != Method::POST {
        return Ok(next.run(request).await);
    }
    let (parts, body) = request.into_parts();
    let body = to_bytes(body, MAX_BODY_BYTES)
        .await
        .map_err(|_| ApiError::InvalidParameter {
            parameter: "body",
            reason: "The body cannot be read, or it has more than 64 KB.",
        })?;
    let is_free = is_free(&body);
    let weight = weight(&body);
    let mut request = Request::from_parts(parts, Body::from(body));
    request.extensions_mut().insert(weight);
    if is_free {
        Ok(next.run(request).await)
    } else {
        enforce_quota(quota_store, source_usage_store, plan_limits, request, next).await
    }
}

/// Returns `true` if `body` is one message with a free method.
fn is_free(body: &[u8]) -> bool {
    /// The part of a message that names what it asks for.
    #[derive(Deserialize)]
    struct Message {
        method: String,
    }
    serde_json::from_slice(body).is_ok_and(|Message { method }| {
        FREE_METHODS.contains(&method.as_str()) || method.starts_with(NOTIFICATION_PREFIX)
    })
}

/// Returns the number of entries in the input `companies` of a call of `get_financials`, [`MAX_COMPANIES`] at most.
///
/// Returns [`CALL_WEIGHT`] for every other message. If a call of `get_financials` names a key twice,
/// the tool refuses a list with more than one company.
fn weight(body: &[u8]) -> CallWeight {
    #[derive(Deserialize)]
    struct Message {
        params: Params,
    }
    #[derive(Deserialize)]
    struct Params {
        name: String,
        arguments: Arguments,
    }
    #[derive(Deserialize)]
    struct Arguments {
        companies: Vec<IgnoredAny>,
    }
    let companies = match serde_json::from_slice(body) {
        Ok(Message { params }) if params.name == BULK_TOOL => {
            params.arguments.companies.len().min(MAX_COMPANIES)
        }
        _ => 0,
    };
    let weight = u32::try_from(companies).ok().and_then(NonZeroU32::new);
    CallWeight(weight.unwrap_or(CALL_WEIGHT))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_be_free_for_the_list_of_tools() {
        let body = br#"{ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }"#;

        let expected_result = true;

        let result = is_free(body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_be_free_for_a_notification() {
        let body = br#"{ "jsonrpc": "2.0", "method": "notifications/initialized" }"#;

        let expected_result = true;

        let result = is_free(body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_for_a_tool_call() {
        let body = br#"{ "jsonrpc": "2.0", "id": 1, "method": "tools/call" }"#;

        let expected_result = false;

        let result = is_free(body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_when_a_second_method_follows_a_free_one() {
        let body = br#"{ "method": "ping", "method": "tools/call" }"#;

        let expected_result = false;

        let result = is_free(body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_for_a_batch_of_messages() {
        let body = br#"[{ "jsonrpc": "2.0", "id": 1, "method": "ping" }]"#;

        let expected_result = false;

        let result = is_free(body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_weigh_one_call_per_company_when_the_call_has_a_list() {
        let body = br#"{ "params": { "name": "get_financials", "arguments": { "companies": ["A", "B", "C"] } } }"#;

        let expected_result = 3;

        let result = weight(body).0.get();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_weigh_ten_calls_when_the_list_is_longer_than_the_limit() {
        let body = br#"{ "params": { "name": "get_financials", "arguments": { "companies": [1,2,3,4,5,6,7,8,9,10,11] } } }"#;

        let expected_result = 10;

        let result = weight(body).0.get();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_weigh_one_call_when_another_tool_gets_a_list() {
        let body =
            br#"{ "params": { "name": "get_segments", "arguments": { "companies": ["A", "B"] } } }"#;

        let expected_result = 1;

        let result = weight(body).0.get();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_weigh_one_call_when_the_call_names_a_single_company() {
        let body =
            br#"{ "params": { "name": "get_financials", "arguments": { "company": "A" } } }"#;

        let expected_result = 1;

        let result = weight(body).0.get();

        assert_eq!(result, expected_result);
    }
}
