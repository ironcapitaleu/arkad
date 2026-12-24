//! # Row Labels
//!
//! Provides [`concept_label`] and [`other_label`], the labels for people of the rows of a statement
//! layout.
//!
//! A row stands below or above its parent, so its label can leave out what the parent says. For
//! example, `NetIncomeAttributableToParent` reads "Attributable to the parent".

use xbrl::core::elements::{
    BalanceSheetConcept, CanonicalElementKind, CashFlowConcept, IncomeStatementConcept,
};
use xbrl::core::template::Template;

/// The labels that differ for one template. The revenue of a bank is what remains after its
/// interest expense.
const TEMPLATE_LABELS: &[(Template, CanonicalElementKind, &str)] = &[(
    Template::Bank,
    IncomeStatementConcept::Revenue.element(),
    "Net revenue",
)];

/// The label of each concept that has a row.
const CONCEPT_LABELS: &[(CanonicalElementKind, &str)] = &[
    (BalanceSheetConcept::Assets.element(), "Total assets"),
    (
        BalanceSheetConcept::CurrentAssets.element(),
        "Current assets",
    ),
    (
        BalanceSheetConcept::NonCurrentAssets.element(),
        "Non-current assets",
    ),
    (
        BalanceSheetConcept::CashAndEquivalents.element(),
        "Cash and equivalents",
    ),
    (
        BalanceSheetConcept::CashAndDueFromBanks.element(),
        "Cash and due from banks",
    ),
    (
        BalanceSheetConcept::InterestBearingDepositsInBanks.element(),
        "Interest-bearing deposits in banks",
    ),
    (
        BalanceSheetConcept::ShortTermInvestments.element(),
        "Short-term investments",
    ),
    (
        BalanceSheetConcept::AccountsReceivable.element(),
        "Accounts receivable",
    ),
    (BalanceSheetConcept::Inventory.element(), "Inventory"),
    (
        BalanceSheetConcept::PropertyPlantEquipment.element(),
        "Property, plant and equipment",
    ),
    (BalanceSheetConcept::Goodwill.element(), "Goodwill"),
    (
        BalanceSheetConcept::IntangibleAssets.element(),
        "Intangible assets",
    ),
    (
        BalanceSheetConcept::OperatingLeaseAssets.element(),
        "Operating lease assets",
    ),
    (
        BalanceSheetConcept::AvailableForSaleSecurities.element(),
        "Securities available for sale",
    ),
    (
        BalanceSheetConcept::HeldToMaturitySecurities.element(),
        "Securities held to maturity",
    ),
    (
        BalanceSheetConcept::LoansNet.element(),
        "Loans, net of the allowance",
    ),
    (
        BalanceSheetConcept::Investments.element(),
        "Total investments",
    ),
    (
        BalanceSheetConcept::PremiumsReceivable.element(),
        "Premiums receivable",
    ),
    (
        BalanceSheetConcept::ReinsuranceRecoverables.element(),
        "Reinsurance recoverables",
    ),
    (
        BalanceSheetConcept::DeferredPolicyAcquisitionCosts.element(),
        "Deferred policy acquisition costs",
    ),
    (
        BalanceSheetConcept::SeparateAccountAssets.element(),
        "Separate account assets",
    ),
    (
        BalanceSheetConcept::LiabilitiesAndEquity.element(),
        "Total liabilities and equity",
    ),
    (
        BalanceSheetConcept::Liabilities.element(),
        "Total liabilities",
    ),
    (
        BalanceSheetConcept::CurrentLiabilities.element(),
        "Current liabilities",
    ),
    (
        BalanceSheetConcept::NonCurrentLiabilities.element(),
        "Non-current liabilities",
    ),
    (
        BalanceSheetConcept::AccountsPayable.element(),
        "Accounts payable",
    ),
    (
        BalanceSheetConcept::ShortTermDebt.element(),
        "Short-term debt",
    ),
    (
        BalanceSheetConcept::AccruedLiabilities.element(),
        "Accrued liabilities",
    ),
    (
        BalanceSheetConcept::DeferredRevenue.element(),
        "Deferred revenue",
    ),
    (
        BalanceSheetConcept::OperatingLeaseLiabilitiesCurrent.element(),
        "Operating lease liabilities, current",
    ),
    (
        BalanceSheetConcept::LongTermDebt.element(),
        "Long-term debt",
    ),
    (
        BalanceSheetConcept::OperatingLeaseLiabilitiesNonCurrent.element(),
        "Operating lease liabilities, non-current",
    ),
    (
        BalanceSheetConcept::DeferredTaxLiabilities.element(),
        "Deferred tax liabilities",
    ),
    (BalanceSheetConcept::Deposits.element(), "Deposits"),
    (
        BalanceSheetConcept::UnpaidClaims.element(),
        "Unpaid claims and claim expenses",
    ),
    (
        BalanceSheetConcept::FuturePolicyBenefits.element(),
        "Future policy benefits",
    ),
    (
        BalanceSheetConcept::UnearnedPremiums.element(),
        "Unearned premiums",
    ),
    (
        BalanceSheetConcept::PolicyholderFunds.element(),
        "Policyholder account balances",
    ),
    (
        BalanceSheetConcept::SeparateAccountLiabilities.element(),
        "Separate account liabilities",
    ),
    (
        BalanceSheetConcept::TemporaryEquity.element(),
        "Temporary equity",
    ),
    (BalanceSheetConcept::Equity.element(), "Total equity"),
    (
        BalanceSheetConcept::EquityAttributableToParent.element(),
        "Attributable to the parent",
    ),
    (
        BalanceSheetConcept::AdditionalPaidInCapital.element(),
        "Additional paid-in capital",
    ),
    (
        BalanceSheetConcept::RetainedEarnings.element(),
        "Retained earnings",
    ),
    (
        BalanceSheetConcept::TreasuryStock.element(),
        "Treasury stock",
    ),
    (
        BalanceSheetConcept::AccumulatedOtherComprehensiveIncome.element(),
        "Accumulated other comprehensive income",
    ),
    (
        BalanceSheetConcept::NoncontrollingInterest.element(),
        "Attributable to noncontrolling interests",
    ),
    (IncomeStatementConcept::Revenue.element(), "Total revenue"),
    (
        IncomeStatementConcept::CostOfRevenue.element(),
        "Cost of revenue",
    ),
    (
        IncomeStatementConcept::GrossProfit.element(),
        "Gross profit",
    ),
    (
        IncomeStatementConcept::OperatingExpenses.element(),
        "Operating expenses",
    ),
    (
        IncomeStatementConcept::SellingGeneralAdmin.element(),
        "Selling, general and administrative",
    ),
    (
        IncomeStatementConcept::ResearchDevelopment.element(),
        "Research and development",
    ),
    (
        IncomeStatementConcept::OperatingIncome.element(),
        "Operating income",
    ),
    (
        IncomeStatementConcept::InterestExpense.element(),
        "Interest expense",
    ),
    (
        IncomeStatementConcept::OperatingInterestIncome.element(),
        "Interest income",
    ),
    (
        IncomeStatementConcept::OperatingInterestExpense.element(),
        "Interest expense",
    ),
    (
        IncomeStatementConcept::NetInterestIncome.element(),
        "Net interest income",
    ),
    (
        IncomeStatementConcept::NoninterestIncome.element(),
        "Noninterest income",
    ),
    (
        IncomeStatementConcept::ProvisionForCreditLosses.element(),
        "Provision for credit losses",
    ),
    (
        IncomeStatementConcept::NoninterestExpense.element(),
        "Noninterest expense",
    ),
    (
        IncomeStatementConcept::CompensationExpense.element(),
        "Salaries and benefits",
    ),
    (
        IncomeStatementConcept::OccupancyExpense.element(),
        "Occupancy",
    ),
    (
        IncomeStatementConcept::PremiumsEarned.element(),
        "Premiums earned",
    ),
    (
        IncomeStatementConcept::NetInvestmentIncome.element(),
        "Net investment income",
    ),
    (
        IncomeStatementConcept::BenefitsLossesAndExpenses.element(),
        "Benefits, losses and expenses",
    ),
    (
        IncomeStatementConcept::PolicyholderBenefitsAndClaims.element(),
        "Benefits and claims",
    ),
    (
        IncomeStatementConcept::PolicyAcquisitionCostAmortization.element(),
        "Amortization of policy acquisition costs",
    ),
    (
        IncomeStatementConcept::InterestCreditedToPolicyholders.element(),
        "Interest credited to policyholders",
    ),
    (
        IncomeStatementConcept::PretaxIncome.element(),
        "Income before tax",
    ),
    (
        IncomeStatementConcept::IncomeTaxExpense.element(),
        "Income tax",
    ),
    (IncomeStatementConcept::NetIncome.element(), "Net income"),
    (
        IncomeStatementConcept::NetIncomeAttributableToParent.element(),
        "Attributable to the parent",
    ),
    (
        IncomeStatementConcept::NetIncomeAttributableToNoncontrollingInterest.element(),
        "Attributable to noncontrolling interests",
    ),
    (
        IncomeStatementConcept::OtherComprehensiveIncome.element(),
        "Other comprehensive income",
    ),
    (
        IncomeStatementConcept::ComprehensiveIncome.element(),
        "Comprehensive income",
    ),
    (
        CashFlowConcept::DepreciationAmortization.element(),
        "Depreciation and amortization",
    ),
    (
        CashFlowConcept::ShareBasedCompensation.element(),
        "Share-based compensation",
    ),
    (
        CashFlowConcept::OperatingCashFlow.element(),
        "Operating cash flow",
    ),
    (
        CashFlowConcept::LoansOriginatedNet.element(),
        "Net change in loans",
    ),
    (
        CashFlowConcept::CapitalExpenditures.element(),
        "Capital expenditures",
    ),
    (CashFlowConcept::Acquisitions.element(), "Acquisitions"),
    (
        CashFlowConcept::InvestmentPurchases.element(),
        "Purchases of investments",
    ),
    (
        CashFlowConcept::InvestmentProceeds.element(),
        "Proceeds from investments",
    ),
    (
        CashFlowConcept::InvestingCashFlow.element(),
        "Investing cash flow",
    ),
    (
        CashFlowConcept::DepositsChange.element(),
        "Net change in deposits",
    ),
    (
        CashFlowConcept::PolicyholderDeposits.element(),
        "Policyholder deposits",
    ),
    (
        CashFlowConcept::PolicyholderWithdrawals.element(),
        "Policyholder withdrawals",
    ),
    (CashFlowConcept::DividendsPaid.element(), "Dividends paid"),
    (
        CashFlowConcept::ShareRepurchases.element(),
        "Share repurchases",
    ),
    (CashFlowConcept::DebtIssued.element(), "Debt issued"),
    (CashFlowConcept::DebtRepaid.element(), "Debt repaid"),
    (CashFlowConcept::DebtChange.element(), "Net change in debt"),
    (CashFlowConcept::StockIssued.element(), "Stock issued"),
    (
        CashFlowConcept::FinancingCashFlow.element(),
        "Financing cash flow",
    ),
    (
        CashFlowConcept::ExchangeRateEffect.element(),
        "Exchange rate effect",
    ),
    (
        CashFlowConcept::NetChangeInCash.element(),
        "Net change in cash",
    ),
    (
        CashFlowConcept::CashAndRestrictedCash.element(),
        "Cash and restricted cash at the end",
    ),
];

