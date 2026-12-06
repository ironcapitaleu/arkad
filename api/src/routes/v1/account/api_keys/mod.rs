//! # API Keys
//!
//! Provides the routes under `/v1/account/api-keys`, and the [`ApiKeys`] store they use.
//!
//! The routes answer `501 not_implemented` while the [`AppState`](crate::AppState) holds no
//! [`ApiKeys`], or no plan store for the access check.

use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::json;
use storage::WriteError;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::error::{ApiError, Problem};
use crate::logging::ApiEvent;
use crate::middleware::authentication::AuthenticatedAccount;
use crate::shared::api_key::ApiKey;
use crate::shared::api_key_id::ApiKeyId;
use crate::shared::api_key_name::ApiKeyName;
use crate::shared::api_key_record::ApiKeyRecord;
use crate::shared::key_environment::KeyEnvironment;
use crate::traits::api_key_repository::ApiKeyRepository;

/// The path of the API keys of the caller.
const API_KEYS_PATH: &str = "/v1/account/api-keys";

/// The reason of an [`ApiError::InvalidParameter`] for a name that [`ApiKeyName::new`] rejects.
const INVALID_NAME_REASON: &str = "must hold 1 to 100 characters and no control characters";

/// The reason of an [`ApiError::InvalidParameter`] for a body that is not the expected JSON.
const INVALID_BODY_REASON: &str = "must be a JSON object with a string field `name`";

/// The reason of an [`ApiError::InvalidParameter`] for a request without a JSON content type.
const INVALID_CONTENT_TYPE_REASON: &str = "must be `application/json`";

/// The reason of an [`ApiError::InvalidParameter`] for a body that the server cannot read, such
/// as a body above the size limit of axum.
const UNREADABLE_BODY_REASON: &str = "cannot be read in full, or is larger than 2 MB";

/// The reason of an [`ApiError::InvalidParameter`] for a key ID that is not a UUID.
const INVALID_KEY_ID_REASON: &str = "must be a UUID";

/// The store of the API keys, and the environment that each new key works in.
#[derive(Clone)]
pub struct ApiKeys {
    repository: Arc<dyn ApiKeyRepository>,
    environment: KeyEnvironment,
}

impl ApiKeys {
    /// Creates a new [`ApiKeys`] that stores keys in `repository` and creates keys for
    /// `environment`.
    #[must_use]
    pub fn new(repository: Arc<dyn ApiKeyRepository>, environment: KeyEnvironment) -> Self {
        Self {
            repository,
            environment,
        }
    }

    /// Returns the store of the keys.
    pub(crate) fn repository(&self) -> Arc<dyn ApiKeyRepository> {
        Arc::clone(&self.repository)
    }

    /// Returns the environment of the server: new keys get it, and the access check accepts only
    /// keys of it.
    pub(crate) const fn environment(&self) -> KeyEnvironment {
        self.environment
    }
}

/// The body of a `POST /v1/account/api-keys` request.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ToSchema)]
pub struct CreateApiKeyRequest {
    /// The label of the key: 1 to 100 characters, without control characters.
    #[schema(example = "CI pipeline")]
    pub name: String,
}

/// A key that the account just created, with its full key.
///
/// No other response shows the full key.
// No `Debug`, so `{:?}` of the type cannot print the key.
#[derive(Clone, Serialize, ToSchema)]
pub struct CreatedApiKey {
    /// The ID that names the key in the list and revoke calls.
    #[schema(example = "019a5f3c-7e2b-7d4e-8f1a-2b3c4d5e6f70")]
    pub key_id: String,
    /// The label of the key.
    #[schema(example = "CI pipeline")]
    pub name: String,
    /// The full key. The API shows it once and stores only its digest.
    #[schema(example = "ak_live_3f9cK2mQ8xR4tV7wY1zB5nH6jL0pD9sF2gA4eC8uT3k_9Zq2Lw")]
    pub key: String,
    /// The prefix and the first 4 characters of the secret, which the list shows.
    #[schema(example = "ak_live_3f9c")]
    pub display_prefix: String,
    /// The environment the key works in: `live` or `test`.
    #[schema(example = "live")]
    pub environment: String,
    /// The time the account created the key, RFC 3339 in UTC.
    #[schema(format = DateTime, example = "2026-10-30T06:00:00Z")]
    pub created_at: String,
}

/// The body of a `POST /v1/account/api-keys` response.
#[derive(Clone, Serialize, ToSchema)]
pub struct CreatedApiKeyResponse {
    /// The key that the account created.
    pub data: CreatedApiKey,
}

