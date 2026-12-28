//! # Series Finding
//!
//! Provides [`FindingRow::from_series_finding`], the row of a finding of the series step.

use jiff::Timestamp;
use xbrl::core::candidate::SeriesKey;
use xbrl::core::fact::Dimensions;
use xbrl::core::filing::EntityId;
use xbrl::core::finding::Finding;

use super::{FindingChange, FindingKind, FindingPeriod, FindingRow, FindingStep};
use crate::datasets::RunColumns;

impl FindingRow {
    /// Returns the row of a finding of the series step, with `step = series`, change `new`, and
    /// `computed_at`, the start time of the series run.
    ///
    /// The row takes the entity of the finding. A `period_start` holds the exact start of a short
    /// duration, 45 days or less, and is `None` for every other period.
    ///
    /// - `Gap`: `concepts` holds the standard concept, and `periods` the expected end with the
    ///   expected quarters and no `period_start`. `reason` holds the name of the known reason,
    ///   such as `Conflict`.
    /// - `Overlap`: `concepts` holds the standard concept of the series, and `periods` the periods
    ///   of both values.
    /// - `Restatement`: `concepts` holds the standard concept, and `periods` the period of the
    ///   restated value.
    /// - `ProductTotal`: `concepts` holds the standard concept, and `periods` the period of the
    ///   value. The row has the filing of the value.
    /// - `SuspiciousPeriod`: `concepts` holds the as-is concept, then the standard concept.
    ///   `periods` holds the period of the value key, with no `period_start`, because the value
    ///   key holds no start. `reason` holds the names of the signals, separated by `,`. The row
    ///   has the filing of the value key and the confirming filing.
    /// - `MissingReport`: `periods` holds the expected end with 0 quarters and no `period_start`.
    ///   `subject` holds the fiscal period, such as `FY` or `Q2`, and `reason` the name of the
    ///   known reason, such as `FiscalYearChange`. `concepts` is empty and the row has no filing.
    /// - `RollUpMismatch`, `NegativeOther`, `MixedStarts`, and `MixedScopes`: `concepts` holds the
    ///   concepts of the finding in their order, and `periods` the period of the finding.
    ///   `reason` holds the name of the group, `balance-sheet` for the balance sheet identity, or
    ///   the name of a template check, such as `insurer-claims`.
    ///   A `MixedStarts` period has no `period_start`, because its slot has two starts.
    /// - `RollForwardMismatch`: as above, with the period of the change and the name of the roll
    ///   forward, such as `cash`.
    /// - `SumMismatch`: as above, with the name of the sum, such as `debt-maturities`.
    /// - `MissingRequired`: `concepts` holds the required concept, and `periods` the period of
    ///   report with 0 quarters and no `period_start`. `reason` holds `Conflict` or `Untagged`.
    ///   The row has the filing.
    ///
    /// Every kind but `MissingReport` and `MissingRequired` holds the unit, if any, and the
    /// dimensions of its values. `RollUpMismatch`, `NegativeOther`, `RollForwardMismatch`, and `SumMismatch`
    /// hold the weakest confidence of their values. A finding without a known reason has no `reason`.
    ///
    /// [`compare_series`](crate::datasets::compare_series) sets the change that the run writes.
    /// Returns `None` for a kind of a filing step: `UndeclaredFamily`, `UnmappedRow`,
    /// `InvalidLabelFile`, `InvalidCalculationFile`, `NotReported`, and `Conflict`.
    #[must_use]
    pub fn from_series_finding(
        finding: &Finding,
        computed_at: Timestamp,
        run: RunColumns,
    ) -> Option<Self> {
        let row = |kind, entity: &EntityId| Self {
            kind,
            entity: entity.clone(),
            concepts: Vec::new(),
            periods: Vec::new(),
            unit: None,
            dimensions: Dimensions::default(),
            subject: None,
            reason: None,
            filing: None,
            confirmed_by: None,
            confidence: None,
            step: FindingStep::Series {
                change: FindingChange::New,
                computed_at,
            },
            run,
        };
        chronology_row(finding, row)
            .or_else(|| check_row(finding, row))
            .or_else(|| missing_required_row(finding, row))
    }
}

