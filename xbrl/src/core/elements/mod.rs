//! # Standard Concepts
//!
//! Provides [`CanonicalElementKind`], the standard concept set, and the traits that describe one
//! concept: [`Concept`], [`Measured`], [`Placed`], [`Summed`], and [`Timed`].
//!
//! The concepts nest by statement and disclosure, as the errors of `sec` nest by level:
//!
//! - [`CanonicalElementKind`] holds a [`StatementConcept`] or a [`DisclosureConcept`].
//! - [`StatementConcept`] holds a [`BalanceSheetConcept`], an [`IncomeStatementConcept`], or a
//!   [`CashFlowConcept`].
//! - [`DisclosureConcept`] holds a [`PerShareConcept`], a [`DebtMaturityConcept`], a
//!   [`ShareCountConcept`], or an [`AverageSharesConcept`].
//!
//! Each level converts up with `From` and down with `TryFrom`.
//!
//! ## Modules
//!
//! - [`disclosure`]: The concepts outside the trees of the statements.
//! - [`roll_up`]: The placements and the groups of the roll-up tree.
//! - [`statement`]: The concepts of the three statements, with their placements and groups.
//!
//! ## Usage
//!
//! ```rust
//! use xbrl::core::elements::{CanonicalElementKind, IncomeStatementConcept};
//!
//! let element = IncomeStatementConcept::NetIncome.element();
//!
//! let expected_result = Ok(IncomeStatementConcept::NetIncome);
//!
//! let result = IncomeStatementConcept::try_from(element);
//!
//! assert_eq!(result, expected_result);
//! ```

use std::fmt;
use std::str::FromStr;

use serde::{Serialize, Serializer};

use super::invalid_value::{InvalidValue, InvalidValueReason};

#[macro_use]
mod macros;

pub mod disclosure;
pub mod roll_up;
pub mod statement;

pub use disclosure::{
    AverageSharesConcept, DebtMaturityConcept, PerShareConcept, ShareCountConcept, ShareKind,
    ShareMeasure,
};
pub use roll_up::{Group, GroupKind, GroupName, Placement, Weight};
pub use statement::{BalanceSheetConcept, CashFlowConcept, IncomeStatementConcept};

/// A standard concept: the top of the concept hierarchy.
///
/// The datasets store the name of the innermost variant, from [`Concept::name`], such as
/// `NetIncome`. They never store the label of `Display`, such as `Net Income`. `Serialize` writes the name, and
/// [`FromStr`] parses it back.
///
/// `Ord` sorts by statement first, then by the order of the variants in the enum of the concept.
///
/// # Examples
///
/// ```rust
/// use xbrl::core::elements::{CanonicalElementKind, IncomeStatementConcept};
///
/// let name = "NetIncome";
///
/// let expected_result = Ok(IncomeStatementConcept::NetIncome.element());
///
/// let result = name.parse::<CanonicalElementKind>();
///
/// assert_eq!(result, expected_result);
/// ```
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CanonicalElementKind {
    /// A concept of a statement, with a place in the roll-up tree of that statement.
    Statement(StatementConcept),
    /// A concept of a disclosure, outside the trees of the statements.
    Disclosure(DisclosureConcept),
}

/// One standard concept of an innermost enum, such as [`BalanceSheetConcept`].
pub trait Concept: Copy + Eq + 'static {
    /// Every variant, in the order of the enum.
    const ALL: &'static [Self];

    /// Returns the stored name, such as `NetIncome`: the name of the variant.
    fn name(self) -> &'static str;

    /// Returns the label for people, such as `Net Income`.
    fn label(self) -> &'static str;
}

/// A concept with a place in the roll-up tree of a statement.
///
/// A concept of a disclosure has no placement, so its enum implements [`Concept`] only.
pub trait Placed: Concept {
    /// Returns the group and the weight of the concept, or [`Placement::Top`].
    fn placement(self) -> Placement;
}

/// The role of a concept in the sum of its disclosure.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SumRole {
    /// The total that the parts add up to.
    Total,
    /// A part of the total.
    Part,
}

