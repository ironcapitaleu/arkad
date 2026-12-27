//! # Registrant
//!
//! Provides [`FilerFacts`], the facts of the filer of a combined report. Some of these reports give the values of
//! the filer only under its member on the legal entity axis.
//!
//! A registrant is an entity that files the report under its own CIK.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use bigdecimal::{BigDecimal, Zero};

use super::notes::row::LEGAL_ENTITY_AXIS;
use crate::core::concept::ConceptName;
use crate::core::dedup::numbers_agree;
use crate::core::fact::{AsIsFact, Dimensions, FactKey, FactValue, MemberFamilies};
use crate::core::filing::EntityId;
use crate::core::finding::Finding;
use crate::core::taxonomy::Taxonomy;
use crate::core::taxonomy::reference::{ConceptAliases, LineTotal};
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
    /// Creates new [`FilerFacts`] from the as-is facts of one filing of `filer`.
    ///
    /// The filing must report total assets only under members. The template rules of `registry` name the concept.
    /// The CIK without dimensions must be the CIK of `filer`, and the cover page must name at least one other
    /// registrant under a member. A member is another registrant if its CIK is not the CIK of `filer`. If the cover
    /// page gives no CIK for the member, its name must differ from the name without dimensions in more than case
    /// and punctuation. If there is no name without dimensions, a name proves nothing.
    ///
    /// Then the filing must prove which of the members with total assets is the filer:
    ///
    /// 1. **Cover page.** At least one of these members is another registrant, and exactly one other member remains.
    /// 2. **Values.** Some values stand in the filing without the axis and under two or more members. At least
    ///    two of these values must equal the value of one member alone. All of them must name the same member, and this
    ///    member must not be another registrant.
    ///
    /// One proof is enough. No fact changes in these cases:
    ///
    /// - The filing has no proof, or the two proofs name different members.
    /// - More values of the member differ from the values without the axis than agree with them. Two zeros do not count.
    ///
    /// A value of the member also stays as filed if the filing gives a value without the member for the same
    /// concept, period, unit, and other dimensions. The same holds if the filing gives an amount for another line
    /// of one sum only without the member. The two lines can show one amount, so no such sum adds both. The plug-ins of `registry` name the
    /// lines of each sum ([`ConceptAliases::totals`]).
    ///
    /// # Examples
    ///
    /// A filing without facts gives none:
    ///
    /// ```rust
    /// use xbrl::adapter::edgar::registrant::FilerFacts;
    /// use xbrl::core::filing::EntityId;
    /// use xbrl::core::taxonomy::registry::Registry;
    /// use xbrl::us_gaap::UsGaap;
    ///
    /// let us_gaap = UsGaap::new();
    /// let registry = Registry::new(vec![&us_gaap])?.with_template_rules(&us_gaap)?;
    /// let filer = EntityId::new("http://www.sec.gov/CIK", "0000320193")?;
    /// let facts = [];
    ///
    /// let filer_facts = FilerFacts::new(&facts, &filer, &registry);
    ///
    /// assert_eq!(filer_facts.facts(), facts);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn new(facts: &'a [AsIsFact], filer: &EntityId, registry: &Registry<'_>) -> Self {
        filer_member(facts, filer, registry).map_or_else(
            || Self {
                facts: Cow::Borrowed(facts),
                filed_keys: HashMap::new(),
            },
            |member| Self::without_member(facts, member, registry),
        )
    }

    /// Takes the legal entity axis off each fact of `member`, if no fact without the axis has the same key or gives
    /// another line of the same sum.
    fn without_member(facts: &[AsIsFact], member: &str, registry: &Registry<'_>) -> Self {
        let sums = sums_of(facts, registry);
        let filed = FiledKeys::new(facts);
        let mut filed_keys = HashMap::new();
        let facts = facts
            .iter()
            .map(|fact| {
                let mut own = fact.clone();
                if legal_entity(&fact.context.dimensions) == Some(member) {
                    own.context.dimensions = without_legal_entity(&fact.context.dimensions);
                    own.context.member_families = MemberFamilies::new(
                        fact.context
                            .member_families
                            .iter()
                            .filter(|(axis, _)| *axis != LEGAL_ENTITY_AXIS)
                            .map(|(axis, family)| (axis, family.clone())),
                    );
                    if !filed.all.contains(&first_rank(&own))
                        && !sums
                            .iter()
                            .any(|sum| filed.has_line_outside(&own, fact, sum))
                    {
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
    let others = other_registrants(facts, significant_digits(filer.id()))?;
    let values = values_by_subject(facts, &members);
    let by_cover = member_by_cover(&members, &others);
    let by_values = member_by_values(&values);
    let member = match (by_cover, by_values) {
        (Some(cover), Some(values)) if cover != values => None,
        (cover, values) => cover.or(values),
    }?;
    (!others.contains(member) && mostly_agrees(member, &values)).then_some(member)
}

/// Returns the members that the cover page shows to be other registrants.
///
/// Returns `None` if there is no such member, or if the CIK without dimensions is not `cik`.
fn other_registrants<'a>(facts: &'a [AsIsFact], cik: &str) -> Option<BTreeSet<&'a str>> {
    let covers = covers_by_subject(facts);
    let filer = covers.get(&Subject::Filer)?;
    if filer.ciks != BTreeSet::from([cik]) {
        return None;
    }
    let others: BTreeSet<&str> = covers
        .iter()
        .filter_map(|(subject, cover)| match subject {
            Subject::Member(member) if !cover.can_be_of(cik, &filer.names) => Some(*member),
            _ => None,
        })
        .collect();
    (!others.is_empty()).then_some(others)
}

/// Returns the one of `members` that `others` leaves for the filer, if `others` holds at least one of them.
fn member_by_cover<'a>(members: &BTreeSet<&'a str>, others: &BTreeSet<&str>) -> Option<&'a str> {
    let mut remaining = members.iter().filter(|member| !others.contains(*member));
    match (remaining.next(), remaining.next()) {
        (Some(member), None) if members.len() > 1 => Some(member),
        _ => None,
    }
}

