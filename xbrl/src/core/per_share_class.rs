//! # Per-Share Class
//!
//! Provides [`add_class_values`], which gives an amount per share that the filer reports only per class of shares, such as
//! the earnings per share.
//!
//! The rules come from [`PerShareClassRule`], so this module names no concept and no member of a taxonomy.

use std::collections::{BTreeMap, BTreeSet};
use std::iter::Sum;

use bigdecimal::{BigDecimal, Zero};

use super::alias::FilingCandidates;
use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::concept::ConceptName;
use super::confidence::Confidence;
use super::dedup::Copies;
use super::fact::{AsIsFact, Dimensions, FactValue};
use super::filed_sum::{PeriodKey, half_unit};
use super::scope::Scope;
use super::taxonomy::per_share_class::{PerShareClassRule, PerShareClassRules};
use super::taxonomy::registry::Registry;
use super::unit::Unit;

/// Adds the amount per share of a class of shares, if the filing reports no amount for the whole company.
///
/// For example, Hershey reports its earnings per share for the common stock and for class B. Every value has a dimension.
///
/// A period with a candidate without dimensions, blocked or not, stays as it is. The classes are the values with one of
/// [`PerShareClassRule::axes`] as the only axis. The first axis with a value counts, and on it the first element of
/// [`PerShareClassRule::concepts`]. A class with one of [`PerShareClassRule::ignored_words`] does not count. The first
/// test that holds gives the value:
///
/// 1. The filing reports two or more classes, and all have the same value.
/// 2. The filing reports only one class, and it is the common stock, or its name holds one of
///    [`PerShareClassRule::only_class_words`]. A depositary share does not count, because it can stand for several shares.
/// 3. The filing reports [`PerShareClassRule::common_stock`] next to other classes. The value is the one of this member. One of
///    [`PerShareClassRule::other_common_stock`] does the same if no name holds the first class and no second one of them
///    has a value.
/// 4. The filing reports the first class and one other class, whose name does not hold the first class. The value is the one
///    of the first class.
/// 5. The name of a class holds the first class, and the class is no depositary share. Its value times its average number of
///    shares gives the income of the company in the same currency, within the rounding. So the number of shares counts
///    every other class as shares of this one. No other class with such a name passes the test, and the products of all
///    classes do not add up to the income. For example, Visa divides its whole net income by its class A shares.
///
/// Tests 3 to 5 need a value other than zero. Tests 2 to 5 need a filing without a class with one of
/// [`PerShareClassRule::redemption_words`]. In every other case, no class is the main one, and the rule gives no value. A
/// conflict on one class gives none either.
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
                let (class, value) = main_class(rule, classes)
                    .or_else(|| class_with_the_whole_income(rule, key, classes, copies))?;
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

/// Returns the classes of the first axis of `rule` with one, and there of the first element with one, by period.
fn classes_by_period<'a>(
    copies: &Copies<'a>,
    rule: &PerShareClassRule,
) -> BTreeMap<PeriodKey, Vec<Class<'a>>> {
    let single = copies.facts.iter().filter_map(|&fact| match &fact.value {
        FactValue::Numeric(value) => Some((fact, Some(value))),
        _ => None,
    });
    let blocked = copies.conflicts.iter().map(|ranks| (ranks[0], None));
    let mut ranked: BTreeMap<PeriodKey, BTreeMap<(usize, usize), Vec<Class<'a>>>> = BTreeMap::new();
    for (fact, value) in single.chain(blocked) {
        let mut pairs = fact.context.dimensions.iter();
        let (Some((axis, name)), None) = (pairs.next(), pairs.next()) else {
            continue;
        };
        let (Some(concept_rank), Some(axis_rank)) = (
            rule.concepts.iter().position(|it| *it == fact.concept),
            rule.axes.iter().position(|it| *it == axis),
        ) else {
            continue;
        };
        let class = Class { name, fact, value };
        if class.has_word_of(rule.ignored_words) {
            continue;
        }
        if let Some(key) = PeriodKey::whole_of(fact) {
            let ranks = ranked.entry(key).or_default();
            ranks
                .entry((axis_rank, concept_rank))
                .or_default()
                .push(class);
        }
    }
    ranked
        .into_iter()
        .filter_map(|(key, ranks)| Some((key, ranks.into_values().next()?)))
        .collect()
}

