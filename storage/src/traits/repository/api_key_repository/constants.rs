//! # API Key Repository Constants
//!
//! Provides the limit that every [`ApiKeyRepository`](super::ApiKeyRepository) enforces.

/// The most active API keys one account holds. A revoked key does not count.
pub const MAX_ACTIVE_API_KEYS_PER_ACCOUNT: usize = 10;
