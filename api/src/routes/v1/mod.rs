//! # V1
//!
//! Provides the routes under `/v1` and the spec that describes them.
//!
//! Every route registers through [`OpenApiRouter`] and the `routes!` macro. The macro adds the
//! route to the router and to the spec in one step, so the two list the same routes.
//!
//! The routes under `/v1/account` run four middleware before their handlers: [`website_access`]
//! first, then [`require_login_token`], then [`check_access`], then [`enforce_quota`].
//!
//! ## Modules
//!
//! - [`account`]: The routes under `/v1/account`, which manage the account of the caller.
//! - [`companies`]: The routes under `/v1/companies`, which answer `501` until their data is
//!   live.
//! - [`concepts`]: `GET /v1/concepts`, the list of canonical concepts.
//! - [`openapi`]: `GET /v1/openapi.json`, the spec.
//! - [`rate_limit_headers`]: Declares in the spec the headers that the quota step sets.

use axum::extract::FromRef;
use axum::middleware::{from_fn, from_fn_with_state};
use utoipa::{Modify, OpenApi};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::error::Problem;
use crate::middleware::authentication::{check_access, require_login_token};
use crate::middleware::quota::enforce_quota;
use crate::middleware::website_access::website_access;
use crate::routes::AppState;
use crate::routes::v1::rate_limit_headers::RateLimitHeaders;

pub mod account;
pub mod companies;
pub mod concepts;
pub mod openapi;
pub mod rate_limit_headers;

/// The path prefix of every route in this module.
pub const V1_PREFIX: &str = "/v1";

/// The parts of the spec that no route adds: the `info` object and the [`Problem`]
/// schema.
#[derive(OpenApi)]
#[openapi(components(schemas(Problem)))]
pub struct V1Spec;

/// Builds the router of every `/v1` route together with its spec.
///
/// The account routes check the credential and count the call with the ports of `state`. A browser
/// lets a page of our website read their answers.
#[must_use]
pub fn router(state: &AppState) -> OpenApiRouter<AppState> {
    build(|account| {
        account
            .route_layer(from_fn_with_state(state.clone(), enforce_quota))
            .route_layer(from_fn_with_state(state.clone(), check_access))
            .route_layer(from_fn(require_login_token))
            .layer(website_access(FromRef::from_ref(state)))
    })
}

/// Returns the spec of every `/v1` route.
#[must_use]
pub fn spec() -> utoipa::openapi::OpenApi {
    build(|account| account).into_openapi()
}

/// Builds every `/v1` route. `guard_account` adds the middleware of the routes under
/// `/v1/account`, which the spec does not need.
fn build(
    guard_account: impl FnOnce(OpenApiRouter<AppState>) -> OpenApiRouter<AppState>,
) -> OpenApiRouter<AppState> {
    let mut account = OpenApiRouter::new()
        .routes(routes!(
            account::api_keys::create_api_key,
            account::api_keys::list_api_keys
        ))
        .routes(routes!(account::api_keys::revoke_api_key));
    RateLimitHeaders.modify(account.get_openapi_mut());
    let routes = OpenApiRouter::new()
        .merge(guard_account(account))
        .routes(routes!(companies::company::list_companies))
        .routes(routes!(companies::company::get_company))
        .routes(routes!(companies::facts::list_facts))
        .routes(routes!(companies::filings::list_filings))
        .routes(routes!(concepts::list_concepts))
        .routes(routes!(openapi::openapi_json));
    OpenApiRouter::with_openapi(V1Spec::openapi()).nest(V1_PREFIX, routes)
}
