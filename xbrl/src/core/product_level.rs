//! # Product Level
//!
//! Provides [`mark_product_levels`], which marks each product value of a filing as a total or a
//! part, its read types [`ProductMark`] and [`ProductLevel`], and [`product_total_findings`], which
//! gives a [`Finding::ProductTotal`] for each total.
//!
//! A filing can tag a total and its parts on one product axis, such as `Product` next to `IPhone`
//! and `Mac`. A list of all members then counts an amount twice. The rule finds the totals by their
//! values: a member is a total if its value equals the sum of a set of other members of its group.
//! The axis kind comes from
//! [`SegmentAxes::segment_axes`](super::taxonomy::segment::SegmentAxes::segment_axes) of the
//! plug-in that resolved each candidate, so this module names no axis and no member of a taxonomy.

use std::collections::BTreeMap;
use std::str::FromStr;

use bigdecimal::num_bigint::Sign;
use bigdecimal::{BigDecimal, Zero};
use jiff::civil::Date;

use super::candidate::{Candidate, CandidateValue};
use super::check_tolerance::BASIS_POINTS_DIVISOR;
use super::elements::CanonicalElementKind;
use super::fact::Dimensions;
use super::filing::{EntityId, FilingId};
use super::finding::Finding;
use super::rule::RuleId;
use super::segment::kind_of;
use super::taxonomy::registry::Registry;
use super::taxonomy::segment::SegmentAxisKind;
use super::unit::Unit;

/// The allowance of the sum check, in basis points of the absolute value of the total: 0.5%.
///
/// A value rounded to millions lies at most 0.5 million from the exact value, which is 0.5% of a
/// revenue of 100 million.
const TOTAL_ALLOWANCE_BASIS_POINTS: u32 = 50;

/// The most members a group can hold for the sum check. A group of `n` members has `2^n` sets.
const MAX_MEMBERS: usize = 16;

/// Whether a product value holds the values of other members of its group, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProductLevel {
    /// The value equals the sum of a set of at least two other members of its group.
    Total,
    /// No set of other members of its group sums to the value.
    Part,
}

/// The level of one product candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductMark {
    /// The candidate with one member on an axis of kind [`SegmentAxisKind::Product`].
    pub candidate: Candidate,
    /// Whether the value is a total or a part.
    pub level: ProductLevel,
}

impl ProductMark {
    /// Returns the rule ID of the mark: `core/segment/product-level@1`.
    ///
    /// # Panics
    ///
    /// Panics if the hardcoded rule ID breaks the form of [`RuleId`], which a unit test rules out.
    #[must_use]
    pub fn rule(&self) -> RuleId {
        RuleId::from_str("core/segment/product-level@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        )
    }
}

/// Marks each reported product candidate of `candidates` as a [`ProductLevel::Total`] or a
/// [`ProductLevel::Part`].
///
/// A product candidate has exactly one member on an axis of kind [`SegmentAxisKind::Product`],
/// and each other pair on a segment axis of its plug-in. A group is one filing, entity, standard
/// concept, period, unit, and set of other pairs, such as one business segment. In a group, a
/// member is a total if its value lies within 0.5% of the sum of a set of at least two other
/// members with its sign. A member with the value zero is a part and joins no set.
///
/// A blocked candidate gets no mark and takes part in no sum. A group with more than 16 members
/// gets no mark, because the check tries each set of members.
#[must_use]
pub fn mark_product_levels(candidates: &[Candidate], registry: &Registry<'_>) -> Vec<ProductMark> {
    let mut groups: BTreeMap<GroupKey, Vec<(Candidate, BigDecimal)>> = BTreeMap::new();
    for candidate in candidates {
        let CandidateValue::Reported { value, .. } = &candidate.value else {
            continue;
        };
        let Some(context) = product_context(candidate, registry) else {
            continue;
        };
        let key = GroupKey {
            filing: candidate.source.filing.clone(),
            entity: candidate.entity.clone(),
            concept: candidate.concept,
            period_end: candidate.period.end(),
            quarters: candidate.period.quarters(),
            unit: candidate.unit.clone(),
            context,
        };
        groups
            .entry(key)
            .or_default()
            .push((candidate.clone(), value.clone()));
    }
    groups
        .into_values()
        .filter(|members| members.len() <= MAX_MEMBERS)
        .flat_map(|members| mark_group(&members))
        .collect()
}

/// Returns one [`Finding::ProductTotal`] for each candidate of `candidates` that
/// [`mark_product_levels`] marks as a [`ProductLevel::Total`], in the order of the marks.
#[must_use]
pub fn product_total_findings(candidates: &[Candidate], registry: &Registry<'_>) -> Vec<Finding> {
    mark_product_levels(candidates, registry)
        .into_iter()
        .filter(|mark| mark.level == ProductLevel::Total)
        .map(|mark| Finding::ProductTotal {
            key: mark.candidate.series_key(),
            filing: mark.candidate.source.filing,
        })
        .collect()
}

/// The filing, entity, standard concept, period, unit, and other pairs of one group.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct GroupKey {
    filing: FilingId,
    entity: EntityId,
    concept: CanonicalElementKind,
    period_end: Date,
    quarters: u16,
    unit: Unit,
    context: Dimensions,
}

