//! # Repository
//!
//! Provides the traits through which code reads and writes records, lists documents, takes the
//! lease of a job kind, stores API keys, counts calls against a quota, and reads the plan of an
//! account.
//!
//! [`ReadRepository`] gives a caller [`get`](ReadRepository::get) and nothing else.
//! [`WriteRepository`] gives it [`persist`](WriteRepository::persist) and nothing else. A caller
//! depends on the trait for the access it needs, so a read-only caller has no write method in
//! scope.
//! [`ListRepository`] gives it [`list_keys`](ListRepository::list_keys) and
//! [`list`](ListRepository::list), and no read by key.
//! [`LeaseRepository`] gives it [`acquire`](LeaseRepository::acquire) and
//! [`current`](LeaseRepository::current) for the lease of a job kind.
//! [`LeaseDeletion`] gives it [`delete`](LeaseDeletion::delete) for the lease it holds.
//! [`ApiKeyRepository`] adds [`list_by_account`](ApiKeyRepository::list_by_account) and
//! [`revoke`](ApiKeyRepository::revoke) to the read and the write of API keys.
//! [`QuotaStore`] adds [`consume`](QuotaStore::consume) to the read of the daily usage.
//! [`AccountPlanRepository`] names a read of the plan of an account that never returns `None`.
//!
//! ## Modules
//!
//! - [`account_plan_repository`]: [`AccountPlanRepository`] — reads the plan of an account.
//! - [`api_key_repository`]: [`ApiKeyRepository`] — creates, finds, lists, and revokes API keys.
//! - [`lease_deletion`]: [`LeaseDeletion`] — deletes the lease of a job kind.
//! - [`lease_repository`]: [`LeaseRepository`] — takes and reads the lease of a job kind.
//! - [`list_repository`]: [`ListRepository`] — lists the documents a store holds.
//! - [`quota_store`]: [`QuotaStore`] — counts calls against the daily and the per-minute limit.
//! - [`read_repository`]: [`ReadRepository`] — reads a record by key.
//! - [`read_list_repository`]: [`ReadListRepository`] — names a store that reads and lists with
//!   one key type.
//! - [`read_write_repository`]: [`ReadWriteRepository`] — names a store that reads and writes.
//! - [`write_repository`]: [`WriteRepository`] — persists a record.
//!
//! ## Usage
//!
//! ```rust
//! use storage::{ReadRepository, WriteRepository};
//!
//! fn takes_a_store<S>(_store: S)
//! where
//!     S: ReadRepository<Record = String, Key = String> + WriteRepository<Record = String>,
//! {
//! }
//! ```

pub mod account_plan_repository;
pub mod api_key_repository;
pub mod lease_deletion;
pub mod lease_repository;
pub mod list_repository;
pub mod quota_store;
pub mod read_list_repository;
pub mod read_repository;
pub mod read_write_repository;
pub mod write_repository;

pub use account_plan_repository::AccountPlanRepository;
pub use api_key_repository::{ApiKeyRepository, MAX_ACTIVE_API_KEYS_PER_ACCOUNT};
pub use lease_deletion::LeaseDeletion;
pub use lease_repository::LeaseRepository;
pub use list_repository::ListRepository;
pub use quota_store::QuotaStore;
pub use read_list_repository::ReadListRepository;
pub use read_repository::ReadRepository;
pub use read_write_repository::ReadWriteRepository;
pub use write_repository::WriteRepository;
