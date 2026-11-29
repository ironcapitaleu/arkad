//! # Settings
//!
//! Provides [`JobStep`], the step that the environment of a run names, and the parsers of its
//! variables. Each parser takes the value of a variable, so a test needs no environment.

use std::fmt::{self, Display, Formatter};

use sec::jobs::plan::PlanId;

use crate::constants::{
    JOB_STEP_ENV_VAR, PLAN_ENV_VAR, TASK_ATTEMPT_ENV_VAR, TASK_COUNT_ENV_VAR, TASK_INDEX_ENV_VAR,
    UNITS_ENV_VAR,
};

/// The step of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobStep {
    /// The plan step, with the units it takes.
    Plan {
        /// Whether the step takes every stored unit, from `ARKAD_UNITS=all`.
        all_units: bool,
    },
    /// One task of the worker step.
    Work(WorkTask),
}

/// One task of the worker step, as Cloud Run and the workflow name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkTask {
    /// The plan of the worker step.
    pub plan_id: PlanId,
    /// The index of the task, from 0.
    pub task_index: u32,
    /// The number of tasks of the execution.
    pub task_count: u32,
    /// The attempt of the task, from 0.
    pub attempt: u32,
}

/// A variable that holds no valid value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidSetting {
    /// The name of the variable.
    pub variable: &'static str,
    /// The value of the variable, or empty if it is unset.
    pub value: String,
}

impl Display for InvalidSetting {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[InvalidSetting] Variable '{}' holds no valid value, Reason: '{}'",
            self.variable, self.value
        )
    }
}

/// The values of the variables of a run. A field is `None` if its variable is unset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Variables {
    /// `ARKAD_JOB_STEP`.
    pub job_step: Option<String>,
    /// `ARKAD_UNITS`.
    pub units: Option<String>,
    /// `ARKAD_PLAN`.
    pub plan: Option<String>,
    /// `CLOUD_RUN_TASK_INDEX`.
    pub task_index: Option<String>,
    /// `CLOUD_RUN_TASK_COUNT`.
    pub task_count: Option<String>,
    /// `CLOUD_RUN_TASK_ATTEMPT`.
    pub task_attempt: Option<String>,
}

impl JobStep {
    /// Returns the step that `variables` name.
    ///
    /// The plan step reads `ARKAD_UNITS`. A task of the worker step reads `ARKAD_PLAN`,
    /// `CLOUD_RUN_TASK_INDEX`, `CLOUD_RUN_TASK_COUNT`, and `CLOUD_RUN_TASK_ATTEMPT`. An unset
    /// attempt is 0.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidSetting`] for the first variable that holds no valid value.
    pub fn from_variables(variables: &Variables) -> Result<Self, InvalidSetting> {
        match variables.job_step.as_deref() {
            Some("plan") => match variables.units.as_deref().unwrap_or_default() {
                "" => Ok(Self::Plan { all_units: false }),
                "all" => Ok(Self::Plan { all_units: true }),
                _ => Err(invalid(UNITS_ENV_VAR, variables.units.as_ref())),
            },
            Some("work") => Ok(Self::Work(WorkTask {
                plan_id: variables
                    .plan
                    .as_deref()
                    .and_then(|plan| PlanId::new(plan).ok())
                    .ok_or_else(|| invalid(PLAN_ENV_VAR, variables.plan.as_ref()))?,
                task_index: number(TASK_INDEX_ENV_VAR, variables.task_index.as_ref())?,
                task_count: number(TASK_COUNT_ENV_VAR, variables.task_count.as_ref())?,
                attempt: match &variables.task_attempt {
                    None => 0,
                    attempt => number(TASK_ATTEMPT_ENV_VAR, attempt.as_ref())?,
                },
            })),
            _ => Err(invalid(JOB_STEP_ENV_VAR, variables.job_step.as_ref())),
        }
    }
}

/// Parses a variable that holds a number.
fn number(variable: &'static str, value: Option<&String>) -> Result<u32, InvalidSetting> {
    value
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| invalid(variable, value))
}

/// Returns the [`InvalidSetting`] of a variable.
fn invalid(variable: &'static str, value: Option<&String>) -> InvalidSetting {
    InvalidSetting {
        variable,
        value: value.cloned().unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn work_variables() -> Variables {
        Variables {
            job_step: Some("work".to_owned()),
            plan: Some("2026-11-29T111500.250Z".to_owned()),
            task_index: Some("3".to_owned()),
            task_count: Some("80".to_owned()),
            task_attempt: Some("1".to_owned()),
            ..Variables::default()
        }
    }

    #[test]
    fn should_read_every_value_of_the_task_when_the_step_is_work() {
        let variables = work_variables();

        let expected_result = Ok(JobStep::Work(WorkTask {
            plan_id: PlanId::new("2026-11-29T111500.250Z")
                .expect("Given a hardcoded valid plan ID, parsing should always succeed"),
            task_index: 3,
            task_count: 80,
            attempt: 1,
        }));

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_attempt_0_when_the_attempt_is_unset() {
        let variables = Variables {
            task_attempt: None,
            ..work_variables()
        };

        let expected_result = Some(0);

        let result = match JobStep::from_variables(&variables) {
            Ok(JobStep::Work(task)) => Some(task.attempt),
            _ => None,
        };

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_plan_id_is_missing() {
        let variables = Variables {
            plan: None,
            ..work_variables()
        };

        let expected_result = Err(InvalidSetting {
            variable: "ARKAD_PLAN",
            value: String::new(),
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_task_index_is_no_number() {
        let variables = Variables {
            task_index: Some("first".to_owned()),
            ..work_variables()
        };

        let expected_result = Err(InvalidSetting {
            variable: "CLOUD_RUN_TASK_INDEX",
            value: "first".to_owned(),
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_every_unit_when_the_units_are_all() {
        let variables = Variables {
            job_step: Some("plan".to_owned()),
            units: Some("all".to_owned()),
            ..Variables::default()
        };

        let expected_result = Ok(JobStep::Plan { all_units: true });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_step_is_unset() {
        let variables = Variables::default();

        let expected_result = Err(InvalidSetting {
            variable: "ARKAD_JOB_STEP",
            value: String::new(),
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }
}
