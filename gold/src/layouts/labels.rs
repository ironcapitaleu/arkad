//! # Row Labels
//!
//! Provides [`concept_label`] and [`other_label`], the labels for people of the rows of a statement
//! layout.
//!
//! A row stands below or above its parent, so its label can leave out what the parent says. For
//! example, `NetIncomeAttributableToParent` reads "Attributable to the parent".

use xbrl::core::elements::{
    BalanceSheetConcept, CanonicalElementKind, CashFlowConcept, IncomeStatementConcept,
    StatementConcept,
};
use xbrl::core::template::Template;

/// Returns the label of the row of the concept in a layout of the template, or `None` if no layout
/// has a row for the concept.
///
/// The revenue of a bank is what remains after its interest expense, so it reads "Net revenue".
#[must_use]
pub fn concept_label(concept: CanonicalElementKind, template: Template) -> Option<&'static str> {
    let CanonicalElementKind::Statement(concept) = concept else {
        return None;
    };
    match concept {
        StatementConcept::IncomeStatement(IncomeStatementConcept::Revenue)
            if template == Template::Bank =>
        {
            Some("Net revenue")
        }
        StatementConcept::IncomeStatement(concept) => income_statement_label(concept),
        StatementConcept::BalanceSheet(concept) => balance_sheet_label(concept),
        StatementConcept::CashFlow(concept) => cash_flow_label(concept),
        _ => None,
    }
}

/// Returns the label of the other line of the parent, or `None` if the parent has no other line.
#[must_use]
pub const fn other_label(parent: CanonicalElementKind) -> Option<&'static str> {
    let CanonicalElementKind::Statement(parent) = parent else {
        return None;
    };
    match parent {
        StatementConcept::IncomeStatement(parent) => income_statement_other_label(parent),
        StatementConcept::BalanceSheet(parent) => balance_sheet_other_label(parent),
        StatementConcept::CashFlow(parent) => cash_flow_other_label(parent),
        _ => None,
    }
}

/// Returns the label of a concept of the income statement.
const fn income_statement_label(concept: IncomeStatementConcept) -> Option<&'static str> {
    Some(match concept {
        IncomeStatementConcept::Revenue => "Total revenue",
        IncomeStatementConcept::CostOfRevenue => "Cost of revenue",
        IncomeStatementConcept::GrossProfit => "Gross profit",
        IncomeStatementConcept::OperatingExpenses => "Operating expenses",
        IncomeStatementConcept::SellingGeneralAdmin => "Selling, general and administrative",
        IncomeStatementConcept::ResearchDevelopment => "Research and development",
        IncomeStatementConcept::OperatingIncome => "Operating income",
        IncomeStatementConcept::InterestExpense
        | IncomeStatementConcept::OperatingInterestExpense => "Interest expense",
        IncomeStatementConcept::OperatingInterestIncome => "Interest income",
        IncomeStatementConcept::NetInterestIncome => "Net interest income",
        IncomeStatementConcept::NoninterestIncome => "Noninterest income",
        IncomeStatementConcept::ProvisionForCreditLosses => "Provision for credit losses",
        IncomeStatementConcept::NoninterestExpense => "Noninterest expense",
        IncomeStatementConcept::CompensationExpense => "Salaries and benefits",
        IncomeStatementConcept::OccupancyExpense => "Occupancy",
        IncomeStatementConcept::PremiumsEarned => "Premiums earned",
        IncomeStatementConcept::NetInvestmentIncome => "Net investment income",
        IncomeStatementConcept::CustomerRevenue => "Revenue from customers",
        IncomeStatementConcept::LeaseIncome => "Lease income",
        IncomeStatementConcept::BenefitsLossesAndExpenses => "Benefits, losses and expenses",
        IncomeStatementConcept::PolicyholderBenefitsAndClaims => "Benefits and claims",
        IncomeStatementConcept::PolicyAcquisitionCostAmortization => {
            "Amortization of policy acquisition costs"
        }
        IncomeStatementConcept::InterestCreditedToPolicyholders => {
            "Interest credited to policyholders"
        }
        IncomeStatementConcept::PretaxIncome => "Income before tax",
        IncomeStatementConcept::IncomeTaxExpense => "Income tax",
        IncomeStatementConcept::NetIncome => "Net income",
        IncomeStatementConcept::NetIncomeAttributableToParent => "Attributable to the parent",
        IncomeStatementConcept::NetIncomeAttributableToNoncontrollingInterest => {
            "Attributable to noncontrolling interests"
        }
        IncomeStatementConcept::OtherComprehensiveIncome => "Other comprehensive income",
        IncomeStatementConcept::ComprehensiveIncome => "Comprehensive income",
        _ => return None,
    })
}

