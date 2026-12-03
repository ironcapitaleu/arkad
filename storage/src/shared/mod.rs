//! # Shared
//!
//! Provides the types that the backends and the callers of the crate both use.
//!
//! ## Modules
//!
//! - [`company_id`]: The [`CompanyId`], the internal key of a company.
//! - [`company_identifier`]: The [`CompanyIdentifier`], a `(scheme, value)` pair that names a
//!   company, and its [`CompanyScheme`].
//! - [`crc32c`](mod@crc32c): The [`Crc32c`] checksum of a stored object, and the [`InvalidCrc32c`]
//!   for a string that is not one.
//! - [`job_kind`]: The [`JobKind`] that names the jobs writing one unit key, and the
//!   [`InvalidJobKind`] for a string that is not a job kind.
//! - [`lease`]: The [`Lease`] that names the one run of a job kind that can write, and its
//!   [`LeaseGeneration`].
//! - [`listing_id`]: The [`ListingId`], the internal key of a listing.
//! - [`listing_identifier`]: The [`ListingIdentifier`], a `(scheme, value)` pair that names a
//!   listing, and its [`ListingScheme`].
//! - [`mic`]: The [`Mic`] of ISO 10383 that names an exchange, and the [`InvalidMic`] for a string
//!   that is not a MIC.
//! - [`sha256`]: The [`Sha256Digest`] of a byte slice, and the [`InvalidSha256Digest`] for a
//!   string that is not a digest.

pub mod company_id;
pub mod company_identifier;
pub mod crc32c;
pub mod job_kind;
pub mod lease;
pub mod listing_id;
pub mod listing_identifier;
pub mod mic;
pub mod sha256;

pub use company_id::CompanyId;
pub use company_identifier::{CompanyIdentifier, CompanyScheme};
pub use crc32c::{Crc32c, InvalidCrc32c};
pub use job_kind::{InvalidJobKind, JobKind};
pub use lease::{Lease, LeaseGeneration};
pub use listing_id::ListingId;
pub use listing_identifier::{ListingIdentifier, ListingScheme};
pub use mic::{InvalidMic, Mic};
pub use sha256::{InvalidSha256Digest, Sha256Digest};
