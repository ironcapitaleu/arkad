//! # Required Check
//!
//! Provides [`check_required`], which reports each required standard concept without a value at
//! the period of report of a filing as a [`Finding::MissingRequired`]. The check never removes or
//! derives a value.

use std::collections::BTreeMap;

use jiff::civil::Date;

use super::candidate::Candidate;
use super::chronology::{ANNUAL_FORMS, QUARTERLY_FORMS, is_form, takes_short_duration};
use super::dedup::Series;
use super::elements::CanonicalElementKind;
use super::fact::Dimensions;
use super::filing::{EntityId, Filing};
use super::finding::{Finding, MissingReason};
use super::period::is_near;
use super::period_template::PeriodTemplates;
use super::standardized::StandardizedFact;

/// Returns a [`Finding::MissingRequired`] for each required concept that has no value for the period
/// of report of a filing of `filings`.
///
/// The required concepts of a filing are those of `required`, then those of its template in
/// `templates`. A filing without a template has only those of `required`.
///
/// The check reads only values without dimensions. It covers each filing that is an annual or a
/// quarterly report, is no amendment, and has a period of report. A value of the series or of
/// `added` fills the period if its entity and concept match and its end lies within 7 days of the
/// period of report. A short duration, one of 0 quarters, fills only the period of report of a
/// `10-KT` within 45 days of the previous fiscal year end. A value of any other length fills it, as
/// in the gap check of [`check_chronology`](super::chronology::check_chronology). `added` holds the facts that later
/// rules give for the series, such as the values of Tier 3.
///
/// The finding has a reason only if a rule can tell it:
///
/// - [`MissingReason::Conflict`] if a blocked series key of the concept ends within 7 days of the
///   period of report. A blocked key of a short duration counts only where a short duration fills
///   the period.
/// - Otherwise [`MissingReason::Untagged`] if `candidates` holds no candidate of the filing for the
///   concept, for any period.
///
/// The findings follow the order of `filings`, then the order of the required concepts.
#[must_use]
pub fn check_required(
    series: &Series,
    added: &[StandardizedFact],
    candidates: &[Candidate],
    filings: &[Filing],
    required: &[CanonicalElementKind],
    templates: &PeriodTemplates<'_>,
) -> Vec<Finding> {
    let mut by_entity: BTreeMap<&EntityId, Vec<&Filing>> = BTreeMap::new();
    for filing in filings {
        by_entity.entry(&filing.entity).or_default().push(filing);
    }
    let mut findings = Vec::new();
    for filing in filings.iter().filter(|filing| is_checked(filing)) {
        let Some(period_end) = filing.period_of_report else {
            continue;
        };
        let takes_short = takes_short_duration(&by_entity[&filing.entity], period_end);
        for &concept in required.iter().chain(templates.required_of(&filing.id)) {
            let slot = Slot {
                entity: &filing.entity,
                concept,
                period_end,
            };
            let filled = series.facts.iter().chain(added).any(|fact| {
                (takes_short || fact.period.short_start().is_none())
                    && slot.holds(
                        &fact.entity,
                        fact.concept,
                        &fact.dimensions,
                        fact.period.end(),
                    )
            });
            if filled {
                continue;
            }
            let blocked = series.blocked.iter().any(|key| {
                (takes_short || key.period_start.is_none())
                    && slot.holds(&key.entity, key.concept, &key.dimensions, key.period_end)
            });
            let tagged = candidates.iter().any(|candidate| {
                candidate.source.filing == filing.id
                    && candidate.concept == concept
                    && candidate.dimensions.is_empty()
            });
            let reason = if blocked {
                Some(MissingReason::Conflict)
            } else if tagged {
                None
            } else {
                Some(MissingReason::Untagged)
            };
            findings.push(Finding::MissingRequired {
                entity: filing.entity.clone(),
                filing: filing.id.clone(),
                concept,
                period_end,
                reason,
            });
        }
    }
    findings
}

/// One required concept of one entity at the period of report of one filing.
struct Slot<'a> {
    entity: &'a EntityId,
    concept: CanonicalElementKind,
    period_end: Date,
}

impl Slot<'_> {
    /// Returns `true` if a value or a key with these fields belongs to the slot: same entity and
    /// concept, no dimensions, and an end within 7 days of the period of report.
    fn holds(
        &self,
        entity: &EntityId,
        concept: CanonicalElementKind,
        dimensions: &Dimensions,
        end: Date,
    ) -> bool {
        entity == self.entity
            && concept == self.concept
            && dimensions.is_empty()
            && is_near(end, self.period_end)
    }
}

