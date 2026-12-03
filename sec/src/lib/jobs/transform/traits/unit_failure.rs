//! # Unit Failure
//!
//! Provides [`UnitFailure`], the [`FailureKind`] of the error of a [`UnitWork`](super::UnitWork).

use crate::jobs::transform::FailureKind;

/// An error of a unit work that names its [`FailureKind`] for the run summary.
pub trait UnitFailure {
    /// Returns the kind of the failure.
    fn failure_kind(&self) -> FailureKind;
}
