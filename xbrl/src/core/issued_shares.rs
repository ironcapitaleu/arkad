//! # Issued Shares
//!
//! Provides [`ISSUED_LESS_TREASURY`], the rule that corrects the share total of a filing whose
//! component of common stock counts the issued shares.
//! [`add_share_totals`](super::share_total::add_share_totals) applies it.
//!
//! Some companies report `CommonStockSharesOutstanding` on the component of common stock in the
//! statement of equity, but give the number of issued shares there. The shares that the company
//! holds itself, its treasury shares, stand on a component of their own. The shares outstanding are
//! then the issued shares less the treasury shares.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use bigdecimal::BigDecimal;
use bigdecimal::num_bigint::Sign;

use super::candidate::{Candidate, CandidateValue};
use super::check_tolerance::exceeds_basis_points;
use super::confidence::Confidence;
use super::elements::{AverageSharesConcept, CanonicalElementKind, ShareCountConcept};
use super::fact::{Decimals, FactKey};
use super::filing::EntityId;
use super::period::Period;
use super::rule::RuleId;
use super::share_place::COMPONENT;

/// The rule ID of a total from the issued shares less the treasury shares.
pub const ISSUED_LESS_TREASURY: &str = "core/share-total/issued-less-treasury@1";

/// How far a component can lie from the issued shares and still count them: 0.5%, in basis points.
const ISSUED_TOLERANCE_BASIS_POINTS: u32 = 50;

/// The concepts of the treasury shares, in priority order.
const TREASURY_CONCEPTS: [ShareCountConcept; 2] = [
    ShareCountConcept::CommonTreasurySharesHeld,
    ShareCountConcept::TreasurySharesHeld,
];

/// Subtracts the treasury shares from each total of an entity whose component of common stock
/// counts the issued shares.
///
/// `totals` holds the total of each date from the component of common stock, also for a date with a
/// plain value. `plain` holds the candidates of the filing, of which only those without
/// dimensions count, and `places` its share counts per component of equity.
///
/// The whole filing decides whether the component counts the issued shares, because the statement
/// of equity repeats earlier dates without an issued count. Only dates with treasury shares count:
///
/// 1. If any date has a plain value of the shares outstanding, the latest such date decides. The
///    component counts the issued shares if the subtraction closes more than half of its gap to the
///    plain value.
/// 2. Else the latest date with an issued count decides. The component must lie within 0.5% of it.
///    The latest weighted average shares of the filing must also lie closer to the component after
///    the subtraction. If the filing gives no average above zero, the issued count alone decides.
///
/// A corrected total has the rule [`ISSUED_LESS_TREASURY`] and the confidence
/// [`Confidence::Derived`]. A date without treasury shares, or with at least as many treasury shares
/// as issued shares, gives no total. A blocked total stays as it is.
pub(super) fn subtract_treasury(
    totals: Vec<Candidate>,
    plain: &[Candidate],
    places: &[Candidate],
) -> Vec<Candidate> {
    let treasury = treasury_counts(plain, places);
    let issued: BTreeSet<EntityId> = totals
        .iter()
        .map(|total| &total.entity)
        .filter(|entity| counts_issued_shares(entity, &totals, plain, &treasury))
        .cloned()
        .collect();
    totals
        .into_iter()
        .filter_map(|total| {
            if issued.contains(&total.entity) {
                shares_outstanding(total, &treasury)
            } else {
                Some(total)
            }
        })
        .collect()
}

/// The entity and date of one count.
type CountKey = (EntityId, Period);

/// The treasury shares of one date, as a positive number.
#[derive(Debug, Clone)]
struct TreasuryCount {
    value: BigDecimal,
    decimals: Option<Decimals>,
    inputs: Vec<FactKey>,
}

