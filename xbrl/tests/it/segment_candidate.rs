//! # Segment Candidate Integration Tests
//!
//! Runs `core/dedup/more-precise@1` and tiers 1 and 2 with [`UsGaap`] on facts with dimensions. A
//! registry that holds [`UsGaap`] as [`Plugin::WithSegmentAxes`] gives a candidate for each
//! segment fact. A registry from [`Registry::new`] gives none.
//!
//! ## External Dependencies
//!
//! None. The tests build their facts in code.

use std::str::FromStr;

use bigdecimal::BigDecimal;
use pretty_assertions::assert_eq;
use xbrl::core::alias::resolve_aliases;
use xbrl::core::candidate::CandidateValue;
use xbrl::core::confidence::Confidence;
use xbrl::core::dedup::more_precise;
use xbrl::core::elements::{CanonicalElementKind, IncomeStatementConcept};
use xbrl::core::fact::{AsIsFact, Decimals, Dimensions, FactKey, FactValue};
use xbrl::core::rule::RuleId;
use xbrl::core::taxonomy::registry::{Plugin, Registry};
use xbrl::tests::fixtures::sample_fact::{date, fact, source};
use xbrl::us_gaap::UsGaap;

/// The standard concept, the rule, the dimensions, and the value of a candidate.
type Summary = (CanonicalElementKind, RuleId, Dimensions, CandidateValue);

/// Runs `core/dedup/more-precise@1` and tiers 1 and 2 on `facts`, and returns the summary of each
/// candidate.
fn resolve(facts: &[AsIsFact], registry: &Registry<'_>) -> Vec<Summary> {
    resolve_aliases(&more_precise(facts), registry)
        .candidates
        .into_iter()
        .map(|candidate| {
            (
                candidate.concept,
                candidate.rule,
                candidate.dimensions,
                candidate.value,
            )
        })
        .collect()
}

/// Returns the fact `us-gaap:<local_name>` = `value` with the axis and member pairs `pairs`.
fn fact_with(local_name: &str, value: &str, pairs: &[(&str, &str)]) -> AsIsFact {
    let filing = source("0000320193-24-000123", date(2024, 11, 1));
    let mut fact = fact(&filing, local_name, value);
    fact.context.dimensions = dimensions(pairs);
    fact
}

fn dimensions(pairs: &[(&str, &str)]) -> Dimensions {
    Dimensions::new(pairs.iter().copied())
        .expect("Given hardcoded axis and member pairs, the creation should always succeed")
}

fn rule(text: &str) -> RuleId {
    RuleId::from_str(text)
        .expect("Given a hardcoded rule ID in the documented form, the parse should always succeed")
}

/// Returns the candidate value `value` at `decimals` -6 and confidence [`Confidence::Exact`].
fn exact(value: i64) -> CandidateValue {
    CandidateValue::Reported {
        value: BigDecimal::from(value),
        decimals: Some(Decimals::Finite(-6)),
        confidence: Confidence::Exact,
    }
}

/// Returns the candidate value `value` at `decimals` -6 and confidence [`Confidence::Synonym`].
fn synonym(value: i64) -> CandidateValue {
    CandidateValue::Reported {
        value: BigDecimal::from(value),
        decimals: Some(Decimals::Finite(-6)),
        confidence: Confidence::Synonym,
    }
}

#[test]
fn should_give_a_revenue_candidate_with_the_segment_when_revenues_carry_the_cloud_segment() {
    let us_gaap = UsGaap::new();
    let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
        .expect("Given one plug-in with distinct families, the registry should always start");
    let facts = vec![fact_with(
        "Revenues",
        "24000000000",
        &[("BusinessSegments", "Cloud")],
    )];

    let expected_result = vec![(
        IncomeStatementConcept::Revenue.element(),
        rule("us-gaap/alias/revenue@1"),
        dimensions(&[("BusinessSegments", "Cloud")]),
        exact(24_000_000_000),
    )];

    let result = resolve(&facts, &registry);

    assert_eq!(result, expected_result);
}

