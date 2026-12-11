//! # Postgres
//!
//! Provides the Postgres client that the Postgres adapters of other crates share: the
//! [`PgConfig`] and the [`PgPool`] built from it, the [`PgClient`] and the [`PgTransaction`] that
//! run statements, the [`PgRow`] of a result, and the [`FailedPostgresOperation`] that turns into a storage error.
//! Only the feature `postgres` compiles this module.
//!
//! Every statement runs as an unnamed statement in one round trip, through `query_typed` of
//! `tokio-postgres`. No method prepares a named statement, so every statement works through the
//! transaction pooler of Supabase. The client holds no table and no SQL of one crate. With
//! `sslmode=require`, the client connects over TLS and trusts only the root certificates of its
//! [`PgConfig`].
//!
//! ## Modules
//!
//! - [`constants`]: The time limits of the pool and of each statement.
//! - [`pg_config`]: The [`PgConfig`] of a pool, and the [`InvalidDatabaseUrl`] and
//!   [`InvalidRootCertificate`] errors.
//! - [`failed_postgres_operation`]: The [`FailedPostgresOperation`] of a statement, and its conversion into a storage error.
//! - [`pg_pool`]: The [`PgPool`], the [`PgClient`] and [`PgTransaction`] it gives, and the
//!   [`MissingRootCertificate`] error.
//! - [`pg_row`]: The [`PgRow`] of a result.
//!
//! ## Usage
//!
//! An adapter binds each parameter with its Postgres type. The `?` turns a [`FailedPostgresOperation`] into the
//! [`ReadError`](crate::ReadError) or the [`WriteError`](crate::WriteError) of the port:
//!
//! ```rust,no_run
//! use std::num::NonZeroUsize;
//!
//! use storage::ReadError;
//! use storage::implementations::repository::postgres::{PgConfig, PgPool, Type};
//!
//! async fn count_keys(url: &str) -> Result<i64, ReadError> {
//!     let max_size = NonZeroUsize::new(4)
//!         .expect("Given a hardcoded size above zero, the creation should always succeed");
//!     let config = PgConfig::new(url, max_size)
//!         .expect("Given the URL of the local stack, the parse should always succeed");
//!     let pool = PgPool::new(&config)
//!         .expect("Given a URL with `sslmode=disable`, building the pool should always succeed");
//!     let client = pool.client().await?;
//!     let environment = "test";
//!     let row = client
//!         .query_one(
//!             "SELECT count(*) AS keys FROM access.api_keys WHERE environment = $1",
//!             &[(&environment, Type::TEXT)],
//!         )
//!         .await?;
//!     Ok(row.get("keys")?)
//! }
//! ```

pub mod constants;
pub mod failed_postgres_operation;
pub mod pg_config;
pub mod pg_pool;
pub mod pg_row;

pub use failed_postgres_operation::FailedPostgresOperation;
pub use pg_config::{InvalidDatabaseUrl, InvalidRootCertificate, PgConfig};
pub use pg_pool::{MissingRootCertificate, PgClient, PgPool, PgTransaction};
pub use pg_row::PgRow;
/// The traits and the type that bind a parameter and read a column, so an adapter names no type
/// of `tokio-postgres`.
pub use tokio_postgres::types::{FromSql, ToSql, Type};

/// A parameter of a statement: the value and its Postgres type.
pub type PgParam<'value> = (&'value (dyn ToSql + Sync), Type);

/// Returns the text of `error` and of each error in its source chain, joined by `: `.
///
/// The text of a driver error alone names no cause, such as the option with a bad value of a
/// parse error, or the certificate check of a failed TLS handshake.
fn error_text(error: &tokio_postgres::Error) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}
