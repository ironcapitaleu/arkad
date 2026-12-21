//! # Share Total
//!
//! Provides [`add_share_totals`], which gives one candidate of the shares outstanding per filing
//! and date when the filing reports the shares only per share class or per equity component, and
//! one candidate per class of stock.
//!
//! The axis kind and the component role come from
//! [`ShareClassAxes`] of the plug-in that resolves
//! the concept of each fact, so this module names no axis and no member of a taxonomy.

use std::collections::BTreeMap;
use std::str::FromStr;

use bigdecimal::BigDecimal;

use super::alias::{FilingCandidates, computed_sum};
use super::candidate::{Candidate, CandidateValue};
use super::confidence::Confidence;
use super::dedup::Copies;
use super::elements::{CanonicalElementKind, ShareCountConcept};
use super::fact::{AsIsFact, Dimensions, FactKey, FactValue};
use super::filing::EntityId;
use super::period::Period;
use super::rule::RuleId;
use super::taxonomy::registry::Registry;
use super::taxonomy::share_class::{ComponentRole, ShareClassAxes, ShareClassAxisKind};

/// The rule ID of a total from the sum over the classes of stock.
pub const CLASS_SUM: &str = "core/share-total/class-sum@3";

/// The rule ID of a total from the equity component that holds the common stock.
pub const COMMON_STOCK: &str = "core/share-total/common-stock@1";

/// The rule ID of the count of one class of stock.
pub const CLASS: &str = "core/share-total/class@2";

/// The word before the letter of a class in a member name.
const CLASS_WORD: &str = "Class";

/// The words that mark a member of the class-of-stock axis as no class of common shares
/// outstanding: preferred stock, treasury stock, warrants, restricted stock that a class already
/// counts, and a class that restates the whole company in the shares of one class.
const OTHER_STOCK_WORDS: &[&str] = &[
    "Preferred",
    "Treasury",
    "Warrant",
    "Warrants",
    "RestrictedStock",
    "RestrictedCommon",
    "EquivalentClass",
];

/// Adds one candidate of the shares outstanding without dimensions for each entity and date of
/// the filing that has none, and one candidate per class of stock.
///
/// A fact counts if the plug-in that resolves its concept lists the concept for the shares
/// outstanding, if its unit is the unit of the shares outstanding, and if the fact has exactly one
/// dimension, on an axis of [`ShareClassAxes::share_class_axes`] of that plug-in. A fact on an axis
/// of kind [`ShareClassAxisKind::ClassOfStock`] does not count if its member names other stock than
/// a class of common shares: `Preferred`, `Treasury`, `Warrant`, `Warrants`, `RestrictedStock`,
/// `RestrictedCommon`, or `EquivalentClass` as whole words, such as `SeriesAPreferredStock` or
/// `EquivalentClassA`. The candidates of `resolved` stay as they are, so a value without dimensions
/// always wins, even if the alias rule blocks it.
///
/// For an entity and date without such a candidate:
///
/// 1. The facts on an axis of kind [`ShareClassAxisKind::ClassOfStock`] give their sum, with the
///    rule [`CLASS_SUM`], confidence [`Confidence::Computed`], the least precise `decimals`, and
///    the value key of each summed class in `inputs`. An extension class drops out if a standard
///    class has the same class letter and the same value. A class is an extension if the family of
///    its member is one that the registry does not declare, and standard if the registry declares
///    it. A class without a family, or without a letter, stays.
/// 2. Else the fact of the first [`ComponentRole`] in [`ComponentRole::ALL`] gives its value, with
///    the rule [`COMMON_STOCK`] and confidence [`Confidence::Synonym`].
///
/// A conflict on a class fact blocks the sum, even if every class has a conflict. A conflict on the
/// component of the first role blocks the total in the same way, and the next role does not fill
/// in. `inputs` of a blocked total names each rank with a conflict, sorted.
///
/// Each entity and date also gets one candidate per class of stock, whichever rule gives the total:
/// the class fact with its one pair, the rule [`CLASS`], confidence [`Confidence::Synonym`], and its
/// value key in `inputs`. A copied extension class drops out as for the sum. Here a rank of a class
/// with a conflict counts too: an extension class drops out if one of its ranks has the letter and
/// the value of a rank of a standard class. A conflict on a class blocks only the candidate of that
/// class, and its `inputs` names each rank, sorted. A class that
/// already has a candidate of the same entity, date, and pair gets no second one.
#[must_use]
pub fn add_share_totals(
    resolved: FilingCandidates,
    copies: &Copies<'_>,
    registry: &Registry<'_>,
) -> FilingCandidates {
    let element = ShareCountConcept::SharesOutstanding.element();
    let mut groups: BTreeMap<GroupKey, Group<'_>> = BTreeMap::new();
    for fact in &copies.facts {
        if let Some((key, place)) = share_place(fact, element, registry) {
            groups.entry(key).or_default().add(place, fact);
        }
    }
    for ranks in &copies.conflicts {
        if let Some((key, place)) = share_place(ranks[0], element, registry) {
            let group = groups.entry(key).or_default();
            match place {
                Place::Class => group.conflicts.extend(ranks.iter().copied()),
                Place::Component(role) => group
                    .component_conflicts
                    .extend(ranks.iter().map(|rank| (role, *rank))),
            }
        }
    }
    let mut candidates = resolved.candidates;
    for (key, group) in groups {
        let has_total = candidates.iter().any(|candidate| {
            candidate.concept == element
                && candidate.dimensions.is_empty()
                && candidate.entity == key.entity
                && candidate.period == key.period
        });
        if !has_total && let Some(total) = group.total(element, registry) {
            candidates.push(total);
        }
        for class in group.class_candidates(element, registry) {
            let has_class = candidates.iter().any(|candidate| {
                candidate.concept == element
                    && candidate.dimensions == class.dimensions
                    && candidate.entity == class.entity
                    && candidate.period == class.period
            });
            if !has_class {
                candidates.push(class);
            }
        }
    }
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

/// Where a share fact sits: on a class of stock, or on an equity component with a role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Class,
    Component(ComponentRole),
}