#[test]
fn should_give_a_revenue_candidate_with_both_axes_when_revenues_carry_a_segment_and_a_product() {
    let us_gaap = UsGaap::new();
    let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
        .expect("Given one plug-in with distinct families, the registry should always start");
    let segment_and_product = [
        ("BusinessSegments", "Cloud"),
        ("ProductOrService", "Licenses"),
    ];
    let facts = vec![fact_with("Revenues", "6000000000", &segment_and_product)];

    let expected_result = vec![(
        IncomeStatementConcept::Revenue.element(),
        rule("us-gaap/alias/revenue@1"),
        dimensions(&segment_and_product),
        exact(6_000_000_000),
    )];

    let result = resolve(&facts, &registry);

    assert_eq!(result, expected_result);
}

#[test]
fn should_give_a_part_candidate_of_the_segment_when_the_filing_reports_the_part_alone() {
    let us_gaap = UsGaap::new();
    let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
        .expect("Given one plug-in with distinct families, the registry should always start");
    let cloud = [("BusinessSegments", "Cloud")];
    let facts = vec![fact_with(
        "RevenueFromContractWithCustomerExcludingAssessedTax",
        "24000000000",
        &cloud,
    )];

    let expected_result = vec![
        (
            IncomeStatementConcept::Revenue.element(),
            rule("us-gaap/part/revenue@2"),
            dimensions(&cloud),
            synonym(24_000_000_000),
        ),
        (
            IncomeStatementConcept::CustomerRevenue.element(),
            rule("us-gaap/alias/customer-revenue@1"),
            dimensions(&cloud),
            exact(24_000_000_000),
        ),
    ];

    let result = resolve(&facts, &registry);

    assert_eq!(result, expected_result);
}

#[test]
fn should_give_no_part_candidate_of_the_segment_when_the_filing_reports_an_other_part_without_dimensions()
 {
    let us_gaap = UsGaap::new();
    let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
        .expect("Given one plug-in with distinct families, the registry should always start");
    let facts = vec![
        fact_with(
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "24000000000",
            &[("BusinessSegments", "Cloud")],
        ),
        fact_with("OperatingLeaseLeaseIncome", "500000000", &[]),
    ];

    let expected_result = vec![
        (
            IncomeStatementConcept::CustomerRevenue.element(),
            rule("us-gaap/alias/customer-revenue@1"),
            dimensions(&[("BusinessSegments", "Cloud")]),
            exact(24_000_000_000),
        ),
        (
            IncomeStatementConcept::LeaseIncome.element(),
            rule("us-gaap/narrow-part/lease-income@1"),
            dimensions(&[]),
            synonym(500_000_000),
        ),
    ];

    let result = resolve(&facts, &registry);

    assert_eq!(result, expected_result);
}

#[test]
fn should_give_no_candidate_when_the_fact_carries_a_legal_entity() {
    let us_gaap = UsGaap::new();
    let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
        .expect("Given one plug-in with distinct families, the registry should always start");
    let facts = vec![fact_with(
        "Revenues",
        "24000000000",
        &[("LegalEntity", "OhioPowerCompany")],
    )];

    let expected_result: Vec<Summary> = Vec::new();

    let result = resolve(&facts, &registry);

    assert_eq!(result, expected_result);
}

#[test]
fn should_give_no_candidate_when_the_fact_carries_a_debt_instrument() {
    let us_gaap = UsGaap::new();
    let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
        .expect("Given one plug-in with distinct families, the registry should always start");
    let facts = vec![fact_with(
        "InterestExpense",
        "100000000",
        &[("DebtInstrument", "SeniorNotesDue2030")],
    )];

    let expected_result: Vec<Summary> = Vec::new();

    let result = resolve(&facts, &registry);

    assert_eq!(result, expected_result);
}

