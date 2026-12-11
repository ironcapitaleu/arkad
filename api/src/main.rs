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
    PgAccountPlanRepository, PgApiKeyRepository, PgQuotaStore, SupabaseTokenVerifier,
};
use api::logging::{ApiEvent, init_logger};
use api::routes::v1::account::api_keys::ApiKeys;
use serde_json::json;
use storage::implementations::repository::postgres::{PgConfig, PgPool};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};

/// The file that a debug build loads into the environment, relative to the working directory.
const ENV_FILE: &str = ".env";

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

    let Some(verifier) = create_token_verifier(config.supabase_url()).await else {
        return ExitCode::FAILURE;
    };
    let verifier = Arc::new(verifier);
    let _refresh_task = SupabaseTokenVerifier::spawn_refresh(&verifier);
    let state = with_database_stores(
        AppState::new(verifier, config.plan_limits().clone()),
        pool,
        &config,
    );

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
        Ok(config) => Some(PgPool::new(&trusting_supabase(config))),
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

/// Fetches the public keys of the Supabase project at `supabase_url` and creates the verifier.
///
/// Logs the failure and returns `None` if the HTTP client or the fetch fails.
async fn create_token_verifier(supabase_url: &str) -> Option<SupabaseTokenVerifier> {
    let client = match reqwest::Client::builder().build() {
        Ok(client) => client,
        Err(error) => {
            tracing::error!(
                event = %ApiEvent::StartupFailed,
                message = %format!(
                    "[FailedClientCreation] Failed to create the HTTP client, Reason: '{error}'"
                ),
                context = %json!({}),
            );
            return None;
        }
    };
    match SupabaseTokenVerifier::fetch(&client, supabase_url).await {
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
/// on `pool`. The keys take the environment of `config`.
fn with_database_stores(state: AppState, pool: PgPool, config: &Config) -> AppState {
    let api_keys = ApiKeys::new(
        Arc::new(PgApiKeyRepository::new(pool.clone())),
        config.key_environment(),
    );
    state
        .with_api_keys(api_keys)
        .with_account_plans(Arc::new(PgAccountPlanRepository))
        .with_quota_store(Arc::new(PgQuotaStore::new(pool)))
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
    use pretty_assertions::assert_eq;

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

    #[test]
    fn should_parse_the_compiled_in_root_for_supabase_root_certificate_pem() {
        let config = PgConfig::new(HOSTED_URL, DATABASE_POOL_SIZE)
            .expect("Given a valid hardcoded URL, the parse should always succeed");

        let _trusting_supabase = trusting_supabase(config);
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
}