/// Whether the component of common stock of `entity` counts the issued shares, by the rules of
/// [`subtract_treasury`].
fn counts_issued_shares(
    entity: &EntityId,
    totals: &[Candidate],
    plain: &[Candidate],
    treasury: &BTreeMap<CountKey, TreasuryCount>,
) -> bool {
    let mut counts: Vec<(Period, &BigDecimal, &BigDecimal)> = totals
        .iter()
        .filter(|total| total.entity == *entity)
        .filter_map(|total| {
            let held = &treasury.get(&key_of(total))?.value;
            let count = reported(total)?;
            (is_positive(count) && is_positive(held)).then_some((total.period, count, held))
        })
        .collect();
    counts.sort_by_key(|(period, ..)| Reverse(period.end()));
    let latest_with = |element: CanonicalElementKind| {
        counts.iter().find_map(|(period, count, held)| {
            let reference = without_dimensions(plain, element)
                .filter(|candidate| candidate.entity == *entity && candidate.period == *period)
                .find_map(reported)
                .filter(|value| is_positive(value))?;
            Some((*count, *held, reference))
        })
    };

    if let Some((count, held, outstanding)) =
        latest_with(ShareCountConcept::SharesOutstanding.element())
    {
        return closes_most_of_the_gap(count, held, outstanding);
    }
    let Some((count, held, issued)) = latest_with(ShareCountConcept::CommonSharesIssued.element())
    else {
        return false;
    };
    !exceeds_basis_points(&(count - issued), issued, ISSUED_TOLERANCE_BASIS_POINTS)
        && latest_average(entity, plain)
            .is_none_or(|average| fits_better_without(count, held, average))
}

/// Whether the subtraction of `held` closes more than half of the gap between `count` and
/// `reference`.
///
/// If the subtraction closes only a small part of the gap, the gap has another cause, such as
/// rounding.
fn closes_most_of_the_gap(count: &BigDecimal, held: &BigDecimal, reference: &BigDecimal) -> bool {
    (count - held - reference).abs() * BigDecimal::from(2) < (count - reference).abs()
}

/// Whether `count` lies closer to `reference` after the subtraction of `held` than before.
///
/// The average shares cover a whole period, so a correct count can lie far from them. A limit as in
/// [`closes_most_of_the_gap`] rejects correct subtractions.
fn fits_better_without(count: &BigDecimal, held: &BigDecimal, reference: &BigDecimal) -> bool {
    (count - held - reference).abs() < (count - reference).abs()
}

/// Returns the basic weighted average shares above zero of the shortest period with the latest end.
fn latest_average<'a>(entity: &EntityId, plain: &'a [Candidate]) -> Option<&'a BigDecimal> {
    let element = AverageSharesConcept::WeightedAverageSharesBasic.element();
    without_dimensions(plain, element)
        .filter(|candidate| candidate.entity == *entity)
        .filter_map(|candidate| Some((candidate.period, reported(candidate)?)))
        .filter(|(_, average)| is_positive(average))
        .max_by_key(|(period, _)| (period.end(), Reverse(period.quarters())))
        .map(|(_, average)| average)
}

/// Returns the total less the treasury shares of its date, or `None` if the filing gives no usable
/// treasury shares for the date.
fn shares_outstanding(
    total: Candidate,
    treasury: &BTreeMap<CountKey, TreasuryCount>,
) -> Option<Candidate> {
    let CandidateValue::Reported {
        value, decimals, ..
    } = &total.value
    else {
        return Some(total);
    };
    let held = treasury.get(&key_of(&total))?;
    let outstanding = value - &held.value;
    if !is_positive(&outstanding) {
        return None;
    }
    let decimals = decimals
        .zip(held.decimals)
        .map(|(count, held)| count.min(held));
    let mut inputs = [total.inputs.as_slice(), held.inputs.as_slice()].concat();
    inputs.sort();
    Some(Candidate {
        value: CandidateValue::Reported {
            value: outstanding,
            decimals,
            confidence: Confidence::Derived,
        },
        rule: RuleId::from_str(ISSUED_LESS_TREASURY).expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        ),
        inputs,
        ..total
    })
}

/// Returns the treasury shares of each entity and date.
///
/// The count on a component of equity wins, because the statement of equity gives it for the same
/// dates as the common stock. If two components disagree, or if none has a count, the count without
/// dimensions counts.
fn treasury_counts(plain: &[Candidate], places: &[Candidate]) -> BTreeMap<CountKey, TreasuryCount> {
    let mut components: BTreeMap<CountKey, Vec<TreasuryCount>> = BTreeMap::new();
    let on_component = places
        .iter()
        .filter(|place| place.rule.as_str() == COMPONENT);
    for (key, count) in on_component.filter_map(treasury_count) {
        components.entry(key).or_default().push(count);
    }
    let mut counts: BTreeMap<CountKey, TreasuryCount> = components
        .into_iter()
        .filter(|(_, group)| group.iter().all(|count| count.value == group[0].value))
        .filter_map(|(key, group)| Some((key, group.into_iter().next()?)))
        .collect();
    for concept in TREASURY_CONCEPTS {
        let of_concept = without_dimensions(plain, concept.element());
        for (key, count) in of_concept.filter_map(treasury_count) {
            counts.entry(key).or_insert(count);
        }
    }
    counts
}