/// One key of the account in a list. It holds no digest and no full key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ApiKeySummary {
    /// The ID that names the key in the revoke call.
    #[schema(example = "019a5f3c-7e2b-7d4e-8f1a-2b3c4d5e6f70")]
    pub key_id: String,
    /// The label of the key.
    #[schema(example = "CI pipeline")]
    pub name: String,
    /// The prefix and the first 4 characters of the secret.
    #[schema(example = "ak_live_3f9c")]
    pub display_prefix: String,
    /// The environment the key works in: `live` or `test`.
    #[schema(example = "live")]
    pub environment: String,
    /// The time the account created the key, RFC 3339 in UTC.
    #[schema(format = DateTime, example = "2026-10-30T06:00:00Z")]
    pub created_at: String,
    /// The time of the last call with the key, or `null` if no call used it.
    #[schema(format = DateTime, required = true)]
    pub last_used_at: Option<String>,
    /// The time the account revoked the key, or `null` while the key is active.
    #[schema(format = DateTime, required = true)]
    pub revoked_at: Option<String>,
}

impl ApiKeySummary {
    fn from_record(record: &ApiKeyRecord) -> Self {
        Self {
            key_id: record.key_id.to_string(),
            name: record.name.to_string(),
            display_prefix: record.display_prefix.clone(),
            environment: record.environment.to_string(),
            created_at: rfc_3339(record.created_at),
            last_used_at: record.last_used_at.map(rfc_3339),
            revoked_at: record.revoked_at.map(rfc_3339),
        }
    }
}

/// The body of a `GET /v1/account/api-keys` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ApiKeyList {
    /// The keys of the account, active and revoked, newest first.
    pub data: Vec<ApiKeySummary>,
    /// The cursor of the next page. Always `null`, because the list fits on one page.
    #[schema(required = true)]
    pub next_cursor: Option<String>,
    /// The time of the response, RFC 3339 in UTC.
    #[schema(format = DateTime, example = "2026-10-30T06:00:00Z")]
    pub as_of: String,
}

/// Answers `POST /v1/account/api-keys`: creates an API key for the account of the login token.
///
/// # Errors
///
/// Returns:
/// - [`ApiError::NotImplemented`] if the state holds no [`ApiKeys`].
/// - [`ApiError::InvalidParameter`] if the request has no JSON content type, if the body is not
///   the expected JSON or cannot be read in full, or if the name is invalid.
/// - [`ApiError::ApiKeyLimitReached`] if the account holds 10 active keys.
/// - [`ApiError::InternalError`] if the key cannot be generated or stored. The handler logs the
///   cause, without the key.
#[utoipa::path(
    post,
    path = "/account/api-keys",
    tag = "account",
    description = "Creates an API key for the account of the login token. The response shows the full key once.",
    request_body = CreateApiKeyRequest,
    responses(
        (status = 201, description = "The key, with its full key", body = CreatedApiKeyResponse, headers(
            ("RateLimit-Policy" = String, description = "The daily and the per-minute limit, such as `\"day\";q=1000;w=86400, \"minute\";q=60;w=60`"),
            ("RateLimit" = String, description = "The calls left and the seconds until each window resets, such as `\"day\";r=876;t=40213, \"minute\";r=57;t=21`"),
        )),
        (status = 400, description = "The content type, the body, or the name is invalid", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "The login token is missing or invalid", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The credential is an API key, not a login token", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The account holds 10 active keys", body = Problem, content_type = "application/problem+json"),
        (status = 500, description = "The server failed to create the key", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "The account passed its daily or its per-minute limit", body = Problem, content_type = "application/problem+json", headers(
            ("Retry-After" = u32, description = "The seconds until the window that rejected the call resets"),
            ("RateLimit-Policy" = String, description = "The daily and the per-minute limit, such as `\"day\";q=1000;w=86400, \"minute\";q=60;w=60`"),
            ("RateLimit" = String, description = "The calls left and the seconds until each window resets, such as `\"day\";r=876;t=40213, \"minute\";r=57;t=21`"),
        )),
        (status = 501, description = "The server has no key store, no plan store, or no quota store yet", body = Problem, content_type = "application/problem+json"),
    ),
)]
pub async fn create_api_key(
    account: AuthenticatedAccount,
    State(api_keys): State<Option<ApiKeys>>,
    body: Result<Json<CreateApiKeyRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<CreatedApiKeyResponse>), ApiError> {
    let api_keys = api_keys.ok_or(ApiError::NotImplemented)?;
    let Json(request) = body.map_err(|rejection| invalid_body(&rejection))?;
    let name = ApiKeyName::new(request.name).map_err(|_| ApiError::InvalidParameter {
        parameter: "name",
        reason: INVALID_NAME_REASON,
    })?;
    let api_key = ApiKey::generate(api_keys.environment).map_err(|error| {
        log_failure(&format!(
            "[FailedApiKeyCreation] Failed to create the API key, Caused by: {error}"
        ));
        ApiError::InternalError
    })?;
    let record = ApiKeyRecord {
        key_id: ApiKeyId::from_uuid(Uuid::now_v7()),
        account_id: account.account_id(),
        name,
        digest: api_key.digest(),
        display_prefix: api_key.display_prefix().to_owned(),
        environment: api_key.environment(),
        created_at: Timestamp::now(),
        last_used_at: None,
        revoked_at: None,
    };
    let created = CreatedApiKey {
        key_id: record.key_id.to_string(),
        name: record.name.to_string(),
        key: api_key.expose_secret().to_owned(),
        display_prefix: record.display_prefix.clone(),
        environment: record.environment.to_string(),
        created_at: rfc_3339(record.created_at),
    };
    api_keys
        .repository
        .persist(record)
        .await
        .map_err(|error| match error {
            WriteError::FailedIntegrityCheck { .. } => ApiError::ApiKeyLimitReached,
            error => {
                log_failure(&format!(
                    "[FailedApiKeyCreation] Failed to store the API key, Caused by: {error}"
                ));
                ApiError::InternalError
            }
        })?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedApiKeyResponse { data: created }),
    ))
}

