//! # Settings
//!
//! Provides [`TransformJob`] and [`JobStep`], the job and the step that the environment of a run
//! names, and the parsers of its variables. Each parser takes the value of a variable, so a test
//! needs no environment.

use std::fmt::{self, Display, Formatter};

use sec::jobs::plan::{LeaseTerms, PlanId};

use crate::constants::{
    ATTEMPTS_PER_TASK, DAILY_JOB_KIND, DAILY_PARALLEL_TASKS, JOB_KIND_ENV_VAR, JOB_STEP_ENV_VAR,
    NOTES_JOB_KIND, NOTES_PARALLEL_TASKS, PLAN_ENV_VAR, TASK_ATTEMPT_ENV_VAR, TASK_COUNT_ENV_VAR,
    TASK_INDEX_ENV_VAR, TASK_TIMEOUT, UNITS_ENV_VAR,
};

/// The job of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformJob {
    /// `transform-notes`: one unit per Notes file.
    Notes,
    /// `transform-daily`: one unit per filed date.
    Daily,
}

impl TransformJob {
    /// Returns the job that `ARKAD_JOB_KIND` names.
    ///
    /// # Errors
    ///
    /// Returns [`SettingError::MissingSetting`] if the variable is unset, and
    /// [`SettingError::InvalidSetting`] if it names no job.
    pub fn from_variables(variables: &Variables) -> Result<Self, SettingError> {
        match required(JOB_KIND_ENV_VAR, variables.job_kind.as_ref())? {
            NOTES_JOB_KIND => Ok(Self::Notes),
            DAILY_JOB_KIND => Ok(Self::Daily),
            value => Err(invalid(JOB_KIND_ENV_VAR, value)),
        }
    }

    /// Returns the job kind, which names the lease and the folder of the plans.
    pub const fn kind(self) -> &'static str {
        match self {
            Self::Notes => NOTES_JOB_KIND,
            Self::Daily => DAILY_JOB_KIND,
        }
    }

    /// Returns the settings of the worker step of the job: its parallel tasks, a task timeout of
    /// 1 hour, and 2 attempts per task.
    pub const fn lease_terms(self) -> LeaseTerms {
        LeaseTerms {
            parallel_tasks: match self {
                Self::Notes => NOTES_PARALLEL_TASKS,
                Self::Daily => DAILY_PARALLEL_TASKS,
            },
            task_timeout: TASK_TIMEOUT,
            attempts_per_task: ATTEMPTS_PER_TASK,
        }
    }
}

