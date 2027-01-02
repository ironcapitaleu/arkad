//! # Balance Sheet Concepts
//!
//! Provides [`BalanceSheetConcept`] and its placements. Provides [`BalanceSheetGroup`] and
//! [`GROUPS`], the groups whose parent is a balance sheet concept.

use crate::core::elements::Placed;
use crate::core::elements::roll_up::{Group, GroupKind, Placement, Weight};

innermost_concepts! {
    /// A standard concept of the balance sheet. Each value is an instant.
    pub enum BalanceSheetConcept in Statement(StatementConcept::BalanceSheet) {
        /// Total assets.
        Assets => "Assets",
        /// Current assets subtotal.
        CurrentAssets => "Current Assets",
        /// Non-current assets subtotal.
        NonCurrentAssets => "Non-Current Assets",
        /// Cash and cash equivalents.
        CashAndEquivalents => "Cash and Equivalents",
        /// Short-term investments.
        ShortTermInvestments => "Short-Term Investments",
        /// Accounts receivable (net).
        AccountsReceivable => "Accounts Receivable",
        /// Inventory (net).
        Inventory => "Inventory",
        /// Property, plant, and equipment (net).
        PropertyPlantEquipment => "Property, Plant & Equipment",
        /// Goodwill.
        Goodwill => "Goodwill",
        /// Intangible assets (net, excluding goodwill).
        IntangibleAssets => "Intangible Assets",
        /// Right-of-use assets of operating leases.
        OperatingLeaseAssets => "Operating Lease Assets",
        /// Total liabilities, temporary equity, and equity.
        LiabilitiesAndEquity => "Liabilities and Equity",
        /// Total liabilities.
        Liabilities => "Liabilities",
        /// Temporary equity, such as redeemable stock, including the portion of the
        /// noncontrolling interest.
        TemporaryEquity => "Temporary Equity",
        /// Stockholders' equity, including the portion of the noncontrolling interest.
        Equity => "Equity",
        /// Current liabilities subtotal.
        CurrentLiabilities => "Current Liabilities",
        /// Non-current liabilities subtotal.
        NonCurrentLiabilities => "Non-Current Liabilities",
        /// Accounts payable (current).
        AccountsPayable => "Accounts Payable",
        /// Short-term borrowings and current maturities of long-term debt, including current
        /// finance lease obligations.
        ShortTermDebt => "Short-Term Debt",
        /// Accrued liabilities (current).
        AccruedLiabilities => "Accrued Liabilities",
        /// Deferred revenue from contracts with customers (current).
        DeferredRevenue => "Deferred Revenue",
        /// Operating lease liabilities (current).
        OperatingLeaseLiabilitiesCurrent => "Operating Lease Liabilities (Current)",
        /// Long-term debt.
        LongTermDebt => "Long-Term Debt",
        /// Operating lease liabilities (non-current).
        OperatingLeaseLiabilitiesNonCurrent => "Operating Lease Liabilities (Non-Current)",
        /// Deferred tax liabilities, net of deferred tax assets.
        DeferredTaxLiabilities => "Deferred Tax Liabilities",
        /// Stockholders' equity attributable to the parent.
        EquityAttributableToParent => "Equity Attributable to Parent",
        /// Equity of the noncontrolling interest.
        NoncontrollingInterest => "Noncontrolling Interest",
        /// Additional paid-in capital.
        AdditionalPaidInCapital => "Additional Paid-In Capital",
        /// Retained earnings (accumulated deficit).
        RetainedEarnings => "Retained Earnings",
        /// Treasury stock, at cost. The value is positive.
        TreasuryStock => "Treasury Stock",
        /// Accumulated other comprehensive income (loss), net of tax.
        AccumulatedOtherComprehensiveIncome => "Accumulated Other Comprehensive Income",
        /// Cash on hand and the noninterest-bearing balances of a bank at other banks.
        CashAndDueFromBanks => "Cash and Due from Banks",
        /// Interest-bearing deposits of a bank at other banks, including the central bank.
        InterestBearingDepositsInBanks => "Interest-Bearing Deposits in Banks",
        /// Interest-bearing deposits of a bank at other banks that the bank does not count as cash. A
        /// date has this value or the one of [`InterestBearingDepositsInBanks`](Self::InterestBearingDepositsInBanks),
        /// never both.
        DepositsOutsideCash => "Interest-Bearing Deposits Outside Cash",
        /// Debt securities that are available for sale, at fair value.
        AvailableForSaleSecurities => "Securities Available for Sale",
        /// Debt securities that are held to maturity, after the allowance for credit losses. If the
        /// filing does not report that amount without accrued interest, the value is the amount
        /// before the allowance.
        HeldToMaturitySecurities => "Securities Held to Maturity",
        /// Loans and leases of a bank, after the allowance for credit losses.
        LoansNet => "Loans, Net of the Allowance",
        /// Deposits of the customers of a bank, a liability.
        Deposits => "Deposits",
        /// Total investments of an insurer, including the short-term investments.
        Investments => "Total Investments",
        /// Premiums that policyholders owe to an insurer. If the filing does not report that line,
        /// the value can also hold other receivables.
        PremiumsReceivable => "Premiums Receivable",
        /// Amounts that reinsurers owe to an insurer. If the filing reports no total, the value
        /// leaves out the prepaid reinsurance premiums.
        ReinsuranceRecoverables => "Reinsurance Recoverables",
        /// Costs to acquire insurance policies that the insurer has not yet expensed.
        DeferredPolicyAcquisitionCosts => "Deferred Policy Acquisition Costs",
        /// Assets that an insurer holds in separate accounts for its policyholders.
        SeparateAccountAssets => "Separate Account Assets",
        /// Claims that an insurer has not yet paid, and the expenses to settle them.
        UnpaidClaims => "Unpaid Claims and Claim Expenses",
        /// Benefits that an insurer expects to pay on its long-duration contracts. If the filing
        /// reports only one line for these benefits and the unpaid claims, the value holds both.
        FuturePolicyBenefits => "Future Policy Benefits",
        /// Premiums that an insurer received for coverage that it has not yet provided.
        UnearnedPremiums => "Unearned Premiums",
        /// Balances that policyholders hold in their contracts with an insurer. If the filing does not
        /// report that line, the value can also hold other policyholder funds.
        PolicyholderFunds => "Policyholder Account Balances",
        /// Liabilities of an insurer to the policyholders of its separate accounts.
        SeparateAccountLiabilities => "Separate Account Liabilities",
    }
}

