//! # Registrant
//!
//! Provides [`FilerFacts`], which reads the values of the filer from a combined report of two or more
//! registrants, if the report gives them only under the member of the filer on the legal entity axis.
//!
//! A registrant is a company that files the report under its own CIK.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use bigdecimal::{BigDecimal, Zero};

use super::notes::row::LEGAL_ENTITY_AXIS;
use crate::core::fact::{AsIsFact, Dimensions, FactKey, FactValue};
use crate::core::filing::EntityId;
use crate::core::finding::Finding;
use crate::core::taxonomy::registry::Registry;

/// The family of the concepts of the cover page.
const COVER_FAMILY: &str = "dei";
/// The concept of the cover page that holds the CIK of a registrant.
const REGISTRANT_CIK: &str = "EntityCentralIndexKey";
/// The concept of the cover page that holds the name of a registrant.
const REGISTRANT_NAME: &str = "EntityRegistrantName";
/// How many values must name the member of the filer. One value can match by chance.
const MIN_VALUES: usize = 2;

/// The as-is facts of one filing, as the facts of its filer.
///
/// A combined report can give the statements of each registrant under a member of the legal entity axis, and none
/// without a member. [`FilerFacts::new`] then finds the member of the filer and takes the axis off its facts. In
/// every other filing, the facts stay as filed.
#[derive(Debug, Clone)]
pub struct FilerFacts<'a> {
    facts: Cow<'a, [AsIsFact]>,
    filed_keys: HashMap<FactKey, FactKey>,
}

impl<'a> FilerFacts<'a> {
    /// Reads the facts of `filer` from the as-is facts of one filing.
    ///
    /// The filing must report total assets only under members. The template rules of `registry` name the concept.
    /// The CIK without dimensions must be the CIK of `filer`. Then the filing must prove which of the members with
    /// total assets is the filer:
    ///
    /// 1. **Cover page.** A member is another registrant if its CIK is not the CIK of `filer`. If the cover page gives no
    ///    CIK for the member, its name must differ from the name without dimensions. At least one member must
    ///    be another registrant, and exactly one other member must remain.
    /// 2. **Values.** Some values stand in the filing without the axis and under two or more members. At least
    ///    two of these values must equal the value of one member alone, and all of them must name the same member.
    ///
    /// One proof is enough. If the filing has no proof, or if the two proofs name different members, no fact changes.
    /// A value of the member also stays as filed if the filing gives a value without the member for the same
    /// concept, period, unit, and other dimensions.
    #[must_use]
    pub fn new(facts: &'a [AsIsFact], filer: &EntityId, registry: &Registry<'_>) -> Self {
        filer_member(facts, filer, registry).map_or_else(
            || Self {
                facts: Cow::Borrowed(facts),
                filed_keys: HashMap::new(),
            },
            |member| Self::without_member(facts, member),
        )
    }

    /// Takes the legal entity axis off each fact of `member`, if no fact without the axis has the same key.
    fn without_member(facts: &[AsIsFact], member: &str) -> Self {
        let filed: HashSet<FactKey> = facts.iter().map(first_rank).collect();
        let mut filed_keys = HashMap::new();
        let facts = facts
            .iter()
            .map(|fact| {
                let mut own = fact.clone();
                if legal_entity(&fact.context.dimensions) == Some(member) {
                    own.context.dimensions = without_legal_entity(&fact.context.dimensions);
                    if !filed.contains(&first_rank(&own)) {
                        filed_keys.insert(own.key(), fact.key());
                        return own;
                    }
                }
                fact.clone()
            })
            .collect();
        Self {
            facts: Cow::Owned(facts),
            filed_keys,
        }
    }

    /// Returns the facts.
    #[must_use]
    pub fn facts(&self) -> &[AsIsFact] {
        &self.facts
    }

    /// Replaces each key with the key of the as-is fact, which holds the member of the filer.
    pub fn restore_keys<'k>(&self, keys: impl IntoIterator<Item = &'k mut FactKey>) {
        for key in keys {
            if let Some(filed) = self.filed_keys.get(key) {
                *key = filed.clone();
            }
        }
    }

    /// Replaces the key of each [`Finding::Conflict`] with the key of the as-is fact, as
    /// [`FilerFacts::restore_keys`] does.
    pub fn restore_conflicts(&self, findings: &mut [Finding]) {
        self.restore_keys(findings.iter_mut().filter_map(|finding| match finding {
            Finding::Conflict { key, .. } => Some(key),
            _ => None,
        }));
    }
}

