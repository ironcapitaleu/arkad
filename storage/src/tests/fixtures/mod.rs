//! # Common Test Fixtures
//!
//! Reusable test doubles and sample records for building `storage` tests.
//!
//! ## Modules
//!
//! - `fake_access_token_source`: An access token source of the GCS client that gives a fixed
//!   answer. Only the feature `gcs` compiles it.
//! - [`fake_account_plan_repository`]: A fake
//!   [`AccountPlanRepository`](crate::AccountPlanRepository) that holds the plan of each
//!   subscribed account.
//! - [`fake_api_key_repository`]: A fake [`ApiKeyRepository`](crate::ApiKeyRepository) that
//!   keeps its keys in memory.
//! - [`fake_entity_resolver`]: A fake [`EntityResolver`](crate::EntityResolver) that holds dated
//!   company identifier rows.
//! - `fake_gcs_server`: A local HTTP server that answers in order and records each request, for
//!   the tests of the GCS client. Only the feature `gcs` compiles it.
//! - [`fake_listing_resolver`]: A fake [`ListingResolver`](crate::ListingResolver) that holds
//!   dated listing identifier rows.
//! - [`fake_lease_repository`]: A fake [`LeaseRepository`](crate::LeaseRepository) that keeps its
//!   leases in memory.
//! - [`fake_list_repository`]: A fake that lists and reads its seeded entries, in byte order of
//!   the key text.
//! - [`fake_quota_store`]: A fake [`QuotaStore`](crate::QuotaStore) that counts in memory, and
//!   the clock that sets its time.
//! - [`fake_read_repository`]: A fake [`ReadRepository`](crate::ReadRepository) initialized
//!   with key-to-record entries.
//! - [`fake_read_write_repository`]: A fake that implements both
//!   [`ReadRepository`](crate::ReadRepository) and [`WriteRepository`](crate::WriteRepository),
//!   and round-trips a record.
//! - [`fake_write_repository`]: A fake [`WriteRepository`](crate::WriteRepository) that records
//!   what it persists.
//! - [`identifier_row`]: One dated identifier row of any level of identity, for the fake
//!   resolvers.
//! - [`sample_document`]: A document type that exists only for tests, and fixed metadata of it.
//! - [`ticker`]: A future that counts how often the task polls it while another future runs.

#[cfg(feature = "gcs")]
pub mod fake_access_token_source;
pub mod fake_account_plan_repository;
pub mod fake_api_key_repository;
pub mod fake_entity_resolver;
#[cfg(feature = "gcs")]
pub mod fake_gcs_server;
pub mod fake_lease_repository;
pub mod fake_list_repository;
pub mod fake_listing_resolver;
pub mod fake_quota_store;
pub mod fake_read_repository;
pub mod fake_read_write_repository;
pub mod fake_write_repository;
pub mod identifier_row;
pub mod sample_document;
pub mod ticker;
