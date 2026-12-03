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
use api::config::{Config, InternalDocs};
use api::implementations::SupabaseTokenVerifier;
use api::logging::{ApiEvent, init_logger};
use serde_json::json;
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

/// Describes a failed load of [`ENV_FILE`] without the content of the file, because the file can
/// hold secrets. The text of a [`dotenvy::Error::LineParse`] holds the entry, so the reason names
/// only the position of the error in the entry.
fn env_file_failure_reason(error: &dotenvy::Error) -> String {
    match error {
        dotenvy::Error::LineParse(_, index) => {
            format!("an entry does not parse at character {index}")
        }
        error => error.to_string(),
    }
}

/// Reads the configuration, then serves requests until a shutdown signal arrives.
async fn run() -> ExitCode {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            tracing::error!(
                event = %ApiEvent::StartupFailed,
                message = %format!(
                    "[FailedConfigRead] Failed to read the configuration, Caused by: {error}"
                ),
                context = %json!({ "env_var": error.name() }),
            );
            return ExitCode::FAILURE;
        }
    };

    let Some(verifier) = create_token_verifier(config.supabase_url()).await else {
        return ExitCode::FAILURE;
    };
    let verifier = Arc::new(verifier);
    let _refresh_task = SupabaseTokenVerifier::spawn_refresh(&verifier);
    let state = AppState::new(verifier);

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

/// Completes on `Ctrl+C` or on `SIGTERM`.
async fn shutdown_signal() {
    let mut terminate = signal(SignalKind::terminate())
        .expect("Given a Unix process with a Tokio runtime, registering the SIGTERM handler should always succeed");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {},
        _ = terminate.recv() => {},
    }
}
