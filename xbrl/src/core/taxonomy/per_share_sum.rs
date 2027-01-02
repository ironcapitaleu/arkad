//! # Per-Share Sum Rules
//!
//! Provides the [`PerShareSumRules`] trait, which a plug-in implements next to [`Taxonomy`] to find an amount per share
//! that the filer reports only in two parts: the amounts of the continuing and of the discontinued operations.
//!
//! The rules are data. The core runs them, so it names no concept of a taxonomy.

use serde::Serialize;

use super::Taxonomy;
use crate::core::concept::ConceptName;
use crate::core::elements::CanonicalElementKind;
use crate::core::rule::RuleId;

/// The rules that find an amount per share that the filer reports only in two parts.
///
/// A plug-in without such rules does not implement this trait.
///
/// # Required Traits
///
/// - [`Taxonomy`]: a candidate carries the release of its plug-in.
pub trait PerShareSumRules: Taxonomy {
    /// Returns the rules, at most one per standard concept.
    fn per_share_sum_rules(&self) -> &[PerShareSumRule];
}

/// The rule that adds the amounts per share of the continuing and the discontinued operations.
///
/// [`add_per_share_sums`](crate::core::per_share_sum::add_per_share_sums) applies it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct PerShareSumRule {
    /// The standard concept.
    pub element: CanonicalElementKind,
    /// The ID of the rule, of the kind [`RuleId::PROVEN_SUM_KIND`].
    pub rule: RuleId,
    /// The elements of the amount per share of the continuing operations, in priority order.
    pub continuing: Vec<ConceptName>,
    /// The elements of the amount per share of the discontinued operations, in priority order.
    pub discontinued: Vec<ConceptName>,
    /// The elements of the average number of shares that divides both amounts, in priority order.
    pub average_shares: Vec<ConceptName>,
    /// The elements of the income that the whole amount divides, in priority order. An income after the dividends of the
    /// preferred stock comes before the net income.
    pub incomes: Vec<ConceptName>,
    /// The elements of the income of the discontinued operations, in any order.
    pub discontinued_incomes: Vec<ConceptName>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_per_share_sum_rule() {
        implements_auto_traits::<PerShareSumRule>();
    }
}