/// Returns the member of the filer on the legal entity axis, as [`FilerFacts::new`] describes.
fn filer_member<'a>(
    facts: &'a [AsIsFact],
    filer: &EntityId,
    registry: &Registry<'_>,
) -> Option<&'a str> {
    let members = members_with_assets(facts, registry)?;
    let covers = covers_by_member(facts);
    let cik = significant_digits(filer.id());
    if covers.get(&Subject::Company)?.ciks != BTreeSet::from([cik]) {
        return None;
    }
    let by_cover = member_by_cover(&members, &covers, cik);
    let by_values = member_by_values(facts, &members);
    match (by_cover, by_values) {
        (Some(cover), Some(values)) if cover != values => None,
        (cover, values) => cover.or(values),
    }
}

/// Returns the one member that the cover page leaves for the filer, next to at least one other registrant.
fn member_by_cover<'a>(
    members: &BTreeSet<&'a str>,
    covers: &BTreeMap<Subject<'_>, Cover<'_>>,
    cik: &str,
) -> Option<&'a str> {
    let names = &covers.get(&Subject::Company)?.names;
    let (others, remaining): (Vec<&str>, Vec<&str>) = members.iter().partition(|member| {
        covers
            .get(&Subject::Member(member))
            .is_some_and(|cover| !cover.is_of(cik, names))
    });
    match remaining[..] {
        [member] if !others.is_empty() => Some(member),
        _ => None,
    }
}

/// Returns the one member that the values without dimensions name.
///
/// A value names a member if two or more members give the same concept, period, and unit, and only this member gives
/// the same number. A zero names no member, because two companies often share it.
fn member_by_values<'a>(facts: &'a [AsIsFact], members: &BTreeSet<&'a str>) -> Option<&'a str> {
    let mut values: BTreeMap<FactKey, BTreeMap<Subject<'_>, &BigDecimal>> = BTreeMap::new();
    for fact in facts.iter().filter(|fact| fact.copy_rank == 0) {
        if let FactValue::Numeric(value) = &fact.value
            && let Some(subject) = subject(fact)
            && match subject {
                Subject::Company => true,
                Subject::Member(member) => members.contains(member),
            }
        {
            let key = FactKey {
                dimensions: Dimensions::default(),
                ..fact.key()
            };
            values.entry(key).or_default().insert(subject, value);
        }
    }
    let named: Vec<&str> = values.values().filter_map(member_with_the_value).collect();
    let first = *named.first()?;
    (named.len() >= MIN_VALUES && named.iter().all(|member| *member == first)).then_some(first)
}

/// Returns the only member whose value equals the value of the company, if two or more members have a value.
fn member_with_the_value<'a>(values: &BTreeMap<Subject<'a>, &BigDecimal>) -> Option<&'a str> {
    let company = values
        .get(&Subject::Company)
        .filter(|value| !value.is_zero())?;
    let members: Vec<(&str, bool)> = values
        .iter()
        .filter_map(|(subject, value)| match subject {
            Subject::Company => None,
            Subject::Member(member) => Some((*member, value == company)),
        })
        .collect();
    let mut equal = members.iter().filter(|(_, equal)| *equal);
    match (equal.next(), equal.next()) {
        (Some((member, _)), None) if members.len() > 1 => Some(member),
        _ => None,
    }
}

/// What the cover page says about one registrant.
#[derive(Debug, Default)]
struct Cover<'a> {
    ciks: BTreeSet<&'a str>,
    names: BTreeSet<&'a str>,
}

impl Cover<'_> {
    /// Returns `true` if the cover gives `cik`, or if it gives no CIK and one of `names`.
    fn is_of(&self, cik: &str, names: &BTreeSet<&str>) -> bool {
        if self.ciks.is_empty() {
            !self.names.is_disjoint(names)
        } else {
            self.ciks.contains(cik)
        }
    }
}

/// Returns each member that alone gives total assets, or `None` if a fact without dimensions gives them.
fn members_with_assets<'a>(
    facts: &'a [AsIsFact],
    registry: &Registry<'_>,
) -> Option<BTreeSet<&'a str>> {
    facts
        .iter()
        .filter(|fact| matches!(fact.value, FactValue::Numeric(_)))
        .filter(|fact| {
            registry
                .routed_template_rules()
                .any(|rules| *rules.total_assets() == fact.concept)
        })
        .filter_map(subject)
        .map(|subject| match subject {
            Subject::Company => None,
            Subject::Member(member) => Some(member),
        })
        .collect()
}

