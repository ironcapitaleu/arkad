//! # GCS
//!
//! Provides [`GcsClient`], the client of the GCS JSON API that the GCS backends share, the
//! [`AccessTokenSource`] it takes its token from, and the [`MetadataToken`] source of Cloud Run.
//! Only the feature `gcs` compiles this module.
//!
//! ## Modules
//!
//! - [`access_token_source`]: The [`AccessTokenSource`] trait.
//! - [`client`]: The [`GcsClient`] that uploads, downloads, and lists the objects of one bucket.
//! - [`constants`]: The endpoints, header names, and time limits of the client.
//! - [`metadata_token`]: The [`MetadataToken`] that the metadata server of Cloud Run gives.

use std::error::Error;

pub mod access_token_source;
pub mod client;
pub mod constants;
pub mod metadata_token;

pub use access_token_source::AccessTokenSource;
pub use client::{GcsClient, ListedObject, ObjectPage, UploadOutcome};
pub use metadata_token::MetadataToken;
/// The URL type that [`GcsClient::new`] and [`MetadataToken::new`] take.
pub use reqwest::Url;

/// Returns the text of a `reqwest` error and of each error in its source chain, joined by `: `.
///
/// The text of a `reqwest` error alone names the URL, but not the cause, such as a refused
/// connection.
fn error_text(error: &reqwest::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}
