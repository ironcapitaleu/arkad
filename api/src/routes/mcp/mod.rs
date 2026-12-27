//! # MCP
//!
//! Provides the route `/mcp`, through which an AI client reads our figures over the Model Context
//! Protocol (MCP).
//!
//! ## Modules
//!
//! - [`call_count`]: The [`count_tool_calls`] middleware, which counts tool calls toward the quota.
//! - [`mod@find_company`]: The search of a company by name, ticker, or CIK.
//! - [`tool_error`]: The [`ToolError`] that a client reads in the answer of a tool.

use std::sync::Arc;

use axum::Router;
use axum::extract::FromRef;
use axum::middleware::{from_fn, from_fn_with_state};
use axum::routing::{any, any_service};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use serde::Serialize;
use serde_json::json;

use crate::error::ApiError;
use crate::middleware::authentication::{check_access, require_api_key};
use crate::middleware::log_failure;
use crate::routes::AppState;
use crate::traits::company_data_source::{CompanyDataError, CompanyDataSource};

pub mod call_count;
pub mod find_company;
pub mod tool_error;

pub use call_count::count_tool_calls;
pub use find_company::{FindCompanyAnswer, FindCompanyInput, find_company};
pub use tool_error::ToolError;

/// The path of the MCP server.
pub const MCP_PATH: &str = "/mcp";

/// What a client learns about the server when it connects.
const INSTRUCTIONS: &str = "Figures of companies that file with the SEC, taken from their filings. \
    Call find_company first to get the CIK of a company. \
    The tools give figures only, no advice and no rating.";

/// Builds the route [`MCP_PATH`]. Each request passes the check of the API key and the plan, then
/// the count of the tool calls, before a tool runs.
///
/// Without an [`McpServer`] in the state, a request that passes both gets
/// [`ApiError::NotImplemented`].
pub(super) fn router(state: &AppState) -> Router<AppState> {
    let route = Option::<McpServer>::from_ref(state).map_or_else(
        || any(async || ApiError::NotImplemented),
        |server| any_service(service(server)),
    );
    Router::new()
        .route(MCP_PATH, route)
        .route_layer(from_fn_with_state(state.clone(), count_tool_calls))
        .route_layer(from_fn_with_state(state.clone(), check_access))
        .route_layer(from_fn(require_api_key))
}

/// Serves `server` without a session, so any instance can answer any request, also after a restart.
///
/// The service refuses a request with an `Origin`, because no web page calls the server. It accepts
/// every `Host`, because a web page that attacks through a false host name sends `Origin` too.
fn service(server: McpServer) -> StreamableHttpService<McpServer, NeverSessionManager> {
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .disable_allowed_hosts()
        .enforce_origin_validation();
    StreamableHttpService::new(move || Ok(server.clone()), Arc::default(), config)
}

/// The tools of the MCP server, on top of a [`CompanyDataSource`].
#[derive(Clone)]
pub struct McpServer {
    source: Arc<dyn CompanyDataSource>,
}

#[tool_router]
impl McpServer {
    /// Creates a server whose tools read from `source`.
    #[must_use]
    pub fn new(source: Arc<dyn CompanyDataSource>) -> Self {
        Self { source }
    }

    #[tool(
        description = "Finds a company by name, ticker, or CIK. Returns the CIK, the name, and the \
            tickers of the 5 best matches at most, the best one first.",
        annotations(read_only_hint = true)
    )]
    async fn find_company(
        &self,
        Parameters(input): Parameters<FindCompanyInput>,
    ) -> CallToolResult {
        let answer = self
            .source
            .companies()
            .await
            .map_err(|error| unavailable_data(&error))
            .and_then(|companies| find_company(&companies, &input.query));
        tool_result(answer)
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "The macro generates a method that awaits nothing"
)]
#[tool_handler]
impl ServerHandler for McpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("arkadic", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}

/// Returns `answer` as JSON, or its error as a text that the client reads.
fn tool_result<T: Serialize>(answer: Result<T, ToolError>) -> CallToolResult {
    match answer {
        Ok(answer) => CallToolResult::structured(json!(answer)),
        Err(error) => CallToolResult::error(vec![ContentBlock::text(error.to_string())]),
    }
}

/// Logs a failed read of the company data, and returns the error that the client gets.
fn unavailable_data(error: &CompanyDataError) -> ToolError {
    log_failure(
        &format!("[FailedToolCall] A tool got no company data, Caused by: {error}"),
        MCP_PATH,
    );
    ToolError::UnavailableData
}