/// Returns the key and the count of `candidate` if it reports treasury shares.
///
/// Some companies file the count with a minus sign, so the count takes the absolute value.
fn treasury_count(candidate: &Candidate) -> Option<(CountKey, TreasuryCount)> {
    let is_treasury = TREASURY_CONCEPTS
        .iter()
        .any(|concept| candidate.concept == concept.element());
    let CandidateValue::Reported {
        value, decimals, ..
    } = &candidate.value
    else {
        return None;
    };
    is_treasury.then(|| {
        let count = TreasuryCount {
            value: value.abs(),
            decimals: *decimals,
            inputs: candidate.inputs.clone(),
        };
        (key_of(candidate), count)
    })
}

/// Returns the candidates of `element` that have no dimension.
fn without_dimensions(
    candidates: &[Candidate],
    element: CanonicalElementKind,
) -> impl Iterator<Item = &Candidate> {
    candidates
        .iter()
        .filter(move |candidate| candidate.concept == element && candidate.dimensions.is_empty())
}

/// Returns the entity and date of `candidate`.
fn key_of(candidate: &Candidate) -> CountKey {
    (candidate.entity.clone(), candidate.period)
}

/// Returns the value of `candidate`, or `None` if a conflict blocks it.
const fn reported(candidate: &Candidate) -> Option<&BigDecimal> {
    match &candidate.value {
        CandidateValue::Reported { value, .. } => Some(value),
        CandidateValue::Blocked => None,
    }
}

/// Whether `value` is above zero.
fn is_positive(value: &BigDecimal) -> bool {
    value.sign() == Sign::Plus
}

#[cfg(test)]
mod tests {
    use jiff::civil::Date;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::dedup::more_precise;
    use crate::core::fact::{AsIsFact, Dimensions, FactValue};
    use crate::core::period::Duration;
    use crate::core::share_total::{COMMON_STOCK, add_share_totals};
    use crate::core::taxonomy::registry::{Plugin, Registry};
    use crate::core::unit::Unit;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const ALIAS: &str = "us-gaap/alias/shares-outstanding@1";
    const OUTSTANDING: &str = "CommonStockSharesOutstanding";
    const ISSUED: &str = "CommonStockSharesIssued";
    const TREASURY: &str = "TreasuryStockCommonShares";
    const COMMON: &str = "CommonStock";
    const TREASURY_COMPONENT: &str = "TreasuryStockCommon";

    fn year_end(year: i16) -> Date {
        date(year, 12, 31)
    }

    /// Returns `concept` = `millions` of shares at the end of `year`, on the equity component
    /// `component`, or without dimensions if `component` is empty.
    fn shares(concept: &str, component: &str, year: i16, millions: i64) -> AsIsFact {
        let filing = source("0000798354-26-000009", date(2026, 2, 19));
        let mut shares = fact(&filing, concept, &(millions * 1_000_000).to_string());
        shares.unit = Some(
            Unit::from_str("shares")
                .expect("Given a hardcoded unit with one measure, the parse should always succeed"),
        );
        shares.context.period = Period::Instant {
            end: year_end(year),
        };
        if !component.is_empty() {
            shares.context.dimensions = Dimensions::new([("EquityComponents", component)])
                .expect("Given one hardcoded pair, the creation should always succeed");
        }
        shares
    }

    /// Returns the basic weighted average shares of `year`, in millions.
    fn average(year: i16, millions: i64) -> AsIsFact {
        let concept = "WeightedAverageNumberOfSharesOutstandingBasic";
        let mut average = shares(concept, "", year, millions);
        average.context.period = Period::Duration(
            Duration::from_dates(date(year, 1, 1), year_end(year))
                .expect("Given a start before the end, the creation should always succeed"),
        );
        average
    }

    /// Returns the basic weighted average shares of the last three months of `year`, in millions.
    fn quarter_average(year: i16, millions: i64) -> AsIsFact {
        let mut average = average(year, millions);
        average.context.period = Period::Duration(
            Duration::from_dates(date(year, 10, 1), year_end(year))
                .expect("Given a start before the end, the creation should always succeed"),
        );
        average
    }

