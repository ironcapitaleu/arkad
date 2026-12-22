//! # Share Count Concepts
//!
//! Provides [`ShareCountConcept`], the counts of shares of the disclosure `ShareCount`, with the
//! [`ShareKind`] and the [`ShareMeasure`] of each count.

use crate::core::elements::{Cadence, Measured, Timed};

innermost_concepts! {
    /// A count of shares. It adds to no line of a statement, and each value is in `shares`.
    ///
    /// A count of shares bought covers a period. Every other count holds at an instant.
    pub enum ShareCountConcept in Disclosure(DisclosureConcept::ShareCount) {
        /// The number of common shares outstanding at an instant.
        SharesOutstanding => "Shares Outstanding",
        /// The number of common shares issued, treasury shares included.
        CommonSharesIssued => "Common Shares Issued",
        /// The number of common shares that the company is allowed to issue.
        CommonSharesAuthorized => "Common Shares Authorized",
        /// The number of preferred shares outstanding.
        PreferredSharesOutstanding => "Preferred Shares Outstanding",
        /// The number of preferred shares issued.
        PreferredSharesIssued => "Preferred Shares Issued",
        /// The number of preferred shares that the company is allowed to issue.
        PreferredSharesAuthorized => "Preferred Shares Authorized",
        /// The number of redeemable shares outstanding.
        RedeemableSharesOutstanding => "Redeemable Shares Outstanding",
        /// The number of redeemable shares issued.
        RedeemableSharesIssued => "Redeemable Shares Issued",
        /// The number of redeemable shares that the company is allowed to issue.
        RedeemableSharesAuthorized => "Redeemable Shares Authorized",
        /// The number of shares outstanding of a stock that the element does not name.
        UnspecifiedSharesOutstanding => "Shares Outstanding of Unspecified Stock",
        /// The number of shares issued of a stock that the element does not name.
        UnspecifiedSharesIssued => "Shares Issued of Unspecified Stock",
        /// The number of shares held in treasury.
        TreasurySharesHeld => "Treasury Shares Held",
        /// The number of common shares held in treasury.
        CommonTreasurySharesHeld => "Common Treasury Shares Held",
        /// The number of preferred shares held in treasury.
        PreferredTreasurySharesHeld => "Preferred Treasury Shares Held",
        /// The number of shares bought in a period and held in treasury.
        SharesBoughtIntoTreasury => "Shares Bought Into Treasury",
        /// The number of shares bought back in a period, not retired and not held in treasury.
        SharesBoughtBack => "Shares Bought Back",
        /// The number of shares bought and retired in a period.
        SharesBoughtAndRetired => "Shares Bought and Retired",
    }
}

/// The stock that a share count counts.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShareKind {
    /// Common stock.
    Common,
    /// Preferred stock.
    Preferred,
    /// Stock that the company can be forced to buy back for cash or other assets.
    Redeemable,
    /// Stock that the company bought back and holds.
    Treasury,
}

/// What a share count says about the stock.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShareMeasure {
    /// The shares that holders own.
    Outstanding,
    /// The shares that the company issued.
    Issued,
    /// The shares that the company is allowed to issue.
    Authorized,
    /// The shares that the company holds.
    Held,
    /// The shares bought in a period and held in treasury.
    BoughtIntoTreasury,
    /// The shares bought back in a period, not retired and not held in treasury.
    BoughtBack,
    /// The shares bought and retired in a period.
    BoughtAndRetired,
}

impl ShareCountConcept {
    /// Returns the stock that the count counts, or `None` if the filed element does not name it.
    #[must_use]
    pub const fn kind(self) -> Option<ShareKind> {
        match self {
            Self::SharesOutstanding | Self::CommonSharesIssued | Self::CommonSharesAuthorized => {
                Some(ShareKind::Common)
            }
            Self::PreferredSharesOutstanding
            | Self::PreferredSharesIssued
            | Self::PreferredSharesAuthorized => Some(ShareKind::Preferred),
            Self::RedeemableSharesOutstanding
            | Self::RedeemableSharesIssued
            | Self::RedeemableSharesAuthorized => Some(ShareKind::Redeemable),
            Self::UnspecifiedSharesOutstanding
            | Self::UnspecifiedSharesIssued
            | Self::SharesBoughtIntoTreasury
            | Self::SharesBoughtBack
            | Self::SharesBoughtAndRetired => None,
            Self::TreasurySharesHeld
            | Self::CommonTreasurySharesHeld
            | Self::PreferredTreasurySharesHeld => Some(ShareKind::Treasury),
        }
    }

