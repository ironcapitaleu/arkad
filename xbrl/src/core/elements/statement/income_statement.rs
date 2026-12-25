//! # Income Statement Concepts
//!
//! Provides [`IncomeStatementConcept`] and its placements. Provides [`IncomeStatementGroup`] and
//! [`GROUPS`], the groups whose parent is an income statement concept.
//!
//! The income statement is a cascade of steps from revenue to comprehensive income. Each subtotal
//! is the start of the next step.

use crate::core::elements::Placed;
use crate::core::elements::roll_up::{Group, GroupKind, Placement, Weight};

innermost_concepts! {
    /// A standard concept of the income statement, comprehensive income included. Each value is
    /// a duration.
    pub enum IncomeStatementConcept in Statement(StatementConcept::IncomeStatement) {
        /// Total revenue.
        Revenue => "Revenue",
        /// Cost of goods sold / cost of revenue.
        CostOfRevenue => "Cost of Revenue",
        /// Gross profit.
        GrossProfit => "Gross Profit",
        /// Total operating expenses: the costs of operations other than the cost of revenue.
        OperatingExpenses => "Operating Expenses",
        /// Selling, general, and administrative expense.
        SellingGeneralAdmin => "SG&A",
        /// Research and development expense.
        ResearchDevelopment => "R&D",
        /// Operating income (loss).
        OperatingIncome => "Operating Income",
        /// Interest expense.
        InterestExpense => "Interest Expense",
        /// Income (loss) from continuing operations before income taxes, including the portion of
        /// the noncontrolling interest.
        PretaxIncome => "Pretax Income",
        /// Income tax expense (benefit) of continuing operations.
        IncomeTaxExpense => "Income Tax Expense",
        /// Net income (loss), including the portion of the noncontrolling interest.
        NetIncome => "Net Income",
        /// The portion of net income (loss) attributable to the parent.
        NetIncomeAttributableToParent => "Net Income Attributable to Parent",
        /// The portion of net income (loss) attributable to the noncontrolling interest.
        NetIncomeAttributableToNoncontrollingInterest =>
            "Net Income Attributable to Noncontrolling Interest",
        /// Other comprehensive income (unrealized gains/losses, FX, pensions), including the
        /// portion of the noncontrolling interest.
        OtherComprehensiveIncome => "Other Comprehensive Income",
        /// Comprehensive income (net income + OCI), including the portion of the noncontrolling
        /// interest.
        ComprehensiveIncome => "Comprehensive Income",
        /// Interest and dividend income of the operations of a bank.
        OperatingInterestIncome => "Operating Interest Income",
        /// Interest expense of the operations of a bank. For a company that is no bank, the value can
        /// be its total interest expense.
        OperatingInterestExpense => "Operating Interest Expense",
        /// Interest income less interest expense, before the provision for credit losses.
        NetInterestIncome => "Net Interest Income",
        /// Total income of a bank other than interest, such as fees.
        NoninterestIncome => "Noninterest Income",
        /// The amount that a bank takes from its income for expected credit losses. A release gives a
        /// negative value.
        ProvisionForCreditLosses => "Provision for Credit Losses",
        /// Total expenses of a bank other than interest and the provision for credit losses.
        NoninterestExpense => "Noninterest Expense",
        /// Salaries and benefits of the employees.
        CompensationExpense => "Compensation Expense",
        /// Net cost of the premises that a bank occupies.
        OccupancyExpense => "Occupancy Expense",
        /// Premiums that an insurer earned in the period, after reinsurance.
        PremiumsEarned => "Premiums Earned",
        /// Income of the investments of an insurer, after the investment expenses.
        NetInvestmentIncome => "Net Investment Income",
        /// Revenue from contracts with customers, such as goods, freight, and fees. For an insurer, it
        /// is the revenue of its other businesses.
        CustomerRevenue => "Revenue From Customers",
        /// Income of a lessor from its leases. The total of all leases always counts. The income of
        /// operating leases alone counts only if the filing reports no net investment income, because an
        /// insurer can hold its rent there.
        LeaseIncome => "Lease Income",
        /// All costs of an insurer: benefits, claims, and expenses.
        BenefitsLossesAndExpenses => "Benefits, Losses, and Expenses",
        /// Benefits and claims that an insurer incurred in the period, after reinsurance. If the
        /// filing does not report that line, the value is the incurred claims of the liability
        /// roll-forward, which can leave out other benefits.
        PolicyholderBenefitsAndClaims => "Benefits and Claims",
        /// Amortization of the deferred costs to acquire insurance policies.
        PolicyAcquisitionCostAmortization => "Amortization of Policy Acquisition Costs",
        /// Interest that an insurer credits to the account balances of its policyholders.
        InterestCreditedToPolicyholders => "Interest Credited to Policyholders",
    }
}

