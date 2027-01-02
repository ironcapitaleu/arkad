use api::config::InternalDocs;
use api::tests::fixtures::fake_app_state::fake_app_state;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::response::Response;
use http_body_util::BodyExt;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn get_concepts() -> Response {
    let request = Request::get("/v1/concepts")
        .body(Body::empty())
        .expect("Given a hardcoded method and path, building the request should always succeed");
    api::router(InternalDocs::Disabled, fake_app_state())
        .oneshot(request)
        .await
        .expect("Given the router's infallible service, calling it should always succeed")
}

async fn body_json(response: Response) -> Value {
    let body = response
        .into_body()
        .collect()
        .await
        .expect("Given a fully buffered JSON body, collecting it should always succeed")
        .to_bytes();
    serde_json::from_slice(&body)
        .expect("Given the JSON body of the concepts handler, parsing it should always succeed")
}

#[tokio::test]
async fn should_answer_200_for_concepts_request() {
    let expected_result = StatusCode::OK;

    let result = get_concepts().await.status();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_null_next_cursor_for_concepts_request() {
    let expected_result = Value::Null;

    let body = body_json(get_concepts().await).await;
    let result = body["next_cursor"].clone();

    assert_eq!(result, expected_result);
}

// The test writes out every concept in one place, so a concept that goes missing fails it.
#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn should_list_one_entry_per_mapped_concept_for_concepts_request() {
    // `json!` nests one macro call per token, so one call per entry keeps the depth constant
    // as the list grows.
    let every_mapped_concept = Value::Array(
        [
            ("revenue", "Revenue"),
            ("operating_income", "Operating Income"),
            ("net_income", "Net Income"),
            ("assets", "Assets"),
            ("liabilities", "Liabilities"),
            ("equity", "Equity"),
            ("operating_cash_flow", "Operating Cash Flow"),
            ("investing_cash_flow", "Investing Cash Flow"),
            ("financing_cash_flow", "Financing Cash Flow"),
            ("current_assets", "Current Assets"),
            ("non_current_assets", "Non-Current Assets"),
            ("cash_and_equivalents", "Cash and Equivalents"),
            ("short_term_investments", "Short-Term Investments"),
            ("accounts_receivable", "Accounts Receivable"),
            ("inventory", "Inventory"),
            ("property_plant_equipment", "Property, Plant & Equipment"),
            ("goodwill", "Goodwill"),
            ("intangible_assets", "Intangible Assets"),
            ("operating_lease_assets", "Operating Lease Assets"),
            ("liabilities_and_equity", "Liabilities and Equity"),
            ("temporary_equity", "Temporary Equity"),
            ("current_liabilities", "Current Liabilities"),
            ("non_current_liabilities", "Non-Current Liabilities"),
            ("accounts_payable", "Accounts Payable"),
            ("short_term_debt", "Short-Term Debt"),
            ("accrued_liabilities", "Accrued Liabilities"),
            ("deferred_revenue", "Deferred Revenue"),
            (
                "operating_lease_liabilities_current",
                "Operating Lease Liabilities (Current)",
            ),
            ("long_term_debt", "Long-Term Debt"),
            (
                "operating_lease_liabilities_non_current",
                "Operating Lease Liabilities (Non-Current)",
            ),
            ("deferred_tax_liabilities", "Deferred Tax Liabilities"),
            (
                "equity_attributable_to_parent",
                "Equity Attributable to Parent",
            ),
            ("noncontrolling_interest", "Noncontrolling Interest"),
            ("additional_paid_in_capital", "Additional Paid-In Capital"),
            ("retained_earnings", "Retained Earnings"),
            ("treasury_stock", "Treasury Stock"),
            (
                "accumulated_other_comprehensive_income",
                "Accumulated Other Comprehensive Income",
            ),
            ("cost_of_revenue", "Cost of Revenue"),
            ("gross_profit", "Gross Profit"),
            ("selling_general_admin", "SG&A"),
            ("research_development", "R&D"),
            ("interest_expense", "Interest Expense"),
            ("operating_expenses", "Operating Expenses"),
            ("pretax_income", "Pretax Income"),
            ("income_tax_expense", "Income Tax Expense"),
            (
                "net_income_attributable_to_parent",
                "Net Income Attributable to Parent",
            ),
            (
                "net_income_attributable_to_noncontrolling_interest",
                "Net Income Attributable to Noncontrolling Interest",
            ),
            ("earnings_per_share_basic", "EPS (Basic)"),
            ("earnings_per_share_diluted", "EPS (Diluted)"),
            ("shares_outstanding", "Shares Outstanding"),
            ("common_shares_issued", "Common Shares Issued"),
            ("common_shares_authorized", "Common Shares Authorized"),
            (
                "preferred_shares_outstanding",
                "Preferred Shares Outstanding",
            ),
            ("preferred_shares_issued", "Preferred Shares Issued"),
            ("preferred_shares_authorized", "Preferred Shares Authorized"),
            (
                "redeemable_shares_outstanding",
                "Redeemable Shares Outstanding",
            ),
            ("redeemable_shares_issued", "Redeemable Shares Issued"),
            (
                "redeemable_shares_authorized",
                "Redeemable Shares Authorized",
            ),
            (
                "unspecified_shares_outstanding",
                "Shares Outstanding of Unspecified Stock",
            ),
            (
                "unspecified_shares_issued",
                "Shares Issued of Unspecified Stock",
            ),
            ("treasury_shares_held", "Treasury Shares Held"),
            ("common_treasury_shares_held", "Common Treasury Shares Held"),
            (
                "preferred_treasury_shares_held",
                "Preferred Treasury Shares Held",
            ),
            ("shares_bought_into_treasury", "Shares Bought Into Treasury"),
            ("shares_bought_back", "Shares Bought Back"),
            ("shares_bought_and_retired", "Shares Bought and Retired"),
            (
                "weighted_average_shares_basic",
                "Weighted Average Shares (Basic)",
            ),
            (
                "weighted_average_shares_diluted",
                "Weighted Average Shares (Diluted)",
            ),
            (
                "long_term_debt_including_current_maturities",
                "Long-Term Debt Including Current Maturities",
            ),
            ("debt_due_in_year_one", "Debt Due in Year One"),
            ("debt_due_in_year_two", "Debt Due in Year Two"),
            ("debt_due_in_year_three", "Debt Due in Year Three"),
            ("debt_due_in_year_four", "Debt Due in Year Four"),
            ("debt_due_in_year_five", "Debt Due in Year Five"),
            ("debt_due_after_year_five", "Debt Due After Year Five"),
            ("depreciation_amortization", "Depreciation & Amortization"),
            ("capital_expenditures", "Capital Expenditures"),
            ("acquisitions", "Acquisitions"),
            ("investment_purchases", "Investment Purchases"),
            ("investment_proceeds", "Investment Proceeds"),
            ("dividends_paid", "Dividends Paid"),
            ("share_repurchases", "Share Repurchases"),
            ("debt_issued", "Debt Issued"),
            ("debt_repaid", "Debt Repaid"),
            ("debt_change", "Debt Change"),
            ("stock_issued", "Stock Issued"),
            ("share_based_compensation", "Share-Based Compensation"),
            ("net_change_in_cash", "Net Change in Cash"),
            ("exchange_rate_effect", "Exchange Rate Effect"),
            ("cash_and_restricted_cash", "Cash and Restricted Cash"),
            ("other_comprehensive_income", "Other Comprehensive Income"),
            ("comprehensive_income", "Comprehensive Income"),
            ("cash_and_due_from_banks", "Cash and Due from Banks"),
            (
                "interest_bearing_deposits_in_banks",
                "Interest-Bearing Deposits in Banks",
            ),
            (
                "available_for_sale_securities",
                "Securities Available for Sale",
            ),
            ("held_to_maturity_securities", "Securities Held to Maturity"),
            ("loans_net", "Loans, Net of the Allowance"),
            ("deposits", "Deposits"),
            ("loans_originated_net", "Net Change in Loans"),
            ("deposits_change", "Net Change in Deposits"),
            ("operating_interest_income", "Operating Interest Income"),
            ("operating_interest_expense", "Operating Interest Expense"),
            ("net_interest_income", "Net Interest Income"),
            ("noninterest_income", "Noninterest Income"),
            ("provision_for_credit_losses", "Provision for Credit Losses"),
            ("noninterest_expense", "Noninterest Expense"),
            ("compensation_expense", "Compensation Expense"),
            ("occupancy_expense", "Occupancy Expense"),
            ("premiums_earned", "Premiums Earned"),
            ("net_investment_income", "Net Investment Income"),
            ("customer_revenue", "Revenue From Customers"),
            ("lease_income", "Lease Income"),
            (
                "benefits_losses_and_expenses",
                "Benefits, Losses, and Expenses",
            ),
            ("policyholder_benefits_and_claims", "Benefits and Claims"),
            (
                "policy_acquisition_cost_amortization",
                "Amortization of Policy Acquisition Costs",
            ),
            (
                "interest_credited_to_policyholders",
                "Interest Credited to Policyholders",
            ),
            ("investments", "Total Investments"),
            ("premiums_receivable", "Premiums Receivable"),
            ("reinsurance_recoverables", "Reinsurance Recoverables"),
            (
                "deferred_policy_acquisition_costs",
                "Deferred Policy Acquisition Costs",
            ),
            ("separate_account_assets", "Separate Account Assets"),
            ("policyholder_deposits", "Policyholder Deposits"),
            ("policyholder_withdrawals", "Policyholder Withdrawals"),
            ("unpaid_claims", "Unpaid Claims and Claim Expenses"),
            ("future_policy_benefits", "Future Policy Benefits"),
            ("unearned_premiums", "Unearned Premiums"),
            ("policyholder_funds", "Policyholder Account Balances"),
            (
                "separate_account_liabilities",
                "Separate Account Liabilities",
            ),
            (
                "deposits_outside_cash",
                "Interest-Bearing Deposits Outside Cash",
            ),
        ]
        .iter()
        .map(|(concept, name)| json!({ "concept": concept, "name": name }))
        .collect(),
    );

    let expected_result = every_mapped_concept;

    let body = body_json(get_concepts().await).await;
    let result = body["data"].clone();

    assert_eq!(result, expected_result);
}
