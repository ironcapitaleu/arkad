//! # Share Total
//!
//! Provides [`add_share_totals`], which gives one candidate of the shares outstanding per filing
//! and date when the filing gives no count without dimensions, but gives one on the equity component
//! of common stock.
//!
//! The axis kind and the component role come from
//! [`ShareClassAxes`] of the plug-in that resolves
//! the concept of each fact, so this module names no axis and no member of a taxonomy.

use std::collections::BTreeMap;
use std::str::FromStr;

use super::alias::FilingCandidates;
use super::candidate::{Candidate, CandidateValue};
use super::confidence::Confidence;
use super::dedup::Copies;
use super::elements::{CanonicalElementKind, ShareCountConcept};
use super::fact::{AsIsFact, Dimensions, FactKey, FactValue};
use super::filing::EntityId;
use super::issued_shares::subtract_treasury;
use super::period::Period;
use super::rule::RuleId;
use super::share_place::share_places;
use super::taxonomy::registry::Registry;
use super::taxonomy::share_class::{ComponentMember, ComponentRole, ShareClassAxes};

/// The rule ID of a total from the equity component that holds the common stock.
pub const COMMON_STOCK: &str = "core/share-total/common-stock@1";

/// Adds one candidate of the shares outstanding without dimensions for each entity and date of
/// the filing that has none.
///
/// A fact counts if the plug-in that resolves its concept lists the concept for the shares
/// outstanding, if its unit is the unit of the shares outstanding, and if the fact has exactly one
/// dimension, a component of [`ShareClassAxes::component_members`] of that plug-in. The candidates
/// of `resolved` stay as they are, so a value without dimensions always wins, even if the alias
/// rule blocks it.
///
/// For an entity and date without such a candidate, the fact of the first [`ComponentRole`] in
/// [`ComponentRole::ALL`] gives its value, with the rule [`COMMON_STOCK`] and confidence
/// [`Confidence::Synonym`]. A conflict on that component blocks the total, and the next role does
/// not fill in. `inputs` of a blocked total names each rank with a conflict, sorted.
///
/// If the component of common stock counts the issued shares, the total is that count less the
/// treasury shares, with the rule [`ISSUED_LESS_TREASURY`](super::issued_shares::ISSUED_LESS_TREASURY)
/// and confidence [`Confidence::Derived`]. A date without treasury shares then gets no total.
///
/// No rule adds the classes of stock. A filing that counts its shares only per class gets no total.
#[must_use]
pub fn add_share_totals(
    resolved: FilingCandidates,
    copies: &Copies<'_>,
    registry: &Registry<'_>,
) -> FilingCandidates {
    let element = ShareCountConcept::SharesOutstanding.element();
    let mut groups: BTreeMap<GroupKey, Vec<Component<'_>>> = BTreeMap::new();
    let facts = copies.facts.iter().map(|fact| vec![*fact]);
    for ranks in facts.chain(copies.conflicts.iter().cloned()) {
        let has_value = ranks
            .iter()
            .any(|rank| matches!(rank.value, FactValue::Numeric(_)));
        if !has_value {
            continue;
        }
        if let Some((key, role)) = component_of(ranks[0], element, registry) {
            groups.entry(key).or_default().push((role, ranks));
        }
    }
    let totals: Vec<Candidate> = groups
        .values()
        .filter_map(|components| total(components, element, registry))
        .collect();
    if totals.is_empty() {
        return resolved;
    }
    let places = share_places(copies, registry);
    let mut candidates = resolved.candidates;
    let mut added = subtract_treasury(totals, &candidates, &places);
    added.retain(|total| {
        !candidates.iter().any(|candidate| {
            candidate.concept == element
                && candidate.dimensions.is_empty()
                && candidate.entity == total.entity
                && candidate.period == total.period
        })
    });
    candidates.extend(added);
    FilingCandidates {
        candidates,
        findings: resolved.findings,
    }
}

/// The entity and date of one total.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct GroupKey {
    entity: EntityId,
    period: Period,
}

/// The role of an equity component and its fact, or each rank of the fact if its ranks conflict.
type Component<'a> = (ComponentRole, Vec<&'a AsIsFact>);