/// The numeric facts of one concept, period, and unit, by their subject.
type Subjects<'a> = BTreeMap<Subject<'a>, &'a AsIsFact>;

/// Returns the numeric facts of the filer and of `members`, by concept, period, and unit.
fn values_by_subject<'a>(
    facts: &'a [AsIsFact],
    members: &BTreeSet<&str>,
) -> BTreeMap<FactKey, Subjects<'a>> {
    let mut values: BTreeMap<FactKey, Subjects<'a>> = BTreeMap::new();
    for fact in facts.iter().filter(|fact| fact.copy_rank == 0) {
        if number(fact).is_some()
            && let Some(subject) = subject(fact)
            && match subject {
                Subject::Filer => true,
                Subject::Member(member) => members.contains(member),
            }
        {
            let key = FactKey {
                dimensions: Dimensions::default(),
                ..fact.key()
            };
            values.entry(key).or_default().insert(subject, fact);
        }
    }
    values
}

/// Returns the one member that the values without dimensions name.
///
/// A value names a member if two or more members give the same concept, period, and unit, and only this member gives
/// the same number. A zero names no member, because two companies often share it.
fn member_by_values<'a>(values: &BTreeMap<FactKey, Subjects<'a>>) -> Option<&'a str> {
    let named: Vec<&str> = values.values().filter_map(member_with_the_value).collect();
    let first = *named.first()?;
    (named.len() >= MIN_VALUES && named.iter().all(|member| *member == first)).then_some(first)
}

/// Returns the only member whose value equals the value of the filer, if two or more members have a value.
fn member_with_the_value<'a>(subjects: &Subjects<'a>) -> Option<&'a str> {
    let filer = number(subjects.get(&Subject::Filer)?).filter(|value| !value.is_zero())?;
    let members: Vec<(&str, bool)> = subjects
        .iter()
        .filter_map(|(subject, fact)| match subject {
            Subject::Filer => None,
            Subject::Member(member) => Some((*member, number(fact) == Some(filer))),
        })
        .collect();
    let mut equal = members.iter().filter(|(_, equal)| *equal);
    match (equal.next(), equal.next()) {
        (Some((member, _)), None) if members.len() > 1 => Some(member),
        _ => None,
    }
}