/// Returns the cover of each member with a CIK or a name, and the cover of the company.
fn covers_by_member(facts: &[AsIsFact]) -> BTreeMap<Subject<'_>, Cover<'_>> {
    let mut covers: BTreeMap<Subject<'_>, Cover<'_>> = BTreeMap::new();
    for fact in facts {
        if fact.concept.family().as_str() != COVER_FAMILY {
            continue;
        }
        let (FactValue::Text(text), Some(subject)) = (&fact.value, subject(fact)) else {
            continue;
        };
        match fact.concept.local_name() {
            REGISTRANT_CIK => {
                let cover = covers.entry(subject).or_default();
                cover.ciks.insert(significant_digits(text));
            }
            REGISTRANT_NAME => {
                covers.entry(subject).or_default().names.insert(text.trim());
            }
            _ => {}
        }
    }
    covers
}

/// Who a fact is about, as its dimensions say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Subject<'a> {
    /// The fact has no dimensions.
    Company,
    /// The fact has the legal entity axis alone, with this member.
    Member(&'a str),
}

/// Returns the subject of the fact, or `None` for a fact with any other axis.
fn subject(fact: &AsIsFact) -> Option<Subject<'_>> {
    let dimensions = &fact.context.dimensions;
    match dimensions.iter().count() {
        0 => Some(Subject::Company),
        1 => legal_entity(dimensions).map(Subject::Member),
        _ => None,
    }
}

/// Returns the CIK without its leading zeros. One source writes 10 digits, another can leave the zeros out.
fn significant_digits(cik: &str) -> &str {
    cik.trim().trim_start_matches('0')
}

/// Returns the member on the legal entity axis.
fn legal_entity(dimensions: &Dimensions) -> Option<&str> {
    dimensions
        .iter()
        .find_map(|(axis, member)| (axis == LEGAL_ENTITY_AXIS).then_some(member))
}

/// Returns the pairs of every other axis.
fn without_legal_entity(dimensions: &Dimensions) -> Dimensions {
    Dimensions::new(
        dimensions
            .iter()
            .filter(|(axis, _)| *axis != LEGAL_ENTITY_AXIS),
    )
    .expect("Given the pairs of valid dimensions, a subset of them should always be valid")
}