/// Returns the class whose value stands for the company, by the tests 1 to 4 of [`add_class_values`].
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
    if has_redemption(rule, classes) {
        return None;
    }
    if classes.len() == 1 {
        let is_main = first.name == rule.common_stock
            || rule.other_common_stock.contains(&first.name)
            || (first.has_word_of(rule.only_class_words)
                && !first.has_word_of(rule.depositary_words));
        return is_main.then_some((first, value));
    }
    let is_first_class_apart = || {
        classes.len() == 2
            && classes.iter().all(|class| {
                class.name == rule.first_class || !class.has_word_of(&[rule.first_class_word])
            })
    };
    let class_named = |name: &str| classes.iter().find(|class| class.name == name);
    let main = class_named(rule.common_stock)
        .or_else(|| other_common_stock(rule, classes))
        .or_else(|| class_named(rule.first_class).filter(|_| is_first_class_apart()))?;
    let value = main.value?;
    (!value.is_zero()).then_some((main, value))
}

/// Returns `true` if the shareholders of one of `classes` can give their shares back.
fn has_redemption(rule: &PerShareClassRule, classes: &[Class<'_>]) -> bool {
    classes
        .iter()
        .any(|class| class.has_word_of(rule.redemption_words))
}

/// Returns the only class with one of the other names of the common stock, if no class holds the first class.
fn other_common_stock<'c, 'a>(
    rule: &PerShareClassRule,
    classes: &'c [Class<'a>],
) -> Option<&'c Class<'a>> {
    if classes
        .iter()
        .any(|class| class.has_word_of(&[rule.first_class_word]))
    {
        return None;
    }
    let mut found = classes
        .iter()
        .filter(|class| rule.other_common_stock.contains(&class.name));
    match (found.next(), found.next()) {
        (Some(class), None) => Some(class),
        _ => None,
    }
}

/// Returns the first class of the common stock, if its value stands for the whole income by test 5 of [`add_class_values`].
fn class_with_the_whole_income<'c, 'a>(
    rule: &PerShareClassRule,
    key: &PeriodKey,
    classes: &'c [Class<'a>],
    copies: &Copies<'_>,
) -> Option<(&'c Class<'a>, &'a BigDecimal)> {
    if has_redemption(rule, classes) {
        return None;
    }
    let is_currency_of_key = |unit: &Unit| unit.numerator() == key.unit.numerator();
    let whole = Dimensions::default();
    let incomes: Vec<Amount> = rule
        .incomes
        .iter()
        .filter_map(|concept| filed_amount(concept, key, &whole, is_currency_of_key, copies))
        .collect();
    let products: Vec<Amount> = classes
        .iter()
        .map(|class| income_of_class(rule, key, class, copies))
        .collect::<Option<_>>()?;
    let is_income = |amount: &Amount| incomes.iter().any(|income| income.is_equal_to(amount));
    if is_income(&products.iter().sum()) {
        return None;
    }
    let mut found = classes.iter().zip(&products).filter(|(class, product)| {
        !product.value.is_zero()
            && class.has_word_of(&[rule.first_class_word])
            && !class.has_word_of(rule.depositary_words)
            && is_income(product)
    });
    match (found.next(), found.next()) {
        (Some((class, _)), None) => Some((class, class.value?)),
        _ => None,
    }
}

/// Returns the value of `class` times its average number of shares, or `None` if the filing does not give both.
fn income_of_class(
    rule: &PerShareClassRule,
    key: &PeriodKey,
    class: &Class<'_>,
    copies: &Copies<'_>,
) -> Option<Amount> {
    let value = class.value?;
    let dimensions = &class.fact.context.dimensions;
    let shares = rule
        .average_shares
        .iter()
        .find_map(|concept| filed_amount(concept, key, dimensions, |_| true, copies))?;
    Some(Amount {
        value: value * &shares.value,
        half_unit: half_unit(class.fact.decimals) * &shares.value + &shares.half_unit * value.abs(),
    })
}

/// Returns the amount of `concept` with `dimensions` in the entity and the period of `key`, in a unit that passes
/// `is_unit`.
pub(super) fn filed_amount(
    concept: &ConceptName,
    key: &PeriodKey,
    dimensions: &Dimensions,
    is_unit: impl Fn(&Unit) -> bool,
    copies: &Copies<'_>,
) -> Option<Amount> {
    let is_same = |fact: &&AsIsFact| {
        fact.concept == *concept
            && fact.context.entity == key.entity
            && fact.context.period == key.period
            && fact.context.dimensions == *dimensions
            && fact.unit.as_ref().is_some_and(&is_unit)
    };
    let fact = copies.facts.iter().copied().find(is_same)?;
    match &fact.value {
        FactValue::Numeric(value) => Some(Amount {
            value: value.clone(),
            half_unit: half_unit(fact.decimals),
        }),
        _ => None,
    }
}

