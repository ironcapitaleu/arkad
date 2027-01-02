//! # Standardize Filing State
//!
//! Provides the [`StandardizeFiling`] state, which turns the as-is facts of one source of one filing
//! into a [`StandardizedFiling`].
//!
//! The state runs these rules of `xbrl` in this order:
//!
//! 1. The facts of the filer in a combined report.
//! 2. The dedup of copy ranks.
//! 3. The resolution of aliases with the registry of the context.
//! 4. The proven part.
//! 5. The wrong sign.
//! 6. The zero revenue.
//! 7. The equity of the parent.
//! 8. The flow parts.
//! 9. The closing balance.
//! 10. The balance line.
//! 11. The outside line.
//! 12. The entity split.
//! 13. The shared amount.
//! 14. The sum of two amounts per share.
//! 15. The value per class of shares.
//! 16. The amount per share in cents.
//! 17. The line sum.
//! 18. The filed sum.
//! 19. The share total.
//! 20. The share places.
//! 21. The cadence filter with the filing.
//!
//! The first rule can take the member of the filer off a fact. The output still names each fact by its key as
//! filed, with the member.
//!
//! The state keeps the candidates that a conflict blocks, and the `Conflict` findings of the resolution.
//! From the deduplicated facts it also assigns the industry template of the filing. From the facts and the
//! calculation linkbase of the filer, it finds the lines that the filing does not report. It returns no
//! error, since the rules return none.
//!
//! ## Modules
//!
//! - [`constants`]: State metadata such as [`STATE_NAME`].
//!
//! ## See Also
//!
//! - [`crate::shared::parsed_filing::ParsedFiling`]: The input of this state.
//! - [`crate::shared::standardized_filing::StandardizedFiling`]: The output of this state.
//! - [`crate::shared::filing_context::FilingContext`]: The context of this state.

use std::fmt;

use async_trait::async_trait;
use serde::Serialize;
use serde::ser::{SerializeStruct, Serializer};
use state_maschine::prelude::State as SMState;
use xbrl::adapter::edgar::registrant::FilerFacts;
use xbrl::core::alias::resolve_aliases;
use xbrl::core::balance_line::add_balance_lines;
use xbrl::core::cadence_filter::keep_by_cadence;
use xbrl::core::cents_per_share::convert_cents;
use xbrl::core::closing_balance::{add_closing_balances, move_outside_lines};
use xbrl::core::dedup::more_precise;
use xbrl::core::entity_split::add_split_lines;
use xbrl::core::filed_sum::add_filed_sums;
use xbrl::core::flow_part::add_flow_parts;
use xbrl::core::line_sum::add_line_sums;
use xbrl::core::parent_equity::add_parent_equity;
use xbrl::core::per_share_class::add_class_values;
use xbrl::core::per_share_sum::add_per_share_sums;
use xbrl::core::proven_part::add_proven_parts;
use xbrl::core::share_place::add_share_places;
use xbrl::core::share_total::add_share_totals;
use xbrl::core::shared_amount::add_shared_amounts;
use xbrl::core::template::assign_template;
use xbrl::core::unreported_cash::find_unreported_cash;
use xbrl::core::unreported_line::find_unreported_lines;
use xbrl::core::unreported_per_share::find_unreported_per_share;
use xbrl::core::wrong_sign::reverse_wrong_signs;
use xbrl::core::zero_revenue::replace_zero_revenues;

use crate::error::State as StateError;
use crate::shared::filing_context::FilingContext;
use crate::shared::parsed_filing::ParsedFiling;
use crate::shared::standardized_filing::StandardizedFiling;
use crate::traits::state_machine::state::State;

pub mod constants;

pub use constants::STATE_NAME;

/// Turns the as-is facts of one source of one filing into a [`StandardizedFiling`].
///
/// The output holds the input unchanged and the candidates, with the ones a conflict blocks. It
/// also holds one `Conflict` finding per value key whose copy ranks disagree, and one `NotReported` finding per
/// standard concept that the filing provably does not report. If the rules assign
/// an industry template, the output holds it too.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StandardizeFiling {
    input: ParsedFiling,
    context: FilingContext,
    output: Option<StandardizedFiling>,
}

impl StandardizeFiling {
    /// Creates a new [`StandardizeFiling`] state from its input and context, with no output
    /// computed yet.
    #[must_use]
    pub const fn new(input: ParsedFiling, context: FilingContext) -> Self {
        Self {
            input,
            context,
            output: None,
        }
    }

    /// Consumes the state and returns its input, optional output, and context.
    #[must_use]
    pub fn into_parts(self) -> (ParsedFiling, Option<StandardizedFiling>, FilingContext) {
        (self.input, self.output, self.context)
    }
}

#[async_trait]
impl State for StandardizeFiling {
    /// Reads the facts of the filer. Runs the dedup, the resolution of aliases, the proven part, the wrong sign, the zero revenue,
    /// the equity of the parent, the flow parts, the closing balance, the balance line, the outside line, the entity split, the shared amount,
    /// the sum of two amounts per share, the value per class of shares, the amount in cents, the line sum, the filed sum, the share total, the share places, and the cadence filter. Then
    /// assigns the industry template, finds the lines that the filing does not report, and stores the [`StandardizedFiling`].
    ///
    /// # Errors
    ///
    /// Never returns an error.
    async fn compute_output_data_async(&mut self) -> Result<(), StateError> {
        let registry = self.context.registry.registry();
        let registrant = FilerFacts::new(&self.input.facts, &self.input.filing.entity, registry);
        let copies = more_precise(registrant.facts());
        let resolved = resolve_aliases(&copies, registry);
        let proven = add_proven_parts(
            resolved,
            &copies,
            &self.input.filed_sums,
            &self.input.line_labels,
            registry,
        );
        let signed = reverse_wrong_signs(proven);
        let revenues = replace_zero_revenues(signed, &copies, &self.input.filed_sums, registry);
        let equity = add_parent_equity(
            revenues,
            &copies,
            &self.input.filed_sums,
            &self.input.line_labels,
            registry,
        );
        let flows = add_flow_parts(
            equity,
            &copies,
            &self.input.filed_sums,
            &self.input.line_labels,
            registry,
        );
        let closed = add_closing_balances(flows, &copies, registry);
        let lined = add_balance_lines(
            closed,
            &copies,
            &self.input.filed_sums,
            &self.input.line_labels,
            registry,
        );
        let moved = move_outside_lines(lined, &copies, registry);
        let split = add_split_lines(moved, &copies, &self.input.filed_sums, registry);
        let shared = add_shared_amounts(split, &copies, &self.input.line_labels, registry);
        let whole = add_per_share_sums(shared, &copies, registry);
        let classed = add_class_values(whole, &copies, registry);
        let converted = convert_cents(classed, &copies, registry);
        let summed = add_line_sums(converted, &copies, registry);
        let filed = add_filed_sums(
            summed,
            &copies,
            &self.input.filed_sums,
            &self.input.line_labels,
            registry,
        );
        let totaled = add_share_totals(filed, &copies, registry);
        let placed = add_share_places(totaled, &copies, registry);
        let mut kept = keep_by_cadence(placed, &self.input.filing);
        let mut template = assign_template(&copies, &self.input.filing, registry);
        registrant.restore_keys(
            kept.candidates
                .iter_mut()
                .flat_map(|candidate| &mut candidate.inputs),
        );
        registrant.restore_keys(
            template
                .iter_mut()
                .flat_map(|template| &mut template.inputs),
        );
        registrant.restore_conflicts(&mut kept.findings);
        let mut not_reported = find_unreported_lines(
            &self.input.filing.id,
            &self.input.facts,
            &self.input.filed_sums,
            &self.input.line_labels,
            registry,
        );
        not_reported.extend(find_unreported_per_share(
            &self.input.filing.id,
            &self.input.facts,
            &self.input.filed_sums,
            registry,
        ));
        not_reported.extend(find_unreported_cash(
            &self.input.filing.id,
            &copies,
            &self.input.filed_sums,
            &self.input.line_labels,
            registry,
        ));
        self.output = Some(StandardizedFiling {
            parsed: self.input.clone(),
            candidates: kept.candidates,
            conflicts: kept.findings,
            not_reported,
            template,
        });
        Ok(())
    }
}

