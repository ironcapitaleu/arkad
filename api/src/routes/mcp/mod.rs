//! # MCP
//!
//! Provides the route `/mcp`, through which an AI client reads our figures over the Model Context
//! Protocol (MCP).
//!
//! ## Modules
//!
//! - [`answer_header`]: The [`AnswerHeader`] of each answer with figures of a company.
//! - [`bulk_financials`]: The [`BulkFinancials`] of a call for a list of companies.
//! - [`call_count`]: The [`count_tool_calls`] middleware, which counts tool calls toward the quota.
//! - [`mod@find_company`]: The search of a company by name, ticker, or CIK.
//! - [`mod@get_financials`]: The lines of the statements and the metrics of one company.
//! - [`mod@get_segments`]: The figures of the segments of one company.
//! - [`searched_identifier`]: The [`SearchedIdentifier`] that a text of a call has the form of.
//! - [`tool_error`]: The [`ToolError`] that a client reads in the answer of a tool.

use std::sync::Arc;

use axum::extract::FromRef;
use axum::http::request::Parts;
use axum::middleware::from_fn_with_state;
use axum::routing::{any, any_service, get};
use axum::{Json, Router};
use rmcp::handler::server::common::Extension;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use serde::Serialize;
use serde_json::json;

use crate::error::ApiError;
use crate::middleware::authentication::{
    AuthenticatedAccount, check_access, require_mcp_credential,
};
use crate::middleware::log_failure;
use crate::middleware::quota::{CALL_WEIGHT, CallWeight};
use crate::routes::AppState;
use crate::shared::cik::Cik;
use crate::shared::company_file::CompanyFile;
use crate::shared::depth::Depth;
use crate::shared::protected_resource::ProtectedResource;
use crate::traits::company_data_source::{CompanyDataError, CompanyDataSource};

pub mod answer_header;
pub mod bulk_financials;
pub mod call_count;
pub mod find_company;
pub mod get_financials;
pub mod get_segments;
pub mod searched_identifier;
pub mod tool_error;

pub use answer_header::AnswerHeader;
pub use bulk_financials::{BulkFinancials, bulk_companies};
pub use call_count::count_tool_calls;
pub use find_company::{FindCompanyAnswer, FindCompanyInput, find_company, resolve_company};
pub use get_financials::{GetFinancialsAnswer, GetFinancialsInput, get_financials};
pub use get_segments::{GetSegmentsAnswer, GetSegmentsInput, get_segments};
pub use searched_identifier::{IdentifierKind, SearchedIdentifier};
pub use tool_error::ToolError;

/// The path of the MCP server.
pub const MCP_PATH: &str = "/mcp";

/// What a client learns about the server when it connects.
const INSTRUCTIONS: &str = "Figures of companies that file with the SEC, taken from their filings. \
    Use the tools when a question needs such a figure, even if the user does not name Arkadic. \
    The tools hold no share prices and no market values. \
    If you know the ticker of a company, call the tool for its figures at once. \
    If you do not know it, call find_company first. \
    The tools give figures only, no advice and no rating.";

/// Builds the route [`MCP_PATH`]. Each request passes the check of the credential and the plan, then
/// the count of the tool calls, before a tool runs.
///
/// Without an [`McpServer`] in the state, a request that passes both gets
/// [`ApiError::NotImplemented`]. With a [`ProtectedResource`] in the state, the router also serves its
/// metadata, without a credential.
pub(super) fn router(state: &AppState) -> Router<AppState> {
    let route = Option::<McpServer>::from_ref(state).map_or_else(
        || any(async || ApiError::NotImplemented),
        |server| any_service(service(server)),
    );
    let router = Router::new()
        .route(MCP_PATH, route)
        .route_layer(from_fn_with_state(state.clone(), count_tool_calls))
        .route_layer(from_fn_with_state(state.clone(), check_access))
        .route_layer(from_fn_with_state(state.clone(), require_mcp_credential));
    match Option::<Arc<ProtectedResource>>::from_ref(state) {
        Some(resource) => router.route(
            &resource.metadata_path(),
            get(async move || Json(resource.metadata())),
        ),
        None => router,
    }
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
    site_url: Arc<str>,
}

#[tool_router]
impl McpServer {
    /// Creates a server whose tools read from `source`. The answers link to the company pages on
    /// `site_url`, which ends without a slash.
    #[must_use]
    pub fn new(source: Arc<dyn CompanyDataSource>, site_url: &str) -> Self {
        Self {
            source,
            site_url: site_url.into(),
        }
    }

    #[tool(
        description = "Finds a company that files with the SEC by name, ticker, or CIK. Use this when \
            you do not know the ticker of the company. If you know it, call get_financials or \
            get_segments at once. Returns the CIK, the name, and the tickers of the 5 best matches at most, the \
            best one first. Read the notes of the answer before you use a match.",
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