/// Returns the total of `components` by the rules of [`add_share_totals`].
fn total(
    components: &[Component<'_>],
    element: CanonicalElementKind,
    registry: &Registry<'_>,
) -> Option<Candidate> {
    // If two components have the same role, one with a conflict wins, so it blocks the total.
    let of_role = |wanted| {
        let is_wanted = move |(role, _): &&Component<'_>| *role == wanted;
        components
            .iter()
            .filter(is_wanted)
            .max_by_key(|(_, ranks)| ranks.len())
    };
    let (_, ranks) = ComponentRole::ALL.into_iter().find_map(of_role)?;
    let first = ranks[0];
    let value = match &first.value {
        FactValue::Numeric(value) if ranks.len() == 1 => CandidateValue::Reported {
            value: value.clone(),
            decimals: first.decimals,
            confidence: Confidence::Synonym,
        },
        _ => CandidateValue::Blocked,
    };
    let mut inputs: Vec<FactKey> = ranks.iter().map(|rank| rank.key()).collect();
    inputs.sort();
    candidate(first, element, registry, value, COMMON_STOCK, inputs)
}

/// Returns the group and the role of `fact` if it counts by the rules of [`add_share_totals`].
fn component_of(
    fact: &AsIsFact,
    element: CanonicalElementKind,
    registry: &Registry<'_>,
) -> Option<(GroupKey, ComponentRole)> {
    let has_unit = element
        .unit()
        .is_none_or(|text| fact.unit.as_ref().is_some_and(|unit| unit.has_text(text)));
    if !has_unit {
        return None;
    }
    let family = fact.concept.family();
    let listed = registry
        .resolver(family)?
        .aliases()
        .iter()
        .any(|aliases| aliases.element == element && aliases.concepts.contains(&fact.concept));
    if !listed {
        return None;
    }
    let role = role_of(&fact.context.dimensions, registry.share_class_axes(family)?)?;
    let key = GroupKey {
        entity: fact.context.entity.clone(),
        period: fact.context.period,
    };
    Some((key, role))
}

/// Returns the role of a fact with exactly one pair, on a component of `axes`.
fn role_of(dimensions: &Dimensions, axes: &dyn ShareClassAxes) -> Option<ComponentRole> {
    let mut pairs = dimensions.iter();
    let (axis_name, member_name) = pairs.next()?;
    if pairs.next().is_some() {
        return None;
    }
    axes.component_members()
        .iter()
        .find(|component| component.axis() == axis_name && component.member() == member_name)
        .map(ComponentMember::role)
}

/// Returns the candidate of `element` without dimensions, with the filing, period, and unit of
/// `fact`.
pub(super) fn candidate(
    fact: &AsIsFact,
    element: CanonicalElementKind,
    registry: &Registry<'_>,
    value: CandidateValue,
    rule: &str,
    inputs: Vec<FactKey>,
) -> Option<Candidate> {
    let plugin = registry.resolver(fact.concept.family())?;
    Some(Candidate {
        source: fact.source.clone(),
        entity: fact.context.entity.clone(),
        concept: element,
        period: fact.context.period,
        unit: fact.unit.clone()?,
        dimensions: Dimensions::default(),
        value,
        rule: RuleId::from_str(rule).expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        ),
        release: plugin.release().clone(),
        inputs,
        scope: None,
    })
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use bigdecimal::BigDecimal;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::dedup::more_precise;
    use crate::core::fact::{Decimals, FilingSource};
    use crate::core::taxonomy::registry::Plugin;
    use crate::core::unit::Unit;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    /// Returns the fact `CommonStockSharesOutstanding` = `value` in shares on 2024-10-18, with one
    /// pair `axis` = `member`, or none if `axis` is empty.
    fn shares(filing: &FilingSource, axis: &str, member: &str, value: &str) -> AsIsFact {
        let mut shares = fact(filing, "CommonStockSharesOutstanding", value);
        shares.unit = Some(
            Unit::from_str("shares")
                .expect("Given a hardcoded unit with one measure, the parse should always succeed"),
        );
        shares.context.period = Period::Instant {
            end: date(2024, 10, 18),
        };
        if !axis.is_empty() {
            shares.context.dimensions = Dimensions::new([(axis, member)])
                .expect("Given one hardcoded pair, the creation should always succeed");
        }
        shares
    }

    fn filing() -> FilingSource {
        source("0001652044-24-000079", date(2024, 10, 30))
    }

    /// Runs tiers 1 and 2 and the share total on `facts` with the US GAAP plug-in, and returns the
    /// candidates of the shares outstanding.
    fn share_candidates(facts: &[AsIsFact]) -> Vec<Candidate> {
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::Taxonomy(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start")
            .with_share_class_axes(&us_gaap)
            .expect("Given the axes of the one plug-in, the registry should always take them");
        let copies = more_precise(facts);
        let resolved = resolve_aliases(&copies, &registry);
        add_share_totals(resolved, &copies, &registry)
            .candidates
            .into_iter()
            .filter(|candidate| candidate.concept == ShareCountConcept::SharesOutstanding.element())
            .collect()
    }

    /// Returns the rule and the value of each total without dimensions of `facts`.
    fn totals(facts: &[AsIsFact]) -> Vec<(String, CandidateValue)> {
        share_candidates(facts)
            .into_iter()
            .filter(|candidate| candidate.dimensions.is_empty())
            .map(|candidate| (candidate.rule.as_str().to_owned(), candidate.value))
            .collect()
    }

    fn reported(value: i64, confidence: Confidence) -> CandidateValue {
        CandidateValue::Reported {
            value: BigDecimal::from(value),
            decimals: Some(Decimals::Finite(-6)),
            confidence,
        }
    }

    #[test]
    fn should_keep_the_plain_value_when_the_filing_reports_a_plain_value_and_a_component() {
        let filing = filing();
        let facts = vec![
            shares(&filing, "", "", "12000000000"),
            shares(&filing, "EquityComponents", "CommonStock", "1400000000"),
        ];

        let expected_result = vec![(
            "us-gaap/alias/shares-outstanding@1".to_owned(),
            reported(12_000_000_000, Confidence::Exact),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_common_stock_when_the_filing_reports_only_equity_components() {
        let filing = filing();
        let facts = vec![shares(
            &filing,
            "EquityComponents",
            "CommonStockIncludingAdditionalPaidInCapital",
            "1500000000",
        )];

        let expected_result = vec![(
            COMMON_STOCK.to_owned(),
            reported(1_500_000_000, Confidence::Synonym),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_first_component_role_when_the_filing_reports_both_components() {
        let filing = filing();
        let facts = vec![
            shares(
                &filing,
                "EquityComponents",
                "CommonStockIncludingAdditionalPaidInCapital",
                "1500000000",
            ),
            shares(&filing, "EquityComponents", "CommonStock", "1400000000"),
        ];

        let expected_result = vec![(
            COMMON_STOCK.to_owned(),
            reported(1_400_000_000, Confidence::Synonym),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_blocked_plain_value_when_the_filing_reports_a_component() {
        let filing = filing();
        let plain = shares(&filing, "", "", "12000000000");
        let mut other_rank = plain.clone();
        other_rank.value = FactValue::Numeric(BigDecimal::from(11_000_000_000_i64));
        other_rank.copy_rank = 1;
        let facts = vec![
            plain,
            other_rank,
            shares(&filing, "EquityComponents", "CommonStock", "1400000000"),
        ];

        let expected_result = vec![(
            "us-gaap/alias/shares-outstanding@1".to_owned(),
            CandidateValue::Blocked,
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_no_total_when_the_unit_is_not_shares() {
        let filing = filing();
        let mut component = shares(&filing, "EquityComponents", "CommonStock", "1400000000");
        component.unit = Some(
            Unit::from_str("USD")
                .expect("Given a hardcoded unit with one measure, the parse should always succeed"),
        );
        let facts = vec![component];

        let expected_result: Vec<(String, CandidateValue)> = Vec::new();

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_block_the_total_when_the_first_component_has_a_conflict() {
        let filing = filing();
        let common_stock = shares(&filing, "EquityComponents", "CommonStock", "1400000000");
        let mut other_rank = common_stock.clone();
        other_rank.value = FactValue::Numeric(BigDecimal::from(1_300_000_000_i64));
        other_rank.copy_rank = 1;
        let facts = vec![
            common_stock,
            other_rank,
            shares(
                &filing,
                "EquityComponents",
                "CommonStockIncludingAdditionalPaidInCapital",
                "1500000000",
            ),
        ];

        let expected_result = vec![(COMMON_STOCK.to_owned(), CandidateValue::Blocked)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_block_the_total_when_the_first_copy_of_the_component_has_no_value() {
        let filing = filing();
        let other_rank = shares(&filing, "EquityComponents", "CommonStock", "1400000000");
        let mut common_stock = other_rank.clone();
        common_stock.value = FactValue::Nil;
        let mut other_rank = other_rank;
        other_rank.copy_rank = 1;
        let facts = vec![
            common_stock,
            other_rank,
            shares(
                &filing,
                "EquityComponents",
                "CommonStockIncludingAdditionalPaidInCapital",
                "1500000000",
            ),
        ];

        let expected_result = vec![(COMMON_STOCK.to_owned(), CandidateValue::Blocked)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_block_the_total_when_the_only_component_has_a_conflict() {
        let filing = filing();
        let common_stock = shares(&filing, "EquityComponents", "CommonStock", "1400000000");
        let mut other_rank = common_stock.clone();
        other_rank.value = FactValue::Numeric(BigDecimal::from(1_300_000_000_i64));
        other_rank.copy_rank = 1;
        let facts = vec![common_stock, other_rank];

        let expected_result = vec![(COMMON_STOCK.to_owned(), CandidateValue::Blocked)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_no_total_when_the_member_is_on_another_axis() {
        let filing = filing();
        let facts = vec![shares(&filing, "BusinessSegments", "GoogleCloud", "100")];

        let expected_result: Vec<(String, CandidateValue)> = Vec::new();

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_no_total_when_the_component_has_no_role() {
        let filing = filing();
        let facts = vec![shares(
            &filing,
            "EquityComponents",
            "TreasuryStockCommon",
            "100",
        )];

        let expected_result: Vec<(String, CandidateValue)> = Vec::new();

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_no_total_when_the_registry_has_no_share_class_axes() {
        let filing = filing();
        let facts = vec![shares(
            &filing,
            "EquityComponents",
            "CommonStock",
            "1400000000",
        )];
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::Taxonomy(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let copies = more_precise(&facts);
        let resolved = resolve_aliases(&copies, &registry);

        let expected_result = resolved.clone();

        let result = add_share_totals(resolved, &copies, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_no_total_when_the_filing_reports_only_classes() {
        let filing = filing();
        let facts = vec![
            shares(&filing, "ClassOfStock", "CommonClassA", "5833000000"),
            shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
        ];

        let expected_result: Vec<(String, CandidateValue)> = Vec::new();

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_common_stock_when_the_filing_reports_classes_and_a_component() {
        let filing = filing();
        let facts = vec![
            shares(&filing, "ClassOfStock", "CommonClassA", "5833000000"),
            shares(&filing, "EquityComponents", "CommonStock", "1400000000"),
        ];

        let expected_result = vec![(
            COMMON_STOCK.to_owned(),
            reported(1_400_000_000, Confidence::Synonym),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_filed_fact_as_the_only_input_when_the_common_stock_gives_the_total() {
        let filing = filing();
        let facts = vec![shares(
            &filing,
            "EquityComponents",
            "CommonStockIncludingAdditionalPaidInCapital",
            "1500000000",
        )];

        let expected_result = vec![facts[0].key()];

        let result: Vec<FactKey> = share_candidates(&facts)
            .into_iter()
            .flat_map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_filed_fact_as_the_only_input_when_the_plain_value_gives_the_total() {
        let filing = filing();
        let facts = vec![
            shares(&filing, "EquityComponents", "CommonStock", "1400000000"),
            shares(&filing, "", "", "12000000000"),
        ];

        let expected_result = vec![facts[1].key()];

        let result: Vec<FactKey> = share_candidates(&facts)
            .into_iter()
            .filter(|candidate| candidate.dimensions.is_empty())
            .flat_map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_each_rank_in_the_inputs_when_the_total_is_blocked() {
        let filing = filing();
        let common_stock = shares(&filing, "EquityComponents", "CommonStock", "1400000000");
        let mut other_rank = common_stock.clone();
        other_rank.value = FactValue::Numeric(BigDecimal::from(1_300_000_000_i64));
        other_rank.copy_rank = 1;
        let facts = vec![common_stock.clone(), other_rank.clone()];

        let expected_result = vec![common_stock.key(), other_rank.key()];

        let result: Vec<FactKey> = share_candidates(&facts)
            .into_iter()
            .flat_map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_parse_the_rule_id_when_the_text_is_common_stock() {
        let expected_result = 1;

        let result = RuleId::from_str(COMMON_STOCK)
            .expect("Given a hardcoded rule ID, the parse should always succeed")
            .version();

        assert_eq!(result, expected_result);
    }
}