impl SMState for StandardizeFiling {
    type InputData = ParsedFiling;
    type OutputData = StandardizedFiling;
    type Context = FilingContext;

    fn state_name(&self) -> impl ToString {
        STATE_NAME
    }

    /// Blocking wrapper around [`compute_output_data_async`](crate::traits::state_machine::state::State::compute_output_data_async).
    ///
    /// # Panics
    ///
    /// - Panics if the async computation returns an error.
    /// - Panics if called inside a `current_thread` runtime, since `block_in_place` needs a
    ///   multi-thread runtime.
    fn compute_output_data(&mut self) {
        let result = if let Ok(handle) = tokio::runtime::Handle::try_current() {
            tokio::task::block_in_place(|| handle.block_on(self.compute_output_data_async()))
        } else {
            tokio::runtime::Runtime::new()
                .expect("Failed to create tokio runtime for blocking compute")
                .block_on(self.compute_output_data_async())
        };

        if let Err(e) = result {
            panic!("compute_output_data failed: {e}")
        }
    }

    fn context_data(&self) -> &Self::Context {
        &self.context
    }

    fn input_data(&self) -> &Self::InputData {
        &self.input
    }

    fn output_data(&self) -> Option<&Self::OutputData> {
        self.output.as_ref()
    }
}

impl fmt::Display for StandardizeFiling {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "`{STATE_NAME}` State Summary\n\
             ---------------------------\n\
             Input Data:\n\tFiling: {}\n\
             Output Data:\n\t{}",
            self.input.filing.id.id(),
            self.output.as_ref().map_or_else(
                || "None".to_owned(),
                |output| format!("Candidates: {}", output.candidates.len())
            )
        )
    }
}

/// Writes the accession number, the number of candidates, and the number of conflicts of the
/// output. It writes no fact and no candidate.
impl Serialize for StandardizeFiling {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("StandardizeFiling", 3)?;
        state.serialize_field("accession_number", self.input.filing.id.id())?;
        state.serialize_field(
            "candidates_count",
            &self.output.as_ref().map(|output| output.candidates.len()),
        )?;
        state.serialize_field(
            "conflicts_count",
            &self.output.as_ref().map(|output| output.conflicts.len()),
        )?;
        state.end()
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use bigdecimal::BigDecimal;
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use xbrl::core::candidate::CandidateValue;
    use xbrl::core::concept::{ConceptName, NamespaceFamily};
    use xbrl::core::elements::{
        BalanceSheetConcept, CanonicalElementKind, CashFlowConcept, IncomeStatementConcept,
        PerShareConcept, ShareCountConcept,
    };
    use xbrl::core::fact::{AsIsFact, Decimals, Dimensions, FactValue};
    use xbrl::core::filing::IndustryCode;
    use xbrl::core::finding::Finding;
    use xbrl::core::fiscal_period::FiscalPeriod;
    use xbrl::core::line_labels::LineLabels;
    use xbrl::core::period::Period;
    use xbrl::core::share_place::CLASS;
    use xbrl::core::taxonomy::reference::CalculationArc;
    use xbrl::core::unit::Unit;
    use xbrl::tests::fixtures::data::notes::notes_fixture_rows;
    use xbrl::tests::fixtures::sample_fact::filing;
    use xbrl::tests::fixtures::sample_template::{QUARTER_END, instant, over, since};

    use super::*;
    use crate::implementations::states::transform::parse_notes_filing::ParseNotesFiling;
    use crate::shared::filing_input::NotesFilingInput;
    use crate::shared::source_counts::SourceCounts;
    use crate::tests::fixtures::sample_filing_context::us_gaap_context;
    use crate::tests::fixtures::sample_source_document::notes_source;

    async fn fixture_parsed_filing() -> ParsedFiling {
        let input = NotesFilingInput {
            rows: notes_fixture_rows(),
            source: notes_source(),
        };
        let mut state = ParseNotesFiling::new(input, us_gaap_context());
        state
            .compute_output_data_async()
            .await
            .expect("Given the valid sub row of a real filing, the parse should always succeed");
        state
            .into_parts()
            .1
            .expect("Given a computed state, the output should always be present")
    }

    /// Adds a copy of rank 1 with another value to the as-is fact of the first candidate.
    async fn parsed_filing_with_conflict() -> ParsedFiling {
        let mut parsed = fixture_parsed_filing().await;
        let standardized = output_of(parsed.clone()).await;
        let key = standardized.candidates[0].inputs[0].clone();
        let mut copy = parsed
            .facts
            .iter()
            .find(|fact| fact.key() == key)
            .expect("Given the input key of a candidate, the filing should always hold the fact")
            .clone();
        let FactValue::Numeric(value) = &copy.value else {
            panic!("Given the input of a candidate, the fact should always hold a numeric value")
        };
        copy.value = FactValue::Numeric(value + BigDecimal::from(1_000_000_000));
        copy.copy_rank = 1;
        parsed.facts.push(copy);
        parsed
    }

    /// Adds a debt maturity bucket to the 10-Q fixture filing, on the period of report and the
    /// value of its long-term debt without dimensions.
    async fn parsed_filing_with_debt_maturity_bucket() -> ParsedFiling {
        let mut parsed = fixture_parsed_filing().await;
        let report = parsed.filing.period_of_report;
        let mut bucket = parsed
            .facts
            .iter()
            .find(|fact| {
                fact.concept.local_name()
                    == "LongTermDebtAndCapitalLeaseObligationsIncludingCurrentMaturities"
                    && fact.context.dimensions.is_empty()
                    && Some(fact.context.period.end()) == report
            })
            .expect(
                "Given the fixture 10-Q, the filing should always report its long-term debt at the period of report",
            )
            .clone();
        bucket.concept = ConceptName::new(
            bucket.concept.family().clone(),
            "LongTermDebtMaturitiesRepaymentsOfPrincipalInNextTwelveMonths",
        )
        .expect(
            "Given a hardcoded local name without whitespace, the creation should always succeed",
        );
        parsed.facts.push(bucket);
        parsed
    }