group_names! {
    /// A group whose parent is an income statement concept.
    pub enum IncomeStatementGroup in IncomeStatement {
        /// The group whose parent is [`IncomeStatementConcept::GrossProfit`].
        GrossProfit => "gross-profit",
        /// The group whose parent is [`IncomeStatementConcept::OperatingIncome`].
        OperatingIncome => "operating-income",
        /// The group whose parent is [`IncomeStatementConcept::OperatingExpenses`].
        OperatingExpenses => "operating-expenses",
        /// The group whose parent is [`IncomeStatementConcept::PretaxIncome`].
        PretaxIncome => "pretax-income",
        /// The group whose parent is [`IncomeStatementConcept::NetIncome`]: the step from
        /// pretax income.
        NetIncome => "net-income",
        /// The group whose parent is [`IncomeStatementConcept::NetIncome`]: the split between
        /// the parent and the noncontrolling interest.
        NetIncomeAttribution => "net-income-attribution",
        /// The group whose parent is [`IncomeStatementConcept::ComprehensiveIncome`].
        ComprehensiveIncome => "comprehensive-income",
        /// The group of a bank whose parent is [`IncomeStatementConcept::NetInterestIncome`].
        NetInterestIncome => "net-interest-income",
        /// The group of a bank whose parent is [`IncomeStatementConcept::Revenue`].
        BankRevenue => "bank-revenue",
        /// The group of a bank whose parent is [`IncomeStatementConcept::PretaxIncome`].
        BankPretaxIncome => "bank-pretax-income",
        /// The group of a bank whose parent is [`IncomeStatementConcept::NoninterestExpense`].
        NoninterestExpense => "noninterest-expense",
        /// The group of an insurer whose parent is [`IncomeStatementConcept::Revenue`].
        InsurerRevenue => "insurer-revenue",
        /// The group of an insurer whose parent is [`IncomeStatementConcept::PretaxIncome`]: the
        /// step from revenue.
        InsurerPretaxIncome => "insurer-pretax-income",
        /// The group of an insurer whose parent is
        /// [`IncomeStatementConcept::BenefitsLossesAndExpenses`].
        BenefitsLossesAndExpenses => "benefits-losses-and-expenses",
    }
}