/// Returns `true` if at least half of the values of `member` agree with the values without dimensions, within the
/// rounding.
///
/// A few values of the filer itself can differ, for example a note that gives an amount with the opposite sign. The
/// column of a parent alone next to consolidated statements differs in most values. Two equal zeros do not
/// count, because two companies often share them.
fn mostly_agrees(member: &str, values: &BTreeMap<FactKey, Subjects<'_>>) -> bool {
    let (agree, differ): (Vec<bool>, Vec<bool>) = values
        .values()
        .filter_map(|subjects| {
            let filer = subjects.get(&Subject::Filer)?;
            let own = subjects.get(&Subject::Member(member))?;
            let (value, own_value) = (number(filer)?, number(own)?);
            if value.is_zero() && own_value.is_zero() {
                return None;
            }
            Some(numbers_agree(
                value,
                filer.decimals,
                own_value,
                own.decimals,
            ))
        })
        .partition(|agrees| *agrees);
    agree.len() >= differ.len()
}

/// Returns the number of a numeric fact.
const fn number(fact: &AsIsFact) -> Option<&BigDecimal> {
    match &fact.value {
        FactValue::Numeric(value) => Some(value),
        _ => None,
    }
}

/// What the cover page says about one registrant. A name holds only its letters and digits, in lower case.
#[derive(Debug, Default)]
struct Cover<'a> {
    ciks: BTreeSet<&'a str>,
    names: BTreeSet<String>,
}

impl Cover<'_> {
    /// Returns `false` if the cover shows another registrant than the one with `cik` and `names`.
    fn can_be_of(&self, cik: &str, names: &BTreeSet<String>) -> bool {
        if self.ciks.is_empty() {
            names.is_empty() || !self.names.is_disjoint(names)
        } else {
            self.ciks.contains(cik)
        }
    }
}

/// Returns each member with total assets on the legal entity axis alone, or `None` if a fact without dimensions gives
/// them.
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
            Subject::Filer => None,
            Subject::Member(member) => Some(member),
        })
        .collect()
}

/// Returns the cover of the filer and of each member with a CIK or a name.
fn covers_by_subject(facts: &[AsIsFact]) -> BTreeMap<Subject<'_>, Cover<'_>> {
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
                let cover = covers.entry(subject).or_default();
                cover.names.insert(comparable(text));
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
    Filer,
    /// The fact has the legal entity axis alone, with this member.
    Member(&'a str),
}

/// Returns the subject of the fact, or `None` for a fact with any other axis.
fn subject(fact: &AsIsFact) -> Option<Subject<'_>> {
    let dimensions = &fact.context.dimensions;
    match dimensions.iter().count() {
        0 => Some(Subject::Filer),
        1 => legal_entity(dimensions).map(Subject::Member),
        _ => None,
    }
}

/// Returns the CIK without its leading zeros. One source writes 10 digits, another can leave the zeros out.
fn significant_digits(cik: &str) -> &str {
    cik.trim().trim_start_matches('0')
}

/// Returns the letters and digits of `name` in lower case.
fn comparable(name: &str) -> String {
    name.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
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

/// Returns the line totals and parts totals of the plug-ins that resolve a concept of `facts`.
fn sums_of<'r>(facts: &[AsIsFact], registry: &Registry<'r>) -> Vec<&'r LineTotal> {
    let families: BTreeSet<_> = facts.iter().map(|fact| fact.concept.family()).collect();
    families
        .into_iter()
        .filter_map(|family| registry.resolver(family))
        .flat_map(Taxonomy::aliases)
        .flat_map(ConceptAliases::totals)
        .collect()
}

/// The keys of the as-is facts of one filing, without the rank.
struct FiledKeys {
    all: HashSet<FactKey>,
    /// The keys of the numbers other than zero.
    amounts: HashSet<FactKey>,
}

