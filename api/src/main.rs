//! # API Binary
//!
//! Starts the API: reads the configuration, fetches the public keys for login tokens, binds the
//! listener on `$PORT`, and serves the router until a shutdown signal arrives.
//!
//! A debug build first loads the file `.env` of the working directory into the environment. A
//! variable set in the shell wins over the file, and a missing file is not an error. A release
//! build reads no file.

use std::process::ExitCode;
use std::sync::Arc;

use api::AppState;
use api::config::{
    Config, ConfigError, DATABASE_POOL_SIZE, DATABASE_URL_ENV_VAR, DatabaseUrl, InternalDocs,
    SUPABASE_ROOT_CERTIFICATE_PEM,
};
use api::implementations::{
    HttpCompanyDataSource, PgAccountPlanRepository, PgApiKeyRepository, PgQuotaStore,
    PgSourceUsageStore, SupabaseTokenVerifier,
};
use api::logging::{ApiEvent, init_logger};
use api::routes::McpServer;
use api::routes::mcp::MCP_PATH;
use api::routes::v1::account::api_keys::ApiKeys;
use api::shared::key_environment::KeyEnvironment;
use api::shared::protected_resource::ProtectedResource;
use axum::http::HeaderValue;
use serde_json::json;
use storage::implementations::repository::postgres::{PgConfig, PgPool};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};

/// The file that a debug build loads into the environment, relative to the working directory.
const ENV_FILE: &str = ".env";

/// The allocator of the binary on `x86_64`. The allocator of musl, the libc of the static build,
/// makes the memory of a process with many threads grow. On another architecture, the binary keeps
/// the allocator of its libc.
#[cfg(target_arch = "x86_64")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    // Loading `.env` sets variables, which is sound only while no other thread runs. The logger
    // and the Tokio runtime both start threads, so the file loads first.
    let env_file = load_env_file();
    let _guard = init_logger();

    if let Err(error) = env_file {
        tracing::error!(
            event = %ApiEvent::StartupFailed,
            message = %format!(
                "[FailedEnvFileRead] Failed to read the local variables, Reason: '{}'",
                env_file_failure_reason(&error)
            ),
            context = %json!({ "path": ENV_FILE }),
        );
        return ExitCode::FAILURE;
    }

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            tracing::error!(
                event = %ApiEvent::StartupFailed,
                message = %format!(
                    "[FailedRuntimeCreation] Failed to create the Tokio runtime, Reason: '{error}'"
                ),
                context = %json!({}),
            );
            return ExitCode::FAILURE;
        }
    };
    runtime.block_on(run())
}

/// Loads the variables of [`ENV_FILE`] that the shell does not set. A missing file is not an
/// error. A release build loads nothing: it reads its variables from the environment only.
fn load_env_file() -> Result<(), dotenvy::Error> {
    if !cfg!(debug_assertions) {
        return Ok(());
    }
    match dotenvy::from_path(ENV_FILE) {
        Err(error) if error.not_found() => Ok(()),
        result => result,
    }
}

/// Describes a failed load of [`ENV_FILE`] without the value of an entry, because the file can
/// hold secrets. The text of a [`dotenvy::Error::LineParse`] holds the entry, so the reason names
/// the position of the error in the entry, and the key of the entry if the key is a variable name.
fn env_file_failure_reason(error: &dotenvy::Error) -> String {
    match error {
        dotenvy::Error::LineParse(entry, index) => entry_key(entry).map_or_else(
            || format!("an entry does not parse at character {index}"),
            |key| format!("the entry {key} does not parse at character {index}"),
        ),
        error => error.to_string(),
    }
}