/// Returns `true` if `filing` is an annual or a quarterly report and no amendment.
fn is_checked(filing: &Filing) -> bool {
    !filing.is_amendment
        && (is_form(&filing.form, &ANNUAL_FORMS) || is_form(&filing.form, &QUARTERLY_FORMS))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::confidence::Confidence;
    use crate::core::elements::{BalanceSheetConcept, IncomeStatementConcept};
    use crate::core::filing::FilingId;
    use crate::core::period::{Duration, Period};
    use crate::core::template::Template;
    use crate::tests::fixtures::sample_fact::{
        apple, candidate, date, filing, in_cloud_segment, source, standardized,
    };
    use crate::tests::fixtures::sample_template::assignment;

    /// Returns the 10-K of Apple for the fiscal year that ends on 2024-09-28.
    fn annual_report() -> Filing {
        filing("10-K", date(2024, 9, 28), "0928")
    }

    /// Returns an empty series.
    fn no_series() -> Series {
        Series {
            facts: Vec::new(),
            blocked: Vec::new(),
        }
    }

    /// Returns the revenue candidate of [`annual_report`] for the fiscal year 2024.
    fn revenue_of_annual_report() -> Candidate {
        candidate(&source("2024-09-28-10-K", date(2024, 10, 28)), "391")
    }

    /// Returns the reason of each finding in `findings`.
    fn reasons(findings: &[Finding]) -> Vec<Option<MissingReason>> {
        findings
            .iter()
            .filter_map(|finding| match finding {
                Finding::MissingRequired { reason, .. } => Some(*reason),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn should_report_the_concept_as_untagged_when_the_filing_has_no_value_of_it() {
        let filings = vec![annual_report()];
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result = vec![Finding::MissingRequired {
            entity: apple(),
            filing: FilingId::new("sec", "2024-09-28-10-K")
                .expect("Given a hardcoded source and ID, the creation should always succeed"),
            concept: IncomeStatementConcept::Revenue.element(),
            period_end: date(2024, 9, 28),
            reason: Some(MissingReason::Untagged),
        }];

        let result = check_required(
            &no_series(),
            &[],
            &[],
            &filings,
            &required,
            &PeriodTemplates::default(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_reason_conflict_when_dedup_blocks_the_value_of_the_period() {
        let blocked = revenue_of_annual_report();
        let series = Series {
            facts: Vec::new(),
            blocked: vec![blocked.series_key()],
        };
        let candidates = vec![blocked];
        let filings = vec![annual_report()];
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result = vec![Some(MissingReason::Conflict)];

        let result = reasons(&check_required(
            &series,
            &[],
            &candidates,
            &filings,
            &required,
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    /// Returns the duration from `start` to `end`.
    fn duration(start: Date, end: Date) -> Period {
        Period::Duration(
            Duration::from_dates(start, end)
                .expect("Given a start before the end, the creation should always succeed"),
        )
    }

    /// Returns the period of report of each finding in `findings`.
    fn periods(findings: &[Finding]) -> Vec<Date> {
        findings
            .iter()
            .filter_map(|finding| match finding {
                Finding::MissingRequired { period_end, .. } => Some(*period_end),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn should_report_the_concept_when_only_a_short_duration_ends_at_the_period_of_a_10_q() {
        let june = standardized(duration(date(2024, 6, 1), date(2024, 6, 29)), "30");
        let series = Series {
            facts: vec![june],
            blocked: Vec::new(),
        };
        let filings = vec![filing("10-Q", date(2024, 6, 29), "0928")];
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result = vec![date(2024, 6, 29)];

        let result = periods(&check_required(
            &series,
            &[],
            &[],
            &filings,
            &required,
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_finding_for_the_10_kt_when_a_short_duration_fills_a_10_kt_within_45_days_of_the_year_end()
     {
        let transition = standardized(duration(date(2023, 1, 1), date(2023, 1, 31)), "30");
        let series = Series {
            facts: vec![transition],
            blocked: Vec::new(),
        };
        let filings = vec![
            filing("10-K", date(2022, 12, 31), "1231"),
            filing("10-KT", date(2023, 1, 31), "0131"),
        ];
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result = vec![date(2022, 12, 31)];

        let result = periods(&check_required(
            &series,
            &[],
            &[],
            &filings,
            &required,
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_reason_conflict_when_a_blocked_short_key_ends_at_the_period_of_a_10_q() {
        let mut june = candidate(&source("2024-06-29-10-Q", date(2024, 7, 29)), "30");
        june.period = duration(date(2024, 6, 1), date(2024, 6, 29));
        let series = Series {
            facts: Vec::new(),
            blocked: vec![june.series_key()],
        };
        let candidates = vec![june];
        let filings = vec![filing("10-Q", date(2024, 6, 29), "0928")];
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result = vec![None];

        let result = reasons(&check_required(
            &series,
            &[],
            &candidates,
            &filings,
            &required,
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_finding_when_tier_3_derives_the_value() {
        let derived = StandardizedFact {
            concept: BalanceSheetConcept::Liabilities.element(),
            confidence: Confidence::Derived,
            ..standardized(
                Period::Instant {
                    end: date(2024, 9, 28),
                },
                "7468",
            )
        };
        let added = vec![derived];
        let filings = vec![annual_report()];
        let required = [BalanceSheetConcept::Liabilities.element()];

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_required(
            &no_series(),
            &added,
            &[],
            &filings,
            &required,
            &PeriodTemplates::default(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_finding_when_a_value_of_another_filing_fills_the_period_of_report() {
        let fiscal_year = Period::Duration(
            Duration::from_dates(date(2023, 10, 1), date(2024, 9, 28))
                .expect("Given an end after the start, the creation should always succeed"),
        );
        // `standardized` takes its value from accession `0000320193-24-000123`, not from
        // `annual_report`.
        let series = Series {
            facts: vec![standardized(fiscal_year, "391")],
            blocked: Vec::new(),
        };
        let filings = vec![annual_report()];
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_required(
            &series,
            &[],
            &[],
            &filings,
            &required,
            &PeriodTemplates::default(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_reason_when_the_filing_tags_the_concept_for_another_period_only() {
        let earlier_year = Candidate {
            period: Period::Duration(
                Duration::from_dates(date(2022, 9, 25), date(2023, 9, 30))
                    .expect("Given an end after the start, the creation should always succeed"),
            ),
            ..revenue_of_annual_report()
        };
        let candidates = vec![earlier_year];
        let filings = vec![annual_report()];
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result = vec![None];

        let result = reasons(&check_required(
            &no_series(),
            &[],
            &candidates,
            &filings,
            &required,
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_finding_when_only_a_segment_value_covers_the_period() {
        let fiscal_year = Period::Duration(
            Duration::from_dates(date(2023, 10, 1), date(2024, 9, 28))
                .expect("Given an end after the start, the creation should always succeed"),
        );
        let added = in_cloud_segment(vec![standardized(fiscal_year, "100")]);
        let filings = vec![annual_report()];
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result = vec![Some(MissingReason::Untagged)];

        let result = reasons(&check_required(
            &no_series(),
            &added,
            &[],
            &filings,
            &required,
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_the_concept_as_untagged_when_a_quarterly_report_has_no_value_of_it() {
        let filings = vec![filing("10-Q", date(2024, 6, 29), "0928")];
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result = vec![Some(MissingReason::Untagged)];

        let result = reasons(&check_required(
            &no_series(),
            &[],
            &[],
            &filings,
            &required,
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_reason_untagged_when_the_filing_tags_the_concept_in_a_segment_only() {
        let segment = Candidate {
            dimensions: Dimensions::new([("BusinessSegments", "Cloud")])
                .expect("Given one hardcoded axis and member, the creation should always succeed"),
            ..revenue_of_annual_report()
        };
        let candidates = vec![segment];
        let filings = vec![annual_report()];
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result = vec![Some(MissingReason::Untagged)];

        let result = reasons(&check_required(
            &no_series(),
            &[],
            &candidates,
            &filings,
            &required,
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_finding_when_the_filing_has_no_period_of_report() {
        let without_period = Filing {
            period_of_report: None,
            ..annual_report()
        };
        let filings = vec![without_period];
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_required(
            &no_series(),
            &[],
            &[],
            &filings,
            &required,
            &PeriodTemplates::default(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_finding_when_the_filing_is_an_amendment() {
        let filings = vec![filing("10-K/A", date(2024, 9, 28), "0928")];
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_required(
            &no_series(),
            &[],
            &[],
            &filings,
            &required,
            &PeriodTemplates::default(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_finding_when_the_filing_is_no_periodic_report() {
        let filings = vec![filing("8-K", date(2024, 9, 28), "0928")];
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_required(
            &no_series(),
            &[],
            &[],
            &filings,
            &required,
            &PeriodTemplates::default(),
        );

        assert_eq!(result, expected_result);
    }

    /// Returns the concept of each finding in `findings`.
    fn concepts(findings: &[Finding]) -> Vec<&'static str> {
        findings
            .iter()
            .filter_map(|finding| match finding {
                Finding::MissingRequired { concept, .. } => Some(concept.name()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn should_report_the_concepts_of_the_template_after_the_others_when_the_filing_is_an_insurer() {
        let filings = vec![annual_report()];
        let assignments = [assignment(&filings[0], Template::Insurer, false)];
        let templates = PeriodTemplates::new(&filings, &assignments);
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result = vec!["Revenue", "PremiumsEarned", "BenefitsLossesAndExpenses"];

        let result = concepts(&check_required(
            &no_series(),
            &[],
            &[],
            &filings,
            &required,
            &templates,
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_the_concepts_of_the_template_only_for_the_filing_that_has_it() {
        let filings = vec![annual_report(), filing("10-Q", date(2024, 12, 28), "0928")];
        let assignments = [assignment(&filings[1], Template::Bank, false)];
        let templates = PeriodTemplates::new(&filings, &assignments);
        let required = [IncomeStatementConcept::Revenue.element()];

        let expected_result = vec![
            "Revenue",
            "Revenue",
            "NetInterestIncome",
            "NoninterestIncome",
            "NoninterestExpense",
            "Deposits",
        ];

        let result = concepts(&check_required(
            &no_series(),
            &[],
            &[],
            &filings,
            &required,
            &templates,
        ));

        assert_eq!(result, expected_result);
    }
}
