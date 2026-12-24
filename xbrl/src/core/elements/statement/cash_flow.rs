//! # Cash Flow Concepts
//!
//! Provides [`CashFlowConcept`] and its placements. Provides [`CashFlowGroup`] and [`GROUPS`],
//! the groups whose parent is a cash flow concept.

use crate::core::elements::IncomeStatementConcept;
use crate::core::elements::Placed;
use crate::core::elements::roll_up::{Group, GroupKind, Placement, Weight};
use crate::core::taxonomy::reference::PeriodType;

innermost_concepts! {
    /// A standard concept of the cash flow statement. Each value is a duration, except the values
    /// of [`CashFlowConcept::CashAndRestrictedCash`], which are instants.
    pub enum CashFlowConcept in Statement(StatementConcept::CashFlow) {
        /// The net change in cash, cash equivalents, and restricted cash, including the effect of
        /// exchange rates.
        NetChangeInCash => "Net Change in Cash",
        /// Net cash from operating activities.
        OperatingCashFlow => "Operating Cash Flow",
        /// Net cash from investing activities.
        InvestingCashFlow => "Investing Cash Flow",
        /// Net cash from financing activities.
        FinancingCashFlow => "Financing Cash Flow",
        /// The effect of exchange rates on cash, cash equivalents, and restricted cash, including
        /// the cash of disposal groups and discontinued operations.
        ExchangeRateEffect => "Exchange Rate Effect",
        /// Depreciation, depletion, and amortization: the add-back of the cash flow statement
        /// (`DepreciationDepletionAndAmortization`).
        DepreciationAmortization => "Depreciation & Amortization",
        /// Share-based compensation expense.
        ShareBasedCompensation => "Share-Based Compensation",
        /// Capital expenditures: the payments for productive assets, such as property, equipment, and
        /// software (`PaymentsToAcquireProductiveAssets`). Purchases of intangible assets count only
        /// if the filing reports them inside the total.
        CapitalExpenditures => "Capital Expenditures",
        /// Acquisitions: the payments for businesses, less the cash of the acquired businesses
        /// (`PaymentsToAcquireBusinessesNetOfCashAcquired`).
        Acquisitions => "Acquisitions",
        /// Investment purchases: the payments for securities and other investments
        /// (`PaymentsToAcquireInvestments`).
        InvestmentPurchases => "Investment Purchases",
        /// Investment proceeds: the receipts from the sale, the maturity, and the collection of
        /// investments (`ProceedsFromSaleMaturityAndCollectionsOfInvestments`).
        InvestmentProceeds => "Investment Proceeds",
        /// Dividends paid: every dividend payment, including to preferred stockholders and to
        /// the noncontrolling interest, and capital distributions (`PaymentsOfDividends`).
        DividendsPaid => "Dividends Paid",
        /// Share repurchases: the payments for the repurchase of every class of equity
        /// (`PaymentsForRepurchaseOfEquity`).
        ShareRepurchases => "Share Repurchases",
        /// Debt issued: the receipts from new debt, before repayments.
        DebtIssued => "Debt Issued",
        /// Debt repaid: the payments of debt principal.
        DebtRepaid => "Debt Repaid",
        /// Debt change: the receipts from debt less its repayments, for the debt that a filing
        /// reports as one net flow (`ProceedsFromRepaymentsOfDebt`).
        DebtChange => "Debt Change",
        /// Stock issued: the receipts from the sale of equity
        /// (`ProceedsFromIssuanceOrSaleOfEquity`).
        StockIssued => "Stock Issued",
        /// Cash, cash equivalents, and restricted cash at the end of the period, including the
        /// cash of disposal groups and discontinued operations: the balance that the statement
        /// reconciles. A period before ASU 2016-18 has no value.
        CashAndRestrictedCash => "Cash and Restricted Cash",
        /// The net cash that a bank pays out for loans. The value is positive if the loans grow.
        LoansOriginatedNet => "Net Change in Loans",
        /// The net cash that a bank receives from deposits. The value is positive if the deposits
        /// grow.
        DepositsChange => "Net Change in Deposits",
        /// Cash that policyholders pay into their contracts with an insurer.
        PolicyholderDeposits => "Policyholder Deposits",
        /// Cash that an insurer pays out of the contracts of its policyholders. The value is
        /// positive.
        PolicyholderWithdrawals => "Policyholder Withdrawals",
    }
}

