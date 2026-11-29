//! # Traits
//!
//! Provides the traits through which the code that builds a [`GcsClient`](super::GcsClient)
//! plugs in its parts.
//!
//! ## Modules
//!
//! - [`access_token_source`]: The [`AccessTokenSource`] that gives the access token of each
//!   request.

pub mod access_token_source;

pub use access_token_source::AccessTokenSource;