group_names! {
    /// A group whose parent is a balance sheet concept.
    pub enum BalanceSheetGroup in BalanceSheet {
        /// The group whose parent is [`BalanceSheetConcept::Assets`].
        Assets => "assets",
        /// The group whose parent is [`BalanceSheetConcept::CurrentAssets`].
        CurrentAssets => "current-assets",
        /// The group whose parent is [`BalanceSheetConcept::NonCurrentAssets`].
        NonCurrentAssets => "non-current-assets",
        /// The group whose parent is [`BalanceSheetConcept::LiabilitiesAndEquity`].
        LiabilitiesAndEquity => "liabilities-and-equity",
        /// The group whose parent is [`BalanceSheetConcept::Liabilities`].
        Liabilities => "liabilities",
        /// The group whose parent is [`BalanceSheetConcept::CurrentLiabilities`].
        CurrentLiabilities => "current-liabilities",
        /// The group whose parent is [`BalanceSheetConcept::NonCurrentLiabilities`].
        NonCurrentLiabilities => "non-current-liabilities",
        /// The group whose parent is [`BalanceSheetConcept::Equity`].
        Equity => "equity",
        /// The group whose parent is [`BalanceSheetConcept::EquityAttributableToParent`].
        EquityAttributableToParent => "equity-attributable-to-parent",
        /// The group of a bank whose parent is [`BalanceSheetConcept::CashAndEquivalents`].
        BankCash => "bank-cash",
        /// The group of a bank whose parent is [`BalanceSheetConcept::Assets`].
        BankAssets => "bank-assets",
        /// The group of a bank whose parent is [`BalanceSheetConcept::Liabilities`].
        BankLiabilities => "bank-liabilities",
        /// The group of an insurer whose parent is [`BalanceSheetConcept::Assets`].
        InsurerAssets => "insurer-assets",
        /// The group of an insurer whose parent is [`BalanceSheetConcept::Liabilities`].
        InsurerLiabilities => "insurer-liabilities",
    }
}