impl FiledKeys {
    fn new(facts: &[AsIsFact]) -> Self {
        Self {
            all: facts.iter().map(first_rank).collect(),
            amounts: facts
                .iter()
                .filter(|fact| number(fact).is_some_and(|value| !value.is_zero()))
                .map(first_rank)
                .collect(),
        }
    }

    /// Returns `true` if `sum` has another line with an amount that stands only without the member, so that the sum
    /// can count one amount twice.
    ///
    /// `own` is the fact `with_member` without the axis. A line that stands both with and without the member belongs
    /// to the statement of the member, so it does not count. A sum never adds an upper line and its replaced part, so
    /// such a pair does not count either.
    fn has_line_outside(&self, own: &AsIsFact, with_member: &AsIsFact, sum: &LineTotal) -> bool {
        let key_of = |fact: &AsIsFact, line: &ConceptName| FactKey {
            concept: line.clone(),
            ..first_rank(fact)
        };
        let replaces = |upper: &ConceptName, part: &ConceptName| {
            sum.replaced_parts
                .iter()
                .any(|(line, parts)| line == upper && parts.contains(part))
        };
        sum.added_and_subtracted_lines()
            .any(|line| *line == own.concept)
            && sum.added_and_subtracted_lines().any(|line| {
                self.amounts.contains(&key_of(own, line))
                    && !self.all.contains(&key_of(with_member, line))
                    && !replaces(&own.concept, line)
                    && !replaces(line, &own.concept)
            })
    }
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
    use crate::core::fact::Decimals;
    use crate::tests::fixtures::sample_fact::apple;
    use crate::tests::fixtures::sample_template::{instant, us_gaap_registry};

    const FILER_CIK: &str = "0000320193";
    const OTHER_CIK: &str = "0000000002";
    /// A replaced part of [`SECURITIES_SOLD_AND_MATURED`] in the sum of the proceeds from investments.
    const SECURITIES_SOLD: &str = "ProceedsFromSaleOfAvailableForSaleSecuritiesDebt";
    const SECURITIES_SOLD_AND_MATURED: &str =
        "ProceedsFromSaleAndMaturityOfAvailableForSaleSecurities";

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