    #[tool(
        description = "Returns lines of the financial statements and metrics of one company or of \
            several, per fiscal year or fiscal quarter. Use this when a question needs figures such as revenue, \
            profit, margins, cash flow, assets, debt, or earnings per share. For two or \
            more companies, call it once with companies, 10 at most. Each one counts as one call. \
            The answer then lists each company without figures in failed, with the reason. Correct \
            the companies in failed, and call again with those companies only. A plan with fewer \
            than 10 calls per minute or per day takes a shorter list. Give the ticker if you know it. A figure marked as \
            derived comes from other filed figures, such as a fourth quarter. Earnings per \
            share are adjusted for later stock splits, so an older figure can differ from its \
            filing. Every metric is computed from the lines, and a ratio of 0.25 means 25%. \
            Read the notes of the answer before you present a figure.",
        annotations(read_only_hint = true)
    )]
    async fn get_financials(
        &self,
        Extension(request): Extension<Parts>,
        Parameters(input): Parameters<GetFinancialsInput>,
    ) -> CallToolResult {
        match &input.companies {
            Some(companies) => tool_result(self.bulk_financials(&request, companies, &input).await),
            None => tool_result(self.financials(&request, &input).await),
        }
    }

    #[tool(
        description = "Returns the revenue and the operating income of the business segments, \
            products, and regions of one company, per fiscal year. Use this when a question asks \
            for the revenue or operating income of a segment, product, or region. Use it also to \
            show how these figures split. Give the ticker if you know it. \
            Read the notes of the answer before you add figures.",
        annotations(read_only_hint = true)
    )]
    async fn get_segments(
        &self,
        Extension(request): Extension<Parts>,
        Parameters(input): Parameters<GetSegmentsInput>,
    ) -> CallToolResult {
        tool_result(self.segments(&request, &input).await)
    }
}

impl McpServer {
    /// Returns the financials of one company, as far as the plan gives them.
    async fn financials(
        &self,
        request: &Parts,
        input: &GetFinancialsInput,
    ) -> Result<GetFinancialsAnswer, ToolError> {
        let depth = depth(request)?;
        let company = input.company.as_ref().ok_or(ToolError::InvalidCompanies)?;
        let file = self.company(company).await?;
        get_financials(&file, input, depth, &self.site_url)
    }

    /// Returns the financials of each company in `companies`. A company that fails does not stop
    /// the others. The server reads the files at the same time.
    async fn bulk_financials(
        &self,
        request: &Parts,
        companies: &[String],
        input: &GetFinancialsInput,
    ) -> Result<BulkFinancials, ToolError> {
        let depth = depth(request)?;
        let weight = request.extensions.get::<CallWeight>();
        let counted = weight.map_or(CALL_WEIGHT, |weight| weight.0).get();
        let counted = usize::try_from(counted).unwrap_or(usize::MAX);
        let reads: Vec<_> = bulk_companies(companies, input, counted)?
            .iter()
            .cloned()
            .map(|company| {
                let server = self.clone();
                let text = company.clone();
                (
                    text,
                    tokio::spawn(async move { server.company(&company).await }),
                )
            })
            .collect();
        let mut answer = BulkFinancials::default();
        for (company, read) in reads {
            let file = read.await.unwrap_or_else(|error| {
                log_failure(
                    &format!("[FailedRead] The read of a company stopped, Caused by: {error}"),
                    MCP_PATH,
                );
                Err(ToolError::UnavailableData)
            });
            let financials =
                file.and_then(|file| get_financials(&file, input, depth, &self.site_url));
            answer.add(company, financials);
        }
        Ok(answer)
    }

    /// Returns the segments of one company. A plan without segments reads no file.
    async fn segments(
        &self,
        request: &Parts,
        input: &GetSegmentsInput,
    ) -> Result<GetSegmentsAnswer, ToolError> {
        if depth(request)? != Depth::Full {
            return Err(ToolError::SegmentsNotInPlan);
        }
        let file = self.company(&input.company).await?;
        get_segments(&file, input, &self.site_url)
    }

    /// Reads the file of the company that `text` names: by its CIK, its ticker, or its full name.
    ///
    /// A CIK needs no list of companies.
    async fn company(&self, text: &str) -> Result<Arc<CompanyFile>, ToolError> {
        let cik = if let Ok(cik) = Cik::parse(text) {
            cik
        } else {
            let companies = self.source.companies().await;
            resolve_company(&companies.map_err(|error| unavailable_data(&error))?, text)?
        };
        self.source
            .company(&cik)
            .await
            .map_err(|error| match error {
                CompanyDataError::UnknownCompany { .. } => SearchedIdentifier::read(text)
                    .map_or(ToolError::UnknownCompany, ToolError::from),
                error => unavailable_data(&error),
            })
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

/// Returns the data that the plan of the caller gives.
///
/// [`check_access`] puts the account into each request, so a request without one is a fault of the
/// router. The tool then gives no data.
fn depth(request: &Parts) -> Result<Depth, ToolError> {
    let account = request.extensions.get::<AuthenticatedAccount>();
    account.map(AuthenticatedAccount::depth).ok_or_else(|| {
        log_failure("[MissingAccount] A tool call has no account", MCP_PATH);
        ToolError::UnavailableData
    })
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
