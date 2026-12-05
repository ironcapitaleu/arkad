//! # Series Compare
//!
//! Provides [`compare_series()`], which turns the new rows and the current rows of one entity into
//! the rows that a series run writes.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use jiff::Timestamp;

use crate::datasets::{RunColumns, SeriesChange, SeriesCompareError, SeriesRow};
use crate::shared::row_digest::ByteForm;

/// Returns the rows that a series run writes for one entity, sorted by the bytes of their row key.
///
/// `current` holds the stored rows of the entity, in any order. The compare skips a row with no
/// `computed_at`, such as a finding of the filing step, because no series run wrote it. The current
/// row of a key is its row with the latest `computed_at`, unless that row is closed. Per key:
///
/// | Current row | New row | Written |
/// | ----------- | ------- | ------- |
/// | None | Present | The new row, [`SeriesChange::New`] |
/// | Present | Present, other compared part | The new row, [`SeriesChange::Changed`] |
/// | Present | Present, same compared part | Nothing |
/// | Present | None | A copy of the current row, [`SeriesChange::Closed`] |
///
/// Every written row gets `computed_at` and `run`.
///
/// # Errors
///
/// Returns:
/// - [`SeriesCompareError::UnexpectedLaterRow`] if a row of `current` has a `computed_at` after
///   `computed_at`, the start time of the run.
/// - [`SeriesCompareError::DuplicateRowKey`] if two rows of `new` have one row key.
///
/// # Examples
///
/// ```rust
/// use jiff::Timestamp;
/// use sec::datasets::{FindingRow, RunColumns, compare_series};
///
/// let current: Vec<FindingRow> = Vec::new();
/// let new: Vec<FindingRow> = Vec::new();
/// let run = RunColumns {
///     transform_version: 1,
///     execution_id: uuid::Uuid::nil(),
///     loaded_at: Timestamp::UNIX_EPOCH,
/// };
///
/// let expected_result: Vec<FindingRow> = Vec::new();
///
/// let result = compare_series(current, new, Timestamp::UNIX_EPOCH, run)
///     .expect("Given no rows, no current row is later and no two new rows share a key");
///
/// assert_eq!(result, expected_result);
/// ```
pub fn compare_series<R: SeriesRow>(
    current: Vec<R>,
    new: Vec<R>,
    computed_at: Timestamp,
    run: RunColumns,
) -> Result<Vec<R>, SeriesCompareError> {
    let mut open = current_rows(current, computed_at)?;
    let mut written = BTreeMap::new();
    for row in new {
        let key = row_key(&row);
        if written.contains_key(&key) {
            return Err(SeriesCompareError::duplicate_row_key(&key));
        }
        let change = match open.remove(&key) {
            None => Some(SeriesChange::New),
            Some(current) if compared(&current) == compared(&row) => None,
            Some(_) => Some(SeriesChange::Changed),
        };
        let row = change.map(|change| row.with_change(change, computed_at, run));
        written.insert(key, row);
    }
    for (key, row) in open {
        written.insert(
            key,
            Some(row.with_change(SeriesChange::Closed, computed_at, run)),
        );
    }
    Ok(written.into_values().flatten().collect())
}

/// Returns the current row of each key: the row of a series run with the latest `computed_at`,
/// unless it is closed.
///
/// Of two rows with one `computed_at`, the later row of `rows` wins. Fails if a row has a
/// `computed_at` after `computed_at`, the start time of the run.
fn current_rows<R: SeriesRow>(
    rows: Vec<R>,
    computed_at: Timestamp,
) -> Result<BTreeMap<Vec<u8>, R>, SeriesCompareError> {
    let mut latest: BTreeMap<Vec<u8>, R> = BTreeMap::new();
    for row in rows {
        let Some(row_computed_at) = row.computed_at() else {
            continue;
        };
        let key = row_key(&row);
        if row_computed_at > computed_at {
            return Err(SeriesCompareError::unexpected_later_row(
                &key,
                row_computed_at,
                computed_at,
            ));
        }
        match latest.entry(key) {
            Entry::Vacant(entry) => {
                entry.insert(row);
            }
            Entry::Occupied(mut entry) => {
                if row.computed_at() >= entry.get().computed_at() {
                    entry.insert(row);
                }
            }
        }
    }
    latest.retain(|_, row| !row.is_closed());
    Ok(latest)
}