impl Placed for IncomeStatementConcept {
    fn placement(self) -> Placement {
        match self {
            Self::Revenue
            | Self::GrossProfit
            | Self::OperatingIncome
            | Self::PretaxIncome
            | Self::NetIncome
            | Self::ComprehensiveIncome => Placement::Top,
            Self::CostOfRevenue => {
                Placement::child(IncomeStatementGroup::GrossProfit.name(), Weight::Minus)
            }
            Self::OperatingExpenses => {
                Placement::child(IncomeStatementGroup::OperatingIncome.name(), Weight::Minus)
            }
            Self::SellingGeneralAdmin | Self::ResearchDevelopment => {
                Placement::child(IncomeStatementGroup::OperatingExpenses.name(), Weight::Plus)
            }
            Self::InterestExpense => {
                Placement::child(IncomeStatementGroup::PretaxIncome.name(), Weight::Minus)
            }
            Self::IncomeTaxExpense => {
                Placement::child(IncomeStatementGroup::NetIncome.name(), Weight::Minus)
            }
            Self::NetIncomeAttributableToParent => Placement::child(
                IncomeStatementGroup::NetIncomeAttribution.name(),
                Weight::Plus,
            ),
            Self::NetIncomeAttributableToNoncontrollingInterest => Placement::child_zero_if_absent(
                IncomeStatementGroup::NetIncomeAttribution.name(),
                Weight::Plus,
            ),
            Self::OtherComprehensiveIncome => Placement::child(
                IncomeStatementGroup::ComprehensiveIncome.name(),
                Weight::Plus,
            ),
            Self::OperatingInterestIncome => {
                Placement::child(IncomeStatementGroup::NetInterestIncome.name(), Weight::Plus)
            }
            Self::OperatingInterestExpense => Placement::child(
                IncomeStatementGroup::NetInterestIncome.name(),
                Weight::Minus,
            ),
            Self::NetInterestIncome | Self::NoninterestIncome => {
                Placement::child(IncomeStatementGroup::BankRevenue.name(), Weight::Plus)
            }
            Self::ProvisionForCreditLosses | Self::NoninterestExpense => {
                Placement::child(IncomeStatementGroup::BankPretaxIncome.name(), Weight::Minus)
            }
            Self::CompensationExpense | Self::OccupancyExpense => Placement::child(
                IncomeStatementGroup::NoninterestExpense.name(),
                Weight::Plus,
            ),
            Self::PremiumsEarned
            | Self::NetInvestmentIncome
            | Self::CustomerRevenue
            | Self::LeaseIncome => {
                Placement::child(IncomeStatementGroup::InsurerRevenue.name(), Weight::Plus)
            }
            Self::BenefitsLossesAndExpenses => Placement::child(
                IncomeStatementGroup::InsurerPretaxIncome.name(),
                Weight::Minus,
            ),
            Self::PolicyholderBenefitsAndClaims
            | Self::PolicyAcquisitionCostAmortization
            | Self::InterestCreditedToPolicyholders => Placement::child(
                IncomeStatementGroup::BenefitsLossesAndExpenses.name(),
                Weight::Plus,
            ),
        }
    }
}

