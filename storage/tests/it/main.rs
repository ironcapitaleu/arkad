//! # Integration Tests of `storage`
//!
//! One binary holds every integration test of the crate, so the crate links one test binary.
//! Each module is one test file. Its own `//!` docstring lists its external dependencies.

mod filesystem_repository;