/// The share facts of one entity and date.
#[derive(Default)]
struct Group<'a> {
    classes: Vec<&'a AsIsFact>,
    components: Vec<(ComponentRole, &'a AsIsFact)>,
    conflicts: Vec<&'a AsIsFact>,
    component_conflicts: Vec<(ComponentRole, &'a AsIsFact)>,
}

impl<'a> Group<'a> {
    fn add(&mut self, place: Place, fact: &'a AsIsFact) {
        match place {
            Place::Class => self.classes.push(fact),
            Place::Component(role) => self.components.push((role, fact)),
        }
    }

    /// Returns the total of the group by the rules of [`add_share_totals`], or `None` if the
    /// group has no class and no component.
    fn total(&self, element: CanonicalElementKind, registry: &Registry<'_>) -> Option<Candidate> {
        if let Some(first) = self.conflicts.first().copied() {
            let mut inputs: Vec<FactKey> = self.conflicts.iter().map(|rank| rank.key()).collect();
            inputs.sort();
            return candidate(
                first,
                element,
                registry,
                CandidateValue::Blocked,
                CLASS_SUM,
                inputs,
            );
        }
        let classes = without_copied_classes(&self.classes, registry);
        if let Some(first) = classes.first().copied() {
            // `share_place` keeps only numeric facts, so the sum always has a value.
            let value = computed_sum(classes.iter().copied())?;
            let mut inputs: Vec<FactKey> = classes.iter().map(|class| class.key()).collect();
            inputs.sort();
            return candidate(first, element, registry, value, CLASS_SUM, inputs);
        }
        let role = ComponentRole::ALL.into_iter().find(|role| {
            self.components
                .iter()
                .chain(&self.component_conflicts)
                .any(|(component_role, _)| component_role == role)
        })?;
        let ranks: Vec<&AsIsFact> = self
            .component_conflicts
            .iter()
            .filter(|(component_role, _)| *component_role == role)
            .map(|(_, rank)| *rank)
            .collect();
        if let Some(first) = ranks.first().copied() {
            let mut inputs: Vec<FactKey> = ranks.iter().map(|rank| rank.key()).collect();
            inputs.sort();
            return candidate(
                first,
                element,
                registry,
                CandidateValue::Blocked,
                COMMON_STOCK,
                inputs,
            );
        }
        let (_, component) = self
            .components
            .iter()
            .find(|(component_role, _)| *component_role == role)?;
        // `share_place` keeps only numeric facts, so this branch always runs.
        let FactValue::Numeric(value) = &component.value else {
            return None;
        };
        let value = CandidateValue::Reported {
            value: value.clone(),
            decimals: component.decimals,
            confidence: Confidence::Synonym,
        };
        candidate(
            component,
            element,
            registry,
            value,
            COMMON_STOCK,
            vec![component.key()],
        )
    }

    /// Returns one candidate per class of stock of the group, by the rules of
    /// [`add_share_totals`].
    fn class_candidates(
        &self,
        element: CanonicalElementKind,
        registry: &Registry<'_>,
    ) -> Vec<Candidate> {
        let every_rank: Vec<&AsIsFact> = self
            .classes
            .iter()
            .chain(&self.conflicts)
            .copied()
            .collect();
        let reported = self
            .classes
            .iter()
            .copied()
            .filter(|class| !is_copied_class(class, &every_rank, registry))
            .filter_map(|class| {
                let value = CandidateValue::Reported {
                    value: numeric(class)?.clone(),
                    decimals: class.decimals,
                    confidence: Confidence::Synonym,
                };
                class_candidate(class, element, registry, value, vec![class.key()])
            });
        let mut conflicts: BTreeMap<&Dimensions, Vec<&AsIsFact>> = BTreeMap::new();
        for rank in &self.conflicts {
            conflicts
                .entry(&rank.context.dimensions)
                .or_default()
                .push(rank);
        }
        let blocked = conflicts
            .into_values()
            .filter(|ranks| {
                !ranks
                    .iter()
                    .any(|rank| is_copied_class(rank, &every_rank, registry))
            })
            .filter_map(|ranks| {
                let mut inputs: Vec<FactKey> = ranks.iter().map(|rank| rank.key()).collect();
                inputs.sort();
                class_candidate(ranks[0], element, registry, CandidateValue::Blocked, inputs)
            });
        reported.chain(blocked).collect()
    }
}

/// Returns the candidate of the class of `fact`: the pair of `fact`, and the rule [`CLASS`].
fn class_candidate(
    fact: &AsIsFact,
    element: CanonicalElementKind,
    registry: &Registry<'_>,
    value: CandidateValue,
    inputs: Vec<FactKey>,
) -> Option<Candidate> {
    let class = candidate(fact, element, registry, value, CLASS, inputs)?;
    Some(Candidate {
        dimensions: fact.context.dimensions.clone(),
        ..class
    })
}

/// Returns the classes without each extension class that copies a standard class: same class
/// letter, same value.
fn without_copied_classes<'a>(
    classes: &[&'a AsIsFact],
    registry: &Registry<'_>,
) -> Vec<&'a AsIsFact> {
    classes
        .iter()
        .copied()
        .filter(|class| !is_copied_class(class, classes, registry))
        .collect()
}