group_names! {
    /// A group whose parent is a cash flow concept.
    pub enum CashFlowGroup in CashFlow {
        /// The group whose parent is [`CashFlowConcept::NetChangeInCash`].
        NetChangeInCash => "net-change-in-cash",
        /// The group whose parent is [`CashFlowConcept::OperatingCashFlow`].
        OperatingCashFlow => "operating-cash-flow",
        /// The group whose parent is [`CashFlowConcept::InvestingCashFlow`].
        InvestingCashFlow => "investing-cash-flow",
        /// The group whose parent is [`CashFlowConcept::FinancingCashFlow`].
        FinancingCashFlow => "financing-cash-flow",
        /// The group of a bank whose parent is [`CashFlowConcept::InvestingCashFlow`].
        BankInvestingCashFlow => "bank-investing-cash-flow",
        /// The group of a bank whose parent is [`CashFlowConcept::FinancingCashFlow`].
        BankFinancingCashFlow => "bank-financing-cash-flow",
        /// The group of an insurer whose parent is [`CashFlowConcept::FinancingCashFlow`].
        InsurerFinancingCashFlow => "insurer-financing-cash-flow",
    }
}

impl CashFlowConcept {
    /// Returns the period type of each value of the concept: [`PeriodType::Instant`] for
    /// [`CashFlowConcept::CashAndRestrictedCash`], and [`PeriodType::Duration`] for the others.
    #[must_use]
    pub const fn period_type(self) -> PeriodType {
        match self {
            Self::CashAndRestrictedCash => PeriodType::Instant,
            _ => PeriodType::Duration,
        }
    }
}

impl Placed for CashFlowConcept {
    fn placement(self) -> Placement {
        match self {
            Self::NetChangeInCash | Self::CashAndRestrictedCash => Placement::Top,
            Self::OperatingCashFlow | Self::InvestingCashFlow | Self::FinancingCashFlow => {
                Placement::child(CashFlowGroup::NetChangeInCash.name(), Weight::Plus)
            }
            Self::ExchangeRateEffect => {
                Placement::child_zero_if_absent(CashFlowGroup::NetChangeInCash.name(), Weight::Plus)
            }
            Self::DepreciationAmortization | Self::ShareBasedCompensation => {
                Placement::child(CashFlowGroup::OperatingCashFlow.name(), Weight::Plus)
            }
            Self::CapitalExpenditures | Self::Acquisitions | Self::InvestmentPurchases => {
                Placement::child(CashFlowGroup::InvestingCashFlow.name(), Weight::Minus)
            }
            Self::InvestmentProceeds => {
                Placement::child(CashFlowGroup::InvestingCashFlow.name(), Weight::Plus)
            }
            Self::DividendsPaid | Self::ShareRepurchases | Self::DebtRepaid => {
                Placement::child(CashFlowGroup::FinancingCashFlow.name(), Weight::Minus)
            }
            Self::LoansOriginatedNet => {
                Placement::child(CashFlowGroup::BankInvestingCashFlow.name(), Weight::Minus)
            }
            Self::DepositsChange => {
                Placement::child(CashFlowGroup::BankFinancingCashFlow.name(), Weight::Plus)
            }
            Self::PolicyholderDeposits => {
                Placement::child(CashFlowGroup::InsurerFinancingCashFlow.name(), Weight::Plus)
            }
            Self::PolicyholderWithdrawals => Placement::child(
                CashFlowGroup::InsurerFinancingCashFlow.name(),
                Weight::Minus,
            ),
            Self::DebtIssued | Self::DebtChange | Self::StockIssued => {
                Placement::child(CashFlowGroup::FinancingCashFlow.name(), Weight::Plus)
            }
        }
    }
}

