//! # Stored Submissions Constants
//!
//! Provides the parts of the key of a stored `submissions` document.

/// The start of the key of a stored `submissions` document, before the 10-digit CIK.
pub const SUBMISSIONS_KEY_PREFIX: &str = "sec/submissions/CIK";

/// The end of the key of a stored `submissions` document, after the 10-digit CIK.
pub const SUBMISSIONS_KEY_SUFFIX: &str = ".json";