/// Returns the pairs of `candidate` other than its product pair, or `None` if it is no product
/// candidate.
fn product_context(candidate: &Candidate, registry: &Registry<'_>) -> Option<Dimensions> {
    let plugin = registry.segment_axes(candidate.inputs.first()?.concept.family())?;
    let mut products = 0;
    let mut context = Vec::new();
    for (axis, member) in candidate.dimensions.iter() {
        if kind_of(plugin, axis)? == SegmentAxisKind::Product {
            products += 1;
        } else {
            context.push((axis, member));
        }
    }
    if products == 1 {
        Dimensions::new(context).ok()
    } else {
        None
    }
}

/// Marks each member of one group.
fn mark_group(members: &[(Candidate, BigDecimal)]) -> Vec<ProductMark> {
    let sums = subset_sums(members);
    members
        .iter()
        .enumerate()
        .map(|(index, (candidate, _))| ProductMark {
            candidate: candidate.clone(),
            level: if is_total(index, members, &sums) {
                ProductLevel::Total
            } else {
                ProductLevel::Part
            },
        })
        .collect()
}

/// Returns the sum of each set of `members`, indexed by the bit mask of the set.
fn subset_sums(members: &[(Candidate, BigDecimal)]) -> Vec<BigDecimal> {
    let mut sums = vec![BigDecimal::from(0); 1 << members.len()];
    for mask in 1..sums.len() {
        let lowest = mask.trailing_zeros() as usize;
        sums[mask] = &sums[mask & (mask - 1)] + &members[lowest].1;
    }
    sums
}

