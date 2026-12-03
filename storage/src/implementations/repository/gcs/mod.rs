//! # GCS
//!
//! Provides [`GcsClient`], the client of the GCS JSON API that the GCS backends share, the
//! [`AccessTokenSource`] it takes its token from, the [`MetadataToken`] source of Cloud Run, and
//! the [`GcloudToken`] source of a run elsewhere.
//! Only the feature `gcs` compiles this module.
//!
//! ## Modules
//!
//! - [`client`]: The [`GcsClient`] that uploads, replaces, downloads, lists, and deletes the objects of one bucket, and reads their generations and whether the bucket exists.
//! - [`constants`]: The endpoints, header names, and time limits of the client, and the command of [`GcloudToken`].
//! - [`gcloud_token`]: The [`GcloudToken`] of the local `gcloud` login.
//! - [`metadata_token`]: The [`MetadataToken`] that the metadata server of Cloud Run gives.
//! - [`traits`]: The [`AccessTokenSource`] that the code that builds a client chooses.

use std::error::Error;

pub mod client;
pub mod constants;
pub mod gcloud_token;
pub mod metadata_token;
pub mod traits;

pub use client::{DeleteOutcome, GcsClient, ListedObject, ObjectPage, UploadOutcome};
pub use gcloud_token::GcloudToken;
pub use metadata_token::MetadataToken;
/// The URL type that [`GcsClient::new`] and [`MetadataToken::new`] take.
pub use reqwest::Url;
pub use traits::AccessTokenSource;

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