/// The groups of every company whose parent is an income statement concept.
///
/// The list holds no group of a bank or an insurer. [`BANK_GROUPS`] and [`INSURER_GROUPS`] hold them. The list follows the order of the first row
/// that names each group in the table of the income statement.
pub const GROUPS: &[Group] = &[
    Group {
        name: IncomeStatementGroup::GrossProfit.name(),
        parent: IncomeStatementConcept::GrossProfit.element(),
        kind: GroupKind::Step {
            start: IncomeStatementConcept::Revenue.element(),
        },
        closed: true,
    },
    Group {
        name: IncomeStatementGroup::OperatingIncome.name(),
        parent: IncomeStatementConcept::OperatingIncome.element(),
        kind: GroupKind::Step {
            start: IncomeStatementConcept::GrossProfit.element(),
        },
        closed: false,
    },
    Group {
        name: IncomeStatementGroup::OperatingExpenses.name(),
        parent: IncomeStatementConcept::OperatingExpenses.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
    Group {
        name: IncomeStatementGroup::PretaxIncome.name(),
        parent: IncomeStatementConcept::PretaxIncome.element(),
        kind: GroupKind::Step {
            start: IncomeStatementConcept::OperatingIncome.element(),
        },
        closed: false,
    },
    Group {
        name: IncomeStatementGroup::NetIncome.name(),
        parent: IncomeStatementConcept::NetIncome.element(),
        kind: GroupKind::Step {
            start: IncomeStatementConcept::PretaxIncome.element(),
        },
        closed: false,
    },
    Group {
        name: IncomeStatementGroup::NetIncomeAttribution.name(),
        parent: IncomeStatementConcept::NetIncome.element(),
        kind: GroupKind::Breakdown,
        closed: true,
    },
    Group {
        name: IncomeStatementGroup::ComprehensiveIncome.name(),
        parent: IncomeStatementConcept::ComprehensiveIncome.element(),
        kind: GroupKind::Step {
            start: IncomeStatementConcept::NetIncome.element(),
        },
        closed: true,
    },
];

/// The groups of a bank whose parent is an income statement concept.
///
/// The first three groups are closed. The derivation visits them in this order. If two groups
/// can give the same line, the first one wins.
pub const BANK_GROUPS: &[Group] = &[
    Group {
        name: IncomeStatementGroup::NetInterestIncome.name(),
        parent: IncomeStatementConcept::NetInterestIncome.element(),
        kind: GroupKind::Breakdown,
        closed: true,
    },
    Group {
        name: IncomeStatementGroup::BankRevenue.name(),
        parent: IncomeStatementConcept::Revenue.element(),
        kind: GroupKind::Breakdown,
        closed: true,
    },
    Group {
        name: IncomeStatementGroup::BankPretaxIncome.name(),
        parent: IncomeStatementConcept::PretaxIncome.element(),
        kind: GroupKind::Step {
            start: IncomeStatementConcept::Revenue.element(),
        },
        closed: true,
    },
    Group {
        name: IncomeStatementGroup::NoninterestExpense.name(),
        parent: IncomeStatementConcept::NoninterestExpense.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
];

/// The groups of an insurer whose parent is an income statement concept.
pub const INSURER_GROUPS: &[Group] = &[
    Group {
        name: IncomeStatementGroup::InsurerRevenue.name(),
        parent: IncomeStatementConcept::Revenue.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
    Group {
        name: IncomeStatementGroup::InsurerPretaxIncome.name(),
        parent: IncomeStatementConcept::PretaxIncome.element(),
        kind: GroupKind::Step {
            start: IncomeStatementConcept::Revenue.element(),
        },
        closed: false,
    },
    Group {
        name: IncomeStatementGroup::BenefitsLossesAndExpenses.name(),
        parent: IncomeStatementConcept::BenefitsLossesAndExpenses.element(),
        kind: GroupKind::Breakdown,
        closed: false,
    },
];

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::elements::Concept;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_income_statement_concept() {
        implements_auto_traits::<IncomeStatementConcept>();
    }

    // The test writes out the placement of every income statement concept in one place, so it reads
    // as the table.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn should_place_every_income_statement_concept_as_the_table_gives_it() {
        let concepts = IncomeStatementConcept::ALL;

        let expected_result = vec![
            (IncomeStatementConcept::Revenue, Placement::Top),
            (
                IncomeStatementConcept::CostOfRevenue,
                Placement::child(IncomeStatementGroup::GrossProfit.name(), Weight::Minus),
            ),
            (IncomeStatementConcept::GrossProfit, Placement::Top),
            (
                IncomeStatementConcept::OperatingExpenses,
                Placement::child(IncomeStatementGroup::OperatingIncome.name(), Weight::Minus),
            ),
            (
                IncomeStatementConcept::SellingGeneralAdmin,
                Placement::child(IncomeStatementGroup::OperatingExpenses.name(), Weight::Plus),
            ),
            (
                IncomeStatementConcept::ResearchDevelopment,
                Placement::child(IncomeStatementGroup::OperatingExpenses.name(), Weight::Plus),
            ),
            (IncomeStatementConcept::OperatingIncome, Placement::Top),
            (
                IncomeStatementConcept::InterestExpense,
                Placement::child(IncomeStatementGroup::PretaxIncome.name(), Weight::Minus),
            ),
            (IncomeStatementConcept::PretaxIncome, Placement::Top),
            (
                IncomeStatementConcept::IncomeTaxExpense,
                Placement::child(IncomeStatementGroup::NetIncome.name(), Weight::Minus),
            ),
            (IncomeStatementConcept::NetIncome, Placement::Top),
            (
                IncomeStatementConcept::NetIncomeAttributableToParent,
                Placement::child(
                    IncomeStatementGroup::NetIncomeAttribution.name(),
                    Weight::Plus,
                ),
            ),
            (
                IncomeStatementConcept::NetIncomeAttributableToNoncontrollingInterest,
                Placement::child_zero_if_absent(
                    IncomeStatementGroup::NetIncomeAttribution.name(),
                    Weight::Plus,
                ),
            ),
            (
                IncomeStatementConcept::OtherComprehensiveIncome,
                Placement::child(
                    IncomeStatementGroup::ComprehensiveIncome.name(),
                    Weight::Plus,
                ),
            ),
            (IncomeStatementConcept::ComprehensiveIncome, Placement::Top),
            (
                IncomeStatementConcept::OperatingInterestIncome,
                Placement::child(IncomeStatementGroup::NetInterestIncome.name(), Weight::Plus),
            ),
            (
                IncomeStatementConcept::OperatingInterestExpense,
                Placement::child(
                    IncomeStatementGroup::NetInterestIncome.name(),
                    Weight::Minus,
                ),
            ),
            (
                IncomeStatementConcept::NetInterestIncome,
                Placement::child(IncomeStatementGroup::BankRevenue.name(), Weight::Plus),
            ),
            (
                IncomeStatementConcept::NoninterestIncome,
                Placement::child(IncomeStatementGroup::BankRevenue.name(), Weight::Plus),
            ),
            (
                IncomeStatementConcept::ProvisionForCreditLosses,
                Placement::child(IncomeStatementGroup::BankPretaxIncome.name(), Weight::Minus),
            ),
            (
                IncomeStatementConcept::NoninterestExpense,
                Placement::child(IncomeStatementGroup::BankPretaxIncome.name(), Weight::Minus),
            ),
            (
                IncomeStatementConcept::CompensationExpense,
                Placement::child(
                    IncomeStatementGroup::NoninterestExpense.name(),
                    Weight::Plus,
                ),
            ),
            (
                IncomeStatementConcept::OccupancyExpense,
                Placement::child(
                    IncomeStatementGroup::NoninterestExpense.name(),
                    Weight::Plus,
                ),
            ),
            (
                IncomeStatementConcept::PremiumsEarned,
                Placement::child(IncomeStatementGroup::InsurerRevenue.name(), Weight::Plus),
            ),
            (
                IncomeStatementConcept::NetInvestmentIncome,
                Placement::child(IncomeStatementGroup::InsurerRevenue.name(), Weight::Plus),
            ),
            (
                IncomeStatementConcept::CustomerRevenue,
                Placement::child(IncomeStatementGroup::InsurerRevenue.name(), Weight::Plus),
            ),
            (
                IncomeStatementConcept::LeaseIncome,
                Placement::child(IncomeStatementGroup::InsurerRevenue.name(), Weight::Plus),
            ),
            (
                IncomeStatementConcept::BenefitsLossesAndExpenses,
                Placement::child(
                    IncomeStatementGroup::InsurerPretaxIncome.name(),
                    Weight::Minus,
                ),
            ),
            (
                IncomeStatementConcept::PolicyholderBenefitsAndClaims,
                Placement::child(
                    IncomeStatementGroup::BenefitsLossesAndExpenses.name(),
                    Weight::Plus,
                ),
            ),
            (
                IncomeStatementConcept::PolicyAcquisitionCostAmortization,
                Placement::child(
                    IncomeStatementGroup::BenefitsLossesAndExpenses.name(),
                    Weight::Plus,
                ),
            ),
            (
                IncomeStatementConcept::InterestCreditedToPolicyholders,
                Placement::child(
                    IncomeStatementGroup::BenefitsLossesAndExpenses.name(),
                    Weight::Plus,
                ),
            ),
        ];

        let result: Vec<(IncomeStatementConcept, Placement)> = concepts
            .iter()
            .map(|concept| (*concept, concept.placement()))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_kebab_case_name_for_every_income_statement_group() {
        let groups = IncomeStatementGroup::ALL;

        let expected_result = vec![
            "gross-profit",
            "operating-income",
            "operating-expenses",
            "pretax-income",
            "net-income",
            "net-income-attribution",
            "comprehensive-income",
            "net-interest-income",
            "bank-revenue",
            "bank-pretax-income",
            "noninterest-expense",
            "insurer-revenue",
            "insurer-pretax-income",
            "benefits-losses-and-expenses",
        ];

        let result: Vec<&str> = groups.iter().map(|group| group.as_str()).collect();

        assert_eq!(result, expected_result);
    }
}
