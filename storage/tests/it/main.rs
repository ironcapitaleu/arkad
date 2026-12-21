//! # Integration Tests of `storage`
//!
//! This binary holds every integration test of the crate, except a test that sets its own
//! `#[global_allocator]`. Each module is one test file. Its own `//!` docstring lists its
//! external dependencies.

mod filesystem_repository;