    /// Returns the totals of the shares outstanding that the filing of `facts` gives.
    fn total_candidates(facts: &[AsIsFact]) -> Vec<Candidate> {
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::Taxonomy(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start")
            .with_share_class_axes(&us_gaap)
            .expect("Given the axes of the one plug-in, the registry should always take them");
        let copies = more_precise(facts);
        let resolved = resolve_aliases(&copies, &registry);
        let totaled = add_share_totals(resolved, &copies, &registry);
        without_dimensions(
            &totaled.candidates,
            ShareCountConcept::SharesOutstanding.element(),
        )
        .cloned()
        .collect()
    }

    /// Returns the year, the rule, and the value in millions of each total, sorted. A blocked
    /// total has no value.
    fn totals(facts: &[AsIsFact]) -> Vec<(i16, String, Option<BigDecimal>)> {
        let mut totals: Vec<_> = total_candidates(facts)
            .iter()
            .map(|total| {
                let millions = reported(total).map(|value| value / BigDecimal::from(1_000_000));
                let year = total.period.end().year();
                (year, total.rule.as_str().to_owned(), millions)
            })
            .collect();
        totals.sort();
        totals
    }

    fn row(year: i16, rule: &str, millions: i64) -> (i16, String, Option<BigDecimal>) {
        (year, rule.to_owned(), Some(BigDecimal::from(millions)))
    }

    /// Returns the counts of the 10-K of Fiserv for 2025: the component of common stock counts the
    /// issued shares.
    fn fiserv() -> Vec<AsIsFact> {
        vec![
            shares(OUTSTANDING, COMMON, 2025, 784),
            shares(ISSUED, "", 2025, 784),
            shares(TREASURY, TREASURY_COMPONENT, 2025, 250),
            average(2025, 547),
        ]
    }

    #[test]
    fn should_subtract_the_treasury_shares_when_the_common_stock_counts_the_issued_shares() {
        let facts = fiserv();

        let expected_result = vec![row(2025, ISSUED_LESS_TREASURY, 534)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_subtract_the_treasury_shares_when_an_earlier_date_has_no_issued_count() {
        let mut facts = fiserv();
        facts.push(shares(OUTSTANDING, COMMON, 2022, 784));
        facts.push(shares(TREASURY, TREASURY_COMPONENT, 2022, 154));

        let expected_result = vec![
            row(2022, ISSUED_LESS_TREASURY, 630),
            row(2025, ISSUED_LESS_TREASURY, 534),
        ];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_common_stock_when_the_average_shares_support_it() {
        // The values of PBF Energy: its issued count already leaves out the treasury shares.
        let facts = vec![
            shares(OUTSTANDING, COMMON, 2025, 117),
            shares(ISSUED, "", 2025, 117),
            shares(TREASURY, TREASURY_COMPONENT, 2025, 32),
            average(2025, 114),
        ];

        let expected_result = vec![row(2025, COMMON_STOCK, 117)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_common_stock_when_the_plain_value_equals_the_issued_shares() {
        let facts = vec![
            shares(OUTSTANDING, "", 2025, 784),
            shares(ISSUED, "", 2025, 784),
            shares(OUTSTANDING, COMMON, 2025, 784),
            shares(TREASURY, TREASURY_COMPONENT, 2025, 250),
            shares(OUTSTANDING, COMMON, 2022, 784),
            shares(TREASURY, TREASURY_COMPONENT, 2022, 154),
        ];

        let expected_result = vec![row(2022, COMMON_STOCK, 784), row(2025, ALIAS, 784)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_let_the_latest_date_decide_when_two_dates_have_an_issued_count() {
        let facts = vec![
            shares(OUTSTANDING, COMMON, 2025, 534),
            shares(ISSUED, "", 2025, 784),
            shares(TREASURY, TREASURY_COMPONENT, 2025, 250),
            shares(OUTSTANDING, COMMON, 2022, 784),
            shares(ISSUED, "", 2022, 784),
            shares(TREASURY, TREASURY_COMPONENT, 2022, 154),
        ];

        let expected_result = vec![row(2022, COMMON_STOCK, 784), row(2025, COMMON_STOCK, 534)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_common_stock_when_it_lies_just_outside_the_tolerance() {
        let facts = vec![
            // 4M of 784M is 0.51%.
            shares(OUTSTANDING, COMMON, 2025, 780),
            shares(ISSUED, "", 2025, 784),
            shares(TREASURY, TREASURY_COMPONENT, 2025, 250),
        ];

        let expected_result = vec![row(2025, COMMON_STOCK, 780)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_subtract_the_treasury_shares_when_the_filing_does_not_name_their_kind() {
        let facts = vec![
            shares(OUTSTANDING, COMMON, 2025, 784),
            shares(ISSUED, "", 2025, 784),
            shares("TreasuryStockShares", "", 2025, 250),
        ];

        let expected_result = vec![row(2025, ISSUED_LESS_TREASURY, 534)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_earlier_average_when_the_latest_average_is_zero() {
        let facts = vec![
            shares(OUTSTANDING, COMMON, 2025, 117),
            shares(ISSUED, "", 2025, 117),
            shares(TREASURY, TREASURY_COMPONENT, 2025, 32),
            average(2025, 0),
            average(2024, 114),
        ];

        let expected_result = vec![row(2025, COMMON_STOCK, 117)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_common_stock_when_the_subtraction_closes_half_of_the_gap_to_the_plain_value()
    {
        let facts = vec![
            shares(OUTSTANDING, "", 2025, 593),
            shares(OUTSTANDING, COMMON, 2025, 595),
            shares(TREASURY, TREASURY_COMPONENT, 2025, 3),
            shares(OUTSTANDING, COMMON, 2023, 610),
        ];

        let expected_result = vec![row(2023, COMMON_STOCK, 610), row(2025, ALIAS, 593)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_subtract_the_treasury_shares_when_the_common_stock_lies_within_the_tolerance() {
        let facts = vec![
            // 2M of 784M is 0.26%.
            shares(OUTSTANDING, COMMON, 2025, 782),
            shares(ISSUED, "", 2025, 784),
            shares(TREASURY, TREASURY_COMPONENT, 2025, 250),
        ];

        let expected_result = vec![row(2025, ISSUED_LESS_TREASURY, 532)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_average_of_the_quarter_when_two_averages_have_the_same_end() {
        let facts = vec![
            shares(OUTSTANDING, COMMON, 2025, 784),
            shares(ISSUED, "", 2025, 784),
            shares(TREASURY, TREASURY_COMPONENT, 2025, 100),
            average(2025, 740),
            quarter_average(2025, 690),
        ];

        let expected_result = vec![row(2025, ISSUED_LESS_TREASURY, 684)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_subtract_the_treasury_shares_when_the_subtraction_closes_most_of_the_gap() {
        // The subtraction closes 7M of the gap of 10M.
        let facts = vec![
            shares(OUTSTANDING, "", 2025, 593),
            shares(OUTSTANDING, COMMON, 2025, 603),
            shares(TREASURY, TREASURY_COMPONENT, 2025, 7),
            shares(OUTSTANDING, COMMON, 2023, 620),
            shares(TREASURY, TREASURY_COMPONENT, 2023, 5),
        ];

        let expected_result = vec![row(2023, ISSUED_LESS_TREASURY, 615), row(2025, ALIAS, 593)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_subtract_the_treasury_shares_when_the_count_lies_a_little_closer_to_the_average() {
        // The values of Associated Banc-Corp: the subtraction closes a third of the gap.
        let facts = vec![
            shares(OUTSTANDING, COMMON, 2025, 167),
            shares(ISSUED, "", 2025, 167),
            shares(TREASURY, TREASURY_COMPONENT, 2025, 15),
            average(2025, 158),
        ];

        let expected_result = vec![row(2025, ISSUED_LESS_TREASURY, 152)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_compare_with_the_latest_average_when_the_filing_reports_two_years() {
        let mut facts = fiserv();
        facts.push(average(2010, 784));

        let expected_result = vec![row(2025, ISSUED_LESS_TREASURY, 534)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_subtract_the_treasury_shares_when_the_filing_reports_no_average() {
        let mut facts = fiserv();
        facts.pop();

        let expected_result = vec![row(2025, ISSUED_LESS_TREASURY, 534)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_subtract_the_treasury_shares_when_a_plain_value_of_another_date_shows_the_basis() {
        // The values of Union Pacific: a plain value for the balance sheet date only.
        let facts = vec![
            shares(OUTSTANDING, "", 2025, 593),
            shares(OUTSTANDING, COMMON, 2025, 1113),
            shares(TREASURY, TREASURY_COMPONENT, 2025, 520),
            shares(OUTSTANDING, COMMON, 2023, 1113),
            shares(TREASURY, TREASURY_COMPONENT, 2023, 503),
        ];

        let expected_result = vec![row(2023, ISSUED_LESS_TREASURY, 610), row(2025, ALIAS, 593)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_common_stock_when_a_plain_value_of_another_date_equals_it() {
        let facts = vec![
            shares(OUTSTANDING, "", 2025, 593),
            shares(OUTSTANDING, COMMON, 2025, 593),
            shares(TREASURY, TREASURY_COMPONENT, 2025, 520),
            shares(OUTSTANDING, COMMON, 2023, 610),
            shares(TREASURY, TREASURY_COMPONENT, 2023, 503),
        ];

        let expected_result = vec![row(2023, COMMON_STOCK, 610), row(2025, ALIAS, 593)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_common_stock_when_it_differs_from_the_issued_shares() {
        let facts = vec![
            shares(OUTSTANDING, COMMON, 2025, 534),
            shares(ISSUED, "", 2025, 784),
            shares(TREASURY, TREASURY_COMPONENT, 2025, 250),
        ];

        let expected_result = vec![row(2025, COMMON_STOCK, 534)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_total_when_a_date_of_issued_shares_has_no_treasury_shares() {
        let mut facts = fiserv();
        facts.push(shares(OUTSTANDING, COMMON, 2022, 784));

        let expected_result = vec![row(2025, ISSUED_LESS_TREASURY, 534)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_total_when_the_treasury_shares_equal_the_issued_shares() {
        let mut facts = fiserv();
        facts.push(shares(OUTSTANDING, COMMON, 2022, 784));
        facts.push(shares(TREASURY, TREASURY_COMPONENT, 2022, 784));

        let expected_result = vec![row(2025, ISSUED_LESS_TREASURY, 534)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_subtract_the_plain_treasury_shares_when_two_components_disagree() {
        let mut facts = fiserv();
        facts.push(shares(TREASURY, COMMON, 2025, 1));
        facts.push(shares(TREASURY, "", 2025, 251));

        let expected_result = vec![row(2025, ISSUED_LESS_TREASURY, 533)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_subtract_the_treasury_shares_when_the_filing_reports_them_as_negative() {
        let facts = vec![
            shares(OUTSTANDING, COMMON, 2025, 784),
            shares(ISSUED, "", 2025, 784),
            shares(TREASURY, "", 2025, -250),
        ];

        let expected_result = vec![row(2025, ISSUED_LESS_TREASURY, 534)];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_blocked_total_when_the_common_stock_of_a_date_has_a_conflict() {
        let mut facts = fiserv();
        let first = shares(OUTSTANDING, COMMON, 2022, 784);
        let mut second = first.clone();
        second.value = FactValue::Numeric(BigDecimal::from(700_000_000));
        second.copy_rank = 1;
        facts.extend([first, second]);

        let expected_result = vec![
            (2022, COMMON_STOCK.to_owned(), None),
            row(2025, ISSUED_LESS_TREASURY, 534),
        ];

        let result = totals(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_both_counts_in_the_inputs_when_the_treasury_shares_are_subtracted() {
        let facts = fiserv();

        let expected_result = vec![facts[0].key(), facts[2].key()];

        let result: Vec<FactKey> = total_candidates(&facts)
            .into_iter()
            .flat_map(|total| total.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_lower_precision_when_the_treasury_shares_are_less_precise() {
        let mut facts = fiserv();
        facts[0].decimals = Some(Decimals::Infinite);
        facts[2].decimals = Some(Decimals::Finite(-5));

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(534_000_000),
            decimals: Some(Decimals::Finite(-5)),
            confidence: Confidence::Derived,
        }];

        let result: Vec<CandidateValue> = total_candidates(&facts)
            .into_iter()
            .map(|total| total.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_parse_the_rule_id_when_the_text_is_issued_less_treasury() {
        let rule = ISSUED_LESS_TREASURY;

        let expected_result = 1;

        let result = RuleId::from_str(rule)
            .expect("Given a hardcoded rule ID, the parse should always succeed")
            .version();

        assert_eq!(result, expected_result);
    }
}
