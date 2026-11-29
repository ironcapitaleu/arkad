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
        /// Whether `ARKAD_UNITS` is `all`.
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

/// A variable of a run that is unset, or holds a value that does not parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingError {
    /// The variable is unset.
    MissingSetting {
        /// The name of the variable.
        variable: &'static str,
    },
    /// The variable holds a value that does not parse.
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
    /// The plan step reads `ARKAD_UNITS`: `all`, or unset. A task of the worker step reads
    /// `ARKAD_PLAN`, `CLOUD_RUN_TASK_INDEX`, `CLOUD_RUN_TASK_COUNT`, and `CLOUD_RUN_TASK_ATTEMPT`.
    /// An unset attempt is 0.
    ///
    /// # Errors
    ///
    /// Returns [`SettingError::MissingSetting`] for the first variable it needs that is unset, and
    /// [`SettingError::InvalidSetting`] for the first variable whose value does not parse.
    pub fn from_variables(variables: &Variables) -> Result<Self, SettingError> {
        match required(JOB_STEP_ENV_VAR, variables.job_step.as_ref())? {
            "plan" => match variables.units.as_deref() {
                None => Ok(Self::Plan { all_units: false }),
                Some("all") => Ok(Self::Plan { all_units: true }),
                Some(value) => Err(invalid(UNITS_ENV_VAR, value)),
            },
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

/// Returns the value of a variable that must be set.
fn required<'v>(
    variable: &'static str,
    value: Option<&'v String>,
) -> Result<&'v str, SettingError> {
    value
        .map(String::as_str)
        .ok_or(SettingError::MissingSetting { variable })
}

/// Parses a variable that must be set.
fn parsed<T>(
    variable: &'static str,
    value: Option<&String>,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<T, SettingError> {
    let value = required(variable, value)?;
    parse(value).ok_or_else(|| invalid(variable, value))
}

/// Parses a variable that holds a number.
fn number(variable: &'static str, value: Option<&String>) -> Result<u32, SettingError> {
    parsed(variable, value, |value| value.parse().ok())
}

/// Returns the [`SettingError::InvalidSetting`] of a variable.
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

    fn plan_id() -> PlanId {
        PlanId::new("2026-11-29T111500.250Z")
            .expect("Given a hardcoded valid plan ID, parsing should always succeed")
    }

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

    fn plan_variables(units: Option<&str>) -> Variables {
        Variables {
            job_step: Some("plan".to_owned()),
            units: units.map(str::to_owned),
            ..Variables::default()
        }
    }

    #[test]
    fn should_read_every_value_of_the_task_when_the_step_is_work() {
        let variables = work_variables();

        let expected_result = Ok(JobStep::Work(WorkTask {
            plan_id: plan_id(),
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

        let expected_result = Ok(JobStep::Work(WorkTask {
            plan_id: plan_id(),
            task_index: 3,
            task_count: 80,
            attempt: 0,
        }));

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_missing_setting_when_the_plan_id_is_unset() {
        let variables = Variables {
            plan: None,
            ..work_variables()
        };

        let expected_result = Err(SettingError::MissingSetting {
            variable: "ARKAD_PLAN",
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_missing_setting_when_the_task_count_is_unset() {
        let variables = Variables {
            task_count: None,
            ..work_variables()
        };

        let expected_result = Err(SettingError::MissingSetting {
            variable: "CLOUD_RUN_TASK_COUNT",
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

        let expected_result = Err(SettingError::InvalidSetting {
            variable: "CLOUD_RUN_TASK_INDEX",
            value: "first".to_owned(),
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_attempt_is_no_number() {
        let variables = Variables {
            task_attempt: Some(String::new()),
            ..work_variables()
        };

        let expected_result = Err(SettingError::InvalidSetting {
            variable: "CLOUD_RUN_TASK_ATTEMPT",
            value: String::new(),
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_every_unit_when_the_units_are_all() {
        let variables = plan_variables(Some("all"));

        let expected_result = Ok(JobStep::Plan { all_units: true });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_plan_step_without_all_units_when_the_units_are_unset() {
        let variables = plan_variables(None);

        let expected_result = Ok(JobStep::Plan { all_units: false });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_units_are_not_all() {
        let variables = plan_variables(Some("new"));

        let expected_result = Err(SettingError::InvalidSetting {
            variable: "ARKAD_UNITS",
            value: "new".to_owned(),
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_missing_setting_when_the_step_is_unset() {
        let variables = Variables::default();

        let expected_result = Err(SettingError::MissingSetting {
            variable: "ARKAD_JOB_STEP",
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_step_is_neither_plan_nor_work() {
        let variables = Variables {
            job_step: Some("bogus".to_owned()),
            ..Variables::default()
        };

        let expected_result = Err(SettingError::InvalidSetting {
            variable: "ARKAD_JOB_STEP",
            value: "bogus".to_owned(),
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_value_when_the_setting_is_invalid() {
        let error = SettingError::InvalidSetting {
            variable: "CLOUD_RUN_TASK_INDEX",
            value: "first".to_owned(),
        };

        let expected_result =
            "[InvalidSetting] Variable 'CLOUD_RUN_TASK_INDEX' holds no valid value, Input: 'first'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_say_that_the_variable_is_unset_when_the_setting_is_missing() {
        let error = SettingError::MissingSetting {
            variable: "ARKAD_PLAN",
        };

        let expected_result = "[MissingSetting] Variable 'ARKAD_PLAN' is unset";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}
