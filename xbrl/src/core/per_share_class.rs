//! # Per-Share Class
//!
//! Provides [`add_class_values`], which gives an amount per share that the filer reports only per class of shares, such as
//! the earnings per share.
//!
//! The rules come from [`PerShareClassRule`], so this module names no concept and no member of a taxonomy.

use std::collections::{BTreeMap, BTreeSet};

use bigdecimal::{BigDecimal, Zero};

use super::alias::FilingCandidates;
use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::confidence::Confidence;
use super::dedup::Copies;
use super::fact::{AsIsFact, Dimensions, FactValue};
use super::filed_sum::PeriodKey;
use super::scope::Scope;
use super::taxonomy::per_share_class::{PerShareClassRule, PerShareClassRules};
use super::taxonomy::registry::Registry;

/// Adds the amount per share of a class of shares, if the filing reports no amount for the whole company.
///
/// For example, Hershey reports its earnings per share for the common stock and for class B. Every value has a dimension.
///
/// A period with a candidate without dimensions, blocked or not, stays as it is. The classes are the values of the first
/// element of [`PerShareClassRule::concepts`] that has [`PerShareClassRule::axis`] as the only axis. A class with one of
/// [`PerShareClassRule::ignored_words`] does not count. The first test that holds gives the value:
///
/// 1. The filing reports two or more classes, and all have the same value.
/// 2. The filing reports only one class, and it is the common stock or the first class.
/// 3. The filing reports the common stock next to other classes. The value is the one of the common stock.
/// 4. The filing reports the first class and one other class, whose name does not hold the first class. The value is the one
///    of the first class.
///
/// Tests 3 and 4 need a value other than zero, and no class with one of [`PerShareClassRule::redemption_words`]. In every
/// other case, no class is the main one, and the rule gives no value. A conflict on one class gives none either.
///
/// The candidate has the confidence [`Confidence::Synonym`], the rule [`PerShareClassRule::rule`], and the scope
/// [`Scope::PerShareClass`]. So it gives way to a filed value for the whole company from an older filing.
#[must_use]
pub fn add_class_values(
    resolved: FilingCandidates,
    copies: &Copies<'_>,
    registry: &Registry<'_>,
) -> FilingCandidates {
    let FilingCandidates {
        mut candidates,
        findings,
    } = resolved;
    let mut taken: BTreeSet<SeriesKey> = candidates.iter().map(Candidate::series_key).collect();
    for plugin in registry.attached_per_share_class_rules() {
        for rule in plugin.per_share_class_rules() {
            let groups = classes_by_period(copies, rule);
            let found = groups.iter().filter_map(|(key, classes)| {
                let (class, value) = main_class(rule, classes)?;
                Some(candidate(plugin, rule, key, class.fact, value))
            });
            candidates.extend(found.filter(|candidate| taken.insert(candidate.series_key())));
        }
    }
    FilingCandidates {
        candidates,
        findings,
    }
}

/// A value of one class of shares. The value is `None` if a conflict blocks it.
struct Class<'a> {
    name: &'a str,
    fact: &'a AsIsFact,
    value: Option<&'a BigDecimal>,
}

impl Class<'_> {
    fn has_word_of(&self, words: &[&str]) -> bool {
        let name = self.name.to_lowercase();
        words.iter().any(|word| name.contains(word))
    }
}

