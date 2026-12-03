//! # Test Utilities
//!
//! Shared test-only helpers and fixtures for the `api` crate. The unit tests and the `test-fixtures`
//! feature compile them, so the integration tests can use them too.
//!
//! ## Modules
//!
//! - `contracts`: The checks that every implementor of a persistence port passes. Only the unit
//!   tests compile them, because they need the dev-dependency `pretty_assertions`.
//! - [`fixtures`]: Reusable test doubles for the ports of the crate.

#[cfg(test)]
pub mod contracts;
pub mod fixtures;