/// A concept of a disclosure whose values add up to a total of the same disclosure.
pub trait Summed: Concept {
    /// The name of the sum, such as `debt-maturities`: the `reason` of its finding.
    const SUM_NAME: &'static str;

    /// The tolerance of the check in basis points of the largest absolute value in the group.
    const TOLERANCE_BASIS_POINTS: u32;

    /// Returns whether the concept is the total or a part.
    fn role(self) -> SumRole;
}

/// The dates at which a concept has values.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cadence {
    /// Every period that the entity reports.
    EveryPeriod,
    /// Only the fiscal year ends.
    FiscalYearEnd,
    /// Any period, and no period is expected. A period without a value is no gap.
    WhenFiled,
}

/// A concept whose enum gives the cadence of each variant.
///
/// [`CanonicalElementKind::cadence`] gives [`Cadence::EveryPeriod`] for a concept whose enum does
/// not implement this trait.
pub trait Timed: Concept {
    /// Returns the dates at which the concept has values.
    fn cadence(self) -> Cadence;
}

/// A concept whose values all have one unit, such as a count of shares.
///
/// [`CanonicalElementKind::unit`] gives `None` for a concept whose enum does not implement this
/// trait. Tiers 1 and 2 give a concept with a unit no candidate from a fact in another unit.
pub trait Measured: Concept {
    /// Returns the unit of each value in its text form, such as `shares`.
    fn unit(self) -> &'static str;
}

middle_concepts! {
    /// A concept of a statement.
    pub enum StatementConcept in Statement {
        /// A concept of the balance sheet.
        BalanceSheet(BalanceSheetConcept),
        /// A concept of the income statement, comprehensive income included.
        IncomeStatement(IncomeStatementConcept),
        /// A concept of the cash flow statement.
        CashFlow(CashFlowConcept),
    }

    /// A concept of a disclosure.
    pub enum DisclosureConcept in Disclosure {
        /// A per-share amount, such as earnings per share.
        PerShare(PerShareConcept),
        /// The maturity ladder of long-term debt and its total.
        DebtMaturities(DebtMaturityConcept): Summed + Timed,
        /// A count of shares, such as the shares outstanding.
        ShareCount(ShareCountConcept): Measured + Timed,
        /// The weighted average shares of earnings per share.
        AverageShares(AverageSharesConcept): Measured + Timed,
    }
}

impl CanonicalElementKind {
    /// Returns the stored name of the concept, such as `NetIncome`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Statement(concept) => concept.name(),
            Self::Disclosure(concept) => concept.name(),
        }
    }

    /// Returns the label for people of the concept, such as `Net Income`.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Statement(concept) => concept.label(),
            Self::Disclosure(concept) => concept.label(),
        }
    }
}

impl fmt::Display for CanonicalElementKind {
    /// Writes the label for people, such as `Net Income`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl Serialize for CanonicalElementKind {
    /// Writes the stored name, such as `NetIncome`.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl FromStr for CanonicalElementKind {
    type Err = InvalidValue;

