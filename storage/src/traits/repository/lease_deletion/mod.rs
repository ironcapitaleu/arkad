//! # Lease Deletion
//!
//! Provides [`LeaseDeletion`], the port through which the holder of a lease deletes it, so the next
//! run of the job kind does not wait for its expiry.
//!
//! ## Usage
//!
//! A step that failed after it took the lease deletes the lease with its generation:
//!
//! ```rust
//! use storage::{JobKind, LeaseDeletion, LeaseError, LeaseGeneration};
//!
//! async fn free_the_lease<S: LeaseDeletion>(
//!     repository: &S,
//!     kind: &JobKind,
//!     generation: LeaseGeneration,
//! ) -> Result<(), LeaseError> {
//!     repository.delete(kind, generation).await
//! }
//! ```

use async_trait::async_trait;

use crate::error::LeaseError;
use crate::shared::{JobKind, LeaseGeneration};

/// Deletes the lease of a job kind, if the lease still has the generation of the caller.
///
/// It is separate from [`LeaseRepository`](crate::LeaseRepository), so a caller that only takes
/// and reads leases has no delete in scope.
#[async_trait]
pub trait LeaseDeletion: Send + Sync {
    /// Deletes the lease of the job kind if its generation is `generation`.
    ///
    /// After the delete, the job kind has no lease, and the next acquire writes a new generation.
    /// If the job kind has no lease, the call changes nothing and succeeds.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`LeaseError::StaleLeaseGeneration`] if a lease of another generation holds the job kind.
    ///   The repository changes nothing.
    /// - [`LeaseError::Backend`] if the repository cannot read or delete the lease.
    async fn delete(&self, kind: &JobKind, generation: LeaseGeneration) -> Result<(), LeaseError>;
}
