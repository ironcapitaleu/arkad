//! # Share Place
//!
//! Provides [`add_share_places`], which gives one candidate per share count that a filing reports
//! for one class of stock or for one component of equity.
//!
//! The axis kind comes from [`ShareClassAxes`](super::taxonomy::share_class::ShareClassAxes) of the
//! plug-in that resolves the concept of each fact, so this module names no axis and no member of a
//! taxonomy.

use super::alias::FilingCandidates;
use super::candidate::{Candidate, CandidateValue};
use super::confidence::Confidence;
use super::dedup::Copies;
use super::elements::{CanonicalElementKind, DisclosureConcept};
use super::fact::{AsIsFact, FactKey, FactValue};
use super::share_total::candidate;
use super::taxonomy::registry::Registry;
use super::taxonomy::share_class::ShareClassAxisKind;

/// The rule ID of the count of one class of stock.
pub const CLASS: &str = "core/share-total/class@3";

/// The rule ID of the count of one component of equity.
pub const COMPONENT: &str = "core/share-total/component@1";

/// Adds one candidate for each share count with one dimension on a share-class axis.
///
/// A fact counts if all of these hold:
///
/// - The plug-in that resolves its concept lists the concept for a [`ShareCountConcept`](super::elements::ShareCountConcept).
/// - Its value is numeric, and its unit is the unit of the share count.
/// - It has exactly one dimension, on an axis of
///   [`share_class_axes`](super::taxonomy::share_class::ShareClassAxes::share_class_axes).
///
/// The candidate keeps the period, the value, and the dimension as filed. It has the rule [`CLASS`]
/// on an axis of kind [`ShareClassAxisKind::ClassOfStock`] and the rule [`COMPONENT`] on an axis of
/// kind [`ShareClassAxisKind::EquityComponents`], and the confidence [`Confidence::Exact`]. Every
/// member counts, also a component without a role. No rule adds the counts.
///
/// If the copies of a fact conflict, the candidate of its concept, period, and dimension is
/// blocked, and `inputs` names each rank, sorted. A copy without a value conflicts with a copy with
/// one. The other candidates stay as they are.
#[must_use]
pub fn add_share_places(
    resolved: FilingCandidates,
    copies: &Copies<'_>,
    registry: &Registry<'_>,
) -> FilingCandidates {
    let mut candidates = resolved.candidates;
    candidates.extend(share_places(copies, registry));
    FilingCandidates {
        candidates,
        findings: resolved.findings,
    }
}

/// Returns the candidates that [`add_share_places`] adds.
pub(super) fn share_places(copies: &Copies<'_>, registry: &Registry<'_>) -> Vec<Candidate> {
    let reported = copies.facts.iter().filter_map(|fact| {
        let FactValue::Numeric(value) = &fact.value else {
            return None;
        };
        let value = CandidateValue::Reported {
            value: value.clone(),
            decimals: fact.decimals,
            confidence: Confidence::Exact,
        };
        place_candidate(fact, registry, value, vec![fact.key()])
    });
    let blocked = copies.conflicts.iter().filter_map(|ranks| {
        let inputs = ranks.iter().map(|rank| rank.key()).collect();
        place_candidate(ranks[0], registry, CandidateValue::Blocked, inputs)
    });
    reported.chain(blocked).collect()
}

/// Returns the candidate of `fact` under its own dimension, or `None` if the fact does not count
/// by the rules of [`add_share_places`].
fn place_candidate(
    fact: &AsIsFact,
    registry: &Registry<'_>,
    value: CandidateValue,
    inputs: Vec<FactKey>,
) -> Option<Candidate> {
    let element = share_count_of(fact, registry)?;
    let rule = place_rule(fact, registry)?;
    let count = candidate(fact, element, registry, value, rule, inputs)?;
    Some(Candidate {
        dimensions: fact.context.dimensions.clone(),
        ..count
    })
}

/// Returns the share count that lists the concept of `fact`, if the fact has its unit.
fn share_count_of(fact: &AsIsFact, registry: &Registry<'_>) -> Option<CanonicalElementKind> {
    let plugin = registry.resolver(fact.concept.family())?;
    let element = plugin
        .aliases()
        .iter()
        .filter(|aliases| is_share_count(aliases.element))
        .find(|aliases| aliases.concepts.contains(&fact.concept))?
        .element;
    let unit = fact.unit.as_ref()?;
    element
        .unit()
        .is_none_or(|text| unit.has_text(text))
        .then_some(element)
}

/// Whether `element` is a share count.
const fn is_share_count(element: CanonicalElementKind) -> bool {
    matches!(
        element,
        CanonicalElementKind::Disclosure(DisclosureConcept::ShareCount(_))
    )
}

