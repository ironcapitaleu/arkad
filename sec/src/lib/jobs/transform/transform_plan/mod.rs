//! # Transform Plan
//!
//! Provides [`TransformPlan`], the units of one plan of a transform job in task order and the
//! fields of its run, [`PlannedUnit`], one unit of it, and [`FiledDateRange`], the range of filed
//! dates that a run lists.
//!
//! The plan is stored as JSON, for example
//! `{"units":[{"unit_key":"2026-10-27","size_in_bytes":0}],"ingestion_mode":"incremental"}`. Task
//! `i` of the worker step takes the unit at index `i`. A plan without an ingestion mode or a range
//! has no field of it, and a stored plan without the field reads as a plan without it.

use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use storage::implementations::repository::filesystem::IngestionMode;

/// The units of one transform plan, in task order, and the ingestion mode of its run.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TransformPlan {
    /// The units, one per task. Task `i` takes the unit at index `i`.
    pub units: Vec<PlannedUnit>,
    /// The ingestion mode in which the worker step writes every unit, or `None` if each unit takes
    /// the mode of its raw documents, as a Notes unit does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ingestion_mode: Option<IngestionMode>,
    /// The range of the days of the daily indexes that the plan step listed, or `None` if the run
    /// listed the window of days, every stored filing, or the Notes files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filed_date_range: Option<FiledDateRange>,
}

/// A range of days of the daily indexes, from `first_day` through `last_day`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FiledDateRange {
    /// The first day of the range.
    pub first_day: Date,
    /// The last day of the range.
    pub last_day: Date,
}

impl FiledDateRange {
    /// Returns each day of the range, oldest first. A range whose first day comes after
    /// its last day has no date.
    #[must_use]
    pub fn days(self) -> Vec<Date> {
        self.first_day
            .series(1.day())
            .take_while(|day| *day <= self.last_day)
            .collect()
    }
}

/// One unit of a [`TransformPlan`]. The task builds the unit from every stored raw document of
/// its key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlannedUnit {
    /// The unit key: a Notes period, for example `2024q1`, or the day of a daily index, for
    /// example `2026-10-27`.
    pub unit_key: String,
    /// The sum of the sizes of the Notes files of the unit, or 0 for a filing day, as the
    /// reference of a filing names no size.
    pub size_in_bytes: u64,
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_print_the_units_in_task_order_when_encoding_the_plan_as_json() {
        let plan = TransformPlan {
            units: vec![
                PlannedUnit {
                    unit_key: "2024q1".to_owned(),
                    size_in_bytes: 81_234_567,
                },
                PlannedUnit {
                    unit_key: "2023q4".to_owned(),
                    size_in_bytes: 70_000_000,
                },
            ],
            ingestion_mode: None,
            filed_date_range: None,
        };

        let expected_result = r#"{"units":[{"unit_key":"2024q1","size_in_bytes":81234567},{"unit_key":"2023q4","size_in_bytes":70000000}]}"#;

        let result = serde_json::to_string(&plan)
            .expect("Given a plan of strings and integers, the encoding should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_ingestion_mode_after_the_units_when_the_plan_holds_a_mode() {
        let plan = TransformPlan {
            units: vec![PlannedUnit {
                unit_key: "2026-10-27".to_owned(),
                size_in_bytes: 0,
            }],
            ingestion_mode: Some(IngestionMode::Backfill),
            filed_date_range: None,
        };

        let expected_result = r#"{"units":[{"unit_key":"2026-10-27","size_in_bytes":0}],"ingestion_mode":"backfill"}"#;

        let result = serde_json::to_string(&plan).expect(
            "Given a plan of strings, integers, and a mode, the encoding should always succeed",
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_no_ingestion_mode_when_the_stored_plan_has_no_mode_field() {
        let stored = r#"{"units":[{"unit_key":"2026-10-27","size_in_bytes":0}]}"#;

        let expected_result = TransformPlan {
            units: vec![PlannedUnit {
                unit_key: "2026-10-27".to_owned(),
                size_in_bytes: 0,
            }],
            ingestion_mode: None,
            filed_date_range: None,
        };

        let result: TransformPlan = serde_json::from_str(stored)
            .expect("Given the JSON of a plan without a mode, the decoding should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_range_after_the_mode_when_the_plan_holds_a_range() {
        let plan = TransformPlan {
            units: vec![PlannedUnit {
                unit_key: "2026-10-27".to_owned(),
                size_in_bytes: 0,
            }],
            ingestion_mode: Some(IngestionMode::Incremental),
            filed_date_range: Some(FiledDateRange {
                first_day: jiff::civil::date(2026, 10, 26),
                last_day: jiff::civil::date(2026, 10, 27),
            }),
        };

        let expected_result = r#"{"units":[{"unit_key":"2026-10-27","size_in_bytes":0}],"ingestion_mode":"incremental","filed_date_range":{"first_day":"2026-10-26","last_day":"2026-10-27"}}"#;

        let result = serde_json::to_string(&plan)
            .expect("Given a plan of strings, integers, a mode, and dates, the encoding should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_every_day_from_the_first_through_the_last_for_a_range() {
        let range = FiledDateRange {
            first_day: jiff::civil::date(2026, 10, 30),
            last_day: jiff::civil::date(2026, 11, 2),
        };

        let expected_result = vec![
            jiff::civil::date(2026, 10, 30),
            jiff::civil::date(2026, 10, 31),
            jiff::civil::date(2026, 11, 1),
            jiff::civil::date(2026, 11, 2),
        ];

        let result = range.days();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_day_when_the_first_day_comes_after_the_last_day() {
        let range = FiledDateRange {
            first_day: jiff::civil::date(2026, 11, 2),
            last_day: jiff::civil::date(2026, 11, 1),
        };

        let expected_result: Vec<Date> = Vec::new();

        let result = range.days();

        assert_eq!(result, expected_result);
    }
}
