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