/// Returns the key of the fact without its rank, so that two copies share it.
fn first_rank(fact: &AsIsFact) -> FactKey {
    FactKey {
        copy_rank: 0,
        ..fact.key()
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::concept::{ConceptName, NamespaceFamily};
    use crate::tests::fixtures::sample_fact::apple;
    use crate::tests::fixtures::sample_template::{instant, us_gaap_registry};

    const FILER_CIK: &str = "0000320193";
    const OTHER_CIK: &str = "0000000002";

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_filer_facts() {
        implements_auto_traits::<FilerFacts<'_>>();
    }

    /// Returns the fact with the pair of each axis and member. An empty list gives a fact without dimensions.
    fn with_axes(mut fact: AsIsFact, pairs: &[(&str, &str)]) -> AsIsFact {
        fact.context.dimensions = Dimensions::new(pairs.iter().copied())
            .expect("Given hardcoded pairs of distinct axes, the creation should always succeed");
        fact
    }

    /// Returns a value in USD, under `member` if it is not empty.
    fn amount(name: &str, member: &str, value: &str) -> AsIsFact {
        under(instant(name, value), member)
    }

    /// Returns a text fact of the cover page, under `member` if it is not empty.
    fn cover(name: &str, member: &str, text: &str) -> AsIsFact {
        let mut fact = under(instant(name, "0"), member);
        let family = NamespaceFamily::new(COVER_FAMILY).expect(
            "Given a hardcoded family without whitespace, the creation should always succeed",
        );
        fact.concept = ConceptName::new(family, name).expect(
            "Given a hardcoded local name without a colon, the creation should always succeed",
        );
        fact.unit = None;
        fact.value = FactValue::Text(text.to_owned());
        fact
    }

    fn under(fact: AsIsFact, member: &str) -> AsIsFact {
        if member.is_empty() {
            fact
        } else {
            with_axes(fact, &[(LEGAL_ENTITY_AXIS, member)])
        }
    }

    /// Returns the total assets of the members `Parent` and `Sub`, and the CIK of the filer.
    fn combined_report() -> Vec<AsIsFact> {
        vec![
            cover(REGISTRANT_CIK, "", FILER_CIK),
            amount("Assets", "Parent", "500"),
            amount("Assets", "Sub", "400"),
        ]
    }

    /// Returns the numbers without dimensions that the filer reports, with the name of their concept.
    fn company_values(facts: &[AsIsFact]) -> Vec<(String, String)> {
        FilerFacts::new(facts, &apple(), &us_gaap_registry())
            .facts()
            .iter()
            .filter(|fact| fact.context.dimensions.is_empty())
            .filter_map(|fact| match &fact.value {
                FactValue::Numeric(value) => {
                    Some((fact.concept.local_name().to_owned(), value.to_string()))
                }
                _ => None,
            })
            .collect()
    }

    fn values(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn should_give_the_values_of_the_other_member_when_the_cover_gives_the_cik_of_the_subsidiary() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));

        let expected_result = values(&[("Assets", "500")]);

        let result = company_values(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_values_of_the_other_member_when_the_cover_gives_only_the_name_of_the_subsidiary()
     {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_NAME, "", "Cinemark Holdings, Inc."));
        facts.push(cover(REGISTRANT_NAME, "Sub", "Cinemark USA, Inc."));

        let expected_result = values(&[("Assets", "500")]);

        let result = company_values(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_values_of_the_member_when_two_values_without_dimensions_name_it() {
        let mut facts = combined_report();
        for (name, parent, sub) in [("Goodwill", "50", "40"), ("Liabilities", "300", "200")] {
            facts.push(amount(name, "", parent));
            facts.push(amount(name, "Parent", parent));
            facts.push(amount(name, "Sub", sub));
        }

        let expected_result = values(&[
            ("Assets", "500"),
            ("Goodwill", "50"),
            ("Liabilities", "300"),
        ]);

        let result = company_values(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_one_value_alone_names_a_member() {
        let mut facts = combined_report();
        facts.push(amount("Goodwill", "", "50"));
        facts.push(amount("Goodwill", "Parent", "50"));
        facts.push(amount("Goodwill", "Sub", "40"));

        let expected_result = values(&[("Goodwill", "50")]);

        let result = company_values(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_values_name_two_members() {
        let mut facts = combined_report();
        for (name, company) in [("Goodwill", "50"), ("Liabilities", "50"), ("Cash", "40")] {
            facts.push(amount(name, "", company));
            facts.push(amount(name, "Parent", "50"));
            facts.push(amount(name, "Sub", "40"));
        }

        let expected_result = values(&[("Goodwill", "50"), ("Liabilities", "50"), ("Cash", "40")]);

        let result = company_values(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_cover_and_the_values_name_different_members() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Parent", OTHER_CIK));
        for name in ["Goodwill", "Liabilities"] {
            facts.push(amount(name, "", "50"));
            facts.push(amount(name, "Parent", "50"));
            facts.push(amount(name, "Sub", "40"));
        }

        let expected_result = values(&[("Goodwill", "50"), ("Liabilities", "50")]);

        let result = company_values(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_filing_reports_total_assets_without_dimensions() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        facts.push(amount("Assets", "", "700"));

        let expected_result = values(&[("Assets", "700")]);

        let result = company_values(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_two_members_remain_for_the_filer() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        facts.push(amount("Assets", "Fund", "100"));

        let expected_result = values(&[]);

        let result = company_values(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_no_member_is_another_registrant() {
        let facts = [
            cover(REGISTRANT_CIK, "", FILER_CIK),
            amount("Assets", "Predecessor", "500"),
        ];

        let expected_result = values(&[]);

        let result = company_values(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_cover_without_dimensions_gives_another_cik() {
        let facts = [
            cover(REGISTRANT_CIK, "", OTHER_CIK),
            cover(REGISTRANT_CIK, "Sub", "0000000003"),
            amount("Assets", "Parent", "500"),
            amount("Assets", "Sub", "400"),
        ];

        let expected_result = values(&[]);

        let result = company_values(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_value_without_dimensions_when_the_member_gives_another_one() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        facts.push(amount("Goodwill", "", "50"));
        facts.push(amount("Goodwill", "Parent", "60"));

        let expected_result = values(&[("Assets", "500"), ("Goodwill", "50")]);

        let result = company_values(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_segment_axis_when_a_fact_of_the_filer_has_one() {
        let segment = [("BusinessSegments", "Retail")];
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        facts.push(with_axes(
            instant("Goodwill", "30"),
            &[segment[0], (LEGAL_ENTITY_AXIS, "Parent")],
        ));

        let expected_result = Some(with_axes(instant("Goodwill", "30"), &segment));

        let filer = FilerFacts::new(&facts, &apple(), &us_gaap_registry());
        let result = filer.facts().last().cloned();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_restore_the_member_when_a_key_belongs_to_a_fact_of_the_filer() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        let mut keys = [amount("Assets", "", "500").key()];

        let expected_result = [amount("Assets", "Parent", "500").key()];

        FilerFacts::new(&facts, &apple(), &us_gaap_registry()).restore_keys(&mut keys);
        let result = keys;

        assert_eq!(result, expected_result);
    }
}