/// Turns the rejection of a JSON body into the [`ApiError::InvalidParameter`] that names its
/// cause.
const fn invalid_body(rejection: &JsonRejection) -> ApiError {
    match rejection {
        JsonRejection::JsonDataError(_) | JsonRejection::JsonSyntaxError(_) => {
            ApiError::InvalidParameter {
                parameter: "body",
                reason: INVALID_BODY_REASON,
            }
        }
        JsonRejection::MissingJsonContentType(_) => ApiError::InvalidParameter {
            parameter: "Content-Type",
            reason: INVALID_CONTENT_TYPE_REASON,
        },
        _ => ApiError::InvalidParameter {
            parameter: "body",
            reason: UNREADABLE_BODY_REASON,
        },
    }
}

/// Answers `GET /v1/account/api-keys`: lists the keys of the account of the login token.
///
/// # Errors
///
/// Returns:
/// - [`ApiError::NotImplemented`] if the state holds no [`ApiKeys`].
/// - [`ApiError::InternalError`] if the store cannot list the keys. The handler logs the cause.
#[utoipa::path(
    get,
    path = "/account/api-keys",
    tag = "account",
    description = "Lists the keys of the account of the login token, active and revoked, newest first. No key shows its full key.",
    responses(
        (status = 200, description = "The keys of the account", body = ApiKeyList, headers(
            ("RateLimit-Policy" = String, description = "The daily and the per-minute limit, such as `\"day\";q=1000;w=86400, \"minute\";q=60;w=60`"),
            ("RateLimit" = String, description = "The calls left and the seconds until each window resets, such as `\"day\";r=876;t=40213, \"minute\";r=57;t=21`"),
        )),
        (status = 401, description = "The login token is missing or invalid", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The credential is an API key, not a login token", body = Problem, content_type = "application/problem+json"),
        (status = 500, description = "The server failed to list the keys", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "The account passed its daily or its per-minute limit", body = Problem, content_type = "application/problem+json", headers(
            ("Retry-After" = u32, description = "The seconds until the window that rejected the call resets"),
            ("RateLimit-Policy" = String, description = "The daily and the per-minute limit, such as `\"day\";q=1000;w=86400, \"minute\";q=60;w=60`"),
            ("RateLimit" = String, description = "The calls left and the seconds until each window resets, such as `\"day\";r=876;t=40213, \"minute\";r=57;t=21`"),
        )),
        (status = 501, description = "The server has no key store, no plan store, or no quota store yet", body = Problem, content_type = "application/problem+json"),
    ),
)]
pub async fn list_api_keys(
    account: AuthenticatedAccount,
    State(api_keys): State<Option<ApiKeys>>,
) -> Result<Json<ApiKeyList>, ApiError> {
    let api_keys = api_keys.ok_or(ApiError::NotImplemented)?;
    let records = api_keys
        .repository
        .list_by_account(&account.account_id())
        .await
        .map_err(|error| {
            log_failure(&format!(
                "[FailedApiKeyList] Failed to list the API keys, Caused by: {error}"
            ));
            ApiError::InternalError
        })?;
    Ok(Json(ApiKeyList {
        data: records.iter().map(ApiKeySummary::from_record).collect(),
        next_cursor: None,
        as_of: rfc_3339(Timestamp::now()),
    }))
}