/// Returns the text before the first `=` of `entry`, without an `export ` before it, if it is a
/// variable name: letters, digits, and `_`, with no digit first. Other text can be a pasted
/// secret, so it returns `None`.
fn entry_key(entry: &str) -> Option<&str> {
    let (key, _) = entry.split_once('=')?;
    let key = key.trim();
    let key = key.strip_prefix("export ").map_or(key, str::trim_start);
    let mut characters = key.chars();
    let first = characters.next()?;
    let is_name = (first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_');
    is_name.then_some(key)
}

/// Reads the configuration, then serves requests until a shutdown signal arrives.
async fn run() -> ExitCode {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            log_config_error(&error);
            return ExitCode::FAILURE;
        }
    };
    let Some(pool) = create_pool(config.database_url()) else {
        return ExitCode::FAILURE;
    };

    let Some(client) = create_http_client() else {
        return ExitCode::FAILURE;
    };
    let Some(verifier) = create_token_verifier(&client, config.supabase_url()).await else {
        return ExitCode::FAILURE;
    };
    let verifier = Arc::new(verifier);
    let _refresh_task = SupabaseTokenVerifier::spawn_refresh(&verifier);
    let state = with_database_stores(
        AppState::new(verifier, config.plan_limits().clone()),
        pool,
        config.key_environment(),
    );
    let state = with_website(state, client, config.site_url());
    let state = with_mcp_sign_in(state, config.api_public_url(), config.supabase_url());

    let address = config.socket_addr();
    let listener = match TcpListener::bind(address).await {
        Ok(listener) => listener,
        Err(error) => {
            tracing::error!(
                event = %ApiEvent::StartupFailed,
                message = %format!(
                    "[FailedListenerBinding] Failed to bind the listener, Reason: '{error}'"
                ),
                context = %json!({ "address": address.to_string() }),
            );
            return ExitCode::FAILURE;
        }
    };

    tracing::info!(
        event = %ApiEvent::Started,
        message = %"The API listens for requests",
        context = %json!({
            "address": address.to_string(),
            "internal_docs": config.internal_docs() == InternalDocs::Enabled,
            "mcp_sign_in": config.api_public_url().is_some(),
        }),
    );

    if let Err(error) = axum::serve(listener, api::router(config.internal_docs(), state))
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        tracing::error!(
            event = %ApiEvent::Failed,
            message = %format!("[FailedServing] Failed to serve requests, Reason: '{error}'"),
            context = %json!({ "address": address.to_string() }),
        );
        return ExitCode::FAILURE;
    }

    tracing::info!(
        event = %ApiEvent::Stopped,
        message = %"The API stopped after a shutdown signal",
        context = %json!({ "address": address.to_string() }),
    );
    ExitCode::SUCCESS
}

/// Logs a `startup_failed` event for `error`, with the name of its variable.
fn log_config_error(error: &ConfigError) {
    tracing::error!(
        event = %ApiEvent::StartupFailed,
        message = %format!("[FailedConfigRead] Failed to read the configuration, Caused by: {error}"),
        context = %json!({ "env_var": error.name() }),
    );
}

/// Creates the pool of [`DATABASE_POOL_SIZE`] connections to the database at `url`. A
/// connection with `sslmode=require` trusts only [`SUPABASE_ROOT_CERTIFICATE_PEM`].
///
/// The pool opens a connection when a request needs one, so an unreachable database fails the
/// request, not the start. Logs the failure and returns `None` if `url` is not valid.
fn create_pool(url: &DatabaseUrl) -> Option<PgPool> {
    match PgConfig::new(url.as_str(), DATABASE_POOL_SIZE) {
        Ok(config) => Some(PgPool::new(&trusting_supabase(config)).expect(
            "Given a config that trusts the Supabase root, building the pool should always succeed",
        )),
        Err(error) => {
            log_config_error(&ConfigError::invalid_env_var(
                DATABASE_URL_ENV_VAR,
                error.reason,
            ));
            None
        }
    }
}

/// Returns `config` with [`SUPABASE_ROOT_CERTIFICATE_PEM`] as its only trusted root.
fn trusting_supabase(config: PgConfig) -> PgConfig {
    config
        .with_root_certificates(SUPABASE_ROOT_CERTIFICATE_PEM)
        .expect(
            "Given the root certificate compiled into the binary, the parse should always succeed",
        )
}

