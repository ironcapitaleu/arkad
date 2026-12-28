//! # Routes
//!
//! Provides the router of the crate, the routes it joins, and the [`AppState`] it gives them.
//!
//! ## Modules
//!
//! - [`health`]: The `GET /health` endpoint that uptime checks call.
//! - [`mcp`]: The route `/mcp`, through which an AI client reads our figures.
//! - [`v1`]: The routes under `/v1` and the spec that describes them.

use std::sync::Arc;

use axum::extract::FromRef;
use axum::http::HeaderValue;
use axum::middleware::from_fn;
use axum::routing::get;
use axum::{Extension, Router};
use utoipa_swagger_ui::SwaggerUi;

use crate::config::{InternalDocs, PlanLimits};
use crate::implementations::CachedRepository;
use crate::middleware::authentication::ApiKeyLookup;
use crate::routes::v1::account::ApiKeys;
use crate::routes::v1::openapi::{OPENAPI_JSON_PATH, SpecJson};
use crate::shared::protected_resource::ProtectedResource;
use crate::traits::account_plan_repository::AccountPlanRepository;
use crate::traits::quota_store::QuotaStore;
use crate::traits::source_usage_store::SourceUsageStore;
use crate::traits::token_verifier::TokenVerifier;
use crate::traits::usage_history::UsageHistory;
use crate::{error, middleware};

pub mod health;
pub mod mcp;
pub mod v1;

pub use mcp::McpServer;

/// The path of the Swagger UI page.
pub const INTERNAL_DOCS_PATH: &str = "/internal/docs";

/// The state that the router gives its handlers, its extractors, and its middleware.
///
/// Each port in the state has its own [`FromRef`] impl, so an extractor or a middleware asks for
/// the port and not for [`AppState`]. A test can then pass a state that holds only the ports it
/// needs.
///
/// The state puts a [`CachedRepository`] in front of the key lookup and of the plan store, so the
/// access check reads each key and each plan from the store once per time to live at most.
#[derive(Clone)]
pub struct AppState {
    token_verifier: Arc<dyn TokenVerifier>,
    plan_limits: Arc<PlanLimits>,
    api_keys: Option<ApiKeys>,
    api_key_lookup: Option<ApiKeyLookup>,
    account_plans: Option<Arc<dyn AccountPlanRepository>>,
    quota_store: Option<Arc<dyn QuotaStore>>,
    source_usage_store: Option<Arc<dyn SourceUsageStore>>,
    usage_history: Option<Arc<dyn UsageHistory>>,
    mcp_server: Option<McpServer>,
    mcp_resource: Option<Arc<ProtectedResource>>,
    website_origin: Option<HeaderValue>,
}

impl AppState {
    /// Creates a new [`AppState`] that checks login tokens with `token_verifier` and reads what
    /// each plan allows from `plan_limits`. It holds no store.
    #[must_use]
    pub fn new(token_verifier: Arc<dyn TokenVerifier>, plan_limits: PlanLimits) -> Self {
        Self {
            token_verifier,
            plan_limits: Arc::new(plan_limits),
            api_keys: None,
            api_key_lookup: None,
            account_plans: None,
            quota_store: None,
            source_usage_store: None,
            usage_history: None,
            mcp_server: None,
            mcp_resource: None,
            website_origin: None,
        }
    }

    /// Returns the state with `api_keys`, the store that the key routes use and that the access
    /// check finds API keys in.
    ///
    /// Without it, the key routes and the usage route answer `501 not_implemented`, and so does the
    /// access check for a well-formed API key.
    #[must_use]
    pub fn with_api_keys(self, api_keys: ApiKeys) -> Self {
        let api_key_lookup = ApiKeyLookup::new(
            Arc::new(CachedRepository::new(api_keys.repository())),
            api_keys.environment(),
        );
        Self {
            api_keys: Some(api_keys),
            api_key_lookup: Some(api_key_lookup),
            ..self
        }
    }

    /// Returns the state with `account_plans`, the store that the access check reads the plan of
    /// an account from.
    ///
    /// Without it, the access check answers `501 not_implemented` for every credential that passes
    /// its check.
    #[must_use]
    pub fn with_account_plans(self, account_plans: Arc<dyn AccountPlanRepository>) -> Self {
        Self {
            account_plans: Some(Arc::new(CachedRepository::new(account_plans))),
            ..self
        }
    }

    /// Returns the state with `quota_store`, the store that counts each call that passes the
    /// access check.
    ///
    /// Without it, the quota step answers `501 not_implemented` for every call that passes the
    /// access check.
    #[must_use]
    pub fn with_quota_store(self, quota_store: Arc<dyn QuotaStore>) -> Self {
        Self {
            quota_store: Some(quota_store),
            ..self
        }
    }

    /// Returns the state with `source_usage_store`, the store that counts each API call for its
    /// source.
    ///
    /// Without it, no call is counted for its source, and the usage route answers
    /// `501 not_implemented`.
    #[must_use]
    pub fn with_source_usage_store(self, source_usage_store: Arc<dyn SourceUsageStore>) -> Self {
        Self {
            source_usage_store: Some(source_usage_store),
            ..self
        }
    }

