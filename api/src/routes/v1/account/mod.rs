//! # Account
//!
//! Provides the routes under `/v1/account`, which manage the account of the caller.
//!
//! Each route accepts a login token only. An API key gets `403 login_required` before the access
//! check reads any store.
//!
//! ## Modules
//!
//! - [`api_keys`]: The routes under `/v1/account/api-keys`, and the [`ApiKeys`] store they use.
//! - [`usage`]: The route `GET /v1/account/usage`, the API calls and the limits of the caller.

use jiff::Timestamp;

pub mod api_keys;
pub mod usage;

pub use api_keys::ApiKeys;

/// Writes a time in RFC 3339 with whole seconds, as `2026-10-30T06:00:00Z`.
fn rfc_3339(time: Timestamp) -> String {
    format!("{time:.0}")
}
