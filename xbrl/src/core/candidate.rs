//! # Candidate
//!
//! Provides [`Candidate`], the value that one filing gives for one standard concept, before
//! `core/dedup/newest-filing@1` picks one value across filings.

use bigdecimal::BigDecimal;
use jiff::civil::Date;

use super::confidence::Confidence;
use super::elements::CanonicalElementKind;
use super::fact::{Decimals, Dimensions, FactKey, FilingSource};
use super::filing::EntityId;
use super::period::Period;
use super::release::TaxonomyRelease;
use super::rule::RuleId;
use super::scope::Scope;
use super::unit::Unit;

/// The value that one filing gives for one standard concept and one period.
///
/// [`more_precise`](super::dedup::more_precise), then
/// [`resolve_aliases`](super::alias::resolve_aliases), produce at most one candidate per standard
/// concept, period, and filing. [`newest_filing`](super::dedup::newest_filing) picks one candidate
/// across filings and turns it into a [`StandardizedFact`](super::standardized::StandardizedFact).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Candidate {
    /// The filing and when it was filed.
    pub source: FilingSource,
    /// The entity the value is about.
    pub entity: EntityId,
    /// The standard concept.
    pub concept: CanonicalElementKind,
    /// The instant or duration the value covers.
    pub period: Period,
    /// The unit.
    pub unit: Unit,
    /// The axis and member pairs.
    pub dimensions: Dimensions,
    /// The value, or the mark that a conflict blocks it.
    pub value: CandidateValue,
    /// The rule that picked the as-is concept, for example `us-gaap/alias/revenue@1`.
    pub rule: RuleId,
    /// The release of the plug-in that resolved the concept.
    pub release: TaxonomyRelease,
    /// The value keys of the as-is facts. A blocked candidate names every conflicting rank.
    pub inputs: Vec<FactKey>,
    /// The scope that the alias or the part names for the as-is concept, or `None` for the full
    /// scope of the standard concept.
    pub scope: Option<Scope>,
}

impl Candidate {
    /// Returns the key of the series this candidate belongs to.
    #[must_use]
    pub fn series_key(&self) -> SeriesKey {
        SeriesKey {
            entity: self.entity.clone(),
            concept: self.concept,
            period_end: self.period.end(),
            quarters: self.period.quarters(),
            period_start: self.period.short_start(),
            unit: self.unit.clone(),
            dimensions: self.dimensions.clone(),
        }
    }
}

/// The value of a [`Candidate`]: a number, or blocked by a conflict.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum CandidateValue {
    /// The filing reports one value for the concept.
    Reported {
        /// The value.
        value: BigDecimal,
        /// The precision of the value, if the source gives it.
        decimals: Option<Decimals>,
        /// The tier that produced the value.
        confidence: Confidence,
    },
    /// The copy ranks of the concept disagree, so the filing gives no value. A
    /// [`Finding::Conflict`](super::finding::Finding::Conflict) names the ranks.
    Blocked,
}

/// The key on which `core/dedup/newest-filing@1` matches candidates of different filings.
///
/// The key holds the exact end and the length in quarters, as the value key does. It holds the
/// exact start only for a short duration, one of 0 quarters. So a short duration never shares a
/// series with an instant or with a short duration of another start, and a 52-53 week quarter of
/// two filings stays one series.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub struct SeriesKey {
    /// The entity.
    pub entity: EntityId,
    /// The standard concept.
    pub concept: CanonicalElementKind,
    /// The exact end of the period.
    pub period_end: Date,
    /// The length in quarters.
    pub quarters: u16,
    /// The exact start of a short duration, or `None` for an instant and a duration of 1 quarter
    /// or more.
    pub period_start: Option<Date>,
    /// The unit.
    pub unit: Unit,
    /// The axis and member pairs.
    pub dimensions: Dimensions,
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::period::Duration;
    use crate::tests::fixtures::sample_fact::{candidate, date, source};

    /// Returns the start that the series key of a candidate for `period` holds.
    fn start_of_series_key(period: Period) -> Option<Date> {
        let mut candidate = candidate(&source("0000320193-24-000123", date(2024, 11, 1)), "100");
        candidate.period = period;
        candidate.series_key().period_start
    }

    fn duration(start: Date, end: Date) -> Period {
        Period::Duration(
            Duration::from_dates(start, end)
                .expect("Given a start before the end, the creation should always succeed"),
        )
    }

    #[test]
    fn should_hold_the_exact_start_in_the_series_key_when_the_duration_has_0_quarters() {
        let period = duration(date(2024, 9, 1), date(2024, 9, 28));

        let expected_result = Some(date(2024, 9, 1));

        let result = start_of_series_key(period);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_no_start_in_the_series_key_when_the_duration_has_1_quarter() {
        let period = duration(date(2024, 6, 30), date(2024, 9, 28));

        let expected_result = None;

        let result = start_of_series_key(period);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_no_start_in_the_series_key_when_the_period_is_an_instant() {
        let period = Period::Instant {
            end: date(2024, 9, 28),
        };

        let expected_result = None;

        let result = start_of_series_key(period);

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_candidate() {
        implements_auto_traits::<Candidate>();
    }

    #[test]
    const fn should_implement_auto_traits_for_candidate_value() {
        implements_auto_traits::<CandidateValue>();
    }

    #[test]
    const fn should_implement_auto_traits_for_series_key() {
        implements_auto_traits::<SeriesKey>();
    }
}
