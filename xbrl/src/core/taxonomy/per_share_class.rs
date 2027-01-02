//! # Per-Share Class Rules
//!
//! Provides the [`PerShareClassRules`] trait, which a plug-in implements next to [`Taxonomy`] to find an amount per share
//! that the filer reports only per class of shares, or only in two parts.
//!
//! The rules are data. The core runs them, so it names no concept and no member of a taxonomy.

use serde::Serialize;

use super::Taxonomy;
use crate::core::concept::ConceptName;
use crate::core::elements::CanonicalElementKind;
use crate::core::rule::RuleId;

/// The rules that find an amount per share that the filer reports only per class of shares, or only in two parts.
///
/// A plug-in without such rules does not implement this trait.
///
/// # Required Traits
///
/// - [`Taxonomy`]: a candidate carries the release of its plug-in.
pub trait PerShareClassRules: Taxonomy {
    /// Returns the rules, at most one per standard concept.
    fn per_share_class_rules(&self) -> &[PerShareClassRule];

    /// Returns the rules that add two parts, at most one per standard concept.
    fn per_share_sum_rules(&self) -> &[PerShareSumRule];
}

/// The rule that takes the value of a class of shares as one standard concept.
///
/// [`add_class_values`](crate::core::per_share_class::add_class_values) applies it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct PerShareClassRule {
    /// The standard concept.
    pub element: CanonicalElementKind,
    /// The ID of the rule, of the kind [`RuleId::SHARE_CLASS_KIND`].
    pub rule: RuleId,
    /// The elements that report the amount, in priority order.
    pub concepts: Vec<ConceptName>,
    /// The elements of the average number of shares that divides the amount, in priority order.
    pub average_shares: Vec<ConceptName>,
    /// The elements of the income that belongs to the common stock, in any order.
    pub incomes: Vec<ConceptName>,
    /// The axes of the classes, without a prefix, in priority order.
    pub axes: &'static [&'static str],
    /// The member for the common stock without a class.
    pub common_stock: &'static str,
    /// The other members for the common stock without a class, or for the units of the limited partners.
    pub other_common_stock: &'static [&'static str],
    /// The member for the first class of the common stock.
    pub first_class: &'static str,
    /// The word in lowercase that the name of a member with the first class contains, for example `classa` for the members
    /// `CommonClassA` and `CommonClassAAndClassB`.
    pub first_class_word: &'static str,
    /// The words in lowercase that the name of the only class of a filing contains if it is the main one, for example `classa`
    /// or `unitscommon`.
    pub only_class_words: &'static [&'static str],
    /// The words in lowercase of the members that are no common stock, for example `preferred`.
    pub ignored_words: &'static [&'static str],
    /// The words in lowercase of the members that split the common stock by the right to give the shares back, for
    /// example `redeem`. No class with such a member is the main one.
    pub redemption_words: &'static [&'static str],
    /// The words in lowercase of the members that can stand for several shares, for example `deposit`.
    pub depositary_words: &'static [&'static str],
}

/// The rule that adds the amounts per share of the continuing and the discontinued operations.
///
/// [`add_per_share_sums`](crate::core::per_share_sum::add_per_share_sums) applies it. Each list of elements is in priority
/// order, except where its field says otherwise.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct PerShareSumRule {
    /// The standard concept.
    pub element: CanonicalElementKind,
    /// The ID of the rule, of the kind [`RuleId::PROVEN_SUM_KIND`].
    pub rule: RuleId,
    /// The elements of the amount per share of the continuing operations.
    pub continuing: Vec<ConceptName>,
    /// The elements of the amount per share of the discontinued operations.
    pub discontinued: Vec<ConceptName>,
    /// The elements of the average number of shares that divides both amounts.
    pub average_shares: Vec<ConceptName>,
    /// The elements of the income that belongs to the common stock, after the dividends of the preferred stock, in any order.
    pub common_stock_incomes: Vec<ConceptName>,
    /// The element of the income that stands for the one of the common stock if the filing does not report that one.
    pub net_income: ConceptName,
    /// The elements of the income of the discontinued operations, in any order.
    pub discontinued_incomes: Vec<ConceptName>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_per_share_class_rule() {
        implements_auto_traits::<PerShareClassRule>();
    }

    #[test]
    const fn should_implement_auto_traits_for_per_share_sum_rule() {
        implements_auto_traits::<PerShareSumRule>();
    }
}
