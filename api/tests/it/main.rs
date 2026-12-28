//! # Integration Tests of `api`
//!
//! This binary holds every integration test of the crate, except a test that sets its own
//! `#[global_allocator]`. Each module is one test file. Its own `//!` docstring lists its
//! external dependencies.

mod account_api_keys;
mod account_usage;
mod authenticated_account;
mod companies;
mod concepts;
mod env_file;
mod health;
mod http_company_data_source;
mod internal_docs;
mod json_log;
mod mcp;
mod not_found;
mod openapi;
mod request_id;
mod supabase_token_verifier;
mod website_access;
