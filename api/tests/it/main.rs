//! # Integration Tests of `api`
//!
//! One binary holds every integration test of the crate, so the crate links one test binary.
//! Each module is one test file. Its own `//!` docstring lists its external dependencies.

mod account_api_keys;
mod authenticated_account;
mod companies;
mod concepts;
mod env_file;
mod health;
mod internal_docs;
mod json_log;
mod not_found;
mod openapi;
mod request_id;
mod supabase_token_verifier;