/// Creates the HTTP client of the binary. Logs the failure and returns `None` if that fails.
fn create_http_client() -> Option<reqwest::Client> {
    match reqwest::Client::builder().build() {
        Ok(client) => Some(client),
        Err(error) => {
            tracing::error!(
                event = %ApiEvent::StartupFailed,
                message = %format!(
                    "[FailedClientCreation] Failed to create the HTTP client, Reason: '{error}'"
                ),
                context = %json!({}),
            );
            None
        }
    }
}

/// Fetches the public keys of the Supabase project at `supabase_url` and creates the verifier.
///
/// Logs the failure and returns `None` if the fetch fails.
async fn create_token_verifier(
    client: &reqwest::Client,
    supabase_url: &str,
) -> Option<SupabaseTokenVerifier> {
    match SupabaseTokenVerifier::fetch(client, supabase_url).await {
        Ok(verifier) => Some(verifier),
        Err(error) => {
            tracing::error!(
                event = %ApiEvent::StartupFailed,
                message = %format!(
                    "[FailedTokenVerifierCreation] Failed to create the login token verifier, Caused by: {error}"
                ),
                context = %json!({ "supabase_url": supabase_url }),
            );
            None
        }
    }
}

/// Returns `state` with the stores of the API keys, the account plans, and the quota counts, all
/// on `pool`. The keys take `key_environment`.
fn with_database_stores(
    state: AppState,
    pool: PgPool,
    key_environment: KeyEnvironment,
) -> AppState {
    let api_keys = ApiKeys::new(
        Arc::new(PgApiKeyRepository::new(pool.clone())),
        key_environment,
    );
    let quota_store = Arc::new(PgQuotaStore::new(pool.clone()));
    state
        .with_api_keys(api_keys)
        .with_account_plans(Arc::new(PgAccountPlanRepository))
        .with_quota_store(Arc::clone(&quota_store) as _)
        .with_usage_history(quota_store)
        .with_source_usage_store(Arc::new(PgSourceUsageStore::new(pool)))
}

/// Returns `state` with the two parts that depend on our website at `site_url`.
///
/// The tools of `/mcp` read the company data of the website through `client`. A page of the website
/// can call the account routes from a browser.
fn with_website(state: AppState, client: reqwest::Client, site_url: &str) -> AppState {
    let source = HttpCompanyDataSource::new(client, &format!("{site_url}/data"));
    state
        .with_mcp_server(McpServer::new(Arc::new(source), site_url))
        .with_website_origin(website_origin(site_url))
}

/// Returns `state` with the OAuth sign-in of `/mcp`, if the API knows its public address.
///
/// The OAuth server of the Supabase project at `supabase_url` issues the tokens.
fn with_mcp_sign_in(state: AppState, api_public_url: Option<&str>, supabase_url: &str) -> AppState {
    let Some(api_public_url) = api_public_url else {
        return state;
    };
    state.with_mcp_resource(ProtectedResource::new(
        api_public_url,
        MCP_PATH,
        &SupabaseTokenVerifier::issuer(supabase_url),
    ))
}

/// Returns `site_url` as the value of the header `Origin` that a browser sends from our website.
///
/// [`Config::site_url`] has no path and no trailing `/`, so it is an origin if it holds no user name.
fn website_origin(site_url: &str) -> HeaderValue {
    HeaderValue::from_str(site_url)
        .expect("Given a parsed URL, which holds only visible ASCII, the header value should always be valid")
}

/// Completes on `Ctrl+C` or on `SIGTERM`.
async fn shutdown_signal() {
    let mut terminate = signal(SignalKind::terminate())
        .expect("Given a Unix process with a Tokio runtime, registering the SIGTERM handler should always succeed");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {},
        _ = terminate.recv() => {},
    }
}