/// Answers `POST /v1/account/api-keys/{key_id}/revoke`: revokes one key of the account of the
/// login token.
///
/// A revoked key stays revoked, so a second revoke answers `204` too.
///
/// # Errors
///
/// Returns:
/// - [`ApiError::NotImplemented`] if the state holds no [`ApiKeys`].
/// - [`ApiError::InvalidParameter`] if `key_id` is not a UUID, or not valid UTF-8 once decoded.
/// - [`ApiError::ApiKeyNotFound`] if the account has no key with the ID, for an unknown ID and
///   for the key of another account alike.
/// - [`ApiError::InternalError`] if the store cannot write. The handler logs the cause.
#[utoipa::path(
    post,
    path = "/account/api-keys/{key_id}/revoke",
    tag = "account",
    description = "Revokes one key of the account of the login token. A revoked key stays revoked.",
    params(("key_id" = String, Path, description = "The ID of the key", example = "019a5f3c-7e2b-7d4e-8f1a-2b3c4d5e6f70")),
    responses(
        (status = 204, description = "The key is revoked", headers(
            ("RateLimit-Policy" = String, description = "The daily and the per-minute limit, such as `\"day\";q=1000;w=86400, \"minute\";q=60;w=60`"),
            ("RateLimit" = String, description = "The calls left and the seconds until each window resets, such as `\"day\";r=876;t=40213, \"minute\";r=57;t=21`"),
        )),
        (status = 400, description = "The key ID is not a UUID", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "The login token is missing or invalid", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The credential is an API key, not a login token", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The account has no key with the ID", body = Problem, content_type = "application/problem+json"),
        (status = 500, description = "The server failed to revoke the key", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "The account passed its daily or its per-minute limit", body = Problem, content_type = "application/problem+json", headers(
            ("Retry-After" = u32, description = "The seconds until the window that rejected the call resets"),
            ("RateLimit-Policy" = String, description = "The daily and the per-minute limit, such as `\"day\";q=1000;w=86400, \"minute\";q=60;w=60`"),
            ("RateLimit" = String, description = "The calls left and the seconds until each window resets, such as `\"day\";r=876;t=40213, \"minute\";r=57;t=21`"),
        )),
        (status = 501, description = "The server has no key store, no plan store, or no quota store yet", body = Problem, content_type = "application/problem+json"),
    ),
)]
pub async fn revoke_api_key(
    account: AuthenticatedAccount,
    State(api_keys): State<Option<ApiKeys>>,
    key_id: Result<Path<String>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    let api_keys = api_keys.ok_or(ApiError::NotImplemented)?;
    let invalid_key_id = ApiError::InvalidParameter {
        parameter: "key_id",
        reason: INVALID_KEY_ID_REASON,
    };
    let Path(key_id) = key_id.map_err(|rejection| match rejection {
        PathRejection::FailedToDeserializePathParams(_) => invalid_key_id,
        rejection => {
            log_failure(&format!(
                "[FailedApiKeyRevocation] Failed to read the key ID, Caused by: {rejection}"
            ));
            ApiError::InternalError
        }
    })?;
    let key_id: ApiKeyId = key_id.parse().map_err(|_| invalid_key_id)?;
    api_keys
        .repository
        .revoke(&account.account_id(), &key_id)
        .await
        .map_err(|error| match error {
            WriteError::FailedIntegrityCheck { .. } => ApiError::ApiKeyNotFound,
            error => {
                log_failure(&format!(
                    "[FailedApiKeyRevocation] Failed to revoke the API key, Caused by: {error}"
                ));
                ApiError::InternalError
            }
        })?;
    Ok(StatusCode::NO_CONTENT)
}

/// Writes a time in RFC 3339 with whole seconds, as `2026-10-30T06:00:00Z`.
fn rfc_3339(time: Timestamp) -> String {
    format!("{time:.0}")
}

/// Logs a failure of a key route as an `error` event, because the client gets a `500`.
fn log_failure(message: &str) {
    tracing::error!(
        event = %ApiEvent::RequestFailed,
        message = %message,
        context = %json!({ "path": API_KEYS_PATH }),
    );
}