/// The label of the other line of each parent.
const OTHER_LABELS: &[(CanonicalElementKind, &str)] = &[
    (BalanceSheetConcept::Assets.element(), "Other assets"),
    (
        BalanceSheetConcept::CurrentAssets.element(),
        "Other current assets",
    ),
    (
        BalanceSheetConcept::NonCurrentAssets.element(),
        "Other non-current assets",
    ),
    (
        BalanceSheetConcept::CashAndEquivalents.element(),
        "Other cash",
    ),
    (
        BalanceSheetConcept::Liabilities.element(),
        "Other liabilities",
    ),
    (
        BalanceSheetConcept::CurrentLiabilities.element(),
        "Other current liabilities",
    ),
    (
        BalanceSheetConcept::NonCurrentLiabilities.element(),
        "Other non-current liabilities",
    ),
    (
        BalanceSheetConcept::EquityAttributableToParent.element(),
        "Common stock and other",
    ),
    (IncomeStatementConcept::Revenue.element(), "Other revenue"),
    (
        IncomeStatementConcept::OperatingExpenses.element(),
        "Other operating expenses",
    ),
    (
        IncomeStatementConcept::OperatingIncome.element(),
        "Other operating income",
    ),
    (
        IncomeStatementConcept::NoninterestExpense.element(),
        "Other noninterest expense",
    ),
    (
        IncomeStatementConcept::BenefitsLossesAndExpenses.element(),
        "Other expenses",
    ),
    (
        IncomeStatementConcept::PretaxIncome.element(),
        "Other income",
    ),
    (
        IncomeStatementConcept::NetIncome.element(),
        "Other items after tax",
    ),
    (
        CashFlowConcept::OperatingCashFlow.element(),
        "Working capital and other",
    ),
    (
        CashFlowConcept::InvestingCashFlow.element(),
        "Other investing",
    ),
    (
        CashFlowConcept::FinancingCashFlow.element(),
        "Other financing",
    ),
];

