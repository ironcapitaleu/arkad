//! # Export Job
//!
//! Provides the binary `gold-export`, the Cloud Run job that exports the static JSON files of the
//! frontend.
//!
//! The binary is a stub. It exports no file and exits with status 0.

/// The allocator of the binary on `x86_64`. The allocator of musl, the libc of the static build,
/// makes the memory of a run with many threads grow, and slows the run. On another architecture,
/// the binary keeps the allocator of its libc.
#[cfg(target_arch = "x86_64")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

// The test build of the binary flags the empty `main` as a `const fn` candidate. Rust does not
// allow a `const` `main`.
#[allow(clippy::missing_const_for_fn)]
fn main() {}