/// Returns the label of a concept of the balance sheet.
const fn balance_sheet_label(concept: BalanceSheetConcept) -> Option<&'static str> {
    Some(match concept {
        BalanceSheetConcept::Assets => "Total assets",
        BalanceSheetConcept::CurrentAssets => "Current assets",
        BalanceSheetConcept::NonCurrentAssets => "Non-current assets",
        BalanceSheetConcept::CashAndEquivalents => "Cash and equivalents",
        BalanceSheetConcept::CashAndDueFromBanks => "Cash and due from banks",
        BalanceSheetConcept::InterestBearingDepositsInBanks
        | BalanceSheetConcept::DepositsOutsideCash => "Interest-bearing deposits in banks",
        BalanceSheetConcept::ShortTermInvestments => "Short-term investments",
        BalanceSheetConcept::AccountsReceivable => "Accounts receivable",
        BalanceSheetConcept::Inventory => "Inventory",
        BalanceSheetConcept::PropertyPlantEquipment => "Property, plant and equipment",
        BalanceSheetConcept::Goodwill => "Goodwill",
        BalanceSheetConcept::IntangibleAssets => "Intangible assets",
        BalanceSheetConcept::OperatingLeaseAssets => "Operating lease assets",
        BalanceSheetConcept::AvailableForSaleSecurities => "Securities available for sale",
        BalanceSheetConcept::HeldToMaturitySecurities => "Securities held to maturity",
        BalanceSheetConcept::LoansNet => "Loans, net of the allowance",
        BalanceSheetConcept::Investments => "Total investments",
        BalanceSheetConcept::PremiumsReceivable => "Premiums receivable",
        BalanceSheetConcept::ReinsuranceRecoverables => "Reinsurance recoverables",
        BalanceSheetConcept::DeferredPolicyAcquisitionCosts => "Deferred policy acquisition costs",
        BalanceSheetConcept::SeparateAccountAssets => "Separate account assets",
        BalanceSheetConcept::LiabilitiesAndEquity => "Total liabilities and equity",
        BalanceSheetConcept::Liabilities => "Total liabilities",
        BalanceSheetConcept::CurrentLiabilities => "Current liabilities",
        BalanceSheetConcept::NonCurrentLiabilities => "Non-current liabilities",
        BalanceSheetConcept::AccountsPayable => "Accounts payable",
        BalanceSheetConcept::ShortTermDebt => "Short-term debt",
        BalanceSheetConcept::AccruedLiabilities => "Accrued liabilities",
        BalanceSheetConcept::DeferredRevenue => "Deferred revenue",
        BalanceSheetConcept::OperatingLeaseLiabilitiesCurrent => {
            "Operating lease liabilities, current"
        }
        BalanceSheetConcept::LongTermDebt => "Long-term debt",
        BalanceSheetConcept::OperatingLeaseLiabilitiesNonCurrent => {
            "Operating lease liabilities, non-current"
        }
        BalanceSheetConcept::DeferredTaxLiabilities => "Deferred tax liabilities",
        BalanceSheetConcept::Deposits => "Deposits",
        BalanceSheetConcept::UnpaidClaims => "Unpaid claims and claim expenses",
        BalanceSheetConcept::FuturePolicyBenefits => "Future policy benefits",
        BalanceSheetConcept::UnearnedPremiums => "Unearned premiums",
        BalanceSheetConcept::PolicyholderFunds => "Policyholder account balances",
        BalanceSheetConcept::SeparateAccountLiabilities => "Separate account liabilities",
        BalanceSheetConcept::TemporaryEquity => "Temporary equity",
        BalanceSheetConcept::Equity => "Total equity",
        BalanceSheetConcept::EquityAttributableToParent => "Attributable to the parent",
        BalanceSheetConcept::AdditionalPaidInCapital => "Additional paid-in capital",
        BalanceSheetConcept::RetainedEarnings => "Retained earnings",
        BalanceSheetConcept::TreasuryStock => "Treasury stock",
        BalanceSheetConcept::AccumulatedOtherComprehensiveIncome => {
            "Accumulated other comprehensive income"
        }
        BalanceSheetConcept::NoncontrollingInterest => "Attributable to noncontrolling interests",
        _ => return None,
    })
}