/// Returns `true` if a set of at least two other members of `members`, each with the sign of
/// member `index`, sums to its value within the allowance. A member of zero is never a total and
/// joins no set.
fn is_total(index: usize, members: &[(Candidate, BigDecimal)], sums: &[BigDecimal]) -> bool {
    let value = &members[index].1;
    if value.is_zero() {
        return false;
    }
    let negative = value.sign() == Sign::Minus;
    let excluded = members
        .iter()
        .enumerate()
        .filter(|(other, (_, amount))| {
            *other == index || amount.is_zero() || (amount.sign() == Sign::Minus) != negative
        })
        .fold(0_usize, |mask, (other, _)| mask | 1 << other);
    let allowance = value.abs() * BigDecimal::from(TOTAL_ALLOWANCE_BASIS_POINTS)
        / BigDecimal::from(BASIS_POINTS_DIVISOR);
    sums.iter().enumerate().any(|(mask, sum)| {
        mask & excluded == 0 && mask.count_ones() >= 2 && (sum - value).abs() <= allowance
    })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::taxonomy::registry::Plugin;
    use crate::tests::fixtures::sample_fact::{candidate, date, source};
    use crate::us_gaap::UsGaap;

    /// Returns a registry of [`UsGaap`] with its segment axes. The plug-in lives for the whole
    /// test binary, so the registry can borrow it.
    fn us_gaap_registry() -> Registry<'static> {
        let us_gaap: &'static UsGaap = Box::leak(Box::new(UsGaap::new()));
        Registry::with_plugins(vec![Plugin::WithSegmentAxes(us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start")
    }

    /// Runs [`mark_product_levels`] on `candidates` with [`UsGaap`] and its segment axes.
    fn mark_with_us_gaap(candidates: &[Candidate]) -> Vec<ProductMark> {
        mark_product_levels(candidates, &us_gaap_registry())
    }

    /// Returns the revenue candidate `value` with the axis and member pairs `pairs`.
    fn revenue(value: &str, pairs: &[(&str, &str)]) -> Candidate {
        let mut revenue = candidate(&source("0000320193-24-000123", date(2024, 11, 1)), value);
        revenue.dimensions = Dimensions::new(pairs.iter().copied())
            .expect("Given hardcoded axis and member pairs, the creation should always succeed");
        revenue
    }

    /// Returns the revenue candidate `value` of the product `member`.
    fn product(value: &str, member: &str) -> Candidate {
        revenue(value, &[("ProductOrService", member)])
    }

    /// Returns the product member and the level of each mark, sorted by member.
    fn levels(marks: &[ProductMark]) -> Vec<(String, ProductLevel)> {
        let mut levels: Vec<(String, ProductLevel)> = marks
            .iter()
            .filter_map(|mark| {
                mark.candidate
                    .dimensions
                    .iter()
                    .find(|(axis, _)| *axis == "ProductOrService")
                    .map(|(_, member)| (member.to_owned(), mark.level))
            })
            .collect();
        levels.sort();
        levels
    }

    #[test]
    fn should_mark_a_member_as_a_total_when_it_equals_the_sum_of_some_other_members() {
        let candidates = vec![
            product("304", "Product"),
            product("210", "IPhone"),
            product("30", "Mac"),
            product("27", "IPad"),
            product("37", "WearablesHomeandAccessories"),
            product("96", "Service"),
        ];

        let expected_result = vec![
            ("IPad".to_owned(), ProductLevel::Part),
            ("IPhone".to_owned(), ProductLevel::Part),
            ("Mac".to_owned(), ProductLevel::Part),
            ("Product".to_owned(), ProductLevel::Total),
            ("Service".to_owned(), ProductLevel::Part),
            ("WearablesHomeandAccessories".to_owned(), ProductLevel::Part),
        ];

        let result = levels(&mark_with_us_gaap(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_each_total_when_the_filing_reports_one_full_level_of_totals() {
        let candidates = vec![
            product("60", "Product"),
            product("45", "Windows"),
            product("15", "Devices"),
            product("40", "ServiceOther"),
            product("28", "ServerProducts"),
            product("12", "Gaming"),
        ];

        let expected_result = vec![
            ("Devices".to_owned(), ProductLevel::Part),
            ("Gaming".to_owned(), ProductLevel::Part),
            ("Product".to_owned(), ProductLevel::Total),
            ("ServerProducts".to_owned(), ProductLevel::Part),
            ("ServiceOther".to_owned(), ProductLevel::Total),
            ("Windows".to_owned(), ProductLevel::Part),
        ];

        let result = levels(&mark_with_us_gaap(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_each_member_as_a_part_when_no_set_of_other_members_sums_to_it() {
        let candidates = vec![
            product("95", "Advertising"),
            product("5", "ServiceOther"),
            product("2", "Reality"),
        ];

        let expected_result = vec![
            ("Advertising".to_owned(), ProductLevel::Part),
            ("Reality".to_owned(), ProductLevel::Part),
            ("ServiceOther".to_owned(), ProductLevel::Part),
        ];

        let result = levels(&mark_with_us_gaap(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_each_member_as_a_part_when_the_group_has_two_members() {
        let candidates = vec![product("80", "Service"), product("80", "Services")];

        let expected_result = vec![
            ("Service".to_owned(), ProductLevel::Part),
            ("Services".to_owned(), ProductLevel::Part),
        ];

        let result = levels(&mark_with_us_gaap(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_each_member_as_a_part_when_two_equal_members_sit_next_to_a_member_of_zero() {
        let candidates = vec![
            product("80", "Service"),
            product("80", "Services"),
            product("0", "Discontinued"),
        ];

        let expected_result = vec![
            ("Discontinued".to_owned(), ProductLevel::Part),
            ("Service".to_owned(), ProductLevel::Part),
            ("Services".to_owned(), ProductLevel::Part),
        ];

        let result = levels(&mark_with_us_gaap(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_each_member_as_a_part_when_only_a_member_of_the_other_sign_completes_a_sum() {
        let candidates = vec![
            product("10", "Hardware"),
            product("5", "Software"),
            product("4", "Services"),
            product("-5", "Returns"),
        ];

        let expected_result = vec![
            ("Hardware".to_owned(), ProductLevel::Part),
            ("Returns".to_owned(), ProductLevel::Part),
            ("Services".to_owned(), ProductLevel::Part),
            ("Software".to_owned(), ProductLevel::Part),
        ];

        let result = levels(&mark_with_us_gaap(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_a_total_when_the_total_and_its_parts_are_negative() {
        let candidates = vec![
            product("-300", "Product"),
            product("-200", "IPhone"),
            product("-100", "Mac"),
        ];

        let expected_result = vec![
            ("IPhone".to_owned(), ProductLevel::Part),
            ("Mac".to_owned(), ProductLevel::Part),
            ("Product".to_owned(), ProductLevel::Total),
        ];

        let result = levels(&mark_with_us_gaap(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_a_total_when_the_sum_lies_exactly_at_the_allowance() {
        let candidates = vec![
            product("1000", "Product"),
            product("505", "Hardware"),
            product("500", "Software"),
        ];

        let expected_result = vec![
            ("Hardware".to_owned(), ProductLevel::Part),
            ("Product".to_owned(), ProductLevel::Total),
            ("Software".to_owned(), ProductLevel::Part),
        ];

        let result = levels(&mark_with_us_gaap(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_a_total_when_the_sum_lies_within_the_allowance() {
        let candidates = vec![
            product("1000", "Product"),
            product("600", "Hardware"),
            product("404", "Software"),
        ];

        let expected_result = vec![
            ("Hardware".to_owned(), ProductLevel::Part),
            ("Product".to_owned(), ProductLevel::Total),
            ("Software".to_owned(), ProductLevel::Part),
        ];

        let result = levels(&mark_with_us_gaap(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_no_total_when_the_sum_lies_outside_the_allowance() {
        let candidates = vec![
            product("1000", "Product"),
            product("600", "Hardware"),
            product("406", "Software"),
        ];

        let expected_result = vec![
            ("Hardware".to_owned(), ProductLevel::Part),
            ("Product".to_owned(), ProductLevel::Part),
            ("Software".to_owned(), ProductLevel::Part),
        ];

        let result = levels(&mark_with_us_gaap(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_a_member_with_the_value_zero_as_a_part_when_two_members_cancel_out() {
        let candidates = vec![
            product("0", "Hedging"),
            product("5", "Gains"),
            product("-5", "Losses"),
        ];

        let expected_result = vec![
            ("Gains".to_owned(), ProductLevel::Part),
            ("Hedging".to_owned(), ProductLevel::Part),
            ("Losses".to_owned(), ProductLevel::Part),
        ];

        let result = levels(&mark_with_us_gaap(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_compare_the_members_of_one_business_segment_only_when_products_sit_in_segments() {
        let candidates = vec![
            revenue(
                "70",
                &[
                    ("BusinessSegments", "GoogleServices"),
                    ("ProductOrService", "Search"),
                ],
            ),
            revenue(
                "30",
                &[
                    ("BusinessSegments", "GoogleServices"),
                    ("ProductOrService", "YouTube"),
                ],
            ),
            revenue(
                "100",
                &[
                    ("BusinessSegments", "GoogleCloud"),
                    ("ProductOrService", "Cloud"),
                ],
            ),
        ];

        let expected_result = vec![
            ("Cloud".to_owned(), ProductLevel::Part),
            ("Search".to_owned(), ProductLevel::Part),
            ("YouTube".to_owned(), ProductLevel::Part),
        ];

        let result = levels(&mark_with_us_gaap(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_mark_and_no_part_of_a_sum_when_the_candidate_is_blocked() {
        let mut blocked = product("300", "IPhone");
        blocked.value = CandidateValue::Blocked;
        let candidates = vec![
            product("400", "Product"),
            blocked,
            product("100", "Mac"),
            product("50", "IPad"),
        ];

        let expected_result = vec![
            ("IPad".to_owned(), ProductLevel::Part),
            ("Mac".to_owned(), ProductLevel::Part),
            ("Product".to_owned(), ProductLevel::Part),
        ];

        let result = levels(&mark_with_us_gaap(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_mark_when_the_candidate_has_no_product_pair() {
        let candidates = vec![
            revenue("100", &[]),
            revenue("60", &[("BusinessSegments", "Cloud")]),
            revenue("40", &[("Geographical", "US")]),
        ];

        let expected_result: Vec<ProductMark> = Vec::new();

        let result = mark_with_us_gaap(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_mark_when_the_candidate_has_an_axis_that_the_plugin_does_not_name() {
        let candidates = vec![
            revenue(
                "60",
                &[("ProductOrService", "Cloud"), ("LegalEntity", "Subsidiary")],
            ),
            product("40", "Devices"),
        ];

        let expected_result = vec![("Devices".to_owned(), ProductLevel::Part)];

        let result = levels(&mark_with_us_gaap(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_each_member_when_the_group_has_sixteen_members() {
        let candidates: Vec<Candidate> = (0..16)
            .map(|power| product(&3_u64.pow(power).to_string(), &format!("Line{power}")))
            .collect();

        let expected_result = 16;

        let result = mark_with_us_gaap(&candidates).len();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_mark_when_the_group_has_more_than_sixteen_members() {
        let candidates: Vec<Candidate> = (1..=17)
            .map(|number| product(&number.to_string(), &format!("Line{number}")))
            .collect();

        let expected_result: Vec<ProductMark> = Vec::new();

        let result = mark_with_us_gaap(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_one_product_total_finding_for_each_total_when_a_member_sums_others() {
        let candidates = vec![
            product("304", "Product"),
            product("210", "IPhone"),
            product("94", "Mac"),
        ];

        let expected_result = vec![Finding::ProductTotal {
            key: product("304", "Product").series_key(),
            filing: product("304", "Product").source.filing,
        }];

        let result = product_total_findings(&candidates, &us_gaap_registry());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_parse_the_rule_id_for_a_product_mark() {
        let mark = ProductMark {
            candidate: product("10", "Mac"),
            level: ProductLevel::Part,
        };

        let expected_result = "core/segment/product-level@1";

        let result = mark.rule().to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_implement_auto_traits_for_product_mark() {
        fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
        implements_auto_traits::<ProductMark>();
        implements_auto_traits::<ProductLevel>();
    }
}