impl Placed for BalanceSheetConcept {
    fn placement(self) -> Placement {
        match self {
            Self::Assets | Self::LiabilitiesAndEquity => Placement::Top,
            Self::CurrentAssets | Self::NonCurrentAssets => {
                Placement::child(BalanceSheetGroup::Assets.name(), Weight::Plus)
            }
            Self::CashAndEquivalents
            | Self::ShortTermInvestments
            | Self::AccountsReceivable
            | Self::Inventory => {
                Placement::child(BalanceSheetGroup::CurrentAssets.name(), Weight::Plus)
            }
            Self::PropertyPlantEquipment
            | Self::Goodwill
            | Self::IntangibleAssets
            | Self::OperatingLeaseAssets => {
                Placement::child(BalanceSheetGroup::NonCurrentAssets.name(), Weight::Plus)
            }
            Self::Liabilities | Self::Equity => {
                Placement::child(BalanceSheetGroup::LiabilitiesAndEquity.name(), Weight::Plus)
            }
            Self::TemporaryEquity => Placement::child_zero_if_absent(
                BalanceSheetGroup::LiabilitiesAndEquity.name(),
                Weight::Plus,
            ),
            Self::CurrentLiabilities | Self::NonCurrentLiabilities => {
                Placement::child(BalanceSheetGroup::Liabilities.name(), Weight::Plus)
            }
            Self::AccountsPayable
            | Self::ShortTermDebt
            | Self::AccruedLiabilities
            | Self::DeferredRevenue
            | Self::OperatingLeaseLiabilitiesCurrent => {
                Placement::child(BalanceSheetGroup::CurrentLiabilities.name(), Weight::Plus)
            }
            Self::LongTermDebt
            | Self::OperatingLeaseLiabilitiesNonCurrent
            | Self::DeferredTaxLiabilities => Placement::child(
                BalanceSheetGroup::NonCurrentLiabilities.name(),
                Weight::Plus,
            ),
            Self::EquityAttributableToParent => {
                Placement::child(BalanceSheetGroup::Equity.name(), Weight::Plus)
            }
            Self::NoncontrollingInterest => {
                Placement::child_zero_if_absent(BalanceSheetGroup::Equity.name(), Weight::Plus)
            }
            Self::AdditionalPaidInCapital
            | Self::RetainedEarnings
            | Self::AccumulatedOtherComprehensiveIncome => Placement::child(
                BalanceSheetGroup::EquityAttributableToParent.name(),
                Weight::Plus,
            ),
            Self::TreasuryStock => Placement::child(
                BalanceSheetGroup::EquityAttributableToParent.name(),
                Weight::Minus,
            ),
            Self::CashAndDueFromBanks | Self::InterestBearingDepositsInBanks => {
                Placement::child(BalanceSheetGroup::BankCash.name(), Weight::Plus)
            }
            Self::DepositsOutsideCash
            | Self::AvailableForSaleSecurities
            | Self::HeldToMaturitySecurities
            | Self::LoansNet => {
                Placement::child(BalanceSheetGroup::BankAssets.name(), Weight::Plus)
            }
            Self::Deposits => {
                Placement::child(BalanceSheetGroup::BankLiabilities.name(), Weight::Plus)
            }
            Self::Investments
            | Self::PremiumsReceivable
            | Self::ReinsuranceRecoverables
            | Self::DeferredPolicyAcquisitionCosts
            | Self::SeparateAccountAssets => {
                Placement::child(BalanceSheetGroup::InsurerAssets.name(), Weight::Plus)
            }
            Self::UnpaidClaims
            | Self::FuturePolicyBenefits
            | Self::UnearnedPremiums
            | Self::PolicyholderFunds
            | Self::SeparateAccountLiabilities => {
                Placement::child(BalanceSheetGroup::InsurerLiabilities.name(), Weight::Plus)
            }
        }
    }
}