/// Returns the rule of the one dimension of `fact`, or `None` if the fact has no dimension, more
/// than one, or one on another axis.
fn place_rule(fact: &AsIsFact, registry: &Registry<'_>) -> Option<&'static str> {
    let mut pairs = fact.context.dimensions.iter();
    let (axis_name, _) = pairs.next()?;
    if pairs.next().is_some() {
        return None;
    }
    let kind = registry
        .share_class_axes(fact.concept.family())?
        .share_class_axes()
        .iter()
        .find(|axis| axis.name() == axis_name)?
        .kind();
    Some(match kind {
        ShareClassAxisKind::ClassOfStock => CLASS,
        ShareClassAxisKind::EquityComponents => COMPONENT,
    })
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use bigdecimal::BigDecimal;
    use jiff::civil::Date;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::dedup::more_precise;
    use crate::core::fact::Dimensions;
    use crate::core::period::{Duration, Period};
    use crate::core::rule::RuleId;
    use crate::core::share_total::{COMMON_STOCK, add_share_totals};
    use crate::core::taxonomy::registry::Plugin;
    use crate::core::unit::Unit;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    /// The balance sheet date of the filing in these tests.
    const BALANCE_DATE: Date = date(2024, 9, 28);

    /// A candidate as `(concept, member, rule, value)`. A blocked candidate has no value, and one
    /// without a dimension has the member `""`.
    type Row = (&'static str, String, String, Option<BigDecimal>);

    /// Returns the share count `local_name` = `value` at [`BALANCE_DATE`] under `pairs`.
    fn count(local_name: &str, pairs: &[(&str, &str)], value: &str) -> AsIsFact {
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut count = fact(&filing, local_name, value);
        count.unit = Some(
            Unit::from_str("shares")
                .expect("Given a hardcoded unit with one measure, the parse should always succeed"),
        );
        count.context.period = Period::Instant { end: BALANCE_DATE };
        count.context.dimensions = Dimensions::new(pairs.iter().copied())
            .expect("Given hardcoded pairs on distinct axes, the creation should always succeed");
        count
    }

    /// Runs tiers 1 and 2, the share total, and the share places on `facts` with the US GAAP
    /// plug-in.
    fn placed(facts: &[AsIsFact]) -> Vec<Candidate> {
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::Taxonomy(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start")
            .with_share_class_axes(&us_gaap)
            .expect("Given the axes of the one plug-in, the registry should always take them");
        let copies = more_precise(facts);
        let resolved = resolve_aliases(&copies, &registry);
        let totaled = add_share_totals(resolved, &copies, &registry);
        add_share_places(totaled, &copies, &registry).candidates
    }

    fn rows(facts: &[AsIsFact]) -> Vec<Row> {
        placed(facts)
            .into_iter()
            .map(|candidate| {
                let member = candidate.dimensions.iter().next();
                let value = match candidate.value {
                    CandidateValue::Reported { value, .. } => Some(value),
                    CandidateValue::Blocked => None,
                };
                (
                    candidate.concept.name(),
                    member.map_or("", |(_, member)| member).to_owned(),
                    candidate.rule.as_str().to_owned(),
                    value,
                )
            })
            .collect()
    }

    fn row(concept: &'static str, member: &str, rule: &str, value: Option<i64>) -> Row {
        (
            concept,
            member.to_owned(),
            rule.to_owned(),
            value.map(BigDecimal::from),
        )
    }

    #[test]
    fn should_keep_the_count_as_filed_when_it_has_no_dimension_a_class_or_a_component() {
        let element = "PreferredStockSharesOutstanding";
        let facts = vec![
            count(element, &[], "7000"),
            count(
                element,
                &[("ClassOfStock", "SeriesAPreferredStock")],
                "5000",
            ),
            count(element, &[("EquityComponents", "PreferredStock")], "7000"),
        ];

        let alias = "us-gaap/alias/preferred-shares-outstanding@1";
        let name = "PreferredSharesOutstanding";
        let expected_result = vec![
            row(name, "", alias, Some(7000)),
            row(name, "SeriesAPreferredStock", CLASS, Some(5000)),
            row(name, "PreferredStock", COMPONENT, Some(7000)),
        ];

        let result = rows(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_both_values_when_the_filing_reports_two_buyback_elements_for_one_period() {
        let common = [("EquityComponents", "CommonStock")];
        let facts = vec![
            count("StockRepurchasedDuringPeriodShares", &common, "81996"),
            count("TreasuryStockSharesAcquired", &common, "1246190"),
        ];

        let expected_result = vec![
            row("SharesBoughtBack", "CommonStock", COMPONENT, Some(81_996)),
            row(
                "SharesBoughtIntoTreasury",
                "CommonStock",
                COMPONENT,
                Some(1_246_190),
            ),
        ];

        let result = rows(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_period_as_filed_when_the_count_covers_nine_months() {
        let common = [("EquityComponents", "CommonStock")];
        let mut bought = count("StockRepurchasedDuringPeriodShares", &common, "81996");
        let nine_months = Period::Duration(
            Duration::from_dates(date(2024, 1, 1), BALANCE_DATE)
                .expect("Given a start before the end, the creation should always succeed"),
        );
        bought.context.period = nine_months;
        let facts = vec![bought];

        let expected_result = vec![nine_months];

        let result: Vec<Period> = placed(&facts)
            .into_iter()
            .map(|candidate| candidate.period)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_count_has_two_dimensions() {
        let pairs = [
            ("ClassOfStock", "CommonClassA"),
            ("EquityComponents", "CommonStock"),
        ];
        let facts = vec![count("CommonStockSharesIssued", &pairs, "5000")];

        let expected_result: Vec<Row> = Vec::new();

        let result = rows(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_dimension_is_on_another_axis() {
        let pairs = [("SubsidiarySaleOfStock", "IPO")];
        let facts = vec![count("CommonStockSharesIssued", &pairs, "5000")];

        let expected_result: Vec<Row> = Vec::new();

        let result = rows(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_unit_is_not_shares() {
        let mut issued = count(
            "CommonStockSharesIssued",
            &[("ClassOfStock", "CommonClassA")],
            "5000",
        );
        issued.unit = Some(
            Unit::from_str("USD")
                .expect("Given a hardcoded unit with one measure, the parse should always succeed"),
        );
        let facts = vec![issued];

        let expected_result: Vec<Row> = Vec::new();

        let result = rows(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_each_class_and_no_total_when_berkshire_reports_an_equivalent_class() {
        let element = "CommonStockSharesOutstanding";
        let facts = vec![
            count(element, &[("ClassOfStock", "CommonClassA")], "481584"),
            count(element, &[("ClassOfStock", "CommonClassB")], "1405974025"),
            count(element, &[("ClassOfStock", "EquivalentClassA")], "1418900"),
        ];

        // The counts of 2026-09-30. The equivalent class counts the two others in terms of class A.
        let name = "SharesOutstanding";
        let expected_result = vec![
            row(name, "CommonClassA", CLASS, Some(481_584)),
            row(name, "CommonClassB", CLASS, Some(1_405_974_025)),
            row(name, "EquivalentClassA", CLASS, Some(1_418_900)),
        ];

        let result = rows(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_total_and_the_component_when_the_common_stock_has_a_count() {
        let common = [("EquityComponents", "CommonStock")];
        let facts = vec![count("CommonStockSharesOutstanding", &common, "7000")];

        let name = "SharesOutstanding";
        let expected_result = vec![
            row(name, "", COMMON_STOCK, Some(7000)),
            row(name, "CommonStock", COMPONENT, Some(7000)),
        ];

        let result = rows(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_block_only_the_class_with_a_conflict_when_the_copies_of_a_class_disagree() {
        let class_a = [("ClassOfStock", "CommonClassA")];
        let class_b = [("ClassOfStock", "CommonClassB")];
        let mut copy = count("CommonStockSharesIssued", &class_a, "9000000000");
        copy.copy_rank = 1;
        let facts = vec![
            count("CommonStockSharesIssued", &class_a, "5000000000"),
            copy,
            count("CommonStockSharesIssued", &class_b, "2000000000"),
            count("CommonStockSharesAuthorized", &class_a, "8000000000"),
        ];

        let expected_result = vec![
            row(
                "CommonSharesAuthorized",
                "CommonClassA",
                CLASS,
                Some(8_000_000_000),
            ),
            row(
                "CommonSharesIssued",
                "CommonClassB",
                CLASS,
                Some(2_000_000_000),
            ),
            row("CommonSharesIssued", "CommonClassA", CLASS, None),
        ];

        let result = rows(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_block_the_class_when_a_copy_has_no_value() {
        let class_a = [("ClassOfStock", "CommonClassA")];
        let mut copy = count("CommonStockSharesIssued", &class_a, "0");
        copy.copy_rank = 1;
        copy.value = FactValue::Nil;
        let facts = vec![count("CommonStockSharesIssued", &class_a, "0"), copy];

        let expected_result = vec![row("CommonSharesIssued", "CommonClassA", CLASS, None)];

        let result = rows(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_exact_confidence_and_the_key_of_the_fact_when_the_count_is_on_a_class() {
        let issued = count(
            "CommonStockSharesIssued",
            &[("ClassOfStock", "CommonClassA")],
            "5000",
        );
        let facts = vec![issued.clone()];

        let expected_result = vec![(
            CandidateValue::Reported {
                value: BigDecimal::from(5000),
                decimals: issued.decimals,
                confidence: Confidence::Exact,
            },
            vec![issued.key()],
        )];

        let result: Vec<(CandidateValue, Vec<FactKey>)> = placed(&facts)
            .into_iter()
            .map(|candidate| (candidate.value, candidate.inputs))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_each_rank_in_the_inputs_when_the_class_is_blocked() {
        let class_a = [("ClassOfStock", "CommonClassA")];
        let first = count("CommonStockSharesIssued", &class_a, "5000000000");
        let mut copy = count("CommonStockSharesIssued", &class_a, "9000000000");
        copy.copy_rank = 1;
        let facts = vec![copy.clone(), first.clone()];

        let expected_result = vec![vec![first.key(), copy.key()]];

        let result: Vec<Vec<FactKey>> = placed(&facts)
            .into_iter()
            .map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_parse_each_rule_id_of_the_module() {
        let rules = [CLASS, COMPONENT];

        let expected_result = vec![true, true];

        let result: Vec<bool> = rules
            .iter()
            .map(|rule| RuleId::from_str(rule).is_ok())
            .collect();

        assert_eq!(result, expected_result);
    }
}
