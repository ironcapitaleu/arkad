//! # Confidence
//!
//! Resolution confidence levels indicating how a value was obtained.

use std::fmt;

/// Indicates which resolution tier produced a value.
///
/// Higher tiers carry less certainty about the correctness of the resolved value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub enum Confidence {
    /// Tier 1: Resolved from the first concept of the alias list of a plug-in.
    Exact,
    /// Tier 2: Resolved from one of these:
    ///
    /// - A later concept of the alias list.
    /// - A part that the filing reports with no other part.
    /// - A part that the calculation linkbase of the filer proves to be the whole.
    /// - A line of the balance sheet that the filer reports with another element.
    /// - The basic earnings per share that the filer also labels as the diluted ones, or the reverse.
    /// - The operating expenses that replace a contradicted total.
    /// - An ESEF anchor, in a planned `ifrs` plug-in.
    Synonym,
    /// Tier 3: Derived from other standardized values by an accounting identity or a period identity. A filed amount with a
    /// sign that such an identity reverses is also derived. So is an amount per share that the income proves to be in cents.
    Derived,
    /// Tier 4: Computed as a sum along the calculation tree of a plug-in, or as the line total of a
    /// plug-in, or as the sum of the members that cover the company, or as a line of the balance sheet less a filed
    /// amount, or as the sum of the amounts per share of the continuing and the discontinued operations. The line total runs with tiers 1 and 2.
    Computed,
}

impl fmt::Display for Confidence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exact => write!(f, "Exact"),
            Self::Synonym => write!(f, "Synonym"),
            Self::Derived => write!(f, "Derived"),
            Self::Computed => write!(f, "Computed"),
        }
    }
}
