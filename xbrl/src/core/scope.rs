//! # Scope
//!
//! Provides [`Scope`], how the coverage of a value differs from its standard concept.

use std::fmt;
use std::str::FromStr;

use super::invalid_value::{InvalidValue, InvalidValueReason};

/// How the coverage of a value differs from its standard concept.
///
/// A value with no scope covers the full scope of its standard concept. An alias, a part, a
/// balance line rule, or a share class rule of a plug-in names the scope of each value that covers less or more.
///
/// # Examples
///
/// ```
/// use std::str::FromStr;
///
/// use xbrl::core::scope::Scope;
///
/// let input = "ExcludesRestrictedCash";
///
/// let expected_result = Ok(Scope::ExcludesRestrictedCash);
///
/// let result = Scope::from_str(input);
///
/// assert_eq!(result, expected_result);
/// ```
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub enum Scope {
    /// A cash value that leaves out restricted cash, from a concept before ASU 2016-18, for
    /// example `CashAndCashEquivalentsPeriodIncreaseDecrease`.
    ExcludesRestrictedCash,
    /// A debt value that also holds the finance lease obligations, for example from
    /// `LongTermDebtAndCapitalLeaseObligationsIncludingCurrentMaturities`.
    IncludesFinanceLeases,
    /// A buyback value that is the cost of the shares the company took into its treasury, not the cash
    /// it paid, from `TreasuryStockValueAcquiredCostMethod`. It can hold shares withheld for the taxes
    /// of employees.
    CostOfTreasuryShares,
    /// A value of the future policy benefits that also holds the unpaid claims, from
    /// `LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense`.
    IncludesUnpaidClaims,
    /// A value of the cash line of a balance sheet that can also hold restricted cash, for example from
    /// `CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents`.
    CanIncludeRestrictedCash,
    /// An amount per share that the filer reports only per class of shares, for example the earnings per share of class A.
    PerShareClass,
}

impl Scope {
    /// Every scope, in declaration order.
    const ALL: [Self; 6] = [
        Self::ExcludesRestrictedCash,
        Self::IncludesFinanceLeases,
        Self::CostOfTreasuryShares,
        Self::IncludesUnpaidClaims,
        Self::CanIncludeRestrictedCash,
        Self::PerShareClass,
    ];
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExcludesRestrictedCash => write!(f, "ExcludesRestrictedCash"),
            Self::IncludesFinanceLeases => write!(f, "IncludesFinanceLeases"),
            Self::CostOfTreasuryShares => write!(f, "CostOfTreasuryShares"),
            Self::IncludesUnpaidClaims => write!(f, "IncludesUnpaidClaims"),
            Self::CanIncludeRestrictedCash => write!(f, "CanIncludeRestrictedCash"),
            Self::PerShareClass => write!(f, "PerShareClass"),
        }
    }
}

impl FromStr for Scope {
    type Err = InvalidValue;

    /// Parses the name that [`Scope`] displays, for example `ExcludesRestrictedCash`.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidValue`] with [`InvalidValueReason::NoMatchingName`] if no scope has the
    /// input as its name.
    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|scope| scope.to_string() == input)
            .ok_or_else(|| {
                InvalidValue::new("Scope", InvalidValueReason::NoMatchingName("scope"), input)
            })
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_scope() {
        implements_auto_traits::<Scope>();
    }

    #[test]
    fn should_display_the_variant_name_for_excludes_restricted_cash() {
        let scope = Scope::ExcludesRestrictedCash;

        let expected_result = "ExcludesRestrictedCash";

        let result = scope.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_display_the_variant_name_for_includes_finance_leases() {
        let scope = Scope::IncludesFinanceLeases;

        let expected_result = "IncludesFinanceLeases";

        let result = scope.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_display_the_variant_name_for_cost_of_treasury_shares() {
        let scope = Scope::CostOfTreasuryShares;

        let expected_result = "CostOfTreasuryShares";

        let result = scope.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_display_the_variant_name_for_includes_unpaid_claims() {
        let scope = Scope::IncludesUnpaidClaims;

        let expected_result = "IncludesUnpaidClaims";

        let result = scope.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_display_the_variant_name_for_can_include_restricted_cash() {
        let scope = Scope::CanIncludeRestrictedCash;

        let expected_result = "CanIncludeRestrictedCash";

        let result = scope.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_display_the_variant_name_for_per_share_class() {
        let scope = Scope::PerShareClass;

        let expected_result = "PerShareClass";

        let result = scope.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_parse_each_scope_back_when_the_input_is_its_display_name() {
        let names: Vec<String> = Scope::ALL.iter().map(ToString::to_string).collect();

        let expected_result = vec![
            Ok(Scope::ExcludesRestrictedCash),
            Ok(Scope::IncludesFinanceLeases),
            Ok(Scope::CostOfTreasuryShares),
            Ok(Scope::IncludesUnpaidClaims),
            Ok(Scope::CanIncludeRestrictedCash),
            Ok(Scope::PerShareClass),
        ];

        let result: Vec<Result<Scope, InvalidValue>> =
            names.iter().map(|name| Scope::from_str(name)).collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_no_scope_has_the_input_as_its_name() {
        let input = "IncludesRestrictedCash";

        let expected_result = Err(InvalidValue::new(
            "Scope",
            InvalidValueReason::NoMatchingName("scope"),
            "IncludesRestrictedCash",
        ));

        let result = Scope::from_str(input);

        assert_eq!(result, expected_result);
    }
}
