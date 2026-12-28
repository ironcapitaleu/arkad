//! # Env File Tests
//!
//! Runs the `api` binary in a directory of its own, with or without a `.env` file, and reads the
//! first startup log line it writes. A fake Supabase project serves an empty key set, so the
//! binary starts without the local stack.
//!
//! Only a debug build loads `.env`, so the tests run in debug builds only.
//!
//! ## External Dependencies
//!
//! None.

#![cfg(debug_assertions)]

use std::fs;
use std::io::{BufRead, BufReader};
use std::net::TcpListener as StdTcpListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use axum::routing::get;
use axum::{Json, Router};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use api::config::{
    API_KEY_ENVIRONMENT_ENV_VAR, API_PUBLIC_URL_ENV_VAR, DATABASE_URL_ENV_VAR,
    INTERNAL_DOCS_ENABLED_ENV_VAR, PLAN_LIMITS_ENV_VAR, PORT_ENV_VAR, SITE_URL_ENV_VAR,
    SUPABASE_URL_ENV_VAR,
};
use api::tests::fixtures::sample_plan_limits::SAMPLE_PLAN_LIMITS_JSON;

/// The variables that the binary reads. Each run removes them from the environment it inherits.
const CONFIG_ENV_VARS: [&str; 8] = [
    PORT_ENV_VAR,
    SUPABASE_URL_ENV_VAR,
    SITE_URL_ENV_VAR,
    PLAN_LIMITS_ENV_VAR,
    INTERNAL_DOCS_ENABLED_ENV_VAR,
    DATABASE_URL_ENV_VAR,
    API_KEY_ENVIRONMENT_ENV_VAR,
    API_PUBLIC_URL_ENV_VAR,
];

/// The URL of the database of the local stack. The binary opens no connection at start, so no
/// database needs to listen.
const LOCAL_DATABASE_URL: &str =
    "postgres://postgres.pooler-dev:postgres@127.0.0.1:54329/postgres?sslmode=disable";

/// The URL of a website. The binary sends it no request at start.
const SITE_URL: &str = "http://127.0.0.1:1";

/// The events of the log line that ends a startup, as `api::logging::ApiEvent` writes them.
const STARTUP_EVENTS: [&str; 2] = ["api_started", "api_startup_failed"];

/// Serves an empty key set as a Supabase project on a free loopback port, and returns its URL.
async fn serve_fake_supabase() -> String {
    let app = Router::new().route(
        "/auth/v1/.well-known/jwks.json",
        get(|| async { Json(json!({ "keys": [] })) }),
    );
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("Given a free port on the loopback interface, binding should always succeed");
    let port = listener
        .local_addr()
        .expect("Given a bound listener, reading its address should always succeed")
        .port();
    tokio::spawn(async move { axum::serve(listener, app).await });
    format!("http://127.0.0.1:{port}")
}

/// Returns a port that no listener holds right now.
fn free_port() -> u16 {
    StdTcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("Given a free port on the loopback interface, binding should always succeed")
        .port()
}

/// Creates an empty directory for the test `name`. If `env_file` is given, writes it as `.env`.
fn working_directory(name: &str, env_file: Option<&str>) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("env_file_{name}"));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory)
        .expect("Given a path inside the target directory, creating the directory should succeed");
    if let Some(content) = env_file {
        fs::write(directory.join(".env"), content)
            .expect("Given a new directory, writing a file into it should always succeed");
    }
    directory
}

/// Reads the file `.env.example` at the root of the repository.
fn env_example() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.env.example");
    fs::read_to_string(path)
        .expect("Given a checked-in `.env.example` at the root, reading it should always succeed")
}

/// Runs the binary in `directory` with only `shell_vars` of the config variables set, and returns
/// the event, the message, and the context of its first startup log line. Stops the binary after that line.
async fn first_startup_log(directory: PathBuf, shell_vars: Vec<(&'static str, String)>) -> Value {
    tokio::task::spawn_blocking(move || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_api"));
        command.current_dir(directory).stdout(Stdio::piped());
        for name in CONFIG_ENV_VARS {
            command.env_remove(name);
        }
        command.envs(shell_vars);
        let mut child = command
            .spawn()
            .expect("Given the binary that Cargo built for the tests, it should always start");
        let stdout = child
            .stdout
            .take()
            .expect("Given a child with a piped stdout, its stdout should always be present");
        let line = BufReader::new(stdout)
            .lines()
            .map_while(Result::ok)
            .filter_map(|line| serde_json::from_str::<Value>(&line).ok())
            .find(|line| STARTUP_EVENTS.iter().any(|event| line["event"] == *event))
            .expect("Given a binary that starts or fails, it should always log one startup event");
        let _ = child.kill();
        let _ = child.wait();
        json!({ "event": line["event"], "message": line["message"], "context": line["context"] })
    })
    .await
    .expect("Given a blocking task that does not panic, joining it should always succeed")
}