    /// Replaces the shares outstanding without dimensions of the 10-Q fixture filing with two
    /// classes of stock, `CommonClassA` and `CommonClassB`, on the same dates.
    async fn parsed_filing_with_share_classes() -> ParsedFiling {
        let mut parsed = fixture_parsed_filing().await;
        let (plain, others): (Vec<_>, Vec<_>) = parsed.facts.into_iter().partition(|fact| {
            fact.concept.local_name() == "CommonStockSharesOutstanding"
                && fact.context.dimensions.is_empty()
        });
        parsed.facts = others;
        for fact in plain {
            for member in ["CommonClassA", "CommonClassB"] {
                let mut class = fact.clone();
                class.context.dimensions = Dimensions::new([("ClassOfStock", member)])
                    .expect("Given one hardcoded pair, the creation should always succeed");
                parsed.facts.push(class);
            }
        }
        parsed
    }

    /// Returns the 10-Q for [`QUARTER_END`] of a company with the SIC code `sic` and `facts`.
    fn quarterly_report(sic: &str, facts: Vec<AsIsFact>) -> ParsedFiling {
        let mut filing = filing("10-Q", QUARTER_END, "1231");
        filing.company.industry = Some(
            IndustryCode::new(IndustryCode::SIC_SCHEME, sic)
                .expect("Given a hardcoded scheme and code, the creation should always succeed"),
        );
        ParsedFiling {
            facts,
            filing,
            findings: Vec::new(),
            member_labels: Vec::new(),
            filed_sums: Vec::new(),
            line_labels: LineLabels::default(),
            source: notes_source(),
            industry_source: None,
            counts: SourceCounts::default(),
        }
    }

    /// Returns the value of `member` on the axis of products for the quarter that ends on [`QUARTER_END`].
    /// A concept with a prefix is an extension concept.
    fn member_line(member: &str, concept: &str, value: &str) -> AsIsFact {
        let (prefix, name) = concept.split_once(':').unwrap_or(("us-gaap", concept));
        let mut line = since(7, name, value);
        line.concept = NamespaceFamily::new(prefix)
            .and_then(|family| ConceptName::new(family, name))
            .expect("Given a hardcoded concept, the creation should always succeed");
        line.context.dimensions = Dimensions::new([("ProductOrService", member)])
            .expect("Given one hardcoded pair, the creation should always succeed");
        line
    }

    /// Returns the 10-Q for [`QUARTER_END`] with the investing cash flow `-100` and one line of it, `name`, with
    /// the payment `100`.
    fn report_with_one_investing_line(name: &str) -> ParsedFiling {
        let total = since(7, "NetCashProvidedByUsedInInvestingActivities", "-100");
        let line = since(7, name, "100");
        let filed_sums = vec![CalculationArc {
            role: "4".to_owned(),
            parent: total.concept.clone(),
            child: line.concept.clone(),
            weight: BigDecimal::from(-1),
        }];
        ParsedFiling {
            filed_sums,
            ..quarterly_report("3711", vec![total, line])
        }
    }

    /// Returns the rule and the value of each candidate of `element` for `input`.
    async fn values_of(
        input: ParsedFiling,
        element: CanonicalElementKind,
    ) -> Vec<(String, BigDecimal)> {
        values_in(&output_of(input).await, element)
    }

    /// Returns the rule and the value of each candidate of `element` in `output`.
    fn values_in(
        output: &StandardizedFiling,
        element: CanonicalElementKind,
    ) -> Vec<(String, BigDecimal)> {
        output
            .candidates
            .iter()
            .filter(|candidate| candidate.concept == element)
            .filter_map(|candidate| match &candidate.value {
                CandidateValue::Reported { value, .. } => {
                    Some((candidate.rule.to_string(), value.clone()))
                }
                CandidateValue::Blocked => None,
            })
            .collect()
    }

    /// Returns the name of the template, the rule, and the reason of the output of `input`.
    async fn template_of(input: ParsedFiling) -> Option<(&'static str, String, String)> {
        output_of(input).await.template.map(|assignment| {
            (
                assignment.template.as_str(),
                assignment.rule.to_string(),
                assignment.reason,
            )
        })
    }

    async fn output_of(input: ParsedFiling) -> StandardizedFiling {
        let mut state = StandardizeFiling::new(input, us_gaap_context());
        state
            .compute_output_data_async()
            .await
            .expect("Given any as-is facts, the standardization should always succeed");
        state
            .into_parts()
            .1
            .expect("Given a computed state, the output should always be present")
    }