/// Returns the label of a concept of the cash flow statement.
const fn cash_flow_label(concept: CashFlowConcept) -> Option<&'static str> {
    Some(match concept {
        CashFlowConcept::DepreciationAmortization => "Depreciation and amortization",
        CashFlowConcept::ShareBasedCompensation => "Share-based compensation",
        CashFlowConcept::OperatingCashFlow => "Operating cash flow",
        CashFlowConcept::LoansOriginatedNet => "Net change in loans",
        CashFlowConcept::CapitalExpenditures => "Capital expenditures",
        CashFlowConcept::Acquisitions => "Acquisitions",
        CashFlowConcept::InvestmentPurchases => "Purchases of investments",
        CashFlowConcept::InvestmentProceeds => "Proceeds from investments",
        CashFlowConcept::InvestingCashFlow => "Investing cash flow",
        CashFlowConcept::DepositsChange => "Net change in deposits",
        CashFlowConcept::PolicyholderDeposits => "Policyholder deposits",
        CashFlowConcept::PolicyholderWithdrawals => "Policyholder withdrawals",
        CashFlowConcept::DividendsPaid => "Dividends paid",
        CashFlowConcept::ShareRepurchases => "Share repurchases",
        CashFlowConcept::DebtIssued => "Debt issued",
        CashFlowConcept::DebtRepaid => "Debt repaid",
        CashFlowConcept::DebtChange => "Net change in debt",
        CashFlowConcept::StockIssued => "Stock issued",
        CashFlowConcept::FinancingCashFlow => "Financing cash flow",
        CashFlowConcept::ExchangeRateEffect => "Exchange rate effect",
        CashFlowConcept::NetChangeInCash => "Net change in cash",
        CashFlowConcept::CashAndRestrictedCash => "Cash and restricted cash at the end",
        _ => return None,
    })
}

/// Returns the label of the other line of a parent of the income statement.
const fn income_statement_other_label(parent: IncomeStatementConcept) -> Option<&'static str> {
    Some(match parent {
        IncomeStatementConcept::Revenue => "Other revenue",
        IncomeStatementConcept::OperatingExpenses => "Other operating expenses",
        IncomeStatementConcept::OperatingIncome => "Other operating income",
        IncomeStatementConcept::NoninterestExpense => "Other noninterest expense",
        IncomeStatementConcept::BenefitsLossesAndExpenses => "Other expenses",
        IncomeStatementConcept::PretaxIncome => "Other income",
        IncomeStatementConcept::NetIncome => "Other items after tax",
        _ => return None,
    })
}

/// Returns the label of the other line of a parent of the balance sheet.
const fn balance_sheet_other_label(parent: BalanceSheetConcept) -> Option<&'static str> {
    Some(match parent {
        BalanceSheetConcept::Assets => "Other assets",
        BalanceSheetConcept::CurrentAssets => "Other current assets",
        BalanceSheetConcept::NonCurrentAssets => "Other non-current assets",
        BalanceSheetConcept::CashAndEquivalents => "Other cash",
        BalanceSheetConcept::Liabilities => "Other liabilities",
        BalanceSheetConcept::CurrentLiabilities => "Other current liabilities",
        BalanceSheetConcept::NonCurrentLiabilities => "Other non-current liabilities",
        BalanceSheetConcept::EquityAttributableToParent => "Common stock and other",
        _ => return None,
    })
}

/// Returns the label of the other line of a parent of the cash flow statement.
const fn cash_flow_other_label(parent: CashFlowConcept) -> Option<&'static str> {
    Some(match parent {
        CashFlowConcept::OperatingCashFlow => "Working capital and other",
        CashFlowConcept::InvestingCashFlow => "Other investing",
        CashFlowConcept::FinancingCashFlow => "Other financing",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use xbrl::core::elements::PerShareConcept;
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
    fn should_return_no_label_when_no_layout_has_a_row_for_the_concept() {
        let concept = PerShareConcept::EarningsPerShareBasic.element();
        let template = Template::Industrial;

        let expected_result = None;

        let result = concept_label(concept, template);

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
