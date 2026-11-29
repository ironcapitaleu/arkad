//! # Test Utilities
//!
//! Shared test-only helpers and fixtures for the `storage` crate, compiled only under
//! `#[cfg(test)]`.
//!
//! ## Modules
//!
//! - [`contracts`]: The checks that every implementor of a persistence trait passes.
//! - [`fixtures`]: Reusable test doubles for the persistence traits.

pub mod contracts;
pub mod fixtures;