    /// Parses the stored name, such as `NetIncome`, back to its concept.
    ///
    /// # Errors
    ///
    /// Returns an [`InvalidValue`] with [`InvalidValueReason::NoMatchingName`] if no concept has
    /// the input as its name. A label, such as `Net Income`, is no name.
    fn from_str(input: &str) -> Result<Self, Self::Err> {
        INNERMOST
            .iter()
            .flat_map(|elements| elements.iter())
            .copied()
            .find(|element| element.name() == input)
            .ok_or_else(|| {
                InvalidValue::new(
                    "CanonicalElementKind",
                    InvalidValueReason::NoMatchingName("standard concept"),
                    input,
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_canonical_element_kind() {
        implements_auto_traits::<CanonicalElementKind>();
    }

    #[test]
    fn should_match_innermost_when_parsing_the_name_of_every_concept_back() {
        let elements: Vec<CanonicalElementKind> = INNERMOST.concat();

        // The expected result is INNERMOST itself, the reference path: 128 written-out entries
        // would repeat the enums.
        let expected_result: Vec<Result<CanonicalElementKind, InvalidValue>> =
            elements.iter().copied().map(Ok).collect();

        let result: Vec<Result<CanonicalElementKind, InvalidValue>> = elements
            .iter()
            .map(|element| element.name().parse())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_one_distinct_name_per_concept_for_the_128_concepts_in_innermost() {
        let elements: Vec<CanonicalElementKind> = INNERMOST.concat();

        let expected_result = (128, 128);

        let result = (
            elements.len(),
            elements
                .iter()
                .map(|element| element.name())
                .collect::<BTreeSet<_>>()
                .len(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_every_period_when_the_enum_of_the_concept_does_not_implement_timed() {
        let element = IncomeStatementConcept::NetIncome.element();

        let expected_result = Cadence::EveryPeriod;

        let result = element.cadence();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_unit_when_the_enum_of_the_concept_does_not_implement_measured() {
        let element = IncomeStatementConcept::NetIncome.element();

        let expected_result = None;

        let result = element.unit();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_unit_when_measured_follows_another_trait_in_the_list() {
        let concept = ShareCountConcept::SharesOutstanding;

        let expected_result = Some("shares");

        let result = unit_of!(concept; Summed, Timed, Measured);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_the_name_when_no_concept_has_it() {
        let name = "Expenses";

        let expected_result = Err(InvalidValue::new(
            "CanonicalElementKind",
            InvalidValueReason::NoMatchingName("standard concept"),
            name,
        ));

        let result = name.parse::<CanonicalElementKind>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_the_label_when_it_differs_from_the_name() {
        let label = "Net Income";

        let expected_result = Err(InvalidValue::new(
            "CanonicalElementKind",
            InvalidValueReason::NoMatchingName("standard concept"),
            label,
        ));

        let result = label.parse::<CanonicalElementKind>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_serialize_the_name_of_the_innermost_variant_for_net_income() {
        let element = IncomeStatementConcept::NetIncome.element();

        let expected_result = Some("\"NetIncome\"".to_owned());

        let result = serde_json::to_string(&element).ok();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_display_the_label_for_net_income() {
        let element = IncomeStatementConcept::NetIncome.element();

        let expected_result = "Net Income";

        let result = element.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_sort_by_statement_first_then_by_concept_when_sorting_elements() {
        let mut elements = vec![
            PerShareConcept::EarningsPerShareBasic.element(),
            CashFlowConcept::OperatingCashFlow.element(),
            IncomeStatementConcept::Revenue.element(),
            BalanceSheetConcept::RetainedEarnings.element(),
            BalanceSheetConcept::Assets.element(),
        ];

        let expected_result = vec![
            BalanceSheetConcept::Assets.element(),
            BalanceSheetConcept::RetainedEarnings.element(),
            IncomeStatementConcept::Revenue.element(),
            CashFlowConcept::OperatingCashFlow.element(),
            PerShareConcept::EarningsPerShareBasic.element(),
        ];

        elements.sort();
        let result = elements;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_equal_element_when_converting_up_one_level_at_a_time() {
        let concept = BalanceSheetConcept::Assets;

        let expected_result = concept.element();

        let result = CanonicalElementKind::from(StatementConcept::from(concept));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_back_the_element_when_converting_down_to_another_statement() {
        let element = IncomeStatementConcept::Revenue.element();

        let expected_result = Err(element);

        let result = BalanceSheetConcept::try_from(element);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_back_the_element_when_converting_a_disclosure_down_to_a_statement() {
        let element = PerShareConcept::EarningsPerShareDiluted.element();

        let expected_result = Err(element);

        let result = StatementConcept::try_from(element);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_back_the_concept_when_converting_down_to_another_innermost_enum() {
        let concept = StatementConcept::from(CashFlowConcept::DividendsPaid);

        let expected_result = Err(concept);

        let result = IncomeStatementConcept::try_from(concept);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_convert_down_one_level_when_the_disclosure_holds_the_concept() {
        let concept = DisclosureConcept::PerShare(PerShareConcept::EarningsPerShareBasic);

        let expected_result = Ok(PerShareConcept::EarningsPerShareBasic);

        let result = PerShareConcept::try_from(concept);

        assert_eq!(result, expected_result);
    }
}