/// Returns the row of a `Gap`, an `Overlap`, a `Restatement`, a `ProductTotal`, a
/// `SuspiciousPeriod`, or a `MissingReport`, or `None` for another kind.
///
/// `row` gives the row of a kind and an entity with no optional column set.
fn chronology_row(
    finding: &Finding,
    row: impl Fn(FindingKind, &EntityId) -> FindingRow,
) -> Option<FindingRow> {
    match finding {
        Finding::Gap {
            entity,
            concept,
            unit,
            dimensions,
            period_end,
            quarters,
            reason,
            ..
        } => Some(FindingRow {
            concepts: vec![concept.name().to_owned()],
            periods: vec![FindingPeriod {
                period_end: *period_end,
                quarters: *quarters,
                period_start: None,
            }],
            unit: Some(unit.clone()),
            dimensions: dimensions.clone(),
            reason: reason.map(|reason| reason.as_str().to_owned()),
            ..row(FindingKind::Gap, entity)
        }),
        Finding::Overlap { first, second } => {
            let mut periods = vec![series_period(first), series_period(second)];
            periods.sort();
            Some(FindingRow {
                concepts: vec![first.concept.name().to_owned()],
                periods,
                unit: Some(first.unit.clone()),
                dimensions: first.dimensions.clone(),
                ..row(FindingKind::Overlap, &first.entity)
            })
        }
        Finding::Restatement { key } => Some(FindingRow {
            concepts: vec![key.concept.name().to_owned()],
            periods: vec![series_period(key)],
            unit: Some(key.unit.clone()),
            dimensions: key.dimensions.clone(),
            ..row(FindingKind::Restatement, &key.entity)
        }),
        Finding::ProductTotal { key, filing } => Some(FindingRow {
            concepts: vec![key.concept.name().to_owned()],
            periods: vec![series_period(key)],
            unit: Some(key.unit.clone()),
            dimensions: key.dimensions.clone(),
            filing: Some(filing.clone()),
            ..row(FindingKind::ProductTotal, &key.entity)
        }),
        Finding::SuspiciousPeriod {
            entity,
            key,
            standard_concept,
            signals,
            confirmed_by,
        } => Some(FindingRow {
            concepts: vec![key.concept.to_string(), standard_concept.name().to_owned()],
            periods: vec![FindingPeriod {
                period_end: key.period_end,
                quarters: key.quarters,
                period_start: None,
            }],
            reason: Some(
                signals
                    .iter()
                    .map(|signal| signal.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            unit: key.unit.clone(),
            dimensions: key.dimensions.clone(),
            filing: Some(key.filing.clone()),
            confirmed_by: confirmed_by.clone(),
            ..row(FindingKind::SuspiciousPeriod, entity)
        }),
        Finding::MissingReport {
            entity,
            period_end,
            fiscal_period,
            reason,
        } => Some(FindingRow {
            periods: vec![FindingPeriod {
                period_end: *period_end,
                quarters: 0,
                period_start: None,
            }],
            subject: Some(fiscal_period.to_string()),
            reason: reason.map(|reason| reason.as_str().to_owned()),
            ..row(FindingKind::MissingReport, entity)
        }),
        _ => None,
    }
}

/// Returns the row of a `RollUpMismatch`, a `NegativeOther`, a `MixedStarts`, a `MixedScopes`, a
/// `RollForwardMismatch`, or a `SumMismatch`, or `None` for another kind.
///
/// `row` gives the row of a kind and an entity with no optional column set.
fn check_row(
    finding: &Finding,
    row: impl Fn(FindingKind, &EntityId) -> FindingRow,
) -> Option<FindingRow> {
    let (kind, name) = check_kind_and_name(finding)?;
    let (entity, period, unit, dimensions, concepts, confidence) = match finding {
        Finding::RollUpMismatch {
            entity,
            period,
            unit,
            dimensions,
            concepts,
            confidence,
            ..
        }
        | Finding::NegativeOther {
            entity,
            period,
            unit,
            dimensions,
            concepts,
            confidence,
            ..
        }
        | Finding::RollForwardMismatch {
            entity,
            period,
            unit,
            dimensions,
            concepts,
            confidence,
            ..
        }
        | Finding::SumMismatch {
            entity,
            period,
            unit,
            dimensions,
            concepts,
            confidence,
            ..
        } => (
            entity,
            period,
            unit,
            dimensions,
            concepts,
            Some(*confidence),
        ),
        Finding::MixedStarts {
            entity,
            period,
            unit,
            dimensions,
            concepts,
            ..
        }
        | Finding::MixedScopes {
            entity,
            period,
            unit,
            dimensions,
            concepts,
            ..
        } => (entity, period, unit, dimensions, concepts, None),
        _ => return None,
    };
    let period_start = if kind == FindingKind::MixedStarts {
        None
    } else {
        period.short_start()
    };
    Some(FindingRow {
        concepts: concepts
            .iter()
            .map(|concept| concept.name().to_owned())
            .collect(),
        periods: vec![FindingPeriod {
            period_end: period.end(),
            quarters: period.quarters(),
            period_start,
        }],
        unit: Some(unit.clone()),
        dimensions: dimensions.clone(),
        reason: Some(name.to_owned()),
        confidence,
        ..row(kind, entity)
    })
}

/// Returns the kind of a check finding and the name of its check: the group, such as
/// `liabilities`, the roll forward, such as `cash`, or the sum, such as `debt-maturities`.
const fn check_kind_and_name(finding: &Finding) -> Option<(FindingKind, &'static str)> {
    match finding {
        Finding::RollUpMismatch { reason, .. } => {
            Some((FindingKind::RollUpMismatch, reason.as_str()))
        }
        Finding::NegativeOther { reason, .. } => {
            Some((FindingKind::NegativeOther, reason.as_str()))
        }
        Finding::MixedStarts { reason, .. } => Some((FindingKind::MixedStarts, reason.as_str())),
        Finding::MixedScopes { reason, .. } => Some((FindingKind::MixedScopes, reason.as_str())),
        Finding::RollForwardMismatch { reason, .. } => {
            Some((FindingKind::RollForwardMismatch, reason.as_str()))
        }
        Finding::SumMismatch { reason, .. } => Some((FindingKind::SumMismatch, reason)),
        _ => None,
    }
}

/// Returns the row of a `MissingRequired`, or `None` for another kind.
///
/// `row` gives the row of a kind and an entity with no optional column set.
fn missing_required_row(
    finding: &Finding,
    row: impl Fn(FindingKind, &EntityId) -> FindingRow,
) -> Option<FindingRow> {
    let Finding::MissingRequired {
        entity,
        filing,
        concept,
        period_end,
        reason,
    } = finding
    else {
        return None;
    };
    Some(FindingRow {
        concepts: vec![concept.name().to_owned()],
        periods: vec![FindingPeriod {
            period_end: *period_end,
            quarters: 0,
            period_start: None,
        }],
        reason: reason.map(|reason| reason.as_str().to_owned()),
        filing: Some(filing.clone()),
        ..row(FindingKind::MissingRequired, entity)
    })
}

/// Returns the item of `periods` for the period of a series key.
const fn series_period(key: &SeriesKey) -> FindingPeriod {
    FindingPeriod {
        period_end: key.period_end,
        quarters: key.quarters,
        period_start: key.period_start,
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use jiff::civil::{Date, date};
    use pretty_assertions::assert_eq;
    use xbrl::core::concept::NamespaceFamily;
    use xbrl::core::confidence::Confidence;
    use xbrl::core::elements::statement::balance_sheet::BalanceSheetGroup;
    use xbrl::core::elements::statement::cash_flow::CashFlowGroup;
    use xbrl::core::elements::{
        BalanceSheetConcept, CashFlowConcept, DebtMaturityConcept, IncomeStatementConcept,
    };
    use xbrl::core::fact::Dimensions;
    use xbrl::core::finding::{
        GapReason, MissingReason, MissingReportReason, PeriodSignal, RollForward, RollUpCheck,
    };
    use xbrl::core::fiscal_period::FiscalPeriod;
    use xbrl::core::invalid_value::{InvalidValue, InvalidValueReason};
    use xbrl::core::period::{Duration, Period};
    use xbrl::core::unit::Unit;

    use super::*;
    use crate::datasets::fixtures::{PARSE, entity, filing, finding_row, full_key};
    use crate::datasets::implementations::run_columns::sample_run_columns;

    /// A start time of a series run.
    fn computed_at() -> Timestamp {
        Timestamp::from_millisecond(1_793_966_700_000).expect(PARSE)
    }

    /// Returns the step of a new series row of the run at [`computed_at`].
    fn new_series_step() -> FindingStep {
        FindingStep::Series {
            change: FindingChange::New,
            computed_at: computed_at(),
        }
    }

    fn usd() -> Unit {
        Unit::from_str("USD").expect(PARSE)
    }

    /// Returns the dimensions of the iPhone segment.
    fn segment() -> Dimensions {
        Dimensions::new([("StatementBusinessSegmentsAxis", "IPhoneMember")]).expect(PARSE)
    }

    fn duration(start: Date, end: Date) -> Period {
        Period::Duration(Duration::from_dates(start, end).expect(PARSE))
    }

    /// Returns the series key of revenue of [`entity`] in USD for the period.
    fn revenue_key(period_end: Date, quarters: u16) -> SeriesKey {
        SeriesKey {
            entity: entity(),
            concept: IncomeStatementConcept::Revenue.element(),
            period_end,
            quarters,
            period_start: None,
            unit: usd(),
            dimensions: Dimensions::default(),
        }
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
            ..finding_row(FindingKind::MissingReport, new_series_step())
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
            ..finding_row(FindingKind::MissingReport, new_series_step())
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_concept_the_expected_period_and_the_reason_for_a_gap() {
        let finding = Finding::Gap {
            entity: entity(),
            concept: IncomeStatementConcept::Revenue.element(),
            unit: usd(),
            dimensions: segment(),
            period_end: date(2026, 3, 28),
            fiscal_period: Some(FiscalPeriod::new("Q2").expect(PARSE)),
            quarters: 1,
            reason: Some(GapReason::Conflict),
        };

        let expected_result = Some(FindingRow {
            concepts: vec!["Revenue".to_owned()],
            periods: vec![FindingPeriod {
                period_end: date(2026, 3, 28),
                quarters: 1,
                period_start: None,
            }],
            reason: Some("Conflict".to_owned()),
            unit: Some(usd()),
            dimensions: Dimensions::new([("StatementBusinessSegmentsAxis", "IPhoneMember")])
                .expect(PARSE),
            ..finding_row(FindingKind::Gap, new_series_step())
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_concept_and_both_periods_for_an_overlap() {
        let finding = Finding::Overlap {
            first: SeriesKey {
                dimensions: segment(),
                ..revenue_key(date(2025, 9, 27), 4)
            },
            second: SeriesKey {
                dimensions: segment(),
                ..revenue_key(date(2026, 3, 28), 4)
            },
        };

        let expected_result = Some(FindingRow {
            concepts: vec!["Revenue".to_owned()],
            periods: vec![
                FindingPeriod {
                    period_end: date(2025, 9, 27),
                    quarters: 4,
                    period_start: None,
                },
                FindingPeriod {
                    period_end: date(2026, 3, 28),
                    quarters: 4,
                    period_start: None,
                },
            ],
            unit: Some(usd()),
            dimensions: Dimensions::new([("StatementBusinessSegmentsAxis", "IPhoneMember")])
                .expect(PARSE),
            ..finding_row(FindingKind::Overlap, new_series_step())
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_exact_start_of_a_short_duration_for_a_restatement() {
        let finding = Finding::Restatement {
            key: SeriesKey {
                period_start: Some(date(2026, 6, 1)),
                dimensions: segment(),
                ..revenue_key(date(2026, 6, 27), 0)
            },
        };

        let expected_result = Some(FindingRow {
            concepts: vec!["Revenue".to_owned()],
            periods: vec![FindingPeriod {
                period_end: date(2026, 6, 27),
                quarters: 0,
                period_start: Some(date(2026, 6, 1)),
            }],
            unit: Some(usd()),
            dimensions: Dimensions::new([("StatementBusinessSegmentsAxis", "IPhoneMember")])
                .expect(PARSE),
            ..finding_row(FindingKind::Restatement, new_series_step())
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_concept_the_period_the_dimensions_and_the_filing_for_a_product_total() {
        let finding = Finding::ProductTotal {
            key: SeriesKey {
                dimensions: Dimensions::new([("ProductOrService", "Product")]).expect(PARSE),
                ..revenue_key(date(2026, 9, 26), 4)
            },
            filing: filing("0000320193-26-000001"),
        };

        let expected_result = Some(FindingRow {
            concepts: vec!["Revenue".to_owned()],
            periods: vec![FindingPeriod {
                period_end: date(2026, 9, 26),
                quarters: 4,
                period_start: None,
            }],
            unit: Some(usd()),
            dimensions: Dimensions::new([("ProductOrService", "Product")]).expect(PARSE),
            filing: Some(filing("0000320193-26-000001")),
            ..finding_row(FindingKind::ProductTotal, new_series_step())
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_both_concepts_the_signals_and_both_filings_for_a_suspicious_period() {
        let finding = Finding::SuspiciousPeriod {
            entity: entity(),
            key: full_key(),
            standard_concept: IncomeStatementConcept::Revenue.element(),
            signals: vec![
                PeriodSignal::StartBeforeEarliestYear,
                PeriodSignal::EndFarFromReport,
            ],
            confirmed_by: Some(filing("0000320193-25-000079")),
        };

        let expected_result = Some(FindingRow {
            concepts: vec!["us-gaap:Revenues".to_owned(), "Revenue".to_owned()],
            periods: vec![FindingPeriod {
                period_end: date(2026, 9, 26),
                quarters: 4,
                period_start: None,
            }],
            reason: Some("StartBeforeEarliestYear,EndFarFromReport".to_owned()),
            filing: Some(filing("0000320193-26-000001")),
            confirmed_by: Some(filing("0000320193-25-000079")),
            unit: Some(usd()),
            dimensions: Dimensions::new([("StatementBusinessSegmentsAxis", "IPhoneMember")])
                .expect(PARSE),
            ..finding_row(FindingKind::SuspiciousPeriod, new_series_step())
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_group_and_the_confidence_for_a_roll_up_mismatch() {
        let finding = Finding::RollUpMismatch {
            entity: entity(),
            period: Period::Instant {
                end: date(2026, 9, 26),
            },
            unit: usd(),
            dimensions: segment(),
            concepts: vec![
                BalanceSheetConcept::Liabilities.element(),
                BalanceSheetConcept::CurrentLiabilities.element(),
                BalanceSheetConcept::NonCurrentLiabilities.element(),
            ],
            reason: RollUpCheck::Group(BalanceSheetGroup::Liabilities.name()),
            confidence: Confidence::Synonym,
        };

        let expected_result = Some(FindingRow {
            concepts: vec![
                "Liabilities".to_owned(),
                "CurrentLiabilities".to_owned(),
                "NonCurrentLiabilities".to_owned(),
            ],
            periods: vec![FindingPeriod {
                period_end: date(2026, 9, 26),
                quarters: 0,
                period_start: None,
            }],
            reason: Some("liabilities".to_owned()),
            confidence: Some(Confidence::Synonym),
            unit: Some(usd()),
            dimensions: Dimensions::new([("StatementBusinessSegmentsAxis", "IPhoneMember")])
                .expect(PARSE),
            ..finding_row(FindingKind::RollUpMismatch, new_series_step())
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_group_and_the_confidence_for_a_negative_other() {
        let finding = Finding::NegativeOther {
            entity: entity(),
            period: duration(date(2025, 9, 28), date(2026, 9, 26)),
            unit: usd(),
            dimensions: Dimensions::default(),
            concepts: vec![
                CashFlowConcept::OperatingCashFlow.element(),
                CashFlowConcept::DepreciationAmortization.element(),
            ],
            reason: CashFlowGroup::OperatingCashFlow.name(),
            confidence: Confidence::Derived,
        };

        let expected_result = Some(FindingRow {
            concepts: vec![
                "OperatingCashFlow".to_owned(),
                "DepreciationAmortization".to_owned(),
            ],
            periods: vec![FindingPeriod {
                period_end: date(2026, 9, 26),
                quarters: 4,
                period_start: None,
            }],
            reason: Some("operating-cash-flow".to_owned()),
            confidence: Some(Confidence::Derived),
            unit: Some(usd()),
            ..finding_row(FindingKind::NegativeOther, new_series_step())
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_no_period_start_for_mixed_starts_of_a_short_duration() {
        let finding = Finding::MixedStarts {
            entity: entity(),
            period: duration(date(2026, 6, 1), date(2026, 6, 27)),
            unit: usd(),
            dimensions: Dimensions::default(),
            concepts: vec![
                CashFlowConcept::NetChangeInCash.element(),
                CashFlowConcept::OperatingCashFlow.element(),
            ],
            reason: CashFlowGroup::NetChangeInCash.name(),
        };

        let expected_result = Some(FindingRow {
            concepts: vec!["NetChangeInCash".to_owned(), "OperatingCashFlow".to_owned()],
            periods: vec![FindingPeriod {
                period_end: date(2026, 6, 27),
                quarters: 0,
                period_start: None,
            }],
            reason: Some("net-change-in-cash".to_owned()),
            unit: Some(usd()),
            ..finding_row(FindingKind::MixedStarts, new_series_step())
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_group_and_the_short_start_for_mixed_scopes() {
        let finding = Finding::MixedScopes {
            entity: entity(),
            period: duration(date(2026, 6, 1), date(2026, 6, 27)),
            unit: usd(),
            dimensions: Dimensions::default(),
            concepts: vec![
                CashFlowConcept::NetChangeInCash.element(),
                CashFlowConcept::ExchangeRateEffect.element(),
            ],
            reason: CashFlowGroup::NetChangeInCash.name(),
        };

        let expected_result = Some(FindingRow {
            concepts: vec![
                "NetChangeInCash".to_owned(),
                "ExchangeRateEffect".to_owned(),
            ],
            periods: vec![FindingPeriod {
                period_end: date(2026, 6, 27),
                quarters: 0,
                period_start: Some(date(2026, 6, 1)),
            }],
            reason: Some("net-change-in-cash".to_owned()),
            unit: Some(usd()),
            ..finding_row(FindingKind::MixedScopes, new_series_step())
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_exact_start_of_a_short_change_for_a_roll_forward_mismatch() {
        let finding = Finding::RollForwardMismatch {
            entity: entity(),
            period: duration(date(2026, 6, 1), date(2026, 6, 27)),
            unit: usd(),
            dimensions: Dimensions::default(),
            concepts: vec![
                CashFlowConcept::CashAndRestrictedCash.element(),
                CashFlowConcept::NetChangeInCash.element(),
            ],
            reason: RollForward::Cash,
            confidence: Confidence::Exact,
        };

        let expected_result = Some(FindingRow {
            concepts: vec![
                "CashAndRestrictedCash".to_owned(),
                "NetChangeInCash".to_owned(),
            ],
            periods: vec![FindingPeriod {
                period_end: date(2026, 6, 27),
                quarters: 0,
                period_start: Some(date(2026, 6, 1)),
            }],
            reason: Some("cash".to_owned()),
            confidence: Some(Confidence::Exact),
            unit: Some(usd()),
            ..finding_row(FindingKind::RollForwardMismatch, new_series_step())
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_total_the_parts_and_the_sum_name_for_a_sum_mismatch() {
        let finding = Finding::SumMismatch {
            entity: entity(),
            period: Period::Instant {
                end: date(2026, 9, 26),
            },
            unit: usd(),
            dimensions: Dimensions::default(),
            concepts: vec![
                DebtMaturityConcept::LongTermDebtIncludingCurrentMaturities.element(),
                DebtMaturityConcept::DebtDueInYearOne.element(),
                DebtMaturityConcept::DebtDueAfterYearFive.element(),
            ],
            reason: "debt-maturities",
            confidence: Confidence::Computed,
        };

        let expected_result = Some(FindingRow {
            concepts: vec![
                "LongTermDebtIncludingCurrentMaturities".to_owned(),
                "DebtDueInYearOne".to_owned(),
                "DebtDueAfterYearFive".to_owned(),
            ],
            periods: vec![FindingPeriod {
                period_end: date(2026, 9, 26),
                quarters: 0,
                period_start: None,
            }],
            reason: Some("debt-maturities".to_owned()),
            confidence: Some(Confidence::Computed),
            unit: Some(usd()),
            ..finding_row(FindingKind::SumMismatch, new_series_step())
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_concept_the_period_of_report_and_the_filing_for_a_missing_required() {
        let finding = Finding::MissingRequired {
            entity: entity(),
            filing: filing("0000320193-26-000001"),
            concept: IncomeStatementConcept::Revenue.element(),
            period_end: date(2026, 9, 26),
            reason: Some(MissingReason::Untagged),
        };

        let expected_result = Some(FindingRow {
            concepts: vec!["Revenue".to_owned()],
            periods: vec![FindingPeriod {
                period_end: date(2026, 9, 26),
                quarters: 0,
                period_start: None,
            }],
            reason: Some("Untagged".to_owned()),
            filing: Some(filing("0000320193-26-000001")),
            ..finding_row(FindingKind::MissingRequired, new_series_step())
        });

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_finding_has_no_series_row() {
        let finding = Finding::UndeclaredFamily {
            filing: filing("0000320193-26-000001"),
            family: NamespaceFamily::new("xyz/2027").expect(PARSE),
        };

        let expected_result = None;

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_for_an_unmapped_row() {
        let finding = Finding::UnmappedRow {
            filing: filing("0000320193-26-000001"),
            row: "us-gaap:Revenues c-1".to_owned(),
            reason: InvalidValue::new("FactValue", InvalidValueReason::NotANumber, "n/a"),
        };

        let expected_result = None;

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_for_a_conflict() {
        let finding = Finding::Conflict {
            entity: entity(),
            key: full_key(),
            ranks: vec![1],
            standard_concept: Some(IncomeStatementConcept::Revenue.element()),
        };

        let expected_result = None;

        let result = FindingRow::from_series_finding(&finding, computed_at(), sample_run_columns());

        assert_eq!(result, expected_result);
    }
}