    /// Returns the state with `usage_history`, the store that lists the calls of an account
    /// for the usage route.
    ///
    /// Without it, the usage route answers `501 not_implemented`.
    #[must_use]
    pub fn with_usage_history(self, usage_history: Arc<dyn UsageHistory>) -> Self {
        Self {
            usage_history: Some(usage_history),
            ..self
        }
    }

    /// Returns the state with `mcp_server`, the tools of `/mcp`.
    ///
    /// Without it, `/mcp` answers `501 not_implemented` for every call that passes the access check
    /// and the quota.
    #[must_use]
    pub fn with_mcp_server(self, mcp_server: McpServer) -> Self {
        Self {
            mcp_server: Some(mcp_server),
            ..self
        }
    }

    /// Returns the state with `mcp_resource`, which turns on the OAuth sign-in of `/mcp`.
    ///
    /// Without it, `/mcp` accepts an API key only, and the router serves no OAuth metadata.
    #[must_use]
    pub fn with_mcp_resource(self, mcp_resource: ProtectedResource) -> Self {
        Self {
            mcp_resource: Some(Arc::new(mcp_resource)),
            ..self
        }
    }

    /// Returns the state with `website_origin`, the origin of our website, such as
    /// `https://arkadic.dev`. A browser lets a page of this origin read the answers of the routes
    /// under `/v1/account`.
    ///
    /// Without it, a browser lets no other origin read them.
    #[must_use]
    pub fn with_website_origin(self, website_origin: HeaderValue) -> Self {
        Self {
            website_origin: Some(website_origin),
            ..self
        }
    }
}

impl FromRef<AppState> for Arc<dyn TokenVerifier> {
    /// Returns the [`TokenVerifier`] of the [`AppState`].
    fn from_ref(state: &AppState) -> Self {
        Arc::clone(&state.token_verifier)
    }
}

impl FromRef<AppState> for Arc<PlanLimits> {
    /// Returns the [`PlanLimits`] of the [`AppState`].
    fn from_ref(state: &AppState) -> Self {
        Self::clone(&state.plan_limits)
    }
}

impl FromRef<AppState> for Option<ApiKeys> {
    /// Returns the [`ApiKeys`] of the [`AppState`], or `None` if it holds none.
    fn from_ref(state: &AppState) -> Self {
        state.api_keys.clone()
    }
}

impl FromRef<AppState> for Option<ApiKeyLookup> {
    /// Returns the cached [`ApiKeyLookup`] of the [`AppState`], or `None` if it holds no
    /// [`ApiKeys`].
    fn from_ref(state: &AppState) -> Self {
        state.api_key_lookup.clone()
    }
}

impl FromRef<AppState> for Option<Arc<dyn AccountPlanRepository>> {
    /// Returns the cached [`AccountPlanRepository`] of the [`AppState`], or `None` if it holds
    /// none.
    fn from_ref(state: &AppState) -> Self {
        state.account_plans.clone()
    }
}

impl FromRef<AppState> for Option<Arc<dyn QuotaStore>> {
    /// Returns the [`QuotaStore`] of the [`AppState`], or `None` if it holds none.
    fn from_ref(state: &AppState) -> Self {
        state.quota_store.clone()
    }
}

impl FromRef<AppState> for Option<Arc<dyn SourceUsageStore>> {
    /// Returns the [`SourceUsageStore`] of the [`AppState`], or `None` if it holds none.
    fn from_ref(state: &AppState) -> Self {
        state.source_usage_store.clone()
    }
}

impl FromRef<AppState> for Option<Arc<dyn UsageHistory>> {
    /// Returns the [`UsageHistory`] of the [`AppState`], or `None` if it holds none.
    fn from_ref(state: &AppState) -> Self {
        state.usage_history.clone()
    }
}

impl FromRef<AppState> for Option<McpServer> {
    /// Returns the [`McpServer`] of the [`AppState`], or `None` if it holds none.
    fn from_ref(state: &AppState) -> Self {
        state.mcp_server.clone()
    }
}

impl FromRef<AppState> for Option<Arc<ProtectedResource>> {
    /// Returns the [`ProtectedResource`] of `/mcp`, or `None` if the [`AppState`] holds none.
    fn from_ref(state: &AppState) -> Self {
        state.mcp_resource.clone()
    }
}

/// Builds the router with `GET /health`, `/mcp`, and every `/v1` route, and gives the routes `state`.
///
/// The router answers a path that no route matches with a `404` problem body. If
/// `internal_docs` is [`InternalDocs::Enabled`], it serves the Swagger UI at
/// [`INTERNAL_DOCS_PATH`].
pub fn router(internal_docs: InternalDocs, state: AppState) -> Router {
    let (v1, spec) = v1::router(&state).split_for_parts();
    let v1 = v1.layer(Extension(SpecJson::new(&spec)));
    let router = Router::new()
        .route("/health", get(health::health))
        .merge(mcp::router(&state))
        .merge(v1);
    let router = match internal_docs {
        InternalDocs::Enabled => router.merge(
            SwaggerUi::new(INTERNAL_DOCS_PATH)
                .config(utoipa_swagger_ui::Config::new([OPENAPI_JSON_PATH])),
        ),
        InternalDocs::Disabled => router,
    };
    router
        .fallback(error::not_found)
        .layer(from_fn(middleware::problem::render_problem))
        .layer(from_fn(middleware::request_id::assign_request_id))
        .with_state(state)
}
