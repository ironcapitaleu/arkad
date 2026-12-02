//! # GCS Constants
//!
//! Provides the endpoints and the header names that [`GcsClient`](super::GcsClient) uses, and the
//! command that [`GcloudToken`](super::GcloudToken) runs.

use std::time::Duration;

/// The base URL of the GCS JSON API.
pub const GCS_STORAGE_URL: &str = "https://storage.googleapis.com";

/// The base URL of the metadata server of Cloud Run.
pub const METADATA_SERVER_URL: &str = "http://metadata.google.internal";

/// The path of the access token of the default service account on the metadata server.
pub const METADATA_TOKEN_PATH: &str = "/computeMetadata/v1/instance/service-accounts/default/token";

/// The header the metadata server requires on each request, with [`METADATA_FLAVOR_VALUE`].
pub const METADATA_FLAVOR_HEADER: &str = "Metadata-Flavor";

/// The value of [`METADATA_FLAVOR_HEADER`].
pub const METADATA_FLAVOR_VALUE: &str = "Google";

/// The program that [`GcloudToken`](super::GcloudToken) runs.
pub const GCLOUD_PROGRAM: &str = "gcloud";

/// The arguments that make `gcloud` print the access token of the active login, valid for at
/// least 10 minutes.
pub const GCLOUD_TOKEN_ARGUMENTS: [&str; 4] = [
    "config",
    "config-helper",
    "--min-expiry=10m",
    "--format=value(credential.access_token)",
];

/// How long [`GcloudToken`](super::GcloudToken) keeps a token. It is shorter than the
/// `--min-expiry` of [`GCLOUD_TOKEN_ARGUMENTS`], so a kept token stays valid.
pub const GCLOUD_TOKEN_KEEP: Duration = Duration::from_secs(300);

/// How long [`GcloudToken`](super::GcloudToken) waits for `gcloud` to print a token.
pub const GCLOUD_TIMEOUT: Duration = Duration::from_secs(60);

/// The header that carries the CRC32C of an upload, as `crc32c=<base64>`.
pub const HASH_HEADER: &str = "x-goog-hash";

/// How long before its expiry the client fetches a new access token.
pub const TOKEN_REFRESH_MARGIN: Duration = Duration::from_secs(300);

/// How long the client waits to connect to a server.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// How long the client waits for the next bytes of a response.
pub const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// The number of characters of an error body, or of the error output of `gcloud`, that an error
/// reason keeps.
pub const MAX_ERROR_BODY_CHARACTERS: usize = 500;