/// Whether `class` is an extension class with the class letter and the value of a standard class
/// in `classes`.
fn is_copied_class(class: &AsIsFact, classes: &[&AsIsFact], registry: &Registry<'_>) -> bool {
    if member_kind(class, registry) != Some(MemberKind::Extension) {
        return false;
    }
    let Some((letter, value)) = member_of(class).and_then(class_letter).zip(numeric(class)) else {
        return false;
    };
    classes.iter().any(|standard| {
        member_kind(standard, registry) == Some(MemberKind::Standard)
            && member_of(standard).and_then(class_letter) == Some(letter)
            && numeric(standard) == Some(value)
    })
}

/// Whether the member of a class belongs to a taxonomy that the registry declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MemberKind {
    Standard,
    Extension,
}

/// Returns the kind of the member of the one pair of `class`, or `None` if it has no family.
fn member_kind(class: &AsIsFact, registry: &Registry<'_>) -> Option<MemberKind> {
    let (axis, _) = class.context.dimensions.iter().next()?;
    let family = class.context.member_families.get(axis)?;
    Some(if registry.declaration(family).is_some() {
        MemberKind::Standard
    } else {
        MemberKind::Extension
    })
}

/// Returns the member of the one pair of `class`.
fn member_of(class: &AsIsFact) -> Option<&str> {
    class
        .context
        .dimensions
        .iter()
        .next()
        .map(|(_, member)| member)
}

/// Returns the value of `class`, or `None` if it is not numeric.
const fn numeric(class: &AsIsFact) -> Option<&BigDecimal> {
    match &class.value {
        FactValue::Numeric(value) => Some(value),
        FactValue::Text(_) | FactValue::Nil => None,
    }
}

/// Returns the class letter of a member: the capital right after `Class`, if a capital or the end
/// of the name follows it. `CommonClassC` and `CapitalClassC` give `C`, and `ClassACommonStock`
/// gives `A`. `CommonClassB1` gives no letter, so a class `B1` never matches a class `B`.
fn class_letter(member: &str) -> Option<char> {
    member.match_indices(CLASS_WORD).find_map(|(index, _)| {
        let mut rest = member[index + CLASS_WORD.len()..].chars();
        let letter = rest.next().filter(char::is_ascii_uppercase)?;
        match rest.next() {
            None => Some(letter),
            Some(next) if next.is_ascii_uppercase() => Some(letter),
            Some(_) => None,
        }
    })
}