#[test]
fn should_give_no_candidate_when_one_of_two_axes_is_no_segment_axis() {
    let us_gaap = UsGaap::new();
    let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
        .expect("Given one plug-in with distinct families, the registry should always start");
    let facts = vec![fact_with(
        "Revenues",
        "24000000000",
        &[
            ("BusinessSegments", "Cloud"),
            ("LegalEntity", "OhioPowerCompany"),
        ],
    )];

    let expected_result: Vec<Summary> = Vec::new();

    let result = resolve(&facts, &registry);

    assert_eq!(result, expected_result);
}

#[test]
fn should_give_no_candidate_when_the_registry_holds_the_plugin_without_segment_axes() {
    let us_gaap = UsGaap::new();
    let registry = Registry::new(vec![&us_gaap])
        .expect("Given one plug-in with distinct families, the registry should always start");
    let facts = vec![fact_with(
        "Revenues",
        "24000000000",
        &[("BusinessSegments", "Cloud")],
    )];

    let expected_result: Vec<Summary> = Vec::new();

    let result = resolve(&facts, &registry);

    assert_eq!(result, expected_result);
}

#[test]
fn should_give_no_candidate_when_a_per_share_concept_carries_the_cloud_segment() {
    let us_gaap = UsGaap::new();
    let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
        .expect("Given one plug-in with distinct families, the registry should always start");
    let mut eps = fact_with(
        "EarningsPerShareBasic",
        "1.25",
        &[("BusinessSegments", "Cloud")],
    );
    eps.decimals = Some(Decimals::Finite(2));
    let facts = vec![eps];

    let expected_result: Vec<Summary> = Vec::new();

    let result = resolve(&facts, &registry);

    assert_eq!(result, expected_result);
}

#[test]
fn should_block_only_the_segment_candidate_when_the_segment_fact_has_a_conflict() {
    let us_gaap = UsGaap::new();
    let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
        .expect("Given one plug-in with distinct families, the registry should always start");
    let cloud = [("BusinessSegments", "Cloud")];
    let quarter = fact_with("Revenues", "24000000000", &cloud);
    let mut stub = quarter.clone();
    stub.value = FactValue::Numeric(BigDecimal::from(16_000_000_000_i64));
    stub.copy_rank = 1;
    let facts = vec![fact_with("Revenues", "391035000000", &[]), quarter, stub];

    let expected_result = vec![
        (
            IncomeStatementConcept::Revenue.element(),
            rule("us-gaap/alias/revenue@1"),
            Dimensions::default(),
            exact(391_035_000_000),
        ),
        (
            IncomeStatementConcept::Revenue.element(),
            rule("us-gaap/alias/revenue@1"),
            dimensions(&cloud),
            CandidateValue::Blocked,
        ),
    ];

    let result = resolve(&facts, &registry);

    assert_eq!(result, expected_result);
}

#[test]
fn should_give_no_segment_candidate_from_the_goods_part_when_the_goods_part_without_dimensions_is_not_the_consolidated_revenue()
 {
    let us_gaap = UsGaap::new();
    let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
        .expect("Given one plug-in with distinct families, the registry should always start");
    let united_states = [("Geographical", "US")];
    let facts = vec![
        fact_with("Revenues", "60000000", &[]),
        fact_with("SalesRevenueGoodsNet", "45000000", &[]),
        fact_with("ContractsRevenue", "15000000", &[]),
        fact_with("SalesRevenueGoodsNet", "6316000", &united_states),
        fact_with("ContractsRevenue", "7758000", &united_states),
    ];

    let expected_result = vec![(
        IncomeStatementConcept::Revenue.element(),
        rule("us-gaap/alias/revenue@1"),
        Dimensions::default(),
        exact(60_000_000),
    )];

    let result = resolve(&facts, &registry);

    assert_eq!(result, expected_result);
}

