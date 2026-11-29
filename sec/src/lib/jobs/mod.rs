//! # Jobs
//!
//! Provides the code of the jobs that write the datasets in steps: a plan step lists the units of
//! a run, and each task of a worker step writes one unit of the plan.
//!
//! ## Modules
//!
//! - [`plan`]: The storage of the plans that the jobs share, and the expiry of their lease.
//! - [`series`]: The plan of the series job.
//! - [`transform`]: The transform jobs and the source of their units.

pub mod plan;
pub mod series;
pub mod transform;