/// Whether a class-of-stock member names other stock than a class of common shares: its name holds
/// a word sequence of [`OTHER_STOCK_WORDS`] that starts and ends at a word boundary. A word starts
/// at a capital, so `UnrestrictedStock` and `NonpreferredStock` stay classes.
fn is_other_stock(member: &str) -> bool {
    OTHER_STOCK_WORDS.iter().any(|words| {
        member.match_indices(words).any(|(index, _)| {
            member[index + words.len()..]
                .chars()
                .next()
                .is_none_or(|next| !next.is_ascii_lowercase())
        })
    })
}

/// Returns the group and the place of `fact` if it is a share fact of `element`.
fn share_place(
    fact: &AsIsFact,
    element: CanonicalElementKind,
    registry: &Registry<'_>,
) -> Option<(GroupKey, Place)> {
    if !matches!(fact.value, FactValue::Numeric(_)) {
        return None;
    }
    let has_unit = element
        .unit()
        .is_none_or(|text| fact.unit.as_ref().is_some_and(|unit| unit.has_text(text)));
    if !has_unit {
        return None;
    }
    let family = fact.concept.family();
    let plugin = registry.resolver(family)?;
    let listed = plugin
        .aliases()
        .iter()
        .any(|aliases| aliases.element == element && aliases.concepts.contains(&fact.concept));
    if !listed {
        return None;
    }
    let axes = registry.share_class_axes(family)?;
    let place = place_of(&fact.context.dimensions, axes)?;
    let key = GroupKey {
        entity: fact.context.entity.clone(),
        period: fact.context.period,
    };
    Some((key, place))
}

/// Returns the place of a fact with exactly one pair, on a share-class axis of `axes`.
fn place_of(dimensions: &Dimensions, axes: &dyn ShareClassAxes) -> Option<Place> {
    let mut pairs = dimensions.iter();
    let (axis_name, member_name) = pairs.next()?;
    if pairs.next().is_some() {
        return None;
    }
    let kind = axes
        .share_class_axes()
        .iter()
        .find(|share_axis| share_axis.name() == axis_name)?
        .kind();
    match kind {
        ShareClassAxisKind::ClassOfStock => (!is_other_stock(member_name)).then_some(Place::Class),
        ShareClassAxisKind::EquityComponents => axes
            .component_members()
            .iter()
            .find(|component| component.axis() == axis_name && component.member() == member_name)
            .map(|component| Place::Component(component.role())),
    }
}