#[tokio::test(flavor = "multi_thread")]
async fn should_listen_on_the_port_of_the_env_file_when_the_shell_sets_no_variable() {
    let supabase_url = serve_fake_supabase().await;
    let port = free_port();
    let env_file = format!(
        "PORT={port}\nSUPABASE_URL={supabase_url}\nSITE_URL={SITE_URL}\nPLAN_LIMITS='{SAMPLE_PLAN_LIMITS_JSON}'\nDATABASE_URL={LOCAL_DATABASE_URL}\nAPI_KEY_ENVIRONMENT=test\n"
    );
    let directory = working_directory("file_only", Some(&env_file));
    let shell_vars = Vec::new();

    let expected_result = json!({
        "event": "api_started",
        "message": "The API listens for requests",
        "context": { "address": format!("0.0.0.0:{port}"), "internal_docs": false, "mcp_sign_in": false },
    });

    let result = first_startup_log(directory, shell_vars).await;

    assert_eq!(result, expected_result);
}

#[tokio::test(flavor = "multi_thread")]
async fn should_listen_on_the_port_of_the_shell_when_the_env_example_also_sets_a_port() {
    let supabase_url = serve_fake_supabase().await;
    let port = free_port();
    let directory = working_directory("example_and_shell", Some(&env_example()));
    let shell_vars = vec![
        (PORT_ENV_VAR, port.to_string()),
        (SUPABASE_URL_ENV_VAR, supabase_url),
    ];

    let expected_result = json!({
        "event": "api_started",
        "message": "The API listens for requests",
        "context": { "address": format!("0.0.0.0:{port}"), "internal_docs": false, "mcp_sign_in": false },
    });

    let result = first_startup_log(directory, shell_vars).await;

    assert_eq!(result, expected_result);
}

#[tokio::test(flavor = "multi_thread")]
async fn should_start_from_the_shell_variables_when_no_env_file_exists() {
    let supabase_url = serve_fake_supabase().await;
    let port = free_port();
    let directory = working_directory("shell_only", None);
    let shell_vars = vec![
        (PORT_ENV_VAR, port.to_string()),
        (SUPABASE_URL_ENV_VAR, supabase_url),
        (SITE_URL_ENV_VAR, SITE_URL.to_owned()),
        (PLAN_LIMITS_ENV_VAR, SAMPLE_PLAN_LIMITS_JSON.to_owned()),
        (DATABASE_URL_ENV_VAR, LOCAL_DATABASE_URL.to_owned()),
        (API_KEY_ENVIRONMENT_ENV_VAR, "test".to_owned()),
    ];

    let expected_result = json!({
        "event": "api_started",
        "message": "The API listens for requests",
        "context": { "address": format!("0.0.0.0:{port}"), "internal_docs": false, "mcp_sign_in": false },
    });

    let result = first_startup_log(directory, shell_vars).await;

    assert_eq!(result, expected_result);
}

#[tokio::test(flavor = "multi_thread")]
async fn should_fail_to_start_without_logging_the_entry_when_an_entry_of_the_env_file_does_not_parse()
 {
    let env_file = "PORT=8080\nSUPABASE_SECRET_KEY=\"made-up-secret\n";
    let directory = working_directory("malformed", Some(env_file));
    let shell_vars = Vec::new();

    let expected_result = json!({
        "event": "api_startup_failed",
        "message": "[FailedEnvFileRead] Failed to read the local variables, Reason: 'the entry SUPABASE_SECRET_KEY does not parse at character 36'",
        "context": { "path": ".env" },
    });

    let result = first_startup_log(directory, shell_vars).await;

    assert_eq!(result, expected_result);
}

#[tokio::test(flavor = "multi_thread")]
async fn should_fail_to_start_with_the_name_of_the_variable_when_the_database_url_prefers_tls() {
    let supabase_url = serve_fake_supabase().await;
    let directory = working_directory("database_url_prefers_tls", None);
    let shell_vars = vec![
        (PORT_ENV_VAR, free_port().to_string()),
        (SUPABASE_URL_ENV_VAR, supabase_url),
        (SITE_URL_ENV_VAR, SITE_URL.to_owned()),
        (PLAN_LIMITS_ENV_VAR, SAMPLE_PLAN_LIMITS_JSON.to_owned()),
        (
            DATABASE_URL_ENV_VAR,
            "postgres://postgres:postgres@127.0.0.1:54329/postgres?sslmode=prefer".to_owned(),
        ),
        (API_KEY_ENVIRONMENT_ENV_VAR, "test".to_owned()),
    ];

    let expected_result = json!({
        "event": "api_startup_failed",
        "message": "[FailedConfigRead] Failed to read the configuration, Caused by: [InvalidEnvVar] Environment variable 'DATABASE_URL' holds an invalid value, Reason: 'The URL must set `sslmode=require`, or `sslmode=disable` for a database without TLS'",
        "context": { "env_var": "DATABASE_URL" },
    });

    let result = first_startup_log(directory, shell_vars).await;

    assert_eq!(result, expected_result);
}