/// Returns the classes of the first element of `rule` with one, by period.
fn classes_by_period<'a>(
    copies: &Copies<'a>,
    rule: &PerShareClassRule,
) -> BTreeMap<PeriodKey, Vec<Class<'a>>> {
    let single = copies.facts.iter().filter_map(|&fact| match &fact.value {
        FactValue::Numeric(value) => Some((fact, Some(value))),
        _ => None,
    });
    let blocked = copies.conflicts.iter().map(|ranks| (ranks[0], None));
    let mut ranked: BTreeMap<PeriodKey, BTreeMap<usize, Vec<Class<'a>>>> = BTreeMap::new();
    for (fact, value) in single.chain(blocked) {
        let mut pairs = fact.context.dimensions.iter();
        let (Some((axis, name)), None) = (pairs.next(), pairs.next()) else {
            continue;
        };
        let Some(rank) = rule.concepts.iter().position(|it| *it == fact.concept) else {
            continue;
        };
        let class = Class { name, fact, value };
        if axis != rule.axis || class.has_word_of(rule.ignored_words) {
            continue;
        }
        if let Some(key) = PeriodKey::whole_of(fact) {
            let ranks = ranked.entry(key).or_default();
            ranks.entry(rank).or_default().push(class);
        }
    }
    ranked
        .into_iter()
        .filter_map(|(key, ranks)| Some((key, ranks.into_values().next()?)))
        .collect()
}

/// Returns the class whose value stands for the company, by the tests of [`add_class_values`].
fn main_class<'c, 'a>(
    rule: &PerShareClassRule,
    classes: &'c [Class<'a>],
) -> Option<(&'c Class<'a>, &'a BigDecimal)> {
    let values: Vec<_> = classes
        .iter()
        .map(|class| class.value)
        .collect::<Option<_>>()?;
    let (first, value) = (classes.first()?, *values.first()?);
    if classes.len() > 1 && values.iter().all(|other| *other == value) {
        return Some((first, value));
    }
    let named = |name: &str| classes.iter().find(|class| class.name == name);
    let is_first_class_apart = || {
        classes.len() == 2
            && classes.iter().all(|class| {
                class.name == rule.first_class || !class.has_word_of(&[rule.first_class_word])
            })
    };
    let main = named(rule.common_stock).or_else(|| {
        named(rule.first_class).filter(|_| classes.len() == 1 || is_first_class_apart())
    })?;
    let value = main.value?;
    let is_clear = classes.len() == 1
        || (!value.is_zero()
            && !classes
                .iter()
                .any(|class| class.has_word_of(rule.redemption_words)));
    is_clear.then_some((main, value))
}