    /// Returns what the count says about the stock.
    #[must_use]
    pub const fn measure(self) -> ShareMeasure {
        match self {
            Self::SharesOutstanding
            | Self::PreferredSharesOutstanding
            | Self::RedeemableSharesOutstanding
            | Self::UnspecifiedSharesOutstanding => ShareMeasure::Outstanding,
            Self::CommonSharesIssued
            | Self::PreferredSharesIssued
            | Self::RedeemableSharesIssued
            | Self::UnspecifiedSharesIssued => ShareMeasure::Issued,
            Self::CommonSharesAuthorized
            | Self::PreferredSharesAuthorized
            | Self::RedeemableSharesAuthorized => ShareMeasure::Authorized,
            Self::TreasurySharesHeld
            | Self::CommonTreasurySharesHeld
            | Self::PreferredTreasurySharesHeld => ShareMeasure::Held,
            Self::SharesBoughtIntoTreasury => ShareMeasure::BoughtIntoTreasury,
            Self::SharesBoughtBack => ShareMeasure::BoughtBack,
            Self::SharesBoughtAndRetired => ShareMeasure::BoughtAndRetired,
        }
    }
}

impl Measured for ShareCountConcept {
    fn unit(self) -> &'static str {
        "shares"
    }
}

impl Timed for ShareCountConcept {
    /// Gives [`Cadence::EveryPeriod`] for the common shares outstanding, and
    /// [`Cadence::WhenFiled`] for every other count.
    fn cadence(self) -> Cadence {
        match self {
            Self::SharesOutstanding => Cadence::EveryPeriod,
            Self::CommonSharesIssued
            | Self::CommonSharesAuthorized
            | Self::PreferredSharesOutstanding
            | Self::PreferredSharesIssued
            | Self::PreferredSharesAuthorized
            | Self::RedeemableSharesOutstanding
            | Self::RedeemableSharesIssued
            | Self::RedeemableSharesAuthorized
            | Self::UnspecifiedSharesOutstanding
            | Self::UnspecifiedSharesIssued
            | Self::TreasurySharesHeld
            | Self::CommonTreasurySharesHeld
            | Self::PreferredTreasurySharesHeld
            | Self::SharesBoughtIntoTreasury
            | Self::SharesBoughtBack
            | Self::SharesBoughtAndRetired => Cadence::WhenFiled,
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::elements::Concept;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_share_count_concept() {
        implements_auto_traits::<ShareCountConcept>();
    }

    #[test]
    const fn should_implement_auto_traits_for_share_kind() {
        implements_auto_traits::<ShareKind>();
    }

    #[test]
    const fn should_implement_auto_traits_for_share_measure() {
        implements_auto_traits::<ShareMeasure>();
    }

    #[test]
    fn should_give_shares_as_the_unit_for_shares_outstanding() {
        let element = ShareCountConcept::SharesOutstanding.element();

        let expected_result = Some("shares");

        let result = element.unit();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_kind_and_the_measure_for_each_concept() {
        use ShareCountConcept as C;
        use ShareKind as K;
        use ShareMeasure as M;
        let concepts = ShareCountConcept::ALL;

        let expected_result = vec![
            (C::SharesOutstanding, Some(K::Common), M::Outstanding),
            (C::CommonSharesIssued, Some(K::Common), M::Issued),
            (C::CommonSharesAuthorized, Some(K::Common), M::Authorized),
            (
                C::PreferredSharesOutstanding,
                Some(K::Preferred),
                M::Outstanding,
            ),
            (C::PreferredSharesIssued, Some(K::Preferred), M::Issued),
            (
                C::PreferredSharesAuthorized,
                Some(K::Preferred),
                M::Authorized,
            ),
            (
                C::RedeemableSharesOutstanding,
                Some(K::Redeemable),
                M::Outstanding,
            ),
            (C::RedeemableSharesIssued, Some(K::Redeemable), M::Issued),
            (
                C::RedeemableSharesAuthorized,
                Some(K::Redeemable),
                M::Authorized,
            ),
            (C::UnspecifiedSharesOutstanding, None, M::Outstanding),
            (C::UnspecifiedSharesIssued, None, M::Issued),
            (C::TreasurySharesHeld, Some(K::Treasury), M::Held),
            (C::CommonTreasurySharesHeld, Some(K::Treasury), M::Held),
            (C::PreferredTreasurySharesHeld, Some(K::Treasury), M::Held),
            (C::SharesBoughtIntoTreasury, None, M::BoughtIntoTreasury),
            (C::SharesBoughtBack, None, M::BoughtBack),
            (C::SharesBoughtAndRetired, None, M::BoughtAndRetired),
        ];

        let result: Vec<(C, Option<K>, M)> = concepts
            .iter()
            .map(|concept| (*concept, concept.kind(), concept.measure()))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_every_period_only_for_the_common_shares_outstanding() {
        let concepts = ShareCountConcept::ALL;

        let expected_result = vec![ShareCountConcept::SharesOutstanding];

        let result: Vec<ShareCountConcept> = concepts
            .iter()
            .copied()
            .filter(|concept| concept.element().cadence() == Cadence::EveryPeriod)
            .collect();

        assert_eq!(result, expected_result);
    }
}
