//! # Repository
//!
//! Provides the traits through which code reads and writes records, lists documents, and takes
//! the lease of a job kind.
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
//!
//! ## Modules
//!
//! - [`lease_deletion`]: [`LeaseDeletion`] — deletes the lease of a job kind.
//! - [`lease_repository`]: [`LeaseRepository`] — takes and reads the lease of a job kind.
//! - [`list_repository`]: [`ListRepository`] — lists the documents a store holds.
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

pub mod lease_deletion;
pub mod lease_repository;
pub mod list_repository;
pub mod read_list_repository;
pub mod read_repository;
pub mod read_write_repository;
pub mod write_repository;

pub use lease_deletion::LeaseDeletion;
pub use lease_repository::LeaseRepository;
pub use list_repository::ListRepository;
pub use read_list_repository::ReadListRepository;
pub use read_repository::ReadRepository;
pub use read_write_repository::ReadWriteRepository;
pub use write_repository::WriteRepository;