#[test]
fn should_take_the_contract_revenue_of_a_product_when_the_total_of_a_utility_is_one_line_there() {
    let us_gaap = UsGaap::new();
    let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
        .expect("Given one plug-in with distinct families, the registry should always start");
    let transmission = [("ProductOrService", "TransmissionBaseRevenuesTcosRevenues")];
    // Oncor, fiscal year 2025, 0001193311-26-000007.
    let facts = vec![
        fact_with("Revenues", "6778000000", &[]),
        fact_with(
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "1696000000",
            &transmission,
        ),
        fact_with(
            "RegulatedAndUnregulatedOperatingRevenue",
            "3000000",
            &transmission,
        ),
    ];

    let expected_result = vec![
        (
            IncomeStatementConcept::Revenue.element(),
            rule("us-gaap/alias/revenue@1"),
            Dimensions::default(),
            exact(6_778_000_000),
        ),
        (
            IncomeStatementConcept::Revenue.element(),
            rule("us-gaap/part/revenue@2"),
            dimensions(&transmission),
            synonym(1_696_000_000),
        ),
    ];

    let result: Vec<_> = resolve(&facts, &registry)
        .into_iter()
        .filter(|(element, ..)| *element == IncomeStatementConcept::Revenue.element())
        .collect();

    assert_eq!(result, expected_result);
}

#[test]
fn should_take_the_total_of_a_utility_for_a_segment_when_it_is_the_whole_of_the_company() {
    let us_gaap = UsGaap::new();
    let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
        .expect("Given one plug-in with distinct families, the registry should always start");
    let gas = [("BusinessSegments", "GasUtilitiesandInfrastructure")];
    // Duke Energy, second quarter of 2020, 0001326160-21-000216.
    let facts = vec![
        fact_with("RegulatedAndUnregulatedOperatingRevenue", "5421000000", &[]),
        fact_with("RegulatedAndUnregulatedOperatingRevenue", "265000000", &gas),
        fact_with(
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "271000000",
            &gas,
        ),
    ];

    let expected_result = vec![
        (
            IncomeStatementConcept::Revenue.element(),
            rule("us-gaap/alias/revenue@1"),
            Dimensions::default(),
            synonym(5_421_000_000),
        ),
        (
            IncomeStatementConcept::Revenue.element(),
            rule("us-gaap/alias/revenue@1"),
            dimensions(&gas),
            synonym(265_000_000),
        ),
    ];

    let result: Vec<_> = resolve(&facts, &registry)
        .into_iter()
        .filter(|(element, ..)| *element == IncomeStatementConcept::Revenue.element())
        .collect();

    assert_eq!(result, expected_result);
}

/// Returns the inputs of each candidate that tiers 1 and 2 give for `facts` with segment axes.
fn inputs(facts: &[AsIsFact]) -> Vec<Vec<FactKey>> {
    let us_gaap = UsGaap::new();
    let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
        .expect("Given one plug-in with distinct families, the registry should always start");
    resolve_aliases(&more_precise(facts), &registry)
        .candidates
        .into_iter()
        .map(|candidate| candidate.inputs)
        .collect()
}

#[test]
fn should_name_the_filed_fact_as_the_only_input_when_the_company_and_a_segment_have_an_operating_income()
 {
    let facts = vec![
        fact_with("OperatingIncomeLoss", "9000000000", &[]),
        fact_with(
            "OperatingIncomeLoss",
            "7000000000",
            &[("BusinessSegments", "Cloud")],
        ),
    ];

    let expected_result = vec![vec![facts[0].key()], vec![facts[1].key()]];

    let result = inputs(&facts);

    assert_eq!(result, expected_result);
}

#[test]
fn should_name_the_filed_fact_as_the_only_input_when_a_part_carries_the_cloud_segment() {
    let facts = vec![fact_with(
        "RevenueFromContractWithCustomerExcludingAssessedTax",
        "24000000000",
        &[("BusinessSegments", "Cloud")],
    )];

    let expected_result = vec![vec![facts[0].key()], vec![facts[0].key()]];

    let result = inputs(&facts);

    assert_eq!(result, expected_result);
}
