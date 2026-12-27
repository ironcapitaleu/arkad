//! # Member Total
//!
//! Provides [`member_totals`], which adds the members of a line that a filing reports only by member. The caller must
//! prove that the members are the whole line.

use std::collections::{BTreeMap, BTreeSet};

use bigdecimal::BigDecimal;

use super::concept::ConceptName;
use super::dedup::Copies;
use super::fact::{AsIsFact, Decimals, FactValue};
use super::filed_sum::{PeriodKey, Reported};
use super::period::Period;

/// The members of one concept on one axis.
#[derive(Debug, Default)]
pub(super) struct MemberTotal<'a> {
    /// The facts of the members. The least precise one comes first.
    facts: Vec<&'a AsIsFact>,
    value: BigDecimal,
}

impl<'a> MemberTotal<'a> {
    fn add(&mut self, fact: &'a AsIsFact, value: &BigDecimal) {
        self.value += value;
        let place = self
            .facts
            .partition_point(|present| places(present) <= places(fact));
        self.facts.insert(place, fact);
    }

    /// Returns the total as a value, or `None` if it has no member.
    pub(super) fn reported(&'a self) -> Option<Reported<'a>> {
        let (fact, more) = self.facts.split_first()?;
        Some(Reported {
            fact,
            more,
            value: &self.value,
        })
    }
}

/// Returns the places of a fact, or `i32::MAX` if it is exact or states no precision.
const fn places(fact: &AsIsFact) -> i32 {
    match fact.decimals {
        Some(Decimals::Finite(places)) => places,
        Some(Decimals::Infinite) | None => i32::MAX,
    }
}

/// The totals of one axis by concept.
pub(super) type TotalsOfAxis<'a> = BTreeMap<&'a ConceptName, MemberTotal<'a>>;

/// Returns the total of the members of each concept, per duration and axis.
///
/// Only a fact with exactly one dimension is a member here. A concept with a conflict on an axis has no total there.
pub(super) fn member_totals<'a>(
    copies: &Copies<'a>,
) -> BTreeMap<PeriodKey, BTreeMap<&'a str, TotalsOfAxis<'a>>> {
    let conflicts: BTreeSet<(PeriodKey, &str, &ConceptName)> = copies
        .conflicts
        .iter()
        .filter_map(|ranks| place_of(ranks[0]))
        .collect();
    let mut totals: BTreeMap<PeriodKey, BTreeMap<&str, TotalsOfAxis<'_>>> = BTreeMap::new();
    for fact in copies.facts.iter().copied() {
        if let (Some(place), FactValue::Numeric(value)) = (place_of(fact), &fact.value)
            && !conflicts.contains(&place)
        {
            let (key, axis, concept) = place;
            totals
                .entry(key)
                .or_default()
                .entry(axis)
                .or_default()
                .entry(concept)
                .or_default()
                .add(fact, value);
        }
    }
    totals
}

/// Returns the period, the axis, and the concept of a member, or `None` if `fact` has not exactly one dimension, has no
/// unit, or is an instant.
fn place_of(fact: &AsIsFact) -> Option<(PeriodKey, &str, &ConceptName)> {
    let mut dimensions = fact.context.dimensions.iter();
    let (axis, _) = dimensions.next()?;
    if dimensions.next().is_some() || !matches!(fact.context.period, Period::Duration(_)) {
        return None;
    }
    Some((PeriodKey::whole_of(fact)?, axis, &fact.concept))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::dedup::more_precise;
    use crate::core::fact::Dimensions;
    use crate::tests::fixtures::sample_fact::{date, fact, source};

    /// Returns a purchase in USD with the places `places` and the dimensions `pairs`.
    fn member(value: &str, places: i32, pairs: &[(&str, &str)]) -> AsIsFact {
        let filing = source("0001193125-26-083899", date(2026, 3, 2));
        let mut line = fact(&filing, "PaymentsToAcquireRealEstate", value);
        line.decimals = Some(Decimals::Finite(places));
        line.context.dimensions = Dimensions::new(pairs.iter().copied())
            .expect("Given hardcoded pairs with distinct axes, the creation should always succeed");
        line
    }

    /// Returns the value and the places of the first fact of each total.
    fn totals_of(facts: &[AsIsFact]) -> Vec<(BigDecimal, Option<Decimals>)> {
        member_totals(&more_precise(facts))
            .values()
            .flat_map(BTreeMap::values)
            .flat_map(BTreeMap::values)
            .filter_map(MemberTotal::reported)
            .map(|total| (total.value.clone(), total.fact.decimals))
            .collect()
    }

    #[test]
    fn should_put_the_least_precise_member_first_when_the_members_differ_in_precision() {
        let facts = [
            member("50000", -3, &[("LegalEntity", "Parent")]),
            member("2000000", -6, &[("LegalEntity", "Venture")]),
        ];

        let expected_result = vec![(BigDecimal::from(2_050_000), Some(Decimals::Finite(-6)))];

        let result = totals_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_total_when_the_fact_has_two_dimensions() {
        let pairs = [("LegalEntity", "Parent"), ("Segment", "Mining")];
        let facts = [member("70000000", -6, &pairs)];

        let expected_result: Vec<(BigDecimal, Option<Decimals>)> = Vec::new();

        let result = totals_of(&facts);

        assert_eq!(result, expected_result);
    }
}