/// Returns the label of the row of the concept in a layout of the template, or `None` if the
/// tables hold none.
#[must_use]
pub fn concept_label(concept: CanonicalElementKind, template: Template) -> Option<&'static str> {
    TEMPLATE_LABELS
        .iter()
        .find(|(of_template, of_concept, _)| *of_template == template && *of_concept == concept)
        .map(|(_, _, label)| *label)
        .or_else(|| find(CONCEPT_LABELS, concept))
}

/// Returns the label of the other line of the parent, or `None` if the table holds none.
#[must_use]
pub fn other_label(parent: CanonicalElementKind) -> Option<&'static str> {
    find(OTHER_LABELS, parent)
}

/// Returns the label of the concept in the table.
fn find(
    labels: &[(CanonicalElementKind, &'static str)],
    concept: CanonicalElementKind,
) -> Option<&'static str> {
    labels
        .iter()
        .find(|(of_concept, _)| *of_concept == concept)
        .map(|(_, label)| *label)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use xbrl::core::statement::StatementKind;
    use xbrl::core::statement::layout::{LayoutLine, statement_layout};

    use super::*;

    #[test]
    fn should_have_a_label_for_every_row_of_every_layout() {
        let kinds = [
            StatementKind::IncomeStatement,
            StatementKind::BalanceSheet,
            StatementKind::CashFlow,
        ];

        let expected_result = Vec::<(Template, LayoutLine)>::new();

        let result: Vec<(Template, LayoutLine)> = Template::ALL
            .iter()
            .flat_map(|template| kinds.map(|kind| (*template, statement_layout(kind, *template))))
            .flat_map(|(template, rows)| rows.into_iter().map(move |row| (template, row)))
            .map(|(template, row)| (template, row.line().clone()))
            .filter(|(template, line)| {
                let label = match line {
                    LayoutLine::Standard(concept) => concept_label(*concept, *template),
                    LayoutLine::Other { parent, .. } => other_label(*parent),
                    _ => None,
                };
                label.is_none()
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_label_when_the_concept_has_no_row() {
        let concept = IncomeStatementConcept::Revenue.element();

        let expected_result = None;

        let result = find(&[], concept);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_total_revenue_when_the_company_is_no_bank() {
        let concept = IncomeStatementConcept::Revenue.element();
        let template = Template::Industrial;

        let expected_result = Some("Total revenue");

        let result = concept_label(concept, template);

        assert_eq!(result, expected_result);
    }
}