/// The step of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobStep {
    /// The plan step.
    Plan,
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
    /// `ARKAD_JOB_KIND`.
    pub job_kind: Option<String>,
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
    /// A task of the worker step reads
    /// `ARKAD_PLAN`, `CLOUD_RUN_TASK_INDEX`, `CLOUD_RUN_TASK_COUNT`, and `CLOUD_RUN_TASK_ATTEMPT`.
    /// An unset attempt is 0.
    ///
    /// # Errors
    ///
    /// Returns [`SettingError::MissingSetting`] for the first variable it needs that is unset, and
    /// [`SettingError::InvalidSetting`] for the first variable whose value does not parse.
    pub fn from_variables(variables: &Variables) -> Result<Self, SettingError> {
        match required(JOB_STEP_ENV_VAR, variables.job_step.as_ref())? {
            "plan" => Ok(Self::Plan),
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

/// Returns whether `ARKAD_UNITS` is `all`. Unset means no. Only the plan step reads the variable.
///
/// # Errors
///
/// Returns [`SettingError::InvalidSetting`] if the variable holds another value.
pub fn all_units(variables: &Variables) -> Result<bool, SettingError> {
    match variables.units.as_deref() {
        None => Ok(false),
        Some("all") => Ok(true),
        Some(value) => Err(invalid(UNITS_ENV_VAR, value)),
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

    fn job_variables(job_kind: Option<&str>) -> Variables {
        Variables {
            job_kind: job_kind.map(str::to_owned),
            ..Variables::default()
        }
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
    fn should_return_the_plan_step_when_the_step_is_plan() {
        let variables = plan_variables(None);

        let expected_result = Ok(JobStep::Plan);

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_true_when_the_units_are_all() {
        let variables = plan_variables(Some("all"));

        let expected_result = Ok(true);

        let result = all_units(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_false_when_the_units_are_unset() {
        let variables = plan_variables(None);

        let expected_result = Ok(false);

        let result = all_units(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_units_are_not_all() {
        let variables = plan_variables(Some("new"));

        let expected_result = Err(SettingError::InvalidSetting {
            variable: "ARKAD_UNITS",
            value: "new".to_owned(),
        });

        let result = all_units(&variables);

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
    fn should_return_the_daily_job_when_the_job_kind_is_transform_daily() {
        let variables = job_variables(Some("transform-daily"));

        let expected_result = Ok(TransformJob::Daily);

        let result = TransformJob::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_notes_job_when_the_job_kind_is_transform_notes() {
        let variables = job_variables(Some("transform-notes"));

        let expected_result = Ok(TransformJob::Notes);

        let result = TransformJob::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_missing_setting_when_the_job_kind_is_unset() {
        let variables = job_variables(None);

        let expected_result = Err(SettingError::MissingSetting {
            variable: "ARKAD_JOB_KIND",
        });

        let result = TransformJob::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_job_kind_names_no_job() {
        let variables = job_variables(Some("series"));

        let expected_result = Err(SettingError::InvalidSetting {
            variable: "ARKAD_JOB_KIND",
            value: "series".to_owned(),
        });

        let result = TransformJob::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_run_four_tasks_at_once_for_the_daily_job() {
        let job = TransformJob::Daily;

        let expected_result = 4;

        let result = job.lease_terms().parallel_tasks.get();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_run_ten_tasks_at_once_for_the_notes_job() {
        let job = TransformJob::Notes;

        let expected_result = 10;

        let result = job.lease_terms().parallel_tasks.get();

        assert_eq!(result, expected_result);
    }

    /// Returns the lease terms that `workflow` passes to `leased-job` for the job kind `kind`, as
    /// three lines without indentation, or an empty text if the workflow passes none.
    fn passed_terms(workflow: &str, kind: &str) -> String {
        let unindented = workflow
            .lines()
            .map(str::trim)
            .collect::<Vec<_>>()
            .join("\n");
        unindented
            .split_once(&format!("kind: {kind}\n"))
            .and_then(|(_, rest)| rest.split_once("parallel_tasks:"))
            .map(|(_, rest)| {
                let lines = rest.lines().take(3).collect::<Vec<_>>().join("\n");
                format!("parallel_tasks:{lines}\n")
            })
            .unwrap_or_default()
    }

    /// Returns the lease terms of `job` as the lines a path workflow passes to `leased-job`.
    fn workflow_terms(job: TransformJob) -> String {
        let terms = job.lease_terms();
        format!(
            "parallel_tasks: {}\ntask_timeout_seconds: {}\nattempts: {}\n",
            terms.parallel_tasks,
            terms.task_timeout.as_secs(),
            terms.attempts_per_task,
        )
    }

    #[test]
    fn should_pass_the_lease_terms_of_the_daily_job_for_silver_daily() {
        let workflow = include_str!("../../../../deploy/workflows/silver-daily.yaml");

        let expected_result = workflow_terms(TransformJob::Daily);

        let result = passed_terms(workflow, "transform-daily");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pass_the_lease_terms_of_the_notes_job_for_silver_backfill() {
        let workflow = include_str!("../../../../deploy/workflows/silver-backfill.yaml");

        let expected_result = workflow_terms(TransformJob::Notes);

        let result = passed_terms(workflow, "transform-notes");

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
