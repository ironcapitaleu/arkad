//! # Share Count Concepts
//!
//! Provides [`ShareCountConcept`], the counts of shares of the disclosure `ShareCount`.

use crate::core::elements::Measured;

innermost_concepts! {
    /// A count of shares. It adds to no line of a statement, and each value is in `shares`.
    pub enum ShareCountConcept in Disclosure(DisclosureConcept::ShareCount) {
        /// The number of common shares outstanding at an instant.
        SharesOutstanding => "Shares Outstanding",
    }
}

impl Measured for ShareCountConcept {
    fn unit(self) -> &'static str {
        match self {
            Self::SharesOutstanding => "shares",
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_share_count_concept() {
        implements_auto_traits::<ShareCountConcept>();
    }

    #[test]
    fn should_give_shares_as_the_unit_for_shares_outstanding() {
        let element = ShareCountConcept::SharesOutstanding.element();

        let expected_result = Some("shares");

        let result = element.unit();

        assert_eq!(result, expected_result);
    }
}
