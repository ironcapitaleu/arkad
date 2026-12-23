//! # Average Shares Concepts
//!
//! Provides [`AverageSharesConcept`], the weighted average shares of the disclosure
//! `AverageShares`.

use crate::core::elements::{Cadence, Measured, Timed};

innermost_concepts! {
    /// The average number of common shares outstanding over a period, weighted by time.
    ///
    /// A company divides its earnings by it to get earnings per share. The diluted average also
    /// counts securities that can become common shares. Neither average adds to a line
    /// of a statement or adds over periods. Each value is in `shares`.
    pub enum AverageSharesConcept in Disclosure(DisclosureConcept::AverageShares) {
        /// The weighted average shares of basic earnings per share.
        WeightedAverageSharesBasic => "Weighted Average Shares (Basic)",
        /// The weighted average shares of diluted earnings per share.
        WeightedAverageSharesDiluted => "Weighted Average Shares (Diluted)",
    }
}

impl Measured for AverageSharesConcept {
    fn unit(self) -> &'static str {
        "shares"
    }
}

impl Timed for AverageSharesConcept {
    /// Gives [`Cadence::WhenFiled`]: a company that files the average only per class has no value
    /// for the whole company.
    fn cadence(self) -> Cadence {
        match self {
            Self::WeightedAverageSharesBasic | Self::WeightedAverageSharesDiluted => {
                Cadence::WhenFiled
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_average_shares_concept() {
        implements_auto_traits::<AverageSharesConcept>();
    }

    #[test]
    fn should_give_shares_as_the_unit_for_weighted_average_shares_basic() {
        let element = AverageSharesConcept::WeightedAverageSharesBasic.element();

        let expected_result = Some("shares");

        let result = element.unit();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cadence_when_filed_for_both_averages() {
        let basic = AverageSharesConcept::WeightedAverageSharesBasic.element();
        let diluted = AverageSharesConcept::WeightedAverageSharesDiluted.element();

        let expected_result = (Cadence::WhenFiled, Cadence::WhenFiled);

        let result = (basic.cadence(), diluted.cadence());

        assert_eq!(result, expected_result);
    }
}