fn candidate(
    plugin: &dyn PerShareClassRules,
    rule: &PerShareClassRule,
    key: &PeriodKey,
    fact: &AsIsFact,
    value: &BigDecimal,
) -> Candidate {
    Candidate {
        source: fact.source.clone(),
        entity: key.entity.clone(),
        concept: rule.element,
        period: key.period,
        unit: key.unit.clone(),
        dimensions: Dimensions::default(),
        value: CandidateValue::Reported {
            value: value.clone(),
            decimals: fact.decimals,
            confidence: Confidence::Synonym,
        },
        rule: rule.rule.clone(),
        release: plugin.release().clone(),
        inputs: vec![fact.key()],
        scope: Some(Scope::PerShareClass),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::concept::{ConceptName, NamespaceFamily};
    use crate::core::dedup::more_precise;
    use crate::core::elements::PerShareConcept;
    use crate::core::fact::Decimals;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const BASIC: &str = "EarningsPerShareBasic";
    const DILUTED: &str = "EarningsPerShareDiluted";
    const BASIC_AND_DILUTED: &str = "EarningsPerShareBasicAndDiluted";
    const DILUTED_UNIT: &str = "NetIncomeLossNetOfTaxPerOutstandingLimitedPartnershipUnitDiluted";
    const CLASS_RULE: &str = "us-gaap/share-class/earnings-per-share-diluted@1";

    /// An element, its class of shares, and its value.
    type Row = (&'static str, Option<&'static str>, &'static str);

    fn facts(rows: &[Row]) -> Vec<AsIsFact> {
        let filing = source("0000047111-26-000011", date(2026, 2, 18));
        let family = NamespaceFamily::new("us-gaap")
            .expect("Given a hardcoded prefix, the creation should always succeed");
        rows.iter()
            .map(|(name, class, value)| {
                let mut row = fact(&filing, "Revenues", value);
                row.concept = ConceptName::new(family.clone(), *name)
                    .expect("Given a hardcoded local name, the creation should always succeed");
                row.decimals = Some(Decimals::Finite(2));
                row.context.dimensions =
                    Dimensions::new(class.map(|class| ("ClassOfStock", class)))
                        .expect("Given at most one pair, the creation should always succeed");
                row
            })
            .collect()
    }

    fn candidates_of(facts: &[AsIsFact]) -> Vec<Candidate> {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_per_share_class_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");
        let copies = more_precise(facts);
        let resolved = resolve_aliases(&copies, &registry);
        add_class_values(resolved, &copies, &registry).candidates
    }

    /// Returns the value and the rule of `element` that `rows` give for the whole company.
    fn values_of(element: PerShareConcept, rows: &[Row]) -> Vec<(String, String)> {
        candidates_of(&facts(rows))
            .into_iter()
            .filter(|candidate| {
                candidate.concept == element.element() && candidate.dimensions.is_empty()
            })
            .filter_map(|candidate| match candidate.value {
                CandidateValue::Reported { value, .. } => {
                    Some((value.to_string(), candidate.rule.to_string()))
                }
                CandidateValue::Blocked => None,
            })
            .collect()
    }

    fn diluted(rows: &[Row]) -> Vec<(String, String)> {
        values_of(PerShareConcept::EarningsPerShareDiluted, rows)
    }

    fn one(value: &str) -> Vec<(String, String)> {
        vec![(value.to_owned(), CLASS_RULE.to_owned())]
    }

    #[test]
    fn should_give_the_value_when_all_classes_have_the_same_one() {
        let rows = [
            (DILUTED, Some("CommonClassA"), "5.92"),
            (DILUTED, Some("OrdinaryShares"), "5.92"),
        ];

        let expected_result = one("5.92");

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_value_of_the_common_stock_when_another_class_has_another_value() {
        let rows = [
            (DILUTED, Some("CommonClassB"), "4.05"),
            (DILUTED, Some("CommonStock"), "4.34"),
        ];

        let expected_result = one("4.34");

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_value_of_class_a_when_the_filing_reports_one_other_class() {
        let rows = [
            (DILUTED, Some("CommonClassA"), "3.69"),
            (DILUTED, Some("PartnershipsWithExchangeableUnits"), "2.38"),
        ];

        let expected_result = one("3.69");

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_value_of_class_a_when_a_partnership_reports_income_per_unit_of_two_classes()
    {
        let rows = [
            (DILUTED_UNIT, Some("CommonClassA"), "3.10"),
            (DILUTED_UNIT, Some("CommonClassB"), "4.20"),
        ];

        let expected_result = one("3.10");

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_value_of_class_a_when_the_filing_reports_no_other_class() {
        let rows = [(DILUTED, Some("CommonClassA"), "-0.60")];

        let expected_result = one("-0.60");

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_preferred_stock_out_when_the_filing_reports_it_next_to_class_a() {
        let rows = [
            (DILUTED, Some("CommonClassA"), "0.96"),
            (DILUTED, Some("CommonClassB"), "0.94"),
            (DILUTED, Some("SeriesAPreferredStock"), "-79.02"),
        ];

        let expected_result = one("0.96");

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_next_element_when_the_first_one_has_no_class() {
        let rows = [
            (BASIC_AND_DILUTED, Some("CommonClassA"), "0.28"),
            (BASIC_AND_DILUTED, Some("CommonClassB"), "0.28"),
        ];

        let expected_result = one("0.28");

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_value_when_the_filing_also_reports_the_classes() {
        let rows = [
            (DILUTED, None, "1.73"),
            (DILUTED, Some("CommonClassA"), "1.03"),
            (DILUTED, Some("CommonClassB"), "0.40"),
        ];

        let expected_result = vec![(
            "1.73".to_owned(),
            "us-gaap/alias/earnings-per-share-diluted@1".to_owned(),
        )];

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_three_classes_without_common_stock_differ() {
        let rows = [
            (DILUTED, Some("CommonClassA"), "0.55"),
            (DILUTED, Some("CommonClassE"), "0.84"),
            (DILUTED, Some("CommonClassI"), "0.35"),
        ];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_other_class_also_holds_class_a() {
        let rows = [
            (DILUTED, Some("CommonClassA"), "0.14"),
            (DILUTED, Some("ClassAAndClassBOrdinaryShares"), "-0.36"),
        ];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_shareholders_of_one_class_can_redeem_it() {
        let rows = [
            (DILUTED, Some("CommonClassA"), "0.46"),
            (DILUTED, Some("NonredeemableOrdinaryShares"), "-0.30"),
        ];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_class_a_has_zero_and_another_class_has_not() {
        let rows = [
            (DILUTED, Some("CommonClassA"), "0"),
            (DILUTED, Some("CommonClassB"), "4.58"),
        ];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_only_class_is_a_depositary_share() {
        let rows = [(DILUTED, Some("Adr"), "10.31")];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_one_class_has_a_conflict() {
        let rows = [
            (DILUTED, Some("CommonStock"), "4.34"),
            (DILUTED, Some("CommonClassB"), "4.05"),
            (DILUTED, Some("CommonClassB"), "4.95"),
        ];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_value_of_the_common_stock_when_the_filing_reports_no_other_class() {
        let rows = [(DILUTED, Some("CommonStock"), "1.19")];

        let expected_result = one("1.19");

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_warrants_out_when_the_filing_reports_them_next_to_class_a() {
        let rows = [
            (DILUTED, Some("CommonClassA"), "0.96"),
            (DILUTED, Some("CommonClassB"), "0.94"),
            (DILUTED, Some("PublicWarrants"), "0.10"),
        ];

        let expected_result = one("0.96");

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_common_stock_has_zero_and_another_class_has_not() {
        let rows = [
            (DILUTED, Some("CommonStock"), "0"),
            (DILUTED, Some("CommonClassB"), "4.58"),
        ];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_a_class_next_to_the_common_stock_is_subject_to_redemption() {
        let rows = [
            (DILUTED, Some("CommonStock"), "0.46"),
            (DILUTED, Some("CommonStockSubjectToRedemption"), "-0.30"),
        ];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_filed_values_of_the_company_have_a_conflict() {
        let rows = [
            (DILUTED, None, "1.73"),
            (DILUTED, None, "2.95"),
            (DILUTED, Some("CommonStock"), "1.03"),
        ];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_basic_element_for_the_basic_earnings_per_share() {
        let rows = [
            (BASIC, Some("CommonStock"), "4.46"),
            (DILUTED, Some("CommonStock"), "4.34"),
        ];

        let expected_result = vec![(
            "4.46".to_owned(),
            "us-gaap/share-class/earnings-per-share-basic@1".to_owned(),
        )];

        let result = values_of(PerShareConcept::EarningsPerShareBasic, &rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_class_has_a_second_axis() {
        let mut facts = facts(&[(DILUTED, Some("CommonClassA"), "3.69")]);
        facts[0].context.dimensions =
            Dimensions::new([("ClassOfStock", "CommonClassA"), ("Scenario", "ProForma")])
                .expect("Given two different axes, the creation should always succeed");

        let expected_result = 0;

        let result = candidates_of(&facts)
            .iter()
            .filter(|candidate| candidate.dimensions.is_empty())
            .count();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_the_value_with_the_scope_of_a_share_class_when_a_class_gives_it() {
        let facts = facts(&[(DILUTED, Some("CommonClassA"), "3.69")]);

        let expected_result = vec![Some(Scope::PerShareClass)];

        let result: Vec<_> = candidates_of(&facts)
            .into_iter()
            .filter(|candidate| candidate.dimensions.is_empty())
            .map(|candidate| candidate.scope)
            .collect();

        assert_eq!(result, expected_result);
    }
}