/// Returns the bytes of the row key of the row.
fn row_key<R: SeriesRow>(row: &R) -> Vec<u8> {
    let mut byte_form = ByteForm::new();
    row.write_row_key(&mut byte_form);
    byte_form.into_bytes()
}

/// Returns the bytes of the compared part of the row.
fn compared<R: SeriesRow>(row: &R) -> Vec<u8> {
    let mut byte_form = ByteForm::new();
    row.write_compared(&mut byte_form);
    byte_form.into_bytes()
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use uuid::Uuid;
    use xbrl::core::confidence::Confidence;
    use xbrl::core::fact::Dimensions;
    use xbrl::core::finding::Finding;
    use xbrl::core::fiscal_period::FiscalPeriod;
    use xbrl::core::unit::Unit;

    use super::*;
    use crate::datasets::fixtures::{PARSE, entity, fact_row, filing, finding_row, revenue_fact};
    use crate::datasets::implementations::run_columns::sample_run_columns;
    use crate::datasets::{
        FactChange, FindingChange, FindingKind, FindingPeriod, FindingRow, FindingStep,
        StandardizedFactRow,
    };

    const COMPARE: &str =
        "Given new rows with distinct row keys, the compare should always succeed";

    /// Returns the time `millisecond` after 2026-11-07 06:00 UTC.
    fn time(millisecond: i64) -> Timestamp {
        Timestamp::from_millisecond(1_794_031_200_000 + millisecond).expect(PARSE)
    }

    /// Returns the run columns of the run that compares.
    fn this_run() -> RunColumns {
        RunColumns {
            execution_id: Uuid::from_u128(2),
            loaded_at: time(5),
            ..sample_run_columns()
        }
    }

    /// Returns a row of revenue for the fiscal year that ends on 2026-09-26.
    fn fact(value: &str, change: FactChange, computed_at: Timestamp) -> StandardizedFactRow {
        fact_row(revenue_fact(value), change, computed_at)
    }

    /// Returns a new row of the stored value, as the series step gives it.
    fn new_fact(value: &str) -> StandardizedFactRow {
        fact(value, FactChange::New, time(0))
    }

    /// Returns the row as the run writes it, with the change.
    fn written_fact(value: &str, change: FactChange) -> StandardizedFactRow {
        StandardizedFactRow {
            run: this_run(),
            ..fact(value, change, time(10))
        }
    }

    /// Returns a `Gap` of revenue at 2026-06-27, with the reason, as a series row.
    fn finding(reason: &str, change: FindingChange, computed_at: Timestamp) -> FindingRow {
        FindingRow {
            concepts: vec!["Revenue".to_owned()],
            periods: vec![FindingPeriod {
                period_end: date(2026, 6, 27),
                quarters: 1,
                period_start: None,
            }],
            reason: Some(reason.to_owned()),
            ..finding_row(
                FindingKind::Gap,
                FindingStep::Series {
                    change,
                    computed_at,
                },
            )
        }
    }

    /// Returns a new finding with the reason, as the series step gives it.
    fn new_finding(reason: &str) -> FindingRow {
        finding(reason, FindingChange::New, time(0))
    }

    /// Returns the finding as the run writes it, with the change.
    fn written_finding(reason: &str, change: FindingChange) -> FindingRow {
        FindingRow {
            run: this_run(),
            ..finding(reason, change, time(10))
        }
    }

    /// Runs the compare at `time(10)` with the run columns of this run.
    fn compare<R: SeriesRow>(current: Vec<R>, new: Vec<R>) -> Vec<R> {
        compare_series(current, new, time(10), this_run()).expect(COMPARE)
    }

    #[test]
    fn should_write_a_new_fact_when_the_key_has_no_current_row() {
        let current = Vec::new();
        let new = vec![new_fact("7")];

        let expected_result = vec![written_fact("7", FactChange::New)];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_a_new_fact_when_the_current_row_is_removed() {
        let current = vec![
            fact("7", FactChange::New, time(1)),
            fact("7", FactChange::Removed, time(2)),
        ];
        let new = vec![new_fact("7")];

        let expected_result = vec![written_fact("7", FactChange::New)];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_a_changed_fact_when_the_byte_form_differs() {
        let current = vec![fact("7", FactChange::New, time(1))];
        let new = vec![new_fact("8")];

        let expected_result = vec![written_fact("8", FactChange::Changed)];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_nothing_when_only_the_change_computed_at_and_run_columns_differ() {
        let current = vec![StandardizedFactRow {
            run: this_run(),
            ..fact("7", FactChange::Changed, time(1))
        }];
        let new = vec![new_fact("7")];

        let expected_result: Vec<StandardizedFactRow> = Vec::new();

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_compare_with_the_latest_row_when_the_key_has_several_rows() {
        let current = vec![
            fact("8", FactChange::Changed, time(2)),
            fact("7", FactChange::New, time(1)),
        ];
        let new = vec![new_fact("8")];

        let expected_result: Vec<StandardizedFactRow> = Vec::new();

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_compare_with_the_later_row_when_two_rows_share_a_computed_at() {
        let current = vec![
            fact("7", FactChange::New, time(1)),
            fact("8", FactChange::Changed, time(1)),
        ];
        let new = vec![new_fact("8")];

        let expected_result: Vec<StandardizedFactRow> = Vec::new();

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_a_removed_copy_when_the_run_gives_no_fact_for_a_current_key() {
        let current = vec![fact("7", FactChange::New, time(1))];
        let new = Vec::new();

        let expected_result = vec![written_fact("7", FactChange::Removed)];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_two_new_facts_share_a_row_key() {
        let current = Vec::new();
        let new = vec![new_fact("7"), new_fact("8")];

        let expected_result = Err(SeriesCompareError::duplicate_row_key(&row_key(&new_fact(
            "7",
        ))));

        let result = compare_series(current, new, time(10), this_run());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_current_row_is_later_than_the_run() {
        let current = vec![fact("7", FactChange::New, time(11))];
        let new = vec![new_fact("7")];

        let expected_result = Err(SeriesCompareError::unexpected_later_row(
            &row_key(&new_fact("7")),
            time(11),
            time(10),
        ));

        let result = compare_series(current, new, time(10), this_run());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_compare_with_the_current_row_when_it_has_the_computed_at_of_the_run() {
        let current = vec![fact("7", FactChange::New, time(10))];
        let new = vec![new_fact("7")];

        let expected_result: Vec<StandardizedFactRow> = Vec::new();

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_a_new_finding_when_the_key_has_no_open_finding() {
        let current = Vec::new();
        let new = vec![new_finding("Untagged")];

        let expected_result = vec![written_finding("Untagged", FindingChange::New)];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_a_new_finding_when_the_current_finding_is_resolved() {
        let current = vec![finding("Untagged", FindingChange::Resolved, time(1))];
        let new = vec![new_finding("Untagged")];

        let expected_result = vec![written_finding("Untagged", FindingChange::New)];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_a_changed_finding_when_the_reason_differs() {
        let current = vec![finding("Untagged", FindingChange::New, time(1))];
        let new = vec![new_finding("Conflict")];

        let expected_result = vec![written_finding("Conflict", FindingChange::Changed)];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    /// Returns a new `Gap` of revenue, as the series step gives it, in the unit with the
    /// dimensions.
    fn new_gap_in(unit: &str, dimensions: Dimensions) -> FindingRow {
        FindingRow {
            unit: Some(Unit::from_str(unit).expect(PARSE)),
            dimensions,
            ..new_finding("Untagged")
        }
    }

    /// Returns the `Gap` of [`new_gap_in`] as the run writes it, with the change `new`.
    fn written_gap_in(unit: &str, dimensions: Dimensions) -> FindingRow {
        FindingRow {
            unit: Some(Unit::from_str(unit).expect(PARSE)),
            dimensions,
            ..written_finding("Untagged", FindingChange::New)
        }
    }

    #[test]
    fn should_write_two_findings_when_two_new_gaps_differ_only_in_unit() {
        let current = Vec::new();
        let new = vec![
            new_gap_in("USD", Dimensions::default()),
            new_gap_in("CNY", Dimensions::default()),
        ];

        let expected_result = vec![
            written_gap_in("CNY", Dimensions::default()),
            written_gap_in("USD", Dimensions::default()),
        ];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_two_findings_when_two_new_gaps_differ_only_in_dimensions() {
        let segment =
            Dimensions::new([("StatementBusinessSegmentsAxis", "IPhoneMember")]).expect(PARSE);
        let current = Vec::new();
        let new = vec![
            new_gap_in("USD", segment.clone()),
            new_gap_in("USD", Dimensions::default()),
        ];

        let expected_result = vec![
            written_gap_in("USD", Dimensions::default()),
            written_gap_in("USD", segment),
        ];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    /// Returns a `MixedStarts` of `group`, as the series step gives it.
    fn new_mixed_starts(group: &str) -> FindingRow {
        FindingRow {
            kind: FindingKind::MixedStarts,
            ..new_finding(group)
        }
    }

    /// Returns the `MixedStarts` of [`new_mixed_starts`] as the run writes it, with the change
    /// `new`.
    fn written_mixed_starts(group: &str) -> FindingRow {
        FindingRow {
            kind: FindingKind::MixedStarts,
            ..written_finding(group, FindingChange::New)
        }
    }

    #[test]
    fn should_write_two_findings_when_two_new_mixed_starts_differ_only_in_the_reason() {
        let current = Vec::new();
        let new = vec![
            new_mixed_starts("operating-cash-flow"),
            new_mixed_starts("net-change-in-cash"),
        ];

        let expected_result = vec![
            written_mixed_starts("net-change-in-cash"),
            written_mixed_starts("operating-cash-flow"),
        ];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_a_changed_finding_when_the_confirming_filing_differs() {
        let current = vec![finding("Untagged", FindingChange::New, time(1))];
        let confirming = filing("0000320193-26-000001");
        let new = vec![FindingRow {
            confirmed_by: Some(confirming.clone()),
            ..new_finding("Untagged")
        }];

        let expected_result = vec![FindingRow {
            confirmed_by: Some(confirming),
            ..written_finding("Untagged", FindingChange::Changed)
        }];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_a_changed_finding_when_the_confidence_differs() {
        let current = vec![finding("Untagged", FindingChange::New, time(1))];
        let new = vec![FindingRow {
            confidence: Some(Confidence::Synonym),
            ..new_finding("Untagged")
        }];

        let expected_result = vec![FindingRow {
            confidence: Some(Confidence::Synonym),
            ..written_finding("Untagged", FindingChange::Changed)
        }];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_nothing_when_the_open_finding_is_given_again() {
        let current = vec![finding("Untagged", FindingChange::Changed, time(1))];
        let new = vec![new_finding("Untagged")];

        let expected_result: Vec<FindingRow> = Vec::new();

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_a_resolved_copy_when_the_run_does_not_give_an_open_finding_again() {
        let current = vec![finding("Untagged", FindingChange::New, time(1))];
        let new = Vec::new();

        let expected_result = vec![written_finding("Untagged", FindingChange::Resolved)];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_a_resolved_copy_when_a_late_report_covers_a_missing_report() {
        let missing_report = Finding::MissingReport {
            entity: entity(),
            period_end: date(2026, 6, 27),
            fiscal_period: FiscalPeriod::new("Q3").expect(PARSE),
            reason: None,
        };
        let open = FindingRow::from_series_finding(&missing_report, time(1), sample_run_columns())
            .expect("Given a `MissingReport`, the series step should always give a row");
        let current = vec![open];
        let new = Vec::new();

        let expected_result = vec![FindingRow {
            periods: vec![FindingPeriod {
                period_end: date(2026, 6, 27),
                quarters: 0,
                period_start: None,
            }],
            subject: Some("Q3".to_owned()),
            run: this_run(),
            ..finding_row(
                FindingKind::MissingReport,
                FindingStep::Series {
                    change: FindingChange::Resolved,
                    computed_at: time(10),
                },
            )
        }];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_sort_written_rows_by_row_key_when_the_run_writes_several_keys() {
        let current = Vec::new();
        let overlap = FindingRow {
            kind: FindingKind::Overlap,
            ..new_finding("Untagged")
        };
        let new = vec![overlap, new_finding("Untagged")];

        let expected_result = vec![
            written_finding("Untagged", FindingChange::New),
            FindingRow {
                kind: FindingKind::Overlap,
                ..written_finding("Untagged", FindingChange::New)
            },
        ];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_a_new_finding_when_the_current_row_is_a_finding_of_the_filing_step() {
        let current = vec![FindingRow {
            step: FindingStep::Filing,
            ..finding("Conflict", FindingChange::New, time(1))
        }];
        let new = vec![new_finding("Conflict")];

        let expected_result = vec![written_finding("Conflict", FindingChange::New)];

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_no_resolved_copy_when_the_only_current_row_is_a_finding_of_the_filing_step() {
        let current = vec![FindingRow {
            step: FindingStep::Filing,
            ..finding("Conflict", FindingChange::New, time(1))
        }];
        let new = Vec::new();

        let expected_result: Vec<FindingRow> = Vec::new();

        let result = compare(current, new);

        assert_eq!(result, expected_result);
    }
}
