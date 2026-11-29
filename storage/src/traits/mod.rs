//! # Traits
//!
//! Provides the backend-agnostic traits every storage implementation satisfies.
//!
//! ## Modules
//!
//! - [`repository`]: The traits for reading and writing records, for listing documents, for
//!   taking a lease, for storing API keys, for counting calls against a quota, and for reading
//!   the plan of an account.
//! - [`resolver`]: The ports that return the internal key of a subject for one of its
//!   identifiers.

pub mod repository;
pub mod resolver;
