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
//! - `postgres`: The setup of the Postgres tests of the adapters. Only the unit tests compile it.

#[cfg(test)]
pub mod contracts;
pub mod fixtures;
#[cfg(test)]
pub mod postgres;
