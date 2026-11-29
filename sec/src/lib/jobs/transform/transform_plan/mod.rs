//! # Transform Plan
//!
//! Provides [`TransformPlan`], the units of one plan of a transform job in task order, and
//! [`PlannedUnit`], one unit of it.
//!
//! The plan is stored as JSON, for example
//! `{"units":[{"unit_key":"2024q1","size_in_bytes":81234567}]}`. Task `i` of the worker step takes
//! the unit at index `i`.

use serde::{Deserialize, Serialize};

/// The units of one transform plan, in task order.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TransformPlan {
    /// The units, one per task. Task `i` takes the unit at index `i`.
    pub units: Vec<PlannedUnit>,
}

/// One unit of a [`TransformPlan`]. The task builds the unit from every stored raw document of
/// its key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlannedUnit {
    /// The unit key: a Notes period, for example `2024q1`, or a filed date, for example
    /// `2026-10-27`.
    pub unit_key: String,
    /// The sum of the sizes of the Notes files of the unit, or 0 for a filed date, as the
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
        };

        let expected_result = r#"{"units":[{"unit_key":"2024q1","size_in_bytes":81234567},{"unit_key":"2023q4","size_in_bytes":70000000}]}"#;

        let result = serde_json::to_string(&plan)
            .expect("Given a plan of strings and integers, the encoding should always succeed");

        assert_eq!(result, expected_result);
    }
}