/// The groups of every company whose parent is a cash flow concept.
///
/// The list holds no group of a bank or an insurer. [`BANK_GROUPS`] and [`INSURER_GROUPS`] hold them. The list follows the order of the first row
/// that names each group in the table of the cash flow statement.
///
/// `operating-cash-flow` starts from `NetIncome` of the income statement, because the indirect
/// method starts from net income.
pub const GROUPS: &[Group] = &[
    Group {
        name: CashFlowGroup::NetChangeInCash.name(),
        parent: CashFlowConcept::NetChangeInCash.element(),
        kind: GroupKind::Breakdown,
        closed: true,
    },
    Group {
        name: CashFlowGroup::OperatingCashFlow.name(),
        parent: CashFlowConcept::OperatingCashFlow.element(),
        kind: GroupKind::Step {
            start: IncomeStatementConcept::NetIncome.element(),
        },
        closed: false,
    },
    Group {
        name: CashFlowGroup::InvestingCashFlow.name(),
        parent: CashFlowConcept::InvestingCashFlow.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
    Group {
        name: CashFlowGroup::FinancingCashFlow.name(),
        parent: CashFlowConcept::FinancingCashFlow.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
];

/// The groups of a bank whose parent is a cash flow concept.
pub const BANK_GROUPS: &[Group] = &[
    Group {
        name: CashFlowGroup::BankInvestingCashFlow.name(),
        parent: CashFlowConcept::InvestingCashFlow.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
    Group {
        name: CashFlowGroup::BankFinancingCashFlow.name(),
        parent: CashFlowConcept::FinancingCashFlow.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
];

/// The groups of an insurer whose parent is a cash flow concept.
pub const INSURER_GROUPS: &[Group] = &[Group {
    name: CashFlowGroup::InsurerFinancingCashFlow.name(),
    parent: CashFlowConcept::FinancingCashFlow.element(),
    kind: GroupKind::Breakdown,
    closed: false,
}];

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::elements::Concept;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_cash_flow_concept() {
        implements_auto_traits::<CashFlowConcept>();
    }

    #[test]
    fn should_place_every_cash_flow_concept_as_the_table_gives_it() {
        let concepts = CashFlowConcept::ALL;

        let expected_result = vec![
            (CashFlowConcept::NetChangeInCash, Placement::Top),
            (
                CashFlowConcept::OperatingCashFlow,
                Placement::child(CashFlowGroup::NetChangeInCash.name(), Weight::Plus),
            ),
            (
                CashFlowConcept::InvestingCashFlow,
                Placement::child(CashFlowGroup::NetChangeInCash.name(), Weight::Plus),
            ),
            (
                CashFlowConcept::FinancingCashFlow,
                Placement::child(CashFlowGroup::NetChangeInCash.name(), Weight::Plus),
            ),
            (
                CashFlowConcept::ExchangeRateEffect,
                Placement::child_zero_if_absent(
                    CashFlowGroup::NetChangeInCash.name(),
                    Weight::Plus,
                ),
            ),
            (
                CashFlowConcept::DepreciationAmortization,
                Placement::child(CashFlowGroup::OperatingCashFlow.name(), Weight::Plus),
            ),
            (
                CashFlowConcept::ShareBasedCompensation,
                Placement::child(CashFlowGroup::OperatingCashFlow.name(), Weight::Plus),
            ),
            (
                CashFlowConcept::CapitalExpenditures,
                Placement::child(CashFlowGroup::InvestingCashFlow.name(), Weight::Minus),
            ),
            (
                CashFlowConcept::Acquisitions,
                Placement::child(CashFlowGroup::InvestingCashFlow.name(), Weight::Minus),
            ),
            (
                CashFlowConcept::InvestmentPurchases,
                Placement::child(CashFlowGroup::InvestingCashFlow.name(), Weight::Minus),
            ),
            (
                CashFlowConcept::InvestmentProceeds,
                Placement::child(CashFlowGroup::InvestingCashFlow.name(), Weight::Plus),
            ),
            (
                CashFlowConcept::DividendsPaid,
                Placement::child(CashFlowGroup::FinancingCashFlow.name(), Weight::Minus),
            ),
            (
                CashFlowConcept::ShareRepurchases,
                Placement::child(CashFlowGroup::FinancingCashFlow.name(), Weight::Minus),
            ),
            (
                CashFlowConcept::DebtIssued,
                Placement::child(CashFlowGroup::FinancingCashFlow.name(), Weight::Plus),
            ),
            (
                CashFlowConcept::DebtRepaid,
                Placement::child(CashFlowGroup::FinancingCashFlow.name(), Weight::Minus),
            ),
            (
                CashFlowConcept::DebtChange,
                Placement::child(CashFlowGroup::FinancingCashFlow.name(), Weight::Plus),
            ),
            (
                CashFlowConcept::StockIssued,
                Placement::child(CashFlowGroup::FinancingCashFlow.name(), Weight::Plus),
            ),
            (CashFlowConcept::CashAndRestrictedCash, Placement::Top),
            (
                CashFlowConcept::LoansOriginatedNet,
                Placement::child(CashFlowGroup::BankInvestingCashFlow.name(), Weight::Minus),
            ),
            (
                CashFlowConcept::DepositsChange,
                Placement::child(CashFlowGroup::BankFinancingCashFlow.name(), Weight::Plus),
            ),
            (
                CashFlowConcept::PolicyholderDeposits,
                Placement::child(CashFlowGroup::InsurerFinancingCashFlow.name(), Weight::Plus),
            ),
            (
                CashFlowConcept::PolicyholderWithdrawals,
                Placement::child(
                    CashFlowGroup::InsurerFinancingCashFlow.name(),
                    Weight::Minus,
                ),
            ),
        ];

        let result: Vec<(CashFlowConcept, Placement)> = concepts
            .iter()
            .map(|concept| (*concept, concept.placement()))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_an_instant_only_to_the_cash_at_the_end_for_every_cash_flow_concept() {
        let concepts = CashFlowConcept::ALL;

        let expected_result = vec![
            (CashFlowConcept::NetChangeInCash, PeriodType::Duration),
            (CashFlowConcept::OperatingCashFlow, PeriodType::Duration),
            (CashFlowConcept::InvestingCashFlow, PeriodType::Duration),
            (CashFlowConcept::FinancingCashFlow, PeriodType::Duration),
            (CashFlowConcept::ExchangeRateEffect, PeriodType::Duration),
            (
                CashFlowConcept::DepreciationAmortization,
                PeriodType::Duration,
            ),
            (
                CashFlowConcept::ShareBasedCompensation,
                PeriodType::Duration,
            ),
            (CashFlowConcept::CapitalExpenditures, PeriodType::Duration),
            (CashFlowConcept::Acquisitions, PeriodType::Duration),
            (CashFlowConcept::InvestmentPurchases, PeriodType::Duration),
            (CashFlowConcept::InvestmentProceeds, PeriodType::Duration),
            (CashFlowConcept::DividendsPaid, PeriodType::Duration),
            (CashFlowConcept::ShareRepurchases, PeriodType::Duration),
            (CashFlowConcept::DebtIssued, PeriodType::Duration),
            (CashFlowConcept::DebtRepaid, PeriodType::Duration),
            (CashFlowConcept::DebtChange, PeriodType::Duration),
            (CashFlowConcept::StockIssued, PeriodType::Duration),
            (CashFlowConcept::CashAndRestrictedCash, PeriodType::Instant),
            (CashFlowConcept::LoansOriginatedNet, PeriodType::Duration),
            (CashFlowConcept::DepositsChange, PeriodType::Duration),
            (CashFlowConcept::PolicyholderDeposits, PeriodType::Duration),
            (
                CashFlowConcept::PolicyholderWithdrawals,
                PeriodType::Duration,
            ),
        ];

        let result: Vec<(CashFlowConcept, PeriodType)> = concepts
            .iter()
            .map(|concept| (*concept, concept.period_type()))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_kebab_case_name_for_every_cash_flow_group() {
        let groups = CashFlowGroup::ALL;

        let expected_result = vec![
            "net-change-in-cash",
            "operating-cash-flow",
            "investing-cash-flow",
            "financing-cash-flow",
            "bank-investing-cash-flow",
            "bank-financing-cash-flow",
            "insurer-financing-cash-flow",
        ];

        let result: Vec<&str> = groups.iter().map(|group| group.as_str()).collect();

        assert_eq!(result, expected_result);
    }
}
