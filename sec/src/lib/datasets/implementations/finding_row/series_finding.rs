//! # Series Finding
//!
//! Provides [`FindingRow::from_series_finding`], the row of a finding of the series step.

use jiff::Timestamp;
use xbrl::core::finding::{Finding, MissingReportReason};

use super::{FindingChange, FindingKind, FindingPeriod, FindingRow, FindingStep};
use crate::datasets::RunColumns;

impl FindingRow {
    /// Returns the row of a finding of the series step, with `step = series`, change `new`, and
    /// `computed_at`, the start time of the series run.
    ///
    /// - `MissingReport`: `periods` holds the expected end with 0 quarters and no `period_start`.
    ///   `subject` holds the fiscal period, such as `FY` or `Q2`, and `reason` the name of the
    ///   known reason, such as `FiscalYearChange`. `concepts` is empty and the row has no filing.
    ///
    /// [`compare_series`](crate::datasets::compare_series) sets the change that the run writes.
    /// Returns `None` for every other kind.
    #[must_use]
    pub fn from_series_finding(
        finding: &Finding,
        computed_at: Timestamp,
        run: RunColumns,
    ) -> Option<Self> {
        match finding {
            Finding::MissingReport {
                entity,
                period_end,
                fiscal_period,
                reason,
            } => Some(Self {
                kind: FindingKind::MissingReport,
                entity: entity.clone(),
                concepts: Vec::new(),
                periods: vec![FindingPeriod {
                    period_end: *period_end,
                    quarters: 0,
                    period_start: None,
                }],
                subject: Some(fiscal_period.to_string()),
                reason: reason
                    .and_then(missing_report_reason_name)
                    .map(str::to_owned),
                filing: None,
                confirmed_by: None,
                confidence: None,
                step: FindingStep::Series {
                    change: FindingChange::New,
                    computed_at,
                },
                run,
            }),
            _ => None,
        }
    }
}

/// Returns the text of the `reason` column for a reason of a `MissingReport`.
///
/// `MissingReportReason` is `#[non_exhaustive]`, so the match needs a wildcard arm. A reason that
/// this crate does not know yet gives `None`, so the row reads as a finding without a known reason.
const fn missing_report_reason_name(reason: MissingReportReason) -> Option<&'static str> {
    match reason {
        MissingReportReason::FiscalYearChange => Some("FiscalYearChange"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use xbrl::core::elements::IncomeStatementConcept;
    use xbrl::core::fiscal_period::FiscalPeriod;

    use super::*;
    use crate::datasets::fixtures::{PARSE, entity, filing, finding_row};
    use crate::datasets::implementations::run_columns::sample_run_columns;

    /// A start time of a series run.
    fn computed_at() -> Timestamp {
        Timestamp::from_millisecond(1_793_966_700_000).expect(PARSE)
    }

    /// Returns a `MissingReport` of [`entity`] at 2026-06-27 for the fiscal period, with the
    /// reason.
    fn missing_report(fiscal_period: &str, reason: Option<MissingReportReason>) -> Finding {
        Finding::MissingReport {
            entity: entity(),
            period_end: date(2026, 6, 27),
            fiscal_period: FiscalPeriod::new(fiscal_period).expect(PARSE),
            reason,
        }
    }

    #[test]
    fn should_give_the_row_of_the_missing_report_when_the_reason_is_a_fiscal_year_change() {
        let finding = missing_report("Q3", Some(MissingReportReason::FiscalYearChange));

        let expected_result = Some(FindingRow {
            periods: vec![FindingPeriod {
                period_end: date(2026, 6, 27),
                quarters: 0,
                period_start: None,
            }],
            subject: Some("Q3".to_owned()),
            reason: Some("FiscalYearChange".to_owned()),
            ..finding_row(
                FindingKind::MissingReport,
                FindingStep::Series {
                    change: FindingChange::New,
                    computed_at: computed_at(),
                },
            )
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_reason_when_the_missing_report_has_no_known_reason() {
        let finding = missing_report("FY", None);

        let expected_result = Some(FindingRow {
            periods: vec![FindingPeriod {
                period_end: date(2026, 6, 27),
                quarters: 0,
                period_start: None,
            }],
            subject: Some("FY".to_owned()),
            ..finding_row(
                FindingKind::MissingReport,
                FindingStep::Series {
                    change: FindingChange::New,
                    computed_at: computed_at(),
                },
            )
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_finding_has_no_series_row() {
        let finding = Finding::MissingRequired {
            entity: entity(),
            filing: filing("0000320193-26-000001"),
            concept: IncomeStatementConcept::Revenue.element(),
            period_end: date(2026, 9, 26),
            reason: None,
        };

        let expected_result = None;

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }
}