    /// Returns a value in whole USD, under `member` if it is not empty.
    fn amount(name: &str, member: &str, value: &str) -> AsIsFact {
        let mut fact = under(instant(name, value), member);
        fact.decimals = Some(Decimals::Finite(0));
        fact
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

    /// Returns a combined report whose cover page names another registrant that no other fact names, so only the
    /// values can prove the member of the filer.
    fn report_with_unknown_members() -> Vec<AsIsFact> {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Usa", OTHER_CIK));
        facts
    }

    /// Returns a note that gives each value without dimensions, under `Parent`, and under `Sub`.
    fn note(rows: &[(&str, [&str; 3])]) -> Vec<AsIsFact> {
        rows.iter()
            .flat_map(|(name, [filer, parent, sub])| {
                [
                    amount(name, "", filer),
                    amount(name, "Parent", parent),
                    amount(name, "Sub", sub),
                ]
            })
            .collect()
    }

    /// Returns the numbers without dimensions of `filer`, with the name of their concept.
    fn numbers(filer: &FilerFacts<'_>) -> Vec<(String, String)> {
        filer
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

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_values_of_the_other_member_when_the_cover_gives_only_the_name_of_the_subsidiary()
     {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_NAME, "", "Cinemark Holdings, Inc."));
        facts.push(cover(REGISTRANT_NAME, "Sub", "Cinemark USA, Inc."));

        let expected_result = values(&[("Assets", "500")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_values_of_the_member_when_two_values_without_dimensions_name_it() {
        let mut facts = report_with_unknown_members();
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

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_one_value_alone_names_a_member() {
        let mut facts = report_with_unknown_members();
        facts.push(amount("Goodwill", "", "50"));
        facts.push(amount("Goodwill", "Parent", "50"));
        facts.push(amount("Goodwill", "Sub", "40"));

        let expected_result = values(&[("Goodwill", "50")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_values_name_two_members() {
        let mut facts = report_with_unknown_members();
        for (name, company) in [("Goodwill", "50"), ("Liabilities", "50"), ("Cash", "40")] {
            facts.push(amount(name, "", company));
            facts.push(amount(name, "Parent", "50"));
            facts.push(amount(name, "Sub", "40"));
        }

        let expected_result = values(&[("Goodwill", "50"), ("Liabilities", "50"), ("Cash", "40")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_cover_and_the_values_name_different_members() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Parent", OTHER_CIK));
        facts.push(cover(REGISTRANT_CIK, "Fund", "0000000003"));
        facts.push(amount("Assets", "Fund", "100"));
        for name in ["Goodwill", "Liabilities"] {
            facts.push(amount(name, "", "50"));
            facts.push(amount(name, "Parent", "50"));
            facts.push(amount(name, "Fund", "40"));
        }

        let expected_result = values(&[("Goodwill", "50"), ("Liabilities", "50")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_one_member_alone_gives_total_assets() {
        let facts = [
            cover(REGISTRANT_CIK, "", FILER_CIK),
            cover(REGISTRANT_CIK, "Usa", OTHER_CIK),
            amount("Assets", "Predecessor", "500"),
        ];

        let expected_result = values(&[]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_member_on_a_line_when_another_line_of_its_sum_stands_only_without_the_member()
     {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        facts.push(amount("ProceedsFromIssuanceOfSecuredDebt", "", "30"));
        facts.push(amount("ProceedsFromIssuanceOfLongTermDebt", "Parent", "30"));

        let expected_result = values(&[
            ("Assets", "500"),
            ("ProceedsFromIssuanceOfSecuredDebt", "30"),
        ]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_upper_line_of_the_member_when_only_its_replaced_part_stands_without_the_member()
     {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        facts.push(amount(SECURITIES_SOLD, "", "40"));
        facts.push(amount(SECURITIES_SOLD_AND_MATURED, "Parent", "500"));

        let expected_result = values(&[
            ("Assets", "500"),
            ("ProceedsFromSaleOfAvailableForSaleSecuritiesDebt", "40"),
            (
                "ProceedsFromSaleAndMaturityOfAvailableForSaleSecurities",
                "500",
            ),
        ]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_part_of_the_member_when_only_its_upper_line_stands_without_the_member() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        facts.push(amount(SECURITIES_SOLD, "Parent", "40"));
        facts.push(amount(SECURITIES_SOLD_AND_MATURED, "", "500"));

        let expected_result = values(&[
            ("Assets", "500"),
            ("ProceedsFromSaleOfAvailableForSaleSecuritiesDebt", "40"),
            (
                "ProceedsFromSaleAndMaturityOfAvailableForSaleSecurities",
                "500",
            ),
        ]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_line_of_the_member_when_the_line_outside_is_zero() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        facts.push(amount("RepaymentsOfConvertibleDebt", "", "0"));
        facts.push(amount("RepaymentsOfLongTermDebt", "Parent", "500"));

        let expected_result = values(&[
            ("Assets", "500"),
            ("RepaymentsOfConvertibleDebt", "0"),
            ("RepaymentsOfLongTermDebt", "500"),
        ]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_line_of_the_member_when_the_line_outside_is_nil() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        let mut nil = amount("RepaymentsOfConvertibleDebt", "", "0");
        nil.value = FactValue::Nil;
        facts.push(nil);
        facts.push(amount("RepaymentsOfLongTermDebt", "Parent", "500"));

        let expected_result = values(&[("Assets", "500"), ("RepaymentsOfLongTermDebt", "500")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_line_of_the_member_when_the_other_line_of_its_sum_stands_with_and_without_the_member()
     {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        facts.push(amount("ProceedsFromIssuanceOfSecuredDebt", "", "30"));
        facts.push(amount("ProceedsFromIssuanceOfSecuredDebt", "Parent", "30"));
        facts.push(amount("ProceedsFromIssuanceOfLongTermDebt", "Parent", "20"));

        let expected_result = values(&[
            ("Assets", "500"),
            ("ProceedsFromIssuanceOfSecuredDebt", "30"),
            ("ProceedsFromIssuanceOfLongTermDebt", "20"),
        ]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_zeros_without_dimensions_contradict_the_member() {
        let mut facts = report_with_unknown_members();
        facts.extend(note(&[
            ("StockholdersEquity", ["300", "300", "250"]),
            ("ProfitLoss", ["50", "50", "40"]),
            ("Liabilities", ["1000", "600", "150"]),
            ("InvestmentsInSubsidiaries", ["0", "280", "60"]),
            ("DueFromAffiliates", ["0", "30", "20"]),
        ]));

        let expected_result = values(&[
            ("StockholdersEquity", "300"),
            ("ProfitLoss", "50"),
            ("Liabilities", "1000"),
            ("InvestmentsInSubsidiaries", "0"),
            ("DueFromAffiliates", "0"),
        ]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_only_two_zeros_agree_with_the_member() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        for (name, filer, parent) in [("Goodwill", "0", "0"), ("Liabilities", "1000", "600")] {
            facts.push(amount(name, "", filer));
            facts.push(amount(name, "Parent", parent));
        }

        let expected_result = values(&[("Goodwill", "0"), ("Liabilities", "1000")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_values_name_a_member_without_total_assets() {
        let mut facts = report_with_unknown_members();
        for (name, filer, parent) in [("Goodwill", "50", "40"), ("Liabilities", "300", "200")] {
            facts.push(amount(name, "", filer));
            facts.push(amount(name, "Parent", parent));
            facts.push(amount(name, "Guarantor", filer));
        }
        facts.push(amount("Cash", "Guarantor", "70"));

        let expected_result = values(&[("Goodwill", "50"), ("Liabilities", "300")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_values_of_the_member_when_most_values_agree_only_within_the_rounding() {
        let mut rounded = note(&[
            ("Cash", ["8000000", "8100000", "7000000"]),
            ("Land", ["5000000", "5200000", "4000000"]),
            ("Inventory", ["3000000", "2900000", "1000000"]),
        ]);
        for fact in &mut rounded {
            if fact.context.dimensions.is_empty() {
                fact.decimals = Some(Decimals::Finite(-6));
            }
        }
        let mut facts = report_with_unknown_members();
        facts.extend(note(&[
            ("Goodwill", ["50", "50", "40"]),
            ("Liabilities", ["300", "300", "200"]),
        ]));
        facts.extend(rounded);

        let expected_result = values(&[
            ("Assets", "500"),
            ("Goodwill", "50"),
            ("Liabilities", "300"),
            ("Cash", "8000000"),
            ("Land", "5000000"),
            ("Inventory", "3000000"),
        ]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_filing_reports_total_assets_without_dimensions() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        facts.push(amount("Assets", "", "500"));
        facts.push(amount("Goodwill", "Parent", "60"));

        let expected_result = values(&[("Assets", "500")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_two_members_remain_for_the_filer() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        facts.push(amount("Assets", "Fund", "100"));

        let expected_result = values(&[]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_no_member_is_another_registrant() {
        let facts = [
            cover(REGISTRANT_CIK, "", FILER_CIK),
            amount("Assets", "Predecessor", "500"),
        ];

        let expected_result = values(&[]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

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

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_value_without_dimensions_when_the_member_gives_another_one() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        facts.push(amount("Goodwill", "", "50"));
        facts.push(amount("Goodwill", "Parent", "60"));
        facts.push(amount("Liabilities", "", "300"));
        facts.push(amount("Liabilities", "Parent", "300"));

        let expected_result = values(&[
            ("Assets", "500"),
            ("Goodwill", "50"),
            ("Liabilities", "300"),
        ]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_column_of_the_parent_alone_differs_in_most_values() {
        let mut facts = report_with_unknown_members();
        facts.extend(note(&[
            ("StockholdersEquity", ["300", "300", "250"]),
            ("ProfitLoss", ["50", "50", "40"]),
            ("Liabilities", ["1000", "600", "150"]),
            ("Goodwill", ["90", "0", "30"]),
            ("Cash", ["80", "10", "20"]),
        ]));

        let expected_result = values(&[
            ("StockholdersEquity", "300"),
            ("ProfitLoss", "50"),
            ("Liabilities", "1000"),
            ("Goodwill", "90"),
            ("Cash", "80"),
        ]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_values_of_the_member_when_one_value_differs_and_two_agree() {
        let mut facts = report_with_unknown_members();
        facts.extend(note(&[
            ("Goodwill", ["50", "50", "40"]),
            ("Liabilities", ["300", "300", "200"]),
            ("Cash", ["-8", "8", "7"]),
        ]));

        let expected_result = values(&[
            ("Assets", "500"),
            ("Goodwill", "50"),
            ("Liabilities", "300"),
            ("Cash", "-8"),
        ]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_cover_names_no_other_registrant() {
        let mut facts = combined_report();
        facts.extend(note(&[
            ("Goodwill", ["50", "50", "40"]),
            ("Liabilities", ["300", "300", "200"]),
        ]));

        let expected_result = values(&[("Goodwill", "50"), ("Liabilities", "300")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_values_name_another_registrant() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_CIK, "Sub", OTHER_CIK));
        facts.push(amount("Assets", "Fund", "100"));
        facts.extend(note(&[
            ("Goodwill", ["40", "50", "40"]),
            ("Liabilities", ["200", "300", "200"]),
        ]));

        let expected_result = values(&[("Goodwill", "40"), ("Liabilities", "200")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_equal_values_are_zero() {
        let mut facts = report_with_unknown_members();
        facts.extend(note(&[
            ("Goodwill", ["0", "0", "40"]),
            ("Liabilities", ["0", "0", "200"]),
        ]));

        let expected_result = values(&[("Goodwill", "0"), ("Liabilities", "0")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_two_members_share_each_value() {
        let mut facts = report_with_unknown_members();
        facts.extend(note(&[
            ("Goodwill", ["50", "50", "50"]),
            ("Liabilities", ["300", "300", "300"]),
        ]));

        let expected_result = values(&[("Goodwill", "50"), ("Liabilities", "300")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_equal_values_stand_under_one_member() {
        let mut facts = report_with_unknown_members();
        for (name, value) in [("Goodwill", "50"), ("Liabilities", "300")] {
            facts.push(amount(name, "", value));
            facts.push(amount(name, "Parent", value));
        }

        let expected_result = values(&[("Goodwill", "50"), ("Liabilities", "300")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_only_a_second_copy_equals_the_value() {
        let mut facts = report_with_unknown_members();
        let mut copies = note(&[
            ("Goodwill", ["50", "50", "40"]),
            ("Liabilities", ["300", "300", "200"]),
        ]);
        for copy in &mut copies {
            copy.copy_rank = 1;
        }
        facts.extend(copies);

        let expected_result = values(&[("Goodwill", "50"), ("Liabilities", "300")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_cover_gives_no_name_without_dimensions() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_NAME, "Parent", "Cinemark Holdings, Inc."));

        let expected_result = values(&[]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_change_nothing_when_the_names_differ_only_in_case_and_punctuation() {
        let mut facts = combined_report();
        facts.push(cover(REGISTRANT_NAME, "", "Cinemark Holdings, Inc."));
        facts.push(cover(REGISTRANT_NAME, "Parent", "CINEMARK HOLDINGS INC"));

        let expected_result = values(&[]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_values_of_the_other_member_when_the_cover_writes_a_cik_without_leading_zeros()
     {
        let facts = [
            cover(REGISTRANT_CIK, "", "320193"),
            amount("Assets", "Parent", "500"),
            amount("Assets", "Sub", "400"),
            cover(REGISTRANT_CIK, "Sub", "2"),
        ];

        let expected_result = values(&[("Assets", "500")]);

        let result = numbers(&FilerFacts::new(&facts, &apple(), &us_gaap_registry()));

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