/// Returns the candidate of `element` without dimensions, with the filing, period, and unit of
/// `fact`.
fn candidate(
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
    use crate::core::concept::NamespaceFamily;
    use crate::core::dedup::more_precise;
    use crate::core::fact::{Decimals, FilingSource, MemberFamilies};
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

    /// Returns the member, the rule, and the value of each class candidate of `facts`.
    fn classes(facts: &[AsIsFact]) -> Vec<(String, String, CandidateValue)> {
        share_candidates(facts)
            .into_iter()
            .filter_map(|candidate| {
                let (_, member) = candidate.dimensions.iter().next()?;
                Some((
                    member.to_owned(),
                    candidate.rule.as_str().to_owned(),
                    candidate.value,
                ))
            })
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
    fn should_sum_the_classes_when_the_filing_reports_two_classes() {
        let filing = filing();
        let facts = vec![
            shares(&filing, "ClassOfStock", "CommonClassA", "5833000000"),
            shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
        ];

        let expected_result = vec![(
            CLASS_SUM.to_owned(),
            reported(11_301_000_000, Confidence::Computed),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_plain_value_when_the_filing_reports_a_plain_value_and_classes() {
        let filing = filing();
        let facts = vec![
            shares(&filing, "", "", "12000000000"),
            shares(&filing, "ClassOfStock", "CommonClassA", "5833000000"),
            shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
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
    fn should_sum_the_classes_when_the_filing_reports_classes_and_a_component() {
        let filing = filing();
        let facts = vec![
            shares(&filing, "ClassOfStock", "CommonClassA", "5833000000"),
            shares(&filing, "EquityComponents", "CommonStock", "1400000000"),
        ];

        let expected_result = vec![(
            CLASS_SUM.to_owned(),
            reported(5_833_000_000, Confidence::Computed),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_block_the_sum_when_a_class_has_a_conflict() {
        let filing = filing();
        let class_a = shares(&filing, "ClassOfStock", "CommonClassA", "5833000000");
        let mut other_rank = class_a.clone();
        other_rank.value = FactValue::Numeric(BigDecimal::from(5_000_000_000_i64));
        other_rank.copy_rank = 1;
        let facts = vec![
            class_a,
            other_rank,
            shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
        ];

        let expected_result = vec![(CLASS_SUM.to_owned(), CandidateValue::Blocked)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_block_the_sum_when_the_only_class_has_a_conflict() {
        let filing = filing();
        let class_a = shares(&filing, "ClassOfStock", "CommonClassA", "5833000000");
        let mut other_rank = class_a.clone();
        other_rank.value = FactValue::Numeric(BigDecimal::from(5_000_000_000_i64));
        other_rank.copy_rank = 1;
        let facts = vec![
            class_a,
            other_rank,
            shares(&filing, "EquityComponents", "CommonStock", "1400000000"),
        ];

        let expected_result = vec![(CLASS_SUM.to_owned(), CandidateValue::Blocked)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_each_rank_in_the_inputs_when_the_sum_is_blocked() {
        let filing = filing();
        let class_a = shares(&filing, "ClassOfStock", "CommonClassA", "5833000000");
        let mut other_rank = class_a.clone();
        other_rank.value = FactValue::Numeric(BigDecimal::from(5_000_000_000_i64));
        other_rank.copy_rank = 1;
        let facts = vec![class_a.clone(), other_rank.clone()];
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::Taxonomy(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start")
            .with_share_class_axes(&us_gaap)
            .expect("Given the axes of the one plug-in, the registry should always take them");
        let copies = more_precise(&facts);
        let resolved = resolve_aliases(&copies, &registry);

        let expected_result = vec![class_a.key(), other_rank.key()];

        let result: Vec<FactKey> = add_share_totals(resolved, &copies, &registry)
            .candidates
            .into_iter()
            .filter(|candidate| candidate.dimensions.is_empty())
            .flat_map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_least_precise_decimals_when_the_classes_differ_in_precision() {
        let filing = filing();
        let class_a = shares(&filing, "ClassOfStock", "CommonClassA", "5833000000");
        let mut class_c = shares(&filing, "ClassOfStock", "CommonClassC", "5468000000");
        class_c.decimals = Some(Decimals::Finite(-9));
        let facts = vec![class_a, class_c];

        let expected_result = vec![(
            CLASS_SUM.to_owned(),
            CandidateValue::Reported {
                value: BigDecimal::from(11_301_000_000_i64),
                decimals: Some(Decimals::Finite(-9)),
                confidence: Confidence::Computed,
            },
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_blocked_plain_value_when_the_filing_reports_classes() {
        let filing = filing();
        let plain = shares(&filing, "", "", "12000000000");
        let mut other_rank = plain.clone();
        other_rank.value = FactValue::Numeric(BigDecimal::from(11_000_000_000_i64));
        other_rank.copy_rank = 1;
        let facts = vec![
            plain,
            other_rank,
            shares(&filing, "ClassOfStock", "CommonClassA", "5833000000"),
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
        let mut class_a = shares(&filing, "ClassOfStock", "CommonClassA", "5833000000");
        class_a.unit = Some(
            Unit::from_str("USD")
                .expect("Given a hardcoded unit with one measure, the parse should always succeed"),
        );
        let facts = vec![class_a];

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
            "ClassOfStock",
            "CommonClassA",
            "5833000000",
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

    /// Returns `fact` with the family of its member: `us-gaap`, or the filing for an extension.
    fn with_family(mut fact: AsIsFact, family: &str) -> AsIsFact {
        let axis = fact
            .context
            .dimensions
            .iter()
            .next()
            .map(|(axis, _)| axis.to_owned())
            .expect("Given a class fact, the fact should always have one pair");
        let family = NamespaceFamily::new(family).expect(
            "Given a hardcoded family without whitespace, the creation should always succeed",
        );
        fact.context.member_families = MemberFamilies::new([(axis, family)]);
        fact
    }

    const EXTENSION: &str = "sec:0001652044-24-000079";

    #[test]
    fn should_drop_the_extension_class_when_it_copies_a_standard_class() {
        let filing = filing();
        let facts = vec![
            with_family(
                shares(&filing, "ClassOfStock", "CommonClassA", "5833000000"),
                "us-gaap",
            ),
            with_family(
                shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
                "us-gaap",
            ),
            with_family(
                shares(&filing, "ClassOfStock", "CapitalClassC", "5468000000"),
                EXTENSION,
            ),
        ];

        let expected_result = vec![(
            CLASS_SUM.to_owned(),
            reported(11_301_000_000, Confidence::Computed),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_extension_class_when_its_value_differs_from_the_standard_class() {
        let filing = filing();
        let facts = vec![
            with_family(
                shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
                "us-gaap",
            ),
            with_family(
                shares(&filing, "ClassOfStock", "CapitalClassC", "100000000"),
                EXTENSION,
            ),
        ];

        let expected_result = vec![(
            CLASS_SUM.to_owned(),
            reported(5_568_000_000, Confidence::Computed),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_extension_class_when_the_standard_class_has_another_letter() {
        let filing = filing();
        let facts = vec![
            with_family(
                shares(&filing, "ClassOfStock", "CommonClassA", "5468000000"),
                "us-gaap",
            ),
            with_family(
                shares(&filing, "ClassOfStock", "CapitalClassB", "5468000000"),
                EXTENSION,
            ),
        ];

        let expected_result = vec![(
            CLASS_SUM.to_owned(),
            reported(10_936_000_000, Confidence::Computed),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_both_standard_classes_when_they_share_a_letter_and_a_value() {
        let filing = filing();
        let facts = vec![
            with_family(
                shares(&filing, "ClassOfStock", "CommonClassA", "100000000"),
                "us-gaap",
            ),
            with_family(
                shares(&filing, "ClassOfStock", "ClassACommonStock", "100000000"),
                "us-gaap",
            ),
        ];

        let expected_result = vec![(
            CLASS_SUM.to_owned(),
            reported(200_000_000, Confidence::Computed),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_extension_class_when_a_digit_follows_its_letter() {
        let filing = filing();
        let facts = vec![
            with_family(
                shares(&filing, "ClassOfStock", "CommonClassB", "10000000"),
                "us-gaap",
            ),
            with_family(
                shares(&filing, "ClassOfStock", "ClassB1CommonStock", "10000000"),
                EXTENSION,
            ),
        ];

        let expected_result = vec![(
            CLASS_SUM.to_owned(),
            reported(20_000_000, Confidence::Computed),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_extension_class_when_its_member_has_no_class_letter() {
        let filing = filing();
        let facts = vec![
            with_family(
                shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
                "us-gaap",
            ),
            with_family(
                shares(&filing, "ClassOfStock", "CapitalStock", "5468000000"),
                EXTENSION,
            ),
        ];

        let expected_result = vec![(
            CLASS_SUM.to_owned(),
            reported(10_936_000_000, Confidence::Computed),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_class_when_its_member_has_no_family() {
        let filing = filing();
        let facts = vec![
            with_family(
                shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
                "us-gaap",
            ),
            shares(&filing, "ClassOfStock", "CapitalClassC", "5468000000"),
        ];

        let expected_result = vec![(
            CLASS_SUM.to_owned(),
            reported(10_936_000_000, Confidence::Computed),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_only_the_summed_classes_in_the_inputs_when_a_class_drops_out() {
        let filing = filing();
        let class_c = with_family(
            shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
            "us-gaap",
        );
        let copy = with_family(
            shares(&filing, "ClassOfStock", "CapitalClassC", "5468000000"),
            EXTENSION,
        );
        let facts = vec![class_c.clone(), copy];
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::Taxonomy(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start")
            .with_share_class_axes(&us_gaap)
            .expect("Given the axes of the one plug-in, the registry should always take them");
        let copies = more_precise(&facts);
        let resolved = resolve_aliases(&copies, &registry);

        let expected_result = vec![class_c.key()];

        let result: Vec<FactKey> = add_share_totals(resolved, &copies, &registry)
            .candidates
            .into_iter()
            .filter(|candidate| candidate.dimensions.is_empty())
            .flat_map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_letter_after_class_for_each_member_name() {
        let members = [
            "CommonClassC",
            "CapitalClassC",
            "ClassACommonStock",
            "CommonClassB1",
            "Classic",
            "CommonStock",
            "ClassOfStockClassB",
        ];

        let expected_result = vec![Some('C'), Some('C'), Some('A'), None, None, None, Some('B')];

        let result: Vec<Option<char>> = members.into_iter().map(class_letter).collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_equivalent_class_out_of_the_sum_when_the_filing_reports_it() {
        let filing = filing();
        let facts = vec![
            shares(&filing, "ClassOfStock", "CommonClassA", "481584"),
            shares(&filing, "ClassOfStock", "CommonClassB", "1405974025"),
            shares(&filing, "ClassOfStock", "EquivalentClassA", "1418900"),
        ];

        let expected_result = vec![(
            CLASS_SUM.to_owned(),
            reported(1_406_455_609, Confidence::Computed),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_no_class_candidate_when_the_member_is_preferred_stock() {
        let filing = filing();
        let facts = vec![
            shares(&filing, "ClassOfStock", "CommonClassA", "5833000000"),
            shares(&filing, "ClassOfStock", "SeriesAPreferredStock", "5000"),
        ];

        let expected_result = vec![(
            "CommonClassA".to_owned(),
            CLASS.to_owned(),
            reported(5_833_000_000, Confidence::Synonym),
        )];

        let result = classes(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_common_stock_when_every_class_is_other_stock() {
        let filing = filing();
        let facts = vec![
            shares(&filing, "ClassOfStock", "TreasuryStock", "2000000"),
            shares(&filing, "EquityComponents", "CommonStock", "1500000000"),
        ];

        let expected_result = vec![(
            COMMON_STOCK.to_owned(),
            reported(1_500_000_000, Confidence::Synonym),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_sum_the_classes_when_only_the_preferred_stock_has_a_conflict() {
        let filing = filing();
        let preferred = shares(&filing, "ClassOfStock", "SeriesAPreferredStock", "5000");
        let mut other_rank = preferred.clone();
        other_rank.value = FactValue::Numeric(BigDecimal::from(6000));
        other_rank.copy_rank = 1;
        let facts = vec![
            shares(&filing, "ClassOfStock", "CommonClassA", "5833000000"),
            preferred,
            other_rank,
        ];

        let expected_result = vec![(
            CLASS_SUM.to_owned(),
            reported(5_833_000_000, Confidence::Computed),
        )];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_other_stock_only_for_whole_words() {
        let members = [
            "SeriesAPreferredStock",
            "TreasuryStock",
            "Warrant",
            "PublicWarrants",
            "RestrictedStockUnitsRSU",
            "RestrictedCommonStock",
            "EquivalentClassA",
            "NonPreferredStock",
            "NonpreferredStock",
            "UnrestrictedStock",
            "RestrictedClassPUnits",
            "NonVotingCommonEquivalentStock",
            "CommonClassA",
        ];

        let expected_result = vec![
            ("SeriesAPreferredStock", true),
            ("TreasuryStock", true),
            ("Warrant", true),
            ("PublicWarrants", true),
            ("RestrictedStockUnitsRSU", true),
            ("RestrictedCommonStock", true),
            ("EquivalentClassA", true),
            ("NonPreferredStock", true),
            ("NonpreferredStock", false),
            ("UnrestrictedStock", false),
            ("RestrictedClassPUnits", false),
            ("NonVotingCommonEquivalentStock", false),
            ("CommonClassA", false),
        ];

        let result: Vec<(&str, bool)> = members
            .into_iter()
            .map(|member| (member, is_other_stock(member)))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_a_candidate_per_class_when_the_filing_reports_a_plain_value_and_classes() {
        let filing = filing();
        let facts = vec![
            shares(&filing, "", "", "12000000000"),
            shares(&filing, "ClassOfStock", "CommonClassA", "5833000000"),
            shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
        ];

        let expected_result = vec![
            (
                "CommonClassA".to_owned(),
                CLASS.to_owned(),
                reported(5_833_000_000, Confidence::Synonym),
            ),
            (
                "CommonClassC".to_owned(),
                CLASS.to_owned(),
                reported(5_468_000_000, Confidence::Synonym),
            ),
        ];

        let result = classes(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_a_candidate_per_class_when_the_filing_reports_only_classes() {
        let filing = filing();
        let facts = vec![
            shares(&filing, "ClassOfStock", "CommonClassA", "5833000000"),
            shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
        ];

        let expected_result = vec![
            (
                "CommonClassA".to_owned(),
                CLASS.to_owned(),
                reported(5_833_000_000, Confidence::Synonym),
            ),
            (
                "CommonClassC".to_owned(),
                CLASS.to_owned(),
                reported(5_468_000_000, Confidence::Synonym),
            ),
        ];

        let result = classes(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_no_class_candidate_when_the_filing_reports_only_equity_components() {
        let filing = filing();
        let facts = vec![shares(
            &filing,
            "EquityComponents",
            "CommonStock",
            "1400000000",
        )];

        let expected_result: Vec<(String, String, CandidateValue)> = Vec::new();

        let result = classes(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_block_only_the_class_with_a_conflict_when_a_class_has_a_conflict() {
        let filing = filing();
        let class_a = shares(&filing, "ClassOfStock", "CommonClassA", "5833000000");
        let mut other_rank = class_a.clone();
        other_rank.value = FactValue::Numeric(BigDecimal::from(5_000_000_000_i64));
        other_rank.copy_rank = 1;
        let facts = vec![
            class_a,
            other_rank,
            shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
        ];

        let expected_result = vec![
            (
                "CommonClassC".to_owned(),
                CLASS.to_owned(),
                reported(5_468_000_000, Confidence::Synonym),
            ),
            (
                "CommonClassA".to_owned(),
                CLASS.to_owned(),
                CandidateValue::Blocked,
            ),
        ];

        let result = classes(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_each_rank_in_the_inputs_when_a_class_is_blocked() {
        let filing = filing();
        let class_a = shares(&filing, "ClassOfStock", "CommonClassA", "5833000000");
        let mut other_rank = class_a.clone();
        other_rank.value = FactValue::Numeric(BigDecimal::from(5_000_000_000_i64));
        other_rank.copy_rank = 1;
        let facts = vec![other_rank.clone(), class_a.clone()];

        let expected_result = vec![class_a.key(), other_rank.key()];

        let result: Vec<FactKey> = share_candidates(&facts)
            .into_iter()
            .filter(|candidate| !candidate.dimensions.is_empty())
            .flat_map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_no_class_candidate_when_an_extension_class_copies_a_standard_class() {
        let filing = filing();
        let facts = vec![
            with_family(
                shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
                "us-gaap",
            ),
            with_family(
                shares(&filing, "ClassOfStock", "CapitalClassC", "5468000000"),
                EXTENSION,
            ),
        ];

        let expected_result = vec![(
            "CommonClassC".to_owned(),
            CLASS.to_owned(),
            reported(5_468_000_000, Confidence::Synonym),
        )];

        let result = classes(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_no_class_candidate_when_an_extension_class_copies_a_rank_of_a_standard_class() {
        let filing = filing();
        let class_c = with_family(
            shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
            "us-gaap",
        );
        let mut other_rank = class_c.clone();
        other_rank.value = FactValue::Numeric(BigDecimal::from(5_000_000_000_i64));
        other_rank.copy_rank = 1;
        let facts = vec![
            class_c,
            other_rank,
            with_family(
                shares(&filing, "ClassOfStock", "CapitalClassC", "5468000000"),
                EXTENSION,
            ),
        ];

        let expected_result = vec![(
            "CommonClassC".to_owned(),
            CLASS.to_owned(),
            CandidateValue::Blocked,
        )];

        let result = classes(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_no_class_candidate_when_a_rank_of_an_extension_class_copies_a_standard_class() {
        let filing = filing();
        let copy = with_family(
            shares(&filing, "ClassOfStock", "CapitalClassC", "5468000000"),
            EXTENSION,
        );
        let mut other_rank = copy.clone();
        other_rank.value = FactValue::Numeric(BigDecimal::from(5_000_000_000_i64));
        other_rank.copy_rank = 1;
        let facts = vec![
            with_family(
                shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
                "us-gaap",
            ),
            copy,
            other_rank,
        ];

        let expected_result = vec![(
            "CommonClassC".to_owned(),
            CLASS.to_owned(),
            reported(5_468_000_000, Confidence::Synonym),
        )];

        let result = classes(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_no_second_class_candidate_when_the_candidates_already_hold_the_class() {
        let filing = filing();
        let facts = vec![
            shares(&filing, "ClassOfStock", "CommonClassA", "5833000000"),
            shares(&filing, "ClassOfStock", "CommonClassC", "5468000000"),
        ];
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::Taxonomy(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start")
            .with_share_class_axes(&us_gaap)
            .expect("Given the axes of the one plug-in, the registry should always take them");
        let copies = more_precise(&facts);
        let first_run = add_share_totals(resolve_aliases(&copies, &registry), &copies, &registry);

        let expected_result = vec!["CommonClassA".to_owned(), "CommonClassC".to_owned()];

        let result: Vec<String> = add_share_totals(first_run, &copies, &registry)
            .candidates
            .into_iter()
            .filter_map(|candidate| {
                let (_, member) = candidate.dimensions.iter().next()?;
                Some(member.to_owned())
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_parse_each_rule_id_of_the_module() {
        let texts = [CLASS_SUM, COMMON_STOCK, CLASS];

        let expected_result = vec![3, 1, 2];

        let result: Vec<u32> = texts
            .iter()
            .map(|text| {
                RuleId::from_str(text)
                    .expect("Given a hardcoded rule ID, the parse should always succeed")
                    .version()
            })
            .collect();

        assert_eq!(result, expected_result);
    }
}
