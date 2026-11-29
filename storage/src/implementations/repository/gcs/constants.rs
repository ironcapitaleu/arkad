//! # GCS Constants
//!
//! Provides the endpoints and the header names that [`GcsClient`](super::GcsClient) uses.

use std::time::Duration;

/// The base URL of the GCS JSON API.
pub const GCS_STORAGE_URL: &str = "https://storage.googleapis.com";

/// The base URL of the metadata server of Cloud Run and Compute Engine.
pub const METADATA_SERVER_URL: &str = "http://metadata.google.internal";

/// The path of the access token of the default service account on the metadata server.
pub const METADATA_TOKEN_PATH: &str = "/computeMetadata/v1/instance/service-accounts/default/token";

/// The header the metadata server requires on each request, with [`METADATA_FLAVOR_VALUE`].
pub const METADATA_FLAVOR_HEADER: &str = "Metadata-Flavor";

/// The value of [`METADATA_FLAVOR_HEADER`].
pub const METADATA_FLAVOR_VALUE: &str = "Google";

/// The header that carries the CRC32C of an upload, as `crc32c=<base64>`.
pub const HASH_HEADER: &str = "x-goog-hash";

/// The header that carries the generation of a downloaded object.
pub const GENERATION_HEADER: &str = "x-goog-generation";

/// How long before its expiry the client fetches a new access token.
pub const TOKEN_REFRESH_MARGIN: Duration = Duration::from_secs(300);

/// How long the client waits to connect to a server.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// How long the client waits for the next bytes of a response.
pub const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// The number of characters of an error body that an error reason keeps.
pub const MAX_ERROR_BODY_CHARACTERS: usize = 500;