#[cfg(test)]
mod tests {
    use api::tests::fixtures::fake_app_state::fake_app_state;
    use api::traits::account_plan_repository::AccountPlanRepository;
    use api::traits::quota_store::QuotaStore;
    use api::traits::source_usage_store::SourceUsageStore;
    use api::traits::usage_history::UsageHistory;
    use axum::body::Body;
    use axum::extract::FromRef;
    use axum::http::header::{ACCESS_CONTROL_ALLOW_ORIGIN, ACCESS_CONTROL_REQUEST_METHOD, ORIGIN};
    use axum::http::{Method, Request};
    use base64::Engine;
    use pretty_assertions::assert_eq;
    use tower::ServiceExt;

    use super::*;

    #[test]
    fn should_name_the_key_but_not_the_value_when_an_entry_with_a_key_does_not_parse() {
        let error = dotenvy::Error::LineParse("SECRET_KEY=\"made-up-secret".to_owned(), 26);

        let expected_result = "the entry SECRET_KEY does not parse at character 26";

        let result = env_file_failure_reason(&error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_key_when_the_key_has_surrounding_whitespace() {
        let error = dotenvy::Error::LineParse("  SECRET_KEY = \"made-up-secret".to_owned(), 28);

        let expected_result = "the entry SECRET_KEY does not parse at character 28";

        let result = env_file_failure_reason(&error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_key_without_export_when_the_entry_starts_with_export() {
        let error = dotenvy::Error::LineParse("export SECRET_KEY=\"made-up-secret".to_owned(), 33);

        let expected_result = "the entry SECRET_KEY does not parse at character 33";

        let result = env_file_failure_reason(&error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_key_when_the_entry_has_no_equals_sign() {
        let error = dotenvy::Error::LineParse("made-up-pasted-token".to_owned(), 20);

        let expected_result = "an entry does not parse at character 20";

        let result = env_file_failure_reason(&error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_key_when_the_text_before_the_equals_sign_is_not_a_variable_name() {
        let error = dotenvy::Error::LineParse("made up token=x y".to_owned(), 4);

        let expected_result = "an entry does not parse at character 4";

        let result = env_file_failure_reason(&error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_key_when_the_text_before_the_equals_sign_starts_with_a_digit() {
        let error = dotenvy::Error::LineParse("1KEY=\"x".to_owned(), 7);

        let expected_result = "an entry does not parse at character 7";

        let result = env_file_failure_reason(&error);

        assert_eq!(result, expected_result);
    }

    const HOSTED_URL: &str = "postgres://postgres.project:password@aws-0-eu-central-2.pooler.supabase.com:6543/postgres?sslmode=require";

    const UNREACHABLE_URL: &str =
        "postgres://postgres:postgres@127.0.0.1:1/postgres?sslmode=disable";

    /// Returns a pool on `UNREACHABLE_URL`. The pool opens no connection until a caller needs one.
    fn unreachable_pool() -> PgPool {
        let config = PgConfig::new(UNREACHABLE_URL, DATABASE_POOL_SIZE)
            .expect("Given a valid hardcoded URL, the parse should always succeed");
        PgPool::new(&config)
            .expect("Given a URL with `sslmode=disable`, building the pool should always succeed")
    }

    #[test]
    fn should_match_the_fingerprint_of_adr_0123_for_supabase_root_certificate_pem() {
        let base64_body: String = SUPABASE_ROOT_CERTIFICATE_PEM
            .lines()
            .filter(|line| !line.starts_with("-----"))
            .collect();
        let der = base64::engine::general_purpose::STANDARD
            .decode(base64_body)
            .expect("Given the PEM body of the compiled-in root, the decode should always succeed");

        let expected_result = vec![
            0x80, 0x70, 0x25, 0xAD, 0x50, 0xD4, 0xED, 0x21, 0x9D, 0x2C, 0x9C, 0x7D, 0x29, 0x9C,
            0x00, 0x4F, 0x82, 0x4E, 0xB0, 0x0C, 0xF7, 0xF6, 0x5A, 0xFE, 0xF6, 0x07, 0xD0, 0x7B,
            0x72, 0xE6, 0xCA, 0xFA,
        ];

        let result = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, &der)
            .as_ref()
            .to_vec();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_create_a_pool_when_the_database_url_requires_tls() {
        let url = DatabaseUrl::new(HOSTED_URL.to_owned());

        let expected_result = Some(());

        let result = create_pool(&url).map(|_pool| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_create_no_pool_when_the_database_url_prefers_tls() {
        let url = DatabaseUrl::new(
            "postgres://postgres:postgres@127.0.0.1:54329/postgres?sslmode=prefer".to_owned(),
        );

        let expected_result = None;

        let result = create_pool(&url).map(|_pool| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_key_environment_to_the_api_keys_when_adding_the_database_stores() {
        let state = fake_app_state();
        let key_environment = KeyEnvironment::Live;

        let expected_result = Some(KeyEnvironment::Live);

        let state = with_database_stores(state, unreachable_pool(), key_environment);
        let result = Option::<ApiKeys>::from_ref(&state).map(|api_keys| api_keys.environment());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_account_plans_when_adding_the_database_stores() {
        let state = fake_app_state();

        let expected_result = Some(());

        let state = with_database_stores(state, unreachable_pool(), KeyEnvironment::Test);
        let result = Option::<Arc<dyn AccountPlanRepository>>::from_ref(&state).map(|_plans| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_quota_store_when_adding_the_database_stores() {
        let state = fake_app_state();

        let expected_result = Some(());

        let state = with_database_stores(state, unreachable_pool(), KeyEnvironment::Test);
        let result = Option::<Arc<dyn QuotaStore>>::from_ref(&state).map(|_store| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_source_usage_store_when_adding_the_database_stores() {
        let state = fake_app_state();

        let expected_result = Some(());

        let state = with_database_stores(state, unreachable_pool(), KeyEnvironment::Test);
        let result = Option::<Arc<dyn SourceUsageStore>>::from_ref(&state).map(|_store| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_usage_history_when_adding_the_database_stores() {
        let state = fake_app_state();

        let expected_result = Some(());

        let state = with_database_stores(state, unreachable_pool(), KeyEnvironment::Test);
        let result = Option::<Arc<dyn UsageHistory>>::from_ref(&state).map(|_history| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_supabase_project_as_the_token_issuer_when_the_api_knows_its_address() {
        let api_public_url = Some("https://api.example.com");
        let supabase_url = "https://project.supabase.co";

        let expected_result = Some(Arc::new(ProtectedResource::new(
            "https://api.example.com",
            "/mcp",
            "https://project.supabase.co/auth/v1",
        )));

        let state = with_mcp_sign_in(fake_app_state(), api_public_url, supabase_url);
        let result = Option::<Arc<ProtectedResource>>::from_ref(&state);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_allow_the_site_url_when_the_website_sends_a_preflight() {
        let site_url = "https://arkadic.dev";
        let state = with_website(fake_app_state(), reqwest::Client::new(), site_url);
        let preflight = Request::builder()
            .method(Method::OPTIONS)
            .uri("/v1/account/api-keys")
            .header(ORIGIN, site_url)
            .header(ACCESS_CONTROL_REQUEST_METHOD, "POST")
            .body(Body::empty())
            .expect("Given hardcoded parts, building the request should always succeed");

        let expected_result = Some(HeaderValue::from_static("https://arkadic.dev"));

        let response = api::router(InternalDocs::Disabled, state)
            .oneshot(preflight)
            .await
            .expect("Given the router's infallible service, calling it should always succeed");
        let result = response.headers().get(ACCESS_CONTROL_ALLOW_ORIGIN).cloned();

        assert_eq!(result, expected_result);
    }
}
