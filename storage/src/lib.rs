//! # Storage
//!
//! Provides the arkad workspace's persistence layer. Code reads and writes domain records through
//! the backend-agnostic traits, whose methods return the [`error`] types. The concrete backends
//! implement those traits.
//!
//! [`ReadRepository`] reads a record by key. [`WriteRepository`] persists a record.
//! [`ReadWriteRepository`] names a store that does both. [`ListRepository`] lists the documents a
//! store holds, and [`ReadListRepository`] names a store that reads and lists with one key type. A component depends on the trait for the
//! access it needs, so a write from a read-only caller does not compile.
//!
//! [`LeaseRepository`] takes and reads the lease of a [`JobKind`], so one run of the job kind
//! writes at a time.
//!
//! [`ApiKeyRepository`] creates, finds, lists, and revokes the [`ApiKeyRecord`]s of the accounts.
//! [`QuotaStore`] counts the calls of each account against the daily and the per-minute limit.
//! [`AccountPlanRepository`] reads the [`AccountPlan`] of an account.
//!
//! [`EntityResolver`] returns the [`CompanyId`] of a [`CompanyIdentifier`] at a date.
//! [`ListingResolver`] returns the [`ListingId`] of a [`ListingIdentifier`] at a date.
//!
//! The traits are expressed in domain types and name no concrete database or backend. Each backend
//! lives under [`implementations`] and depends on the traits, never the other way round.
//!
//! ## Modules
//!
//! - [`error`]: The error types the crate returns and the conversions between them.
//! - [`implementations`]: The concrete backends, one module per storage medium.
//! - [`shared`]: The types that the backends and the callers of the crate both use, such as the
//!   [`Sha256Digest`].
//! - [`traits`]: The traits for reading and writing records, for listing documents, for taking a
//!   lease, for storing API keys, for counting calls, for reading plans, and for resolving an
//!   identifier to its internal key.
//!
//! ## Usage
//!
//! A component names the trait it needs. This one reads, so it has no way to write:
//!
//! ```rust
//! use storage::{ReadError, ReadRepository};
//!
//! async fn load<R: ReadRepository>(
//!     reader: &R,
//!     key: R::Key,
//! ) -> Result<Option<R::Record>, ReadError> {
//!     reader.get(key).await
//! }
//! ```

pub mod error;
pub mod implementations;
pub mod shared;
pub mod traits;

pub use error::{BackendCause, BackendError, ErrorKind, LeaseError, ReadError, WriteError};
pub use shared::{
    AccountId, AccountPlan, ApiKeyId, ApiKeyName, ApiKeyRecord, Channel, CompanyId,
    CompanyIdentifier, CompanyScheme, DailyUsage, InvalidAccountId, InvalidAccountPlan,
    InvalidApiKeyId, InvalidApiKeyName, InvalidChannel, InvalidJobKind, InvalidKeyEnvironment,
    InvalidMic, InvalidSha256Digest, InvalidUsageKey, InvalidUsageKeyReason, InvalidWindow,
    JobKind, KeyEnvironment, Lease, LeaseGeneration, ListingId, ListingIdentifier, ListingScheme,
    MAX_API_KEY_NAME_CHARACTERS, Mic, QuotaDecision, QuotaRequest, QuotaState, Sha256Digest,
    UsageKey, Window,
};
pub use traits::repository::{
    AccountPlanRepository, ApiKeyRepository, LeaseDeletion, LeaseRepository, ListRepository,
    MAX_ACTIVE_API_KEYS_PER_ACCOUNT, QuotaStore, ReadListRepository, ReadRepository,
    ReadWriteRepository, WriteRepository,
};
pub use traits::resolver::{EntityResolver, ListingResolver};

#[cfg(test)]
pub mod tests;
