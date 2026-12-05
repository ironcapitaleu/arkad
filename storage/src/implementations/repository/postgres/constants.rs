//! # Postgres Constants
//!
//! Provides the time limits of the [`PgPool`](super::PgPool).

use std::time::Duration;

/// The longest time a caller waits for a free connection of the pool.
pub const POOL_WAIT_TIMEOUT: Duration = Duration::from_secs(5);

/// The longest time the pool takes to open a new connection.
pub const POOL_CREATE_TIMEOUT: Duration = Duration::from_secs(5);

/// The longest time the pool takes to check a used connection before it gives it out again.
pub const POOL_RECYCLE_TIMEOUT: Duration = Duration::from_secs(5);