    #[tokio::test]
    async fn should_take_the_filed_sum_when_no_other_rule_knows_the_line() {
        let input = report_with_one_investing_line("PaymentsToAcquireCommercialRealEstate");

        let expected_result = vec![(
            "us-gaap/filed-sum/capital-expenditures@1".to_owned(),
            BigDecimal::from(100),
        )];

        let result = values_of(input, CashFlowConcept::CapitalExpenditures.element()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_take_zero_when_the_label_names_the_only_line_as_another_purchase() {
        let input = report_with_one_investing_line("PaymentsToAcquireProductiveAssets");
        let line_labels = input
            .filed_sums
            .iter()
            .map(|arc| (arc.child.clone(), "Asset acquisitions".to_owned()))
            .collect();
        let input = ParsedFiling {
            line_labels,
            ..input
        };

        let expected_result = vec![(
            "us-gaap/none-reported/capital-expenditures@1".to_owned(),
            BigDecimal::from(0),
        )];

        let result = values_of(input, CashFlowConcept::CapitalExpenditures.element()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_take_zero_when_the_proven_investing_cash_flow_has_no_purchase_of_property() {
        let input = report_with_one_investing_line("PaymentsToAcquireInvestments");

        let expected_result = vec![(
            "us-gaap/none-reported/capital-expenditures@1".to_owned(),
            BigDecimal::from(0),
        )];

        let result = values_of(input, CashFlowConcept::CapitalExpenditures.element()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_take_the_contract_revenue_when_the_calculation_of_the_filer_proves_it() {
        // Fiserv, third quarter of 2026. The other revenue is a detail inside the contract revenue.
        let revenue = since(
            7,
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "5196",
        );
        let other_revenue = since(7, "RevenueNotFromContractWithCustomer", "310");
        let costs = since(7, "CostsAndExpenses", "10690");
        let income = since(7, "OperatingIncomeLoss", "-5494");
        let arc = |child: &AsIsFact, weight: i64| CalculationArc {
            role: "4".to_owned(),
            parent: income.concept.clone(),
            child: child.concept.clone(),
            weight: BigDecimal::from(weight),
        };
        let input = ParsedFiling {
            filed_sums: vec![arc(&revenue, 1), arc(&costs, -1)],
            ..quarterly_report("7374", vec![revenue, other_revenue, costs, income.clone()])
        };

        let expected_result = vec![(
            "us-gaap/proven-part/revenue@2".to_owned(),
            BigDecimal::from(5196),
        )];

        let result = values_of(input, IncomeStatementConcept::Revenue.element()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_take_the_net_sales_when_the_filer_reports_a_revenue_of_zero() {
        // Eaton, year 2015, as a quarter.
        let zero = since(7, "Revenues", "0");
        let net_sales = since(7, "SalesRevenueNet", "20855");
        let income = since(7, "OperatingIncomeLoss", "2000");
        let input = ParsedFiling {
            filed_sums: vec![CalculationArc {
                role: "4".to_owned(),
                parent: income.concept.clone(),
                child: net_sales.concept.clone(),
                weight: BigDecimal::from(1),
            }],
            ..quarterly_report("3590", vec![zero, net_sales, income])
        };

        let expected_result = vec![(
            "us-gaap/alias/revenue@1".to_owned(),
            BigDecimal::from(20855),
        )];

        let result = values_of(input, IncomeStatementConcept::Revenue.element()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_take_the_pretax_income_when_the_calculation_of_the_filer_taxes_it() {
        let pretax = since(
            7,
            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
            "100",
        );
        let tax = since(7, "IncomeTaxExpenseBenefit", "20");
        let equity_income = since(7, "IncomeLossFromEquityMethodInvestments", "5");
        let net_income = since(7, "ProfitLoss", "85");
        let arc = |child: &AsIsFact, weight: i64| CalculationArc {
            role: "4".to_owned(),
            parent: net_income.concept.clone(),
            child: child.concept.clone(),
            weight: BigDecimal::from(weight),
        };
        let input = ParsedFiling {
            filed_sums: vec![arc(&pretax, 1), arc(&tax, -1), arc(&equity_income, 1)],
            ..quarterly_report("7374", vec![pretax, tax, equity_income, net_income.clone()])
        };

        let expected_result = vec![(
            "us-gaap/proven-part/pretax-income@2".to_owned(),
            BigDecimal::from(100),
        )];

        let result = values_of(input, IncomeStatementConcept::PretaxIncome.element()).await;

        assert_eq!(result, expected_result);
    }

    /// Returns a filing with the earnings per share of Wise in cents, for the year to March 2026, 0001193125-26-282911, on the dates of
    /// a quarter.
    fn earnings_per_share_in_cents() -> ParsedFiling {
        let in_unit = |mut fact: AsIsFact, unit: &str| {
            fact.unit = Some(
                Unit::from_str(unit)
                    .expect("Given a hardcoded unit, the parse should always succeed"),
            );
            fact
        };
        quarterly_report(
            "7389",
            vec![
                in_unit(since(7, "EarningsPerShareBasic", "48.92"), "USD/shares"),
                in_unit(
                    since(
                        7,
                        "WeightedAverageNumberOfSharesOutstandingBasic",
                        "1019500000",
                    ),
                    "shares",
                ),
                since(7, "NetIncomeLoss", "498700000"),
            ],
        )
    }

    #[tokio::test]
    async fn should_divide_the_shared_diluted_amount_by_100_when_the_basic_shares_prove_cents() {
        // Magnolia Bancorp, 0000927089-26-000033, also reports one amount for both and only basic shares. The amounts are those of Wise.
        let filing = earnings_per_share_in_cents();
        let line_labels = LineLabels::from_iter([(
            filing.facts[0].concept.clone(),
            "Earnings per common share, basic and diluted".to_owned(),
        )]);
        let input = ParsedFiling {
            line_labels,
            ..filing
        };

        let expected_result = vec![(
            "us-gaap/cents/earnings-per-share-diluted@1".to_owned(),
            BigDecimal::new(4892.into(), 4),
        )];

        let result = values_of(input, PerShareConcept::EarningsPerShareDiluted.element()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_divide_the_earnings_per_share_by_100_when_the_income_proves_that_they_are_in_cents()
     {
        let input = earnings_per_share_in_cents();

        let expected_result = vec![(
            "us-gaap/cents/earnings-per-share-basic@1".to_owned(),
            BigDecimal::new(4892.into(), 4),
        )];

        let result = values_of(input, PerShareConcept::EarningsPerShareBasic.element()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reverse_the_exchange_rate_effect_when_the_two_balances_contradict_it() {
        // The amounts of HUYA for 2024, 0001104659-26-048944, in USD and on the dates of a quarter.
        let cash = "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents";
        let june = Period::Instant {
            end: date(2026, 6, 30),
        };
        let opening = over(june, cash, "530110000");
        let input = quarterly_report(
            "7374",
            vec![
                since(7, "NetCashProvidedByUsedInOperatingActivities", "94283000"),
                since(
                    7,
                    "NetCashProvidedByUsedInInvestingActivities",
                    "3678535000",
                ),
                since(
                    7,
                    "NetCashProvidedByUsedInFinancingActivities",
                    "-3104671000",
                ),
                since(
                    7,
                    "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                    "-7685000",
                ),
                opening,
                instant(cash, "1205942000"),
            ],
        );

        let expected_result = vec![(
            "us-gaap/reversed-sign/exchange-rate-effect@1".to_owned(),
            BigDecimal::from(7_685_000),
        )];

        let result = values_of(input, CashFlowConcept::ExchangeRateEffect.element()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reverse_the_pretax_income_when_the_operating_and_the_net_income_contradict_it()
    {
        let input = quarterly_report(
            "3669",
            vec![
                since(7, "OperatingIncomeLoss", "-48205"),
                since(
                    7,
                    "IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest",
                    "46421",
                ),
                since(7, "ProfitLoss", "-46421"),
            ],
        );

        let expected_result = vec![(
            "us-gaap/reversed-sign/pretax-income@1".to_owned(),
            BigDecimal::from(-46421),
        )];

        let result = values_of(input, IncomeStatementConcept::PretaxIncome.element()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_find_no_line_for_the_operating_income_when_the_costs_lead_to_the_pretax_income()
    {
        let revenue = since(7, "Revenues", "100");
        let costs = since(7, "CostsAndExpenses", "60");
        let pretax = since(
            7,
            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest",
            "40",
        );
        let arc = |child: &AsIsFact, weight: i64| CalculationArc {
            role: "4".to_owned(),
            parent: pretax.concept.clone(),
            child: child.concept.clone(),
            weight: BigDecimal::from(weight),
        };
        let input = ParsedFiling {
            filed_sums: vec![arc(&revenue, 1), arc(&costs, -1)],
            line_labels: LineLabels::from_iter([(
                pretax.concept.clone(),
                "Income before income taxes".to_owned(),
            )]),
            ..quarterly_report("2834", vec![revenue, costs, pretax.clone()])
        };

        let expected_result = vec![Finding::NotReported {
            filing: input.filing.id.clone(),
            concept: IncomeStatementConcept::OperatingIncome.element(),
        }];

        let result = output_of(input).await.not_reported;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_prove_no_cash_when_all_cash_of_the_filing_is_restricted() {
        let assets = instant("Assets", "100");
        let restricted = instant("RestrictedCashAndCashEquivalentsAtCarryingValue", "19");
        let closing = instant(
            "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
            "19",
        );
        let input = ParsedFiling {
            filed_sums: vec![CalculationArc {
                role: "2".to_owned(),
                parent: assets.concept.clone(),
                child: restricted.concept.clone(),
                weight: BigDecimal::from(1),
            }],
            ..quarterly_report("4922", vec![assets, restricted, closing])
        };

        let expected_result = vec![Finding::NotReported {
            filing: input.filing.id.clone(),
            concept: BalanceSheetConcept::CashAndEquivalents.element(),
        }];

        let result = output_of(input).await.not_reported;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_prove_nothing_when_a_label_of_the_restricted_cash_also_names_free_cash() {
        let assets = instant("Assets", "100");
        let restricted = instant("RestrictedCashAndCashEquivalentsAtCarryingValue", "19");
        let closing = instant(
            "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
            "19",
        );
        let input = ParsedFiling {
            filed_sums: vec![CalculationArc {
                role: "2".to_owned(),
                parent: assets.concept.clone(),
                child: restricted.concept.clone(),
                weight: BigDecimal::from(1),
            }],
            line_labels: LineLabels::from_iter([(
                restricted.concept.clone(),
                "Cash and restricted cash".to_owned(),
            )]),
            ..quarterly_report("4922", vec![assets, restricted, closing])
        };

        let expected_result: Vec<Finding> = Vec::new();

        let result = output_of(input).await.not_reported;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_prove_no_amount_per_share_when_the_filing_has_only_a_net_income() {
        let net_income = since(7, "NetIncomeLoss", "10");
        let cash_flow = since(7, "NetCashProvidedByUsedInOperatingActivities", "12");
        let input = ParsedFiling {
            filed_sums: vec![CalculationArc {
                role: "4".to_owned(),
                parent: cash_flow.concept.clone(),
                child: net_income.concept.clone(),
                weight: BigDecimal::from(1),
            }],
            ..quarterly_report("4813", vec![net_income, cash_flow])
        };

        let expected_result = vec![
            Finding::NotReported {
                filing: input.filing.id.clone(),
                concept: PerShareConcept::EarningsPerShareBasic.element(),
            },
            Finding::NotReported {
                filing: input.filing.id.clone(),
                concept: PerShareConcept::EarningsPerShareDiluted.element(),
            },
        ];

        let result = output_of(input).await.not_reported;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_take_the_income_for_common_shareholders_when_the_label_names_a_subsidiary() {
        let net_income = since(7, "ProfitLoss", "1555");
        let noncontrolling = since(7, "NetIncomeLossAttributableToNoncontrollingInterest", "-3");
        let preferred = since(7, "PreferredStockDividendsIncomeStatementImpact", "1");
        let for_common = since(7, "NetIncomeLossAvailableToCommonStockholdersBasic", "1557");
        let arc = |child: &AsIsFact, weight: i64| CalculationArc {
            role: "4".to_owned(),
            parent: for_common.concept.clone(),
            child: child.concept.clone(),
            weight: BigDecimal::from(weight),
        };
        let input = ParsedFiling {
            filed_sums: vec![
                arc(&net_income, 1),
                arc(&noncontrolling, -1),
                arc(&preferred, -1),
            ],
            line_labels: LineLabels::from_iter([(
                preferred.concept.clone(),
                "Preferred stock dividends of subsidiary".to_owned(),
            )]),
            ..quarterly_report(
                "4931",
                vec![net_income, noncontrolling, preferred, for_common.clone()],
            )
        };

        let expected_result = vec![(
            "us-gaap/proven-part/net-income-attributable-to-parent@1".to_owned(),
            BigDecimal::from(1557),
        )];

        let result = values_of(
            input,
            IncomeStatementConcept::NetIncomeAttributableToParent.element(),
        )
        .await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_take_the_equity_line_of_the_filer_when_the_label_names_a_subsidiary() {
        let mut equity = instant("StockholdersEquity", "100");
        equity.concept = NamespaceFamily::new("wec")
            .and_then(|family| ConceptName::new(family, "TotalCommonShareholdersEquity"))
            .expect("Given a hardcoded prefix and name, the creation should always succeed");
        let retained = instant("RetainedEarningsAccumulatedDeficit", "100");
        let liabilities = instant("Liabilities", "50");
        let preferred = instant("PreferredStockValue", "3");
        let balance = instant("LiabilitiesAndStockholdersEquity", "153");
        let arc = |parent: &AsIsFact, child: &AsIsFact| CalculationArc {
            role: "2".to_owned(),
            parent: parent.concept.clone(),
            child: child.concept.clone(),
            weight: BigDecimal::from(1),
        };
        let input = ParsedFiling {
            filed_sums: vec![
                arc(&equity, &retained),
                arc(&balance, &liabilities),
                arc(&balance, &equity),
                arc(&balance, &preferred),
            ],
            line_labels: LineLabels::from_iter([(
                preferred.concept.clone(),
                "Preferred stock of subsidiary".to_owned(),
            )]),
            ..quarterly_report(
                "4931",
                vec![equity, retained, liabilities, preferred, balance],
            )
        };

        let expected_result = vec![(
            "us-gaap/proven-part/equity-attributable-to-parent@1".to_owned(),
            BigDecimal::from(100),
        )];

        let result = values_of(
            input,
            BalanceSheetConcept::EquityAttributableToParent.element(),
        )
        .await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_add_the_discontinued_flow_to_the_operating_cash_flow_when_only_the_label_names_it()
     {
        let operating = since(7, "NetCashProvidedByUsedInOperatingActivities", "500000000");
        let line = since(
            7,
            "NetCashProvidedByUsedInDiscontinuedOperations",
            "-40000000",
        );
        let change_in_cash = since(
            7,
            "CashAndCashEquivalentsPeriodIncreaseDecrease",
            "460000000",
        );
        let input = ParsedFiling {
            line_labels: LineLabels::from_iter([(
                line.concept.clone(),
                "Net cash used in operating activities of discontinued operations".to_owned(),
            )]),
            ..quarterly_report("7510", vec![operating, line, change_in_cash])
        };

        let expected_result = vec![(
            "us-gaap/proven-sum/operating-cash-flow@1".to_owned(),
            BigDecimal::from(460_000_000),
        )];

        let result = values_of(input, CashFlowConcept::OperatingCashFlow.element()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_take_the_cash_line_when_the_balance_sheet_reports_it_with_restricted_cash() {
        let cash = instant(
            "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
            "30",
        );
        let receivables = instant("AccountsReceivableNetCurrent", "20");
        let current_assets = instant("AssetsCurrent", "50");
        let arc = |child: &AsIsFact| CalculationArc {
            role: "2".to_owned(),
            parent: current_assets.concept.clone(),
            child: child.concept.clone(),
            weight: BigDecimal::from(1),
        };
        let input = ParsedFiling {
            filed_sums: vec![arc(&cash), arc(&receivables)],
            ..quarterly_report("2820", vec![cash, receivables, current_assets.clone()])
        };

        let expected_result = vec![(
            "us-gaap/balance-line/cash-and-equivalents@3".to_owned(),
            BigDecimal::from(30),
        )];

        let result = values_of(input, BalanceSheetConcept::CashAndEquivalents.element()).await;

        assert_eq!(result, expected_result);
    }

    /// Returns a 10-Q that reports a cash of 30 without its funds, 5 for them, and 35 with restricted cash. The linkbase
    /// adds `line` to the total assets.
    fn report_with_split_cash(line: &str) -> ParsedFiling {
        let cash_of = |member: &str, value: &str| {
            let mut cash = instant("CashAndCashEquivalentsAtCarryingValue", value);
            cash.context.dimensions = Dimensions::new([("ConsolidatedEntities", member)])
                .expect("Given one hardcoded pair, the creation should always succeed");
            cash
        };
        let facts = vec![
            cash_of("ConsolidatedEntityExcludingVie", "30"),
            cash_of("VariableInterestEntityPrimaryBeneficiary", "5"),
            instant(
                "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                "35",
            ),
        ];
        let filed_sums = vec![CalculationArc {
            role: "2".to_owned(),
            parent: instant("Assets", "0").concept,
            child: instant(line, "0").concept,
            weight: BigDecimal::from(1),
        }];
        ParsedFiling {
            filed_sums,
            ..quarterly_report("6282", facts)
        }
    }

    /// Returns the rules of the cash without dimensions of the output of `input`.
    async fn cash_rules_of(input: ParsedFiling) -> Vec<String> {
        output_of(input)
            .await
            .candidates
            .iter()
            .filter(|candidate| candidate.dimensions.is_empty())
            .filter(|candidate| {
                candidate.concept == BalanceSheetConcept::CashAndEquivalents.element()
            })
            .map(|candidate| candidate.rule.to_string())
            .collect()
    }

    #[tokio::test]
    async fn should_take_the_basic_earnings_per_share_as_the_diluted_ones_when_the_label_names_both()
     {
        // Costamare, 0001140361-26-007868.
        let amount = since(7, "EarningsPerShareBasic", "2.86");
        let line_labels = LineLabels::from_iter([(
            amount.concept.clone(),
            "Earnings per common share, basic and diluted".to_owned(),
        )]);
        let input = ParsedFiling {
            line_labels,
            ..quarterly_report("4412", vec![amount])
        };

        let expected_result = vec![(
            "us-gaap/shared-amount/earnings-per-share-diluted@1".to_owned(),
            BigDecimal::new(286.into(), 2),
        )];

        let result = values_of(input, PerShareConcept::EarningsPerShareDiluted.element()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_prove_the_diluted_sum_with_the_diluted_income_when_the_filing_also_reports_the_basic_one()
     {
        let facts = vec![
            since(
                7,
                "IncomeLossFromContinuingOperationsPerDilutedShare",
                "0.90",
            ),
            since(
                7,
                "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTaxPerDilutedShare",
                "0.05",
            ),
            since(
                7,
                "WeightedAverageNumberOfDilutedSharesOutstanding",
                "100000000",
            ),
            since(
                7,
                "NetIncomeLossAvailableToCommonStockholdersBasic",
                "90000000",
            ),
            since(
                7,
                "NetIncomeLossAvailableToCommonStockholdersDiluted",
                "95000000",
            ),
            since(
                7,
                "IncomeLossFromDiscontinuedOperationsNetOfTaxAttributableToReportingEntity",
                "5000000",
            ),
        ];
        let report = quarterly_report("4412", facts);

        let expected_result = vec![(
            "us-gaap/proven-sum/earnings-per-share-diluted@1".to_owned(),
            BigDecimal::new(95.into(), 2),
        )];

        let result = values_of(report, PerShareConcept::EarningsPerShareDiluted.element()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_add_the_earnings_per_share_of_the_two_parts_when_the_filing_reports_no_total() {
        // agilon health, 0001628280-26-011655.
        let facts = vec![
            since(
                7,
                "IncomeLossFromContinuingOperationsPerDilutedShare",
                "-0.98",
            ),
            since(
                7,
                "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTaxPerDilutedShare",
                "0.03",
            ),
            since(
                7,
                "WeightedAverageNumberOfDilutedSharesOutstanding",
                "413969000",
            ),
            since(7, "NetIncomeLoss", "-391347000"),
            since(
                7,
                "IncomeLossFromDiscontinuedOperationsNetOfTaxAttributableToReportingEntity",
                "14000000",
            ),
        ];

        let expected_result = vec![(
            "us-gaap/proven-sum/earnings-per-share-diluted@1".to_owned(),
            BigDecimal::new((-95).into(), 2),
        )];

        let result = values_of(
            quarterly_report("4412", facts),
            PerShareConcept::EarningsPerShareDiluted.element(),
        )
        .await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_take_the_earnings_per_share_of_the_common_stock_when_the_filing_reports_them_per_class()
     {
        let facts = [("CommonStock", "4.34"), ("CommonClassB", "4.05")]
            .into_iter()
            .map(|(class, value)| {
                let mut row = since(7, "EarningsPerShareDiluted", value);
                row.context.dimensions = Dimensions::new([("ClassOfStock", class)])
                    .expect("Given one pair, the creation should always succeed");
                row.decimals = Some(Decimals::Finite(2));
                row
            })
            .collect();
        let input = quarterly_report("2060", facts);

        let expected_result = vec![(
            "us-gaap/share-class/earnings-per-share-diluted@2".to_owned(),
            BigDecimal::new(434.into(), 2),
        )];

        let result: Vec<_> = output_of(input)
            .await
            .candidates
            .into_iter()
            .filter(|candidate| {
                candidate.concept == PerShareConcept::EarningsPerShareDiluted.element()
                    && candidate.dimensions.is_empty()
            })
            .filter_map(|candidate| match candidate.value {
                CandidateValue::Reported { value, .. } => Some((candidate.rule.to_string(), value)),
                CandidateValue::Blocked => None,
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_take_the_closing_cash_when_the_cash_line_of_a_bank_equals_it() {
        let facts = vec![
            instant("CashAndDueFromBanks", "40"),
            instant("InterestBearingDepositsInBanks", "900"),
            instant(
                "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                "40",
            ),
        ];
        let input = quarterly_report("6022", facts);

        let expected_result = vec!["us-gaap/closing-balance/cash-and-equivalents@1".to_owned()];

        let result = cash_rules_of(input).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_move_the_deposits_out_of_the_cash_when_the_closing_cash_of_a_bank_leaves_them_out()
     {
        let facts = vec![
            instant("CashAndDueFromBanks", "40"),
            instant("InterestBearingDepositsInBanks", "900"),
            instant(
                "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                "40",
            ),
        ];
        let input = quarterly_report("6022", facts);

        let expected_result = vec![BalanceSheetConcept::DepositsOutsideCash.element()];

        let result: Vec<CanonicalElementKind> = output_of(input)
            .await
            .candidates
            .into_iter()
            .map(|candidate| candidate.concept)
            .filter(|concept| {
                [
                    BalanceSheetConcept::InterestBearingDepositsInBanks.element(),
                    BalanceSheetConcept::DepositsOutsideCash.element(),
                ]
                .contains(concept)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_take_the_cash_without_the_funds_when_the_balance_sheet_adds_the_cash() {
        let input = report_with_split_cash("CashAndCashEquivalentsAtCarryingValue");

        let expected_result = vec!["us-gaap/entity-split/cash-and-equivalents@2".to_owned()];

        let result = cash_rules_of(input).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_take_no_part_of_the_cash_when_the_balance_sheet_adds_another_cash_line() {
        let input = report_with_split_cash("CashAndDueFromBanks");

        let expected_result: Vec<String> = Vec::new();

        let result = cash_rules_of(input).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_add_the_two_operating_cash_flows_when_the_linkbase_adds_them_up() {
        let total = since(7, "NetCashProvidedByUsedInOperatingActivities", "0").concept;
        let continuing = since(
            7,
            "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
            "7595",
        );
        let discontinued = since(
            7,
            "CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations",
            "-38",
        );
        let filed_sums = [&continuing, &discontinued]
            .map(|flow| CalculationArc {
                role: "4".to_owned(),
                parent: total.clone(),
                child: flow.concept.clone(),
                weight: BigDecimal::from(1),
            })
            .to_vec();
        let input = ParsedFiling {
            filed_sums,
            ..quarterly_report("4813", vec![continuing, discontinued])
        };

        let expected_result = vec![(
            "us-gaap/proven-sum/operating-cash-flow@1".to_owned(),
            BigDecimal::from(7557),
        )];

        let result = values_of(input, CashFlowConcept::OperatingCashFlow.element()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_correct_the_three_cash_flows_when_the_filing_repeats_the_exchange_rate_effect()
    {
        // Restaurant Brands International Limited Partnership, fiscal year 2025, 0001618755-26-000009.
        let lines = [
            since(
                1,
                "NetCashProvidedByUsedInOperatingActivities",
                "1714000000",
            ),
            since(
                1,
                "NetCashProvidedByUsedInInvestingActivities",
                "-318000000",
            ),
            since(
                1,
                "NetCashProvidedByUsedInFinancingActivities",
                "-1436000000",
            ),
            since(
                1,
                "NetCashProvidedByUsedInDiscontinuedOperations",
                "-81000000",
            ),
            since(
                1,
                "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                "16000000",
            ),
        ];
        let change = since(
            1,
            "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseIncludingExchangeRateEffect",
            "-105000000",
        );
        let filed_sums = lines
            .iter()
            .map(|line| CalculationArc {
                role: "5".to_owned(),
                parent: change.concept.clone(),
                child: line.concept.clone(),
                weight: BigDecimal::from(1),
            })
            .collect();
        let of_note = [
            since(
                1,
                "CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations",
                "-100000000",
            ),
            since(
                1,
                "CashProvidedByUsedInInvestingActivitiesDiscontinuedOperations",
                "-6000000",
            ),
            since(
                1,
                "CashProvidedByUsedInFinancingActivitiesDiscontinuedOperations",
                "25000000",
            ),
            since(
                1,
                "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsDisposalGroupIncludingDiscontinuedOperations",
                "16000000",
            ),
        ];
        let facts = lines.into_iter().chain(of_note).chain([change]).collect();
        let input = ParsedFiling {
            filed_sums,
            ..quarterly_report("5812", facts)
        };

        let expected_result = vec![
            (
                "us-gaap/proven-sum/operating-cash-flow@1".to_owned(),
                BigDecimal::from(1_614_000_000),
            ),
            (
                "us-gaap/proven-sum/investing-cash-flow@1".to_owned(),
                BigDecimal::from(-324_000_000),
            ),
            (
                "us-gaap/proven-sum/financing-cash-flow@1".to_owned(),
                BigDecimal::from(-1_411_000_000),
            ),
        ];

        let output = output_of(input).await;
        let result = [
            CashFlowConcept::OperatingCashFlow,
            CashFlowConcept::InvestingCashFlow,
            CashFlowConcept::FinancingCashFlow,
        ]
        .map(|flow| values_in(&output, flow.element()))
        .concat();

        assert_eq!(result, expected_result);
    }

    /// Returns a combined report of the filer and its subsidiary. Each gives its total assets under its member.
    fn combined_report() -> ParsedFiling {
        let [parent, subsidiary] = [("Parent", "500"), ("Sub", "400")].map(|(member, value)| {
            let mut assets = instant("Assets", value);
            assets.context.dimensions = Dimensions::new([("LegalEntity", member)])
                .expect("Given one hardcoded pair, the creation should always succeed");
            assets
        });
        let [cover, cover_of_subsidiary] = [(&parent, "0000320193"), (&subsidiary, "0000000002")]
            .map(|(assets, cik)| {
                let mut cover = assets.clone();
                cover.concept = NamespaceFamily::new("dei")
                    .and_then(|family| ConceptName::new(family, "EntityCentralIndexKey"))
                    .expect("Given a hardcoded concept, the creation should always succeed");
                cover.value = FactValue::Text(cik.to_owned());
                cover
            });
        let cover = AsIsFact {
            context: instant("Assets", "0").context,
            ..cover
        };
        quarterly_report("7830", vec![cover, cover_of_subsidiary, parent, subsidiary])
    }

    #[tokio::test]
    async fn should_name_the_fact_as_filed_in_the_conflict_when_two_copies_of_the_filer_disagree() {
        let mut input = combined_report();
        let mut copy = input.facts[2].clone();
        copy.copy_rank = 1;
        copy.value = FactValue::Numeric(BigDecimal::from(900_000_000));
        input.facts.push(copy);

        let expected_result = vec![input.facts[2].key()];

        let result: Vec<_> = output_of(input)
            .await
            .conflicts
            .into_iter()
            .filter_map(|finding| match finding {
                Finding::Conflict { key, .. } => Some(key),
                _ => None,
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_the_debt_issued_once_when_the_filer_gives_it_with_and_without_its_member()
    {
        let mut input = combined_report();
        let mut with_member = since(7, "ProceedsFromIssuanceOfLongTermDebt", "30");
        with_member.context.dimensions = Dimensions::new([("LegalEntity", "Parent")])
            .expect("Given one hardcoded pair, the creation should always succeed");
        input.facts.push(with_member);
        input
            .facts
            .push(since(7, "ProceedsFromIssuanceOfSecuredDebt", "30"));

        let expected_result = vec![(
            "us-gaap/total/debt-issued@1".to_owned(),
            BigDecimal::from(30),
        )];

        let result = values_of(input, CashFlowConcept::DebtIssued.element()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_the_total_assets_of_the_filer_when_a_combined_report_gives_them_under_its_member()
     {
        let input = combined_report();

        let expected_result = vec![(Dimensions::default(), vec![input.facts[2].key()])];

        let result: Vec<_> = output_of(input)
            .await
            .candidates
            .into_iter()
            .map(|candidate| (candidate.dimensions, candidate.inputs))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_fact_as_filed_in_the_template_when_the_filing_is_a_combined_report() {
        let input = combined_report();

        let expected_result = Some(vec![input.facts[2].key()]);

        let result = output_of(input)
            .await
            .template
            .map(|template| template.inputs);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_state_name_when_created() {
        let state = StandardizeFiling::new(fixture_parsed_filing().await, us_gaap_context());

        let expected_result = "Standardize Filing";

        let result = state.state_name().to_string();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_facts_of_the_input_when_standardizing_the_fixture_filing() {
        let input = fixture_parsed_filing().await;

        let expected_result = input.facts.clone();

        let result = output_of(input).await.parsed.facts;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_candidates_when_standardizing_the_fixture_filing() {
        let input = fixture_parsed_filing().await;

        let expected_result = 151;

        let result = output_of(input).await.candidates.len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_the_segment_candidates_when_standardizing_the_fixture_filing() {
        let input = fixture_parsed_filing().await;

        // Revenue and customer revenue on 4 segment and product members, and net income, income tax, net income of
        // the parent, depreciation, and compensation expense on the reportable segment, for each
        // of 2 periods.
        let expected_result = 26;

        let result = output_of(input)
            .await
            .candidates
            .iter()
            .filter(|candidate| !candidate.dimensions.is_empty())
            .count();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_drop_the_debt_maturity_bucket_when_the_filing_reports_no_fiscal_year() {
        let input = parsed_filing_with_debt_maturity_bucket().await;

        let expected_result = 151;

        let result = output_of(input).await.candidates.len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_debt_maturity_bucket_when_the_filing_reports_a_fiscal_year() {
        let mut input = parsed_filing_with_debt_maturity_bucket().await;
        input.filing.fiscal_period = Some(
            FiscalPeriod::new("FY")
                .expect("Given a hardcoded fiscal period, the creation should always succeed"),
        );

        let expected_result = 152;

        let result = output_of(input).await.candidates.len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_add_each_class_and_no_total_when_the_filing_reports_the_shares_only_per_class()
    {
        let input = parsed_filing_with_share_classes().await;

        // The fixture 10-Q reports 150,000,000 shares at 2 dates, so each date has two classes.
        let expected_result = vec![
            (CLASS.to_owned(), Some(BigDecimal::from(150_000_000))),
            (CLASS.to_owned(), Some(BigDecimal::from(150_000_000))),
            (CLASS.to_owned(), Some(BigDecimal::from(150_000_000))),
            (CLASS.to_owned(), Some(BigDecimal::from(150_000_000))),
        ];

        let result: Vec<(String, Option<BigDecimal>)> = output_of(input)
            .await
            .candidates
            .iter()
            .filter(|candidate| candidate.concept == ShareCountConcept::SharesOutstanding.element())
            .map(|candidate| {
                let value = match &candidate.value {
                    CandidateValue::Reported { value, .. } => Some(value.clone()),
                    CandidateValue::Blocked => None,
                };
                (candidate.rule.as_str().to_owned(), value)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_add_a_count_per_class_when_the_filing_reports_the_shares_issued_per_class() {
        let mut input = fixture_parsed_filing().await;
        let mut issued = input
            .facts
            .iter()
            .find(|fact| fact.concept.local_name() == "CommonStockSharesIssued")
            .expect("Given the fixture 10-Q, the filing should always report its shares issued")
            .clone();
        issued.context.dimensions = Dimensions::new([("ClassOfStock", "CommonClassA")])
            .expect("Given one hardcoded pair, the creation should always succeed");
        input.facts.push(issued);

        let expected_result = vec![ShareCountConcept::CommonSharesIssued.element()];

        let result: Vec<_> = output_of(input)
            .await
            .candidates
            .iter()
            .filter(|candidate| candidate.rule.as_str() == CLASS)
            .map(|candidate| candidate.concept)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_the_premiums_when_only_one_member_reports_them() {
        let facts = vec![
            since(7, "Revenues", "150"),
            member_line("InsuranceAndOther", "Revenues", "100"),
            member_line("InsuranceAndOther", "PremiumsEarnedNet", "90"),
            member_line("InsuranceAndOther", "brka:OtherFees", "10"),
            member_line("Railroad", "Revenues", "50"),
            member_line("Railroad", "brka:Freight", "30"),
            member_line("Railroad", "brka:Services", "20"),
        ];
        let input = quarterly_report("6331", facts);

        let expected_result = vec!["core/line-sum/product@1".to_owned()];

        let result: Vec<String> = output_of(input)
            .await
            .candidates
            .iter()
            .filter(|candidate| candidate.dimensions.is_empty())
            .filter(|candidate| {
                candidate.concept == IncomeStatementConcept::PremiumsEarned.element()
            })
            .map(|candidate| candidate.rule.to_string())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_no_conflict_when_the_copy_ranks_of_the_fixture_filing_agree() {
        let input = fixture_parsed_filing().await;

        let expected_result = 0;

        let result = output_of(input).await.conflicts.len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_one_conflict_when_two_copy_ranks_disagree() {
        let input = parsed_filing_with_conflict().await;

        let expected_result = 1;

        let result = output_of(input).await.conflicts.len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_blocked_candidate_when_two_copy_ranks_disagree() {
        let input = parsed_filing_with_conflict().await;

        // The conflicting concept is an alias of the customer revenue and a part of the revenue.
        let expected_result = 2;

        let result = output_of(input)
            .await
            .candidates
            .iter()
            .filter(|candidate| candidate.value == CandidateValue::Blocked)
            .count();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_assign_bank_when_deposits_lead_the_liabilities() {
        let facts = vec![
            instant("Assets", "5091545000000"),
            instant("Liabilities", "4719177000000"),
            instant("Deposits", "2780793000000"),
        ];
        let input = quarterly_report("6021", facts);

        let expected_result = Some((
            "bank",
            "us-gaap/template/deposits@1".to_owned(),
            "Deposits 58.9% of Liabilities".to_owned(),
        ));

        let result = template_of(input).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_assign_industrial_when_a_parsed_notes_filing_has_a_classified_balance_sheet() {
        let input = fixture_parsed_filing().await;

        let expected_result = Some((
            "industrial",
            "us-gaap/template/classified@1".to_owned(),
            "AssetsCurrent reported".to_owned(),
        ));

        let result = template_of(input).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_assign_insurer_by_the_sic_code_for_berkshire_hathaway() {
        let facts = vec![
            instant("Assets", "1303907000000"),
            instant("Liabilities", "540279000000"),
            instant("LiabilityForFuturePolicyBenefits", "16712000000"),
        ];
        let input = quarterly_report("6331", facts);

        let expected_result = Some((
            "insurer",
            "us-gaap/template/insurance-carrier@1".to_owned(),
            "sic:6331".to_owned(),
        ));

        let result = template_of(input).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_assign_no_template_when_the_filing_reports_no_total_assets() {
        let facts = vec![instant("Liabilities", "600"), instant("Deposits", "300")];
        let input = quarterly_report("6021", facts);

        let expected_result = None;

        let result = template_of(input).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_assign_no_template_when_the_filing_reports_total_assets_of_ifrs_only() {
        let mut assets = instant("Assets", "1000");
        assets.concept = NamespaceFamily::new("ifrs-full")
            .and_then(|family| ConceptName::new(family, "Assets"))
            .expect("Given a hardcoded family and local name, the creation should always succeed");
        let input = quarterly_report("6021", vec![assets]);

        let expected_result = None;

        let result = template_of(input).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_serialize_counts_instead_of_candidates_when_computed() {
        let mut state = StandardizeFiling::new(fixture_parsed_filing().await, us_gaap_context());
        state
            .compute_output_data_async()
            .await
            .expect("Given any as-is facts, the standardization should always succeed");

        let expected_result = serde_json::json!({
            "accession_number": "0001628280-26-068246",
            "candidates_count": 151,
            "conflicts_count": 0,
        });

        let result = serde_json::to_value(&state).expect(
            "Given a state of strings and numbers, the serialization should always succeed",
        );

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_standardize_filing() {
        implements_auto_traits::<StandardizeFiling>();
    }

    const fn implements_state<T: State + Serialize>() {}
    #[test]
    const fn should_implement_state_and_serialize_for_standardize_filing() {
        implements_state::<StandardizeFiling>();
    }
}
