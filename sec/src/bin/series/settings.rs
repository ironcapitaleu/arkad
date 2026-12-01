//! # Settings
//!
//! Provides the step of a run, as the environment variables name it, and the [`SettingError`] of
//! a variable that is unset or does not parse.

use std::fmt::{self, Display, Formatter};

use sec::jobs::plan::{LeaseTerms, PlanId};

use crate::constants::{
    ATTEMPTS_PER_TASK, JOB_STEP_ENV_VAR, PARALLEL_TASKS, PLAN_ENV_VAR, SERIES_MODE_ENV_VAR,
    TASK_ATTEMPT_ENV_VAR, TASK_COUNT_ENV_VAR, TASK_INDEX_ENV_VAR, TASK_TIMEOUT,
};

/// The values of the environment variables that the binary reads. `None` is an unset variable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Variables {
    /// `ARKAD_JOB_STEP`.
    pub job_step: Option<String>,
    /// `ARKAD_PLAN`.
    pub plan: Option<String>,
    /// `ARKAD_SERIES_MODE`.
    pub series_mode: Option<String>,
    /// `CLOUD_RUN_TASK_INDEX`.
    pub task_index: Option<String>,
    /// `CLOUD_RUN_TASK_COUNT`.
    pub task_count: Option<String>,
    /// `CLOUD_RUN_TASK_ATTEMPT`.
    pub task_attempt: Option<String>,
}

/// The step of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobStep {
    /// The plan step. `asks_for_base` is true if `ARKAD_SERIES_MODE` is `base`.
    Plan {
        /// Whether the operator asks for a base run.
        asks_for_base: bool,
    },
    /// One task of the worker step.
    Work(WorkTask),
}

/// What a task of the worker step reads from the variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkTask {
    /// The plan of the worker step.
    pub plan_id: PlanId,
    /// The index of the task, from 0.
    pub task_index: u16,
    /// The number of tasks of the execution.
    pub task_count: u16,
    /// The attempt of the task, from 0. 0 if `CLOUD_RUN_TASK_ATTEMPT` is unset.
    pub attempt: u32,
}

/// Error of a variable that is unset or does not parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingError {
    /// A required variable is unset.
    MissingSetting {
        /// The name of the variable.
        variable: &'static str,
    },
    /// A variable holds a value that does not parse.
    InvalidSetting {
        /// The name of the variable.
        variable: &'static str,
        /// The value of the variable.
        value: String,
    },
}

impl Display for SettingError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingSetting { variable } => {
                write!(f, "[MissingSetting] Variable '{variable}' is unset")
            }
            Self::InvalidSetting { variable, value } => write!(
                f,
                "[InvalidSetting] Variable '{variable}' holds no valid value, Input: '{value}'"
            ),
        }
    }
}

impl JobStep {
    /// Returns the step that `variables` name.
    ///
    /// # Errors
    ///
    /// Returns the [`SettingError`] of the first variable of the step that is unset or does not
    /// parse.
    pub fn from_variables(variables: &Variables) -> Result<Self, SettingError> {
        match required(JOB_STEP_ENV_VAR, variables.job_step.as_ref())? {
            "plan" => Ok(Self::Plan {
                asks_for_base: match variables.series_mode.as_deref() {
                    None => false,
                    Some("base") => true,
                    Some(value) => return Err(invalid(SERIES_MODE_ENV_VAR, value)),
                },
            }),
            "work" => Ok(Self::Work(WorkTask {
                plan_id: parsed(PLAN_ENV_VAR, variables.plan.as_ref(), |plan| {
                    PlanId::new(plan).ok()
                })?,
                task_index: number(TASK_INDEX_ENV_VAR, variables.task_index.as_ref())?,
                task_count: number(TASK_COUNT_ENV_VAR, variables.task_count.as_ref())?,
                attempt: match &variables.task_attempt {
                    None => 0,
                    attempt => number(TASK_ATTEMPT_ENV_VAR, attempt.as_ref())?,
                },
            })),
            value => Err(invalid(JOB_STEP_ENV_VAR, value)),
        }
    }
}

/// Returns the lease terms of the series job.
pub const fn lease_terms() -> LeaseTerms {
    LeaseTerms {
        parallel_tasks: PARALLEL_TASKS,
        task_timeout: TASK_TIMEOUT,
        attempts_per_task: ATTEMPTS_PER_TASK,
    }
}

/// Returns the value of a required variable.
fn required<'v>(
    variable: &'static str,
    value: Option<&'v String>,
) -> Result<&'v str, SettingError> {
    value
        .map(String::as_str)
        .ok_or(SettingError::MissingSetting { variable })
}

/// Returns the parsed value of a required variable.
fn parsed<T>(
    variable: &'static str,
    value: Option<&String>,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<T, SettingError> {
    let value = required(variable, value)?;
    parse(value).ok_or_else(|| invalid(variable, value))
}

/// Returns the number in a required variable.
fn number<T: std::str::FromStr>(
    variable: &'static str,
    value: Option<&String>,
) -> Result<T, SettingError> {
    parsed(variable, value, |value| value.parse().ok())
}

/// Returns the error of a variable whose value does not parse.
fn invalid(variable: &'static str, value: &str) -> SettingError {
    SettingError::InvalidSetting {
        variable,
        value: value.to_owned(),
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
            task_count: Some("64".to_owned()),
            task_attempt: Some("1".to_owned()),
            ..Variables::default()
        }
    }

    fn plan_variables(series_mode: Option<&str>) -> Variables {
        Variables {
            job_step: Some("plan".to_owned()),
            series_mode: series_mode.map(str::to_owned),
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
            task_count: 64,
            attempt: 1,
        }));

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_a_task_index_above_u16_when_the_step_is_work() {
        let variables = Variables {
            task_index: Some("65536".to_owned()),
            ..work_variables()
        };

        let expected_result = Err(SettingError::InvalidSetting {
            variable: TASK_INDEX_ENV_VAR,
            value: "65536".to_owned(),
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_missing_setting_when_the_plan_is_unset() {
        let variables = Variables {
            plan: None,
            ..work_variables()
        };

        let expected_result = Err(SettingError::MissingSetting {
            variable: PLAN_ENV_VAR,
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ask_for_a_base_when_the_series_mode_is_base() {
        let variables = plan_variables(Some("base"));

        let expected_result = Ok(JobStep::Plan {
            asks_for_base: true,
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ask_for_no_base_when_the_series_mode_is_unset() {
        let variables = plan_variables(None);

        let expected_result = Ok(JobStep::Plan {
            asks_for_base: false,
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_series_mode_is_not_base() {
        let variables = plan_variables(Some("delta"));

        let expected_result = Err(SettingError::InvalidSetting {
            variable: SERIES_MODE_ENV_VAR,
            value: "delta".to_owned(),
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_step_is_unknown() {
        let variables = Variables {
            job_step: Some("release".to_owned()),
            ..Variables::default()
        };

        let expected_result = Err(SettingError::InvalidSetting {
            variable: JOB_STEP_ENV_VAR,
            value: "release".to_owned(),
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }
}
