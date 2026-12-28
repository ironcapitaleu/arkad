//! # Filing Finding
//!
//! Provides [`FindingRow::from_filing_finding`], the row of a finding of one filing, and
//! [`FindingRow::rounded_value`], the row of a value that the row build rounds.

use bigdecimal::BigDecimal;
use xbrl::core::fact::{Dimensions, FactKey};
use xbrl::core::filing::EntityId;
use xbrl::core::finding::Finding;

use super::{FindingKind, FindingPeriod, FindingRow, FindingStep};
use crate::datasets::RunColumns;

impl FindingRow {
    /// Returns the row of a finding of the parse or the standardize filing step, with
    /// `step = filing`.
    ///
    /// - `UndeclaredFamily`: `subject` holds the family.
    /// - `UnmappedRow`: `subject` holds the row as the parser prints it, and `reason` the name of
    ///   the rule the row breaks, for example `NotANumber`.
    /// - `InvalidLabelFile`: `reason` holds the error of the UTF-8 decoder or of the XML parser.
    /// - `InvalidCalculationFile`: `reason` holds the error of the UTF-8 decoder or of the XML parser, or
    ///   the rule that a link, a locator, or an arc breaks.
    /// - `NotReported`: `concepts` holds the standard concept without a line.
    /// - `Conflict`: `concepts` holds the as-is concept, then the standard concept if a plug-in
    ///   maps it. `periods` holds the period of the value key, with no `period_start`, because the
    ///   value key holds no start. `unit` and `dimensions` hold those of the value key.
    ///
    /// A parser finding names no entity, so its row takes `entity`, the entity of the filing. A
    /// `Conflict` row takes the entity of the finding.
    /// Returns `None` for a kind of the series step, such as `Gap`.
    #[must_use]
    pub fn from_filing_finding(
        finding: &Finding,
        entity: &EntityId,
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
            step: FindingStep::Filing,
            run,
        };
        match finding {
            Finding::UndeclaredFamily { filing, family } => Some(Self {
                subject: Some(family.to_string()),
                filing: Some(filing.clone()),
                ..row(FindingKind::UndeclaredFamily, entity)
            }),
            Finding::UnmappedRow {
                filing,
                row: source_row,
                reason,
            } => Some(Self {
                subject: Some(source_row.clone()),
                reason: Some(reason.reason.name().to_owned()),
                filing: Some(filing.clone()),
                ..row(FindingKind::UnmappedRow, entity)
            }),
            Finding::InvalidLabelFile { filing, reason } => Some(Self {
                reason: Some(reason.clone()),
                filing: Some(filing.clone()),
                ..row(FindingKind::InvalidLabelFile, entity)
            }),
            Finding::InvalidCalculationFile { filing, reason } => Some(Self {
                reason: Some(reason.clone()),
                filing: Some(filing.clone()),
                ..row(FindingKind::InvalidCalculationFile, entity)
            }),
            Finding::NotReported { filing, concept } => Some(Self {
                concepts: vec![concept.name().to_owned()],
                filing: Some(filing.clone()),
                ..row(FindingKind::NotReported, entity)
            }),
            Finding::Conflict {
                entity: conflict_entity,
                key,
                standard_concept,
                ..
            } => Some(Self {
                concepts: std::iter::once(key.concept.to_string())
                    .chain(standard_concept.map(|concept| concept.name().to_owned()))
                    .collect(),
                periods: vec![FindingPeriod {
                    period_end: key.period_end,
                    quarters: key.quarters,
                    period_start: None,
                }],
                unit: key.unit.clone(),
                dimensions: key.dimensions.clone(),
                filing: Some(key.filing.clone()),
                ..row(FindingKind::Conflict, conflict_entity)
            }),
            _ => None,
        }
    }

    /// Returns the `RoundedValue` row of the fact with the value key `key`, whose filed value
    /// `filed` has more than 10 digits after the point.
    ///
    /// `concepts` holds the as-is concept, and `subject` the filed value. `periods`, `unit`, and
    /// `dimensions` hold those of the value key, as for a `Conflict`.
    #[must_use]
    pub fn rounded_value(
        entity: &EntityId,
        key: &FactKey,
        filed: &BigDecimal,
        run: RunColumns,
    ) -> Self {
        Self {
            kind: FindingKind::RoundedValue,
            entity: entity.clone(),
            concepts: vec![key.concept.to_string()],
            periods: vec![FindingPeriod {
                period_end: key.period_end,
                quarters: key.quarters,
                period_start: None,
            }],
            unit: key.unit.clone(),
            dimensions: key.dimensions.clone(),
            subject: Some(filed.to_string()),
            reason: None,
            filing: Some(key.filing.clone()),
            confirmed_by: None,
            confidence: None,
            step: FindingStep::Filing,
            run,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use xbrl::core::concept::{ConceptName, NamespaceFamily};
    use xbrl::core::elements::IncomeStatementConcept;
    use xbrl::core::fact::{Dimensions, FactKey};
    use xbrl::core::invalid_value::{InvalidValue, InvalidValueReason};
    use xbrl::core::unit::Unit;

    use super::*;
    use crate::datasets::fixtures::{PARSE, filing};
    use crate::datasets::implementations::run_columns::sample_run_columns;

    fn entity() -> EntityId {
        EntityId::new("sec", "320193").expect(PARSE)
    }

    /// The row of the filing `0000320193-26-000001` about [`entity`], with no optional column set.
    fn filing_row(kind: FindingKind) -> FindingRow {
        FindingRow {
            kind,
            entity: entity(),
            concepts: Vec::new(),
            periods: Vec::new(),
            unit: None,
            dimensions: Dimensions::default(),
            subject: None,
            reason: None,
            filing: Some(filing("0000320193-26-000001")),
            confirmed_by: None,
            confidence: None,
            step: FindingStep::Filing,
            run: sample_run_columns(),
        }
    }

    fn conflict(standard_concept: bool) -> Finding {
        Finding::Conflict {
            entity: entity(),
            key: FactKey {
                filing: filing("0000320193-26-000001"),
                concept: ConceptName::new(
                    NamespaceFamily::new("us-gaap").expect(PARSE),
                    "Revenues",
                )
                .expect(PARSE),
                taxonomy_version: None,
                period_end: date(2026, 9, 26),
                quarters: 4,
                unit: Some(Unit::from_str("USD").expect(PARSE)),
                dimensions: Dimensions::new([("StatementBusinessSegmentsAxis", "IPhoneMember")])
                    .expect(PARSE),
                copy_rank: 0,
            },
            ranks: vec![1],
            standard_concept: standard_concept.then(|| IncomeStatementConcept::Revenue.element()),
        }
    }

    #[test]
    fn should_hold_the_family_as_subject_for_an_undeclared_family() {
        let finding = Finding::UndeclaredFamily {
            filing: filing("0000320193-26-000001"),
            family: NamespaceFamily::new("xyz/2027").expect(PARSE),
        };

        let expected_result = Some(FindingRow {
            subject: Some("xyz/2027".to_owned()),
            ..filing_row(FindingKind::UndeclaredFamily)
        });

        let result = FindingRow::from_filing_finding(&finding, &entity(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_row_and_the_rule_name_for_an_unmapped_row() {
        let finding = Finding::UnmappedRow {
            filing: filing("0000320193-26-000001"),
            row: "num.tsv Revenues us-gaap/2026 2026-09-30 1 USD 0x00000000 0".to_owned(),
            reason: InvalidValue::new(
                "NumRow",
                InvalidValueReason::NoMatchingRow("dim.tsv"),
                "0xff",
            ),
        };

        let expected_result = Some(FindingRow {
            subject: Some("num.tsv Revenues us-gaap/2026 2026-09-30 1 USD 0x00000000 0".to_owned()),
            reason: Some("NoMatchingRow".to_owned()),
            ..filing_row(FindingKind::UnmappedRow)
        });

        let result = FindingRow::from_filing_finding(&finding, &entity(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_standard_concept_for_a_line_that_the_filing_does_not_report() {
        let finding = Finding::NotReported {
            filing: filing("0000320193-26-000001"),
            concept: IncomeStatementConcept::OperatingIncome.element(),
        };

        let expected_result = Some(FindingRow {
            concepts: vec!["OperatingIncome".to_owned()],
            ..filing_row(FindingKind::NotReported)
        });

        let result = FindingRow::from_filing_finding(&finding, &entity(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_error_as_reason_for_an_invalid_label_file() {
        let finding = Finding::InvalidLabelFile {
            filing: filing("0000320193-26-000001"),
            reason: "the root node was opened but never closed".to_owned(),
        };

        let expected_result = Some(FindingRow {
            reason: Some("the root node was opened but never closed".to_owned()),
            ..filing_row(FindingKind::InvalidLabelFile)
        });

        let result = FindingRow::from_filing_finding(&finding, &entity(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_error_as_reason_for_an_invalid_calculation_file() {
        let finding = Finding::InvalidCalculationFile {
            filing: filing("0000320193-26-000001"),
            reason: "an arc has no weight".to_owned(),
        };

        let expected_result = Some(FindingRow {
            reason: Some("an arc has no weight".to_owned()),
            ..filing_row(FindingKind::InvalidCalculationFile)
        });

        let result = FindingRow::from_filing_finding(&finding, &entity(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_both_concepts_and_the_period_for_a_conflict_with_a_standard_concept() {
        let finding = conflict(true);

        let expected_result = Some(FindingRow {
            concepts: vec!["us-gaap:Revenues".to_owned(), "Revenue".to_owned()],
            periods: vec![FindingPeriod {
                period_end: date(2026, 9, 26),
                quarters: 4,
                period_start: None,
            }],
            unit: Some(Unit::from_str("USD").expect(PARSE)),
            dimensions: Dimensions::new([("StatementBusinessSegmentsAxis", "IPhoneMember")])
                .expect(PARSE),
            ..filing_row(FindingKind::Conflict)
        });

        let result = FindingRow::from_filing_finding(&finding, &entity(), sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_only_the_as_is_concept_for_a_conflict_without_a_standard_concept() {
        let finding = conflict(false);

        let expected_result = Some(vec!["us-gaap:Revenues".to_owned()]);

        let result = FindingRow::from_filing_finding(&finding, &entity(), sample_run_columns())
            .map(|row| row.concepts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_entity_of_the_finding_for_a_conflict() {
        let finding = conflict(true);
        let other_entity = EntityId::new("sec", "1").expect(PARSE);

        let expected_result = Some(entity());

        let result = FindingRow::from_filing_finding(&finding, &other_entity, sample_run_columns())
            .map(|row| row.entity);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_as_is_concept_and_the_filed_value_for_a_rounded_value() {
        let Finding::Conflict { key, .. } = conflict(false) else {
            unreachable!("Given `conflict`, the finding is always a `Conflict`")
        };
        let filed = BigDecimal::from_str("0.0833333333333333").expect(PARSE);

        let expected_result = FindingRow {
            concepts: vec!["us-gaap:Revenues".to_owned()],
            periods: vec![FindingPeriod {
                period_end: date(2026, 9, 26),
                quarters: 4,
                period_start: None,
            }],
            unit: Some(Unit::from_str("USD").expect(PARSE)),
            dimensions: Dimensions::new([("StatementBusinessSegmentsAxis", "IPhoneMember")])
                .expect(PARSE),
            subject: Some("0.0833333333333333".to_owned()),
            ..filing_row(FindingKind::RoundedValue)
        };

        let result = FindingRow::rounded_value(&entity(), &key, &filed, sample_run_columns());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_for_a_finding_of_the_series_step() {
        let finding = Finding::MissingRequired {
            entity: entity(),
            filing: filing("0000320193-26-000001"),
            concept: IncomeStatementConcept::Revenue.element(),
            period_end: date(2026, 9, 26),
            reason: None,
        };

        let expected_result = None;

        let result = FindingRow::from_filing_finding(&finding, &entity(), sample_run_columns());

        assert_eq!(result, expected_result);
    }
}
