//! # Release Store Traits
//!
//! Provides the [`ReleaseReader`] and [`ReleaseStore`] traits.
//!
//! ## Modules
//!
//! - [`release_reader`]: The [`ReleaseReader`] port.
//! - [`release_store`]: The [`ReleaseStore`] port.

pub mod release_reader;
pub mod release_store;

pub use release_reader::ReleaseReader;
pub use release_store::ReleaseStore;
