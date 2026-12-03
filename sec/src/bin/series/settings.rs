//! # Settings
//!
//! Provides the step of a run, as the environment variables name it.

use sec::jobs::plan::{LeaseTerms, PlanId};

use crate::constants::{
    ATTEMPTS_PER_TASK, JOB_STEP_ENV_VAR, PARALLEL_TASKS, PLAN_ENV_VAR, SERIES_MODE_ENV_VAR,
    TASK_ATTEMPT_ENV_VAR, TASK_COUNT_ENV_VAR, TASK_INDEX_ENV_VAR, TASK_TIMEOUT,
};
use crate::setting::{SettingError, invalid, number, parsed, required};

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
    fn should_return_invalid_setting_when_the_task_index_is_above_u16() {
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
    fn should_return_invalid_setting_when_the_job_step_is_unknown() {
        let variables = Variables {
            job_step: Some("run".to_owned()),
            ..Variables::default()
        };

        let expected_result = Err(SettingError::InvalidSetting {
            variable: JOB_STEP_ENV_VAR,
            value: "run".to_owned(),
        });

        let result = JobStep::from_variables(&variables);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_attempt_zero_when_the_task_attempt_is_unset() {
        let variables = Variables {
            task_attempt: None,
            ..work_variables()
        };

        let expected_result = Ok(JobStep::Work(WorkTask {
            plan_id: PlanId::new("2026-11-29T111500.250Z")
                .expect("Given a hardcoded valid plan ID, parsing should always succeed"),
            task_index: 3,
            task_count: 64,
            attempt: 0,
        }));

        let result = JobStep::from_variables(&variables);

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

    /// Returns the lease terms of the series job as the lines a path workflow passes to
    /// `leased-job`.
    fn workflow_terms() -> String {
        let terms = lease_terms();
        format!(
            "parallel_tasks: {}\ntask_timeout_seconds: {}\nattempts: {}\n",
            terms.parallel_tasks,
            terms.task_timeout.as_secs(),
            terms.attempts_per_task,
        )
    }

    #[test]
    fn should_pass_the_lease_terms_of_the_series_job_for_silver_daily() {
        let workflow = include_str!("../../../../deploy/workflows/silver-daily.yaml");

        let expected_result = workflow_terms();

        let result = passed_terms(workflow, "series");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pass_the_lease_terms_of_the_series_job_for_silver_backfill() {
        let workflow = include_str!("../../../../deploy/workflows/silver-backfill.yaml");

        let expected_result = workflow_terms();

        let result = passed_terms(workflow, "series");

        assert_eq!(result, expected_result);
    }
}