/// The groups of every company whose parent is a balance sheet concept.
///
/// The list holds no group of a bank or an insurer. [`BANK_GROUPS`] and [`INSURER_GROUPS`] hold
/// them. The list follows the order of the first row that names each group in the table of the
/// balance sheet.
pub const GROUPS: &[Group] = &[
    Group {
        name: BalanceSheetGroup::Assets.name(),
        parent: BalanceSheetConcept::Assets.element(),
        kind: GroupKind::Breakdown,
        closed: true,
    },
    Group {
        name: BalanceSheetGroup::CurrentAssets.name(),
        parent: BalanceSheetConcept::CurrentAssets.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
    Group {
        name: BalanceSheetGroup::NonCurrentAssets.name(),
        parent: BalanceSheetConcept::NonCurrentAssets.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
    Group {
        name: BalanceSheetGroup::LiabilitiesAndEquity.name(),
        parent: BalanceSheetConcept::LiabilitiesAndEquity.element(),
        kind: GroupKind::Breakdown,
        closed: true,
    },
    Group {
        name: BalanceSheetGroup::Liabilities.name(),
        parent: BalanceSheetConcept::Liabilities.element(),
        kind: GroupKind::Breakdown,
        closed: true,
    },
    Group {
        name: BalanceSheetGroup::CurrentLiabilities.name(),
        parent: BalanceSheetConcept::CurrentLiabilities.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
    Group {
        name: BalanceSheetGroup::NonCurrentLiabilities.name(),
        parent: BalanceSheetConcept::NonCurrentLiabilities.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
    Group {
        name: BalanceSheetGroup::Equity.name(),
        parent: BalanceSheetConcept::Equity.element(),
        kind: GroupKind::Breakdown,
        closed: true,
    },
    Group {
        name: BalanceSheetGroup::EquityAttributableToParent.name(),
        parent: BalanceSheetConcept::EquityAttributableToParent.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
];

/// The groups of a bank whose parent is a balance sheet concept.
pub const BANK_GROUPS: &[Group] = &[
    Group {
        name: BalanceSheetGroup::BankCash.name(),
        parent: BalanceSheetConcept::CashAndEquivalents.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
    Group {
        name: BalanceSheetGroup::BankAssets.name(),
        parent: BalanceSheetConcept::Assets.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
    Group {
        name: BalanceSheetGroup::BankLiabilities.name(),
        parent: BalanceSheetConcept::Liabilities.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
];

/// The groups of an insurer whose parent is a balance sheet concept.
pub const INSURER_GROUPS: &[Group] = &[
    Group {
        name: BalanceSheetGroup::InsurerAssets.name(),
        parent: BalanceSheetConcept::Assets.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
    Group {
        name: BalanceSheetGroup::InsurerLiabilities.name(),
        parent: BalanceSheetConcept::Liabilities.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
];

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::elements::{CanonicalElementKind, Concept};

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_balance_sheet_concept() {
        implements_auto_traits::<BalanceSheetConcept>();
    }

    // The test writes out the placement of every concept in one place, so a concept that moves
    // fails it. A split by group would need a filter, and a concept outside every filter would pass.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn should_place_every_balance_sheet_concept_as_the_table_gives_it() {
        let concepts = BalanceSheetConcept::ALL;

        let expected_result = vec![
            (BalanceSheetConcept::Assets, Placement::Top),
            (
                BalanceSheetConcept::CurrentAssets,
                Placement::child(BalanceSheetGroup::Assets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::NonCurrentAssets,
                Placement::child(BalanceSheetGroup::Assets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::CashAndEquivalents,
                Placement::child(BalanceSheetGroup::CurrentAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::ShortTermInvestments,
                Placement::child(BalanceSheetGroup::CurrentAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::AccountsReceivable,
                Placement::child(BalanceSheetGroup::CurrentAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::Inventory,
                Placement::child(BalanceSheetGroup::CurrentAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::PropertyPlantEquipment,
                Placement::child(BalanceSheetGroup::NonCurrentAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::Goodwill,
                Placement::child(BalanceSheetGroup::NonCurrentAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::IntangibleAssets,
                Placement::child(BalanceSheetGroup::NonCurrentAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::OperatingLeaseAssets,
                Placement::child(BalanceSheetGroup::NonCurrentAssets.name(), Weight::Plus),
            ),
            (BalanceSheetConcept::LiabilitiesAndEquity, Placement::Top),
            (
                BalanceSheetConcept::Liabilities,
                Placement::child(BalanceSheetGroup::LiabilitiesAndEquity.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::TemporaryEquity,
                Placement::child_zero_if_absent(
                    BalanceSheetGroup::LiabilitiesAndEquity.name(),
                    Weight::Plus,
                ),
            ),
            (
                BalanceSheetConcept::Equity,
                Placement::child(BalanceSheetGroup::LiabilitiesAndEquity.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::CurrentLiabilities,
                Placement::child(BalanceSheetGroup::Liabilities.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::NonCurrentLiabilities,
                Placement::child(BalanceSheetGroup::Liabilities.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::AccountsPayable,
                Placement::child(BalanceSheetGroup::CurrentLiabilities.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::ShortTermDebt,
                Placement::child(BalanceSheetGroup::CurrentLiabilities.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::AccruedLiabilities,
                Placement::child(BalanceSheetGroup::CurrentLiabilities.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::DeferredRevenue,
                Placement::child(BalanceSheetGroup::CurrentLiabilities.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::OperatingLeaseLiabilitiesCurrent,
                Placement::child(BalanceSheetGroup::CurrentLiabilities.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::LongTermDebt,
                Placement::child(
                    BalanceSheetGroup::NonCurrentLiabilities.name(),
                    Weight::Plus,
                ),
            ),
            (
                BalanceSheetConcept::OperatingLeaseLiabilitiesNonCurrent,
                Placement::child(
                    BalanceSheetGroup::NonCurrentLiabilities.name(),
                    Weight::Plus,
                ),
            ),
            (
                BalanceSheetConcept::DeferredTaxLiabilities,
                Placement::child(
                    BalanceSheetGroup::NonCurrentLiabilities.name(),
                    Weight::Plus,
                ),
            ),
            (
                BalanceSheetConcept::EquityAttributableToParent,
                Placement::child(BalanceSheetGroup::Equity.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::NoncontrollingInterest,
                Placement::child_zero_if_absent(BalanceSheetGroup::Equity.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::AdditionalPaidInCapital,
                Placement::child(
                    BalanceSheetGroup::EquityAttributableToParent.name(),
                    Weight::Plus,
                ),
            ),
            (
                BalanceSheetConcept::RetainedEarnings,
                Placement::child(
                    BalanceSheetGroup::EquityAttributableToParent.name(),
                    Weight::Plus,
                ),
            ),
            (
                BalanceSheetConcept::TreasuryStock,
                Placement::child(
                    BalanceSheetGroup::EquityAttributableToParent.name(),
                    Weight::Minus,
                ),
            ),
            (
                BalanceSheetConcept::AccumulatedOtherComprehensiveIncome,
                Placement::child(
                    BalanceSheetGroup::EquityAttributableToParent.name(),
                    Weight::Plus,
                ),
            ),
            (
                BalanceSheetConcept::CashAndDueFromBanks,
                Placement::child(BalanceSheetGroup::BankCash.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::InterestBearingDepositsInBanks,
                Placement::child(BalanceSheetGroup::BankCash.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::DepositsOutsideCash,
                Placement::child(BalanceSheetGroup::BankAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::AvailableForSaleSecurities,
                Placement::child(BalanceSheetGroup::BankAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::HeldToMaturitySecurities,
                Placement::child(BalanceSheetGroup::BankAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::LoansNet,
                Placement::child(BalanceSheetGroup::BankAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::Deposits,
                Placement::child(BalanceSheetGroup::BankLiabilities.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::Investments,
                Placement::child(BalanceSheetGroup::InsurerAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::PremiumsReceivable,
                Placement::child(BalanceSheetGroup::InsurerAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::ReinsuranceRecoverables,
                Placement::child(BalanceSheetGroup::InsurerAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::DeferredPolicyAcquisitionCosts,
                Placement::child(BalanceSheetGroup::InsurerAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::SeparateAccountAssets,
                Placement::child(BalanceSheetGroup::InsurerAssets.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::UnpaidClaims,
                Placement::child(BalanceSheetGroup::InsurerLiabilities.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::FuturePolicyBenefits,
                Placement::child(BalanceSheetGroup::InsurerLiabilities.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::UnearnedPremiums,
                Placement::child(BalanceSheetGroup::InsurerLiabilities.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::PolicyholderFunds,
                Placement::child(BalanceSheetGroup::InsurerLiabilities.name(), Weight::Plus),
            ),
            (
                BalanceSheetConcept::SeparateAccountLiabilities,
                Placement::child(BalanceSheetGroup::InsurerLiabilities.name(), Weight::Plus),
            ),
        ];

        let result: Vec<(BalanceSheetConcept, Placement)> = concepts
            .iter()
            .map(|concept| (*concept, concept.placement()))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_kebab_case_name_for_every_balance_sheet_group() {
        let groups = BalanceSheetGroup::ALL;

        let expected_result = vec![
            "assets",
            "current-assets",
            "non-current-assets",
            "liabilities-and-equity",
            "liabilities",
            "current-liabilities",
            "non-current-liabilities",
            "equity",
            "equity-attributable-to-parent",
            "bank-cash",
            "bank-assets",
            "bank-liabilities",
            "insurer-assets",
            "insurer-liabilities",
        ];

        let result: Vec<&str> = groups.iter().map(|group| group.as_str()).collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_each_balance_sheet_group_the_parent_kind_and_closure_of_the_table() {
        let groups = GROUPS;

        let expected_result = vec![
            (
                "assets",
                BalanceSheetConcept::Assets.element(),
                GroupKind::Breakdown,
                true,
            ),
            (
                "current-assets",
                BalanceSheetConcept::CurrentAssets.element(),
                GroupKind::Breakdown,
                false,
            ),
            (
                "non-current-assets",
                BalanceSheetConcept::NonCurrentAssets.element(),
                GroupKind::Breakdown,
                false,
            ),
            (
                "liabilities-and-equity",
                BalanceSheetConcept::LiabilitiesAndEquity.element(),
                GroupKind::Breakdown,
                true,
            ),
            (
                "liabilities",
                BalanceSheetConcept::Liabilities.element(),
                GroupKind::Breakdown,
                true,
            ),
            (
                "current-liabilities",
                BalanceSheetConcept::CurrentLiabilities.element(),
                GroupKind::Breakdown,
                false,
            ),
            (
                "non-current-liabilities",
                BalanceSheetConcept::NonCurrentLiabilities.element(),
                GroupKind::Breakdown,
                false,
            ),
            (
                "equity",
                BalanceSheetConcept::Equity.element(),
                GroupKind::Breakdown,
                true,
            ),
            (
                "equity-attributable-to-parent",
                BalanceSheetConcept::EquityAttributableToParent.element(),
                GroupKind::Breakdown,
                false,
            ),
        ];

        let result: Vec<(&str, CanonicalElementKind, GroupKind, bool)> = groups
            .iter()
            .map(|group| (group.name.as_str(), group.parent, group.kind, group.closed))
            .collect();

        assert_eq!(result, expected_result);
    }
}