/// An amount with half of its rounding.
pub(super) struct Amount {
    pub(super) value: BigDecimal,
    pub(super) half_unit: BigDecimal,
}

impl Amount {
    /// Returns `true` if the two amounts differ by no more than their rounding.
    pub(super) fn is_equal_to(&self, other: &Self) -> bool {
        (&self.value - &other.value).abs() <= &self.half_unit + &other.half_unit
    }
}

impl<'a> Sum<&'a Self> for Amount {
    fn sum<I: Iterator<Item = &'a Self>>(amounts: I) -> Self {
        let zero = Self {
            value: BigDecimal::zero(),
            half_unit: BigDecimal::zero(),
        };
        amounts.fold(zero, |sum, amount| Self {
            value: sum.value + &amount.value,
            half_unit: sum.half_unit + &amount.half_unit,
        })
    }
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
    use std::str::FromStr;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::concept::NamespaceFamily;
    use crate::core::dedup::more_precise;
    use crate::core::elements::PerShareConcept;
    use crate::core::fact::Decimals;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const BASIC: &str = "EarningsPerShareBasic";
    const DILUTED: &str = "EarningsPerShareDiluted";
    const BASIC_AND_DILUTED: &str = "EarningsPerShareBasicAndDiluted";
    const DILUTED_UNIT: &str = "NetIncomeLossNetOfTaxPerOutstandingLimitedPartnershipUnitDiluted";
    const BASIC_SHARES: &str = "WeightedAverageNumberOfSharesOutstandingBasic";
    const DILUTED_SHARES: &str = "WeightedAverageNumberOfDilutedSharesOutstanding";
    const CLASS_RULE: &str = "us-gaap/share-class/earnings-per-share-diluted@2";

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
                if name.contains("PerShare") || name.contains("PerOutstanding") {
                    row.unit = Some(
                        Unit::from_str("USD/shares")
                            .expect("Given a hardcoded unit, the parse should always succeed"),
                    );
                } else if name.contains("NumberOf") {
                    row.unit = Some(
                        Unit::from_str("shares")
                            .expect("Given a hardcoded unit, the parse should always succeed"),
                    );
                }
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
            "us-gaap/share-class/earnings-per-share-basic@2".to_owned(),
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

    /// Returns the facts of `rows`, with each class on `axis`.
    fn facts_on(axis: &'static str, rows: &[Row]) -> Vec<AsIsFact> {
        let mut facts = facts(rows);
        for (fact, (_, class, _)) in facts.iter_mut().zip(rows) {
            fact.context.dimensions = Dimensions::new(class.map(|class| (axis, class)))
                .expect("Given at most one pair, the creation should always succeed");
        }
        facts
    }

    /// Returns the values of `element` without dimensions that `facts` give.
    fn amounts_of(element: PerShareConcept, facts: &[AsIsFact]) -> Vec<String> {
        candidates_of(facts)
            .into_iter()
            .filter(|candidate| {
                candidate.concept == element.element() && candidate.dimensions.is_empty()
            })
            .filter_map(|candidate| match candidate.value {
                CandidateValue::Reported { value, .. } => Some(value.to_string()),
                CandidateValue::Blocked => None,
            })
            .collect()
    }

    fn diluted_of(facts: &[AsIsFact]) -> Vec<String> {
        amounts_of(PerShareConcept::EarningsPerShareDiluted, facts)
    }

    /// Returns the facts of a filing with `classes`, each with an amount and a number of shares, and a net income of
    /// 23,504 million USD.
    fn facts_with_shares(classes: &[(&'static str, &'static str, &'static str)]) -> Vec<AsIsFact> {
        let amounts: Vec<Row> = classes
            .iter()
            .map(|(class, amount, _)| (DILUTED, Some(*class), *amount))
            .collect();
        let shares: Vec<Row> = classes
            .iter()
            .map(|(class, _, shares)| (DILUTED_SHARES, Some(*class), *shares))
            .collect();
        let mut facts = facts(&amounts);
        for mut share in self::facts(&shares) {
            share.decimals = Some(Decimals::Finite(-6));
            facts.push(share);
        }
        let mut income = self::facts(&[("NetIncomeLoss", None, "23504000000")]);
        income[0].decimals = Some(Decimals::Finite(-6));
        facts.append(&mut income);
        facts
    }

    /// Three of the five classes of Visa for 2026, 0001403161-26-000134.
    #[test]
    fn should_give_the_value_of_class_a_when_its_shares_divide_the_whole_income() {
        let facts = facts_with_shares(&[
            ("CommonClassA", "12.32", "1907000000"),
            ("CommonClassB1", "19.10", "5000000"),
            ("CommonClassC", "49.30", "10000000"),
        ]);

        let expected_result = vec!["12.32".to_owned()];

        let result = diluted_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_shares_of_class_a_divide_only_a_part_of_the_income() {
        let facts = facts_with_shares(&[
            ("CommonClassA", "12.32", "900000000"),
            ("CommonClassB1", "12.10", "500000000"),
            ("CommonClassC", "12.30", "507000000"),
        ]);

        let expected_result: Vec<String> = Vec::new();

        let result = diluted_of(&facts);

        assert_eq!(result, expected_result);
    }

    /// The rounding of small amounts is wide, so class A alone can also give the income.
    #[test]
    fn should_give_no_value_when_small_amounts_of_all_classes_add_up_to_the_income() {
        let facts = facts_with_shares(&[
            ("CommonClassA", "0.01", "2000000000000"),
            ("CommonClassK", "0.01", "300000000000"),
            ("CommonClassT", "0.02", "10000000000"),
        ]);

        let expected_result: Vec<String> = Vec::new();

        let result = diluted_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_only_the_shares_of_class_b_divide_the_whole_income() {
        let facts = facts_with_shares(&[
            ("CommonClassA", "24.64", "100000000"),
            ("CommonClassB", "12.32", "1907000000"),
            ("CommonClassC", "49.30", "10000000"),
        ]);

        let expected_result: Vec<String> = Vec::new();

        let result = diluted_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_two_first_classes_divide_the_whole_income() {
        let facts = facts_with_shares(&[
            ("CommonClassA", "12.32", "1907000000"),
            ("EquivalentClassA", "24.64", "953500000"),
            ("CommonClassC", "49.30", "10000000"),
        ]);

        let expected_result: Vec<String> = Vec::new();

        let result = diluted_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_a_blank_check_company_divides_the_whole_income_by_class_a() {
        let facts = facts_with_shares(&[
            ("CommonClassA", "12.32", "1907000000"),
            ("CommonClassB", "-0.02", "5000000"),
            ("RedeemableShares", "12.32", "1907000000"),
        ]);

        let expected_result: Vec<String> = Vec::new();

        let result = diluted_of(&facts);

        assert_eq!(result, expected_result);
    }

    /// The value of Plains All American for 2025, 0001070423-26-000014.
    #[test]
    fn should_give_the_value_of_the_common_units_when_a_partnership_reports_no_other_class() {
        let facts = facts_on(
            "LimitedPartnersCapitalAccountByClass",
            &[(DILUTED_UNIT, Some("CommonUnits"), "1.66")],
        );

        let expected_result = vec!["1.66".to_owned()];

        let result = diluted_of(&facts);

        assert_eq!(result, expected_result);
    }

    /// The value of NGL Energy Partners for the quarter to 2026-06-30, 0001504461-26-000016.
    #[test]
    fn should_give_the_value_of_the_limited_partner_when_the_partner_axis_holds_it() {
        let facts = facts_on(
            "PartnerCapitalComponents",
            &[(DILUTED_UNIT, Some("LimitedPartner"), "0.48")],
        );

        let expected_result = vec!["0.48".to_owned()];

        let result = diluted_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_only_class_is_the_general_partner() {
        let facts = facts_on(
            "PartnerCapitalComponents",
            &[(DILUTED_UNIT, Some("GeneralPartner"), "0.48")],
        );

        let expected_result: Vec<String> = Vec::new();

        let result = diluted_of(&facts);

        assert_eq!(result, expected_result);
    }

    /// The value of Ares Management for 2025, 0001628280-26-011413.
    #[test]
    fn should_give_the_value_of_the_only_class_when_its_name_holds_class_a_and_another_class() {
        let rows = [(
            DILUTED,
            Some("ClassACommonStockAndNonVotingCommonStock"),
            "1.71",
        )];

        let expected_result = one("1.71");

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_shareholders_of_the_only_class_can_redeem_it() {
        let rows = [(
            DILUTED,
            Some("ClassAOrdinarySharesSubjectToPossibleRedemption"),
            "0.08",
        )];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    /// The values of Coca-Cola Consolidated for 2025, 0001628280-26-009057.
    #[test]
    fn should_give_the_value_of_the_common_stock_when_its_member_names_no_class() {
        let rows = [
            (DILUTED, Some("CommonClassB"), "6.76"),
            (DILUTED, Some("CommonClassUndefined"), "6.81"),
        ];

        let expected_result = one("6.81");

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_only_class_is_a_depositary_share_of_class_a() {
        let rows = [(
            DILUTED,
            Some("AmericanDepositarySharesEachRepresentingEightClassAOrdinaryShares"),
            "10.31",
        )];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_only_a_depositary_share_of_class_a_divides_the_whole_income() {
        let facts = facts_with_shares(&[
            ("CommonClassA", "1.54", "10000000000"),
            ("CommonClassB", "1.60", "5256000000"),
            ("DepositarySharesOfClassA", "12.32", "1907000000"),
        ]);

        let expected_result: Vec<String> = Vec::new();

        let result = diluted_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_value_of_class_a_when_the_filing_also_reports_common_units() {
        let rows = [
            (DILUTED, Some("CommonClassA"), "3.69"),
            (DILUTED, Some("CommonUnits"), "2.38"),
        ];

        let expected_result = one("3.69");

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_two_other_names_of_the_common_stock_differ() {
        let rows = [
            (DILUTED, Some("CommonUnits"), "1.66"),
            (DILUTED, Some("LimitedPartner"), "1.20"),
        ];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_class_of_stock_when_a_partner_axis_holds_an_earlier_element() {
        let mut facts = facts_on(
            "PartnerCapitalComponents",
            &[(DILUTED, Some("GeneralPartner"), "0.48")],
        );
        facts.extend(self::facts(&[(DILUTED_UNIT, Some("CommonClassA"), "3.10")]));

        let expected_result = vec!["3.10".to_owned()];

        let result = diluted_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_one_class_lacks_its_number_of_shares() {
        let mut facts = facts_with_shares(&[
            ("CommonClassA", "12.32", "1907000000"),
            ("CommonClassB1", "19.10", "5000000"),
        ]);
        facts.extend(self::facts(&[(DILUTED, Some("CommonClassC"), "49.30")]));

        let expected_result: Vec<String> = Vec::new();

        let result = diluted_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_value_of_class_a_when_the_filing_also_reports_its_income_in_another_currency()
     {
        let mut facts = facts_with_shares(&[
            ("CommonClassA", "12.32", "1907000000"),
            ("CommonClassB1", "19.10", "5000000"),
            ("CommonClassC", "49.30", "10000000"),
        ]);
        let mut translated = self::facts(&[("NetIncomeLoss", None, "160000000000")]);
        translated[0].unit = Some(
            Unit::from_str("CNY")
                .expect("Given a hardcoded currency, the parse should always succeed"),
        );
        facts.append(&mut translated);

        let expected_result = vec!["12.32".to_owned()];

        let result = diluted_of(&facts);

        assert_eq!(result, expected_result);
    }

    /// The values of Berkshire Hathaway for the first half of 2026 have this shape, 0001193125-26-341032.
    #[test]
    fn should_give_the_basic_value_of_class_a_when_its_basic_shares_divide_the_whole_income() {
        let mut facts = facts(&[
            (BASIC, Some("EquivalentClassA"), "24889"),
            (BASIC, Some("EquivalentClassB"), "16.59"),
            (BASIC_SHARES, Some("EquivalentClassA"), "1438000"),
            (BASIC_SHARES, Some("EquivalentClassB"), "2157000000"),
            ("NetIncomeLoss", None, "35790000000"),
        ]);
        facts[4].decimals = Some(Decimals::Finite(-6));

        let expected_result = vec!["24889".to_owned()];

        let result = amounts_of(PerShareConcept::EarningsPerShareBasic, &facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_only_class_has_a_short_name_of_a_depositary_share() {
        let rows = [(DILUTED, Some("AdsEachRepresentingTwoClassAShares"), "2.58")];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_only_class_is_an_adr_of_class_a() {
        let rows = [(DILUTED, Some("AdrOfClassAShares"), "2.58")];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_value_of_the_only_class_when_its_name_says_common_units_of_the_partners() {
        let rows = [(DILUTED_UNIT, Some("LimitedPartnershipUnitsCommon"), "1.66")];

        let expected_result = one("1.66");

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_only_class_is_a_class_b_of_common_units() {
        let rows = [(DILUTED_UNIT, Some("ClassBCommonUnits"), "1.66")];

        let expected_result = Vec::new();

        let result = diluted(&rows);

        assert_eq!(result, expected_result);
    }
}
