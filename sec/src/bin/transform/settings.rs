//! # Settings
//!
//! Provides [`TransformJob`], [`JobStep`], and [`PlanUnits`], the job, the step, and the units of
//! the plan step that the environment of a run names, and the parsers of its variables. Each parser takes the value of a variable, so a test
//! needs no environment.

use std::ffi::OsString;
use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;
use sec::jobs::plan::{LeaseTerms, PlanId};
use sec::jobs::transform::FiledDateRange;

use crate::constants::{
    ATTEMPTS_PER_TASK, DAILY_JOB_KIND, DAILY_PARALLEL_TASKS, JOB_KIND_ENV_VAR, JOB_STEP_ENV_VAR,
    NOTES_JOB_KIND, NOTES_PARALLEL_TASKS, PLAN_ENV_VAR, TASK_ATTEMPT_ENV_VAR, TASK_COUNT_ENV_VAR,
    TASK_INDEX_ENV_VAR, TASK_TIMEOUT, UNITS_ENV_VAR,
};
use crate::run_dates::{FROM_ENV_VAR, InvalidRunDates, TO_ENV_VAR, run_range};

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

/// What the plan step lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanUnits {
    /// The window of filed dates that ends yesterday in New York: neither `ARKAD_UNITS` nor
    /// `ARKAD_FROM` is set.
    Window,
    /// Every stored document: `ARKAD_UNITS=all`.
    All,
    /// The filed dates of the range of `ARKAD_FROM` and `ARKAD_TO`.
    Range(FiledDateRange),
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
    /// Two variables are set that exclude each other.
    ConflictingSettings {
        /// The name of the first variable.
        variable: &'static str,
        /// The name of the second variable.
        other: &'static str,
    },
    /// `ARKAD_FROM` and `ARKAD_TO` give no valid range.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    InvalidRange(InvalidRunDates),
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
            Self::ConflictingSettings { variable, other } => write!(
                f,
                "[ConflictingSettings] Variables '{variable}' and '{other}' are both set, set only one"
            ),
            Self::InvalidRange(source) => write!(f, "{source}"),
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
    /// `ARKAD_FROM`.
    pub from: Option<String>,
    /// `ARKAD_TO`.
    pub to: Option<String>,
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

/// Returns what the plan step lists at the time `now`. Only the plan step reads `ARKAD_UNITS`,
/// `ARKAD_FROM`, and `ARKAD_TO`.
///
/// `ARKAD_UNITS=all` lists every stored document. `ARKAD_FROM`, and optionally `ARKAD_TO`, list a
/// range. Each variable takes the form of `daily_filings`: a date, `yesterday`, or `yesterday-N`.
/// An unset `ARKAD_TO` means yesterday. If none is set, the step lists the window. An empty value
/// counts as unset.
///
/// # Errors
///
/// Returns:
/// - [`SettingError::InvalidSetting`] if `ARKAD_UNITS` holds another value than `all`.
/// - [`SettingError::ConflictingSettings`] if `ARKAD_UNITS=all` and a range are both set.
/// - [`SettingError::InvalidRange`] if `ARKAD_FROM` and `ARKAD_TO` give no valid range.
pub fn plan_units(variables: &Variables, now: Timestamp) -> Result<PlanUnits, SettingError> {
    let all_units = match variables.units.as_deref() {
        None => false,
        Some("all") => true,
        Some(value) => return Err(invalid(UNITS_ENV_VAR, value)),
    };
    let from = non_empty(variables.from.as_ref());
    let to = non_empty(variables.to.as_ref());
    match (from, to) {
        (None, None) if all_units => Ok(PlanUnits::All),
        (None, None) => Ok(PlanUnits::Window),
        (from, _) if all_units => Err(SettingError::ConflictingSettings {
            variable: UNITS_ENV_VAR,
            other: if from.is_some() {
                FROM_ENV_VAR
            } else {
                TO_ENV_VAR
            },
        }),
        (from, to) => {
            let (first_day, last_day) =
                run_range(from, to, now).map_err(SettingError::InvalidRange)?;
            Ok(PlanUnits::Range(FiledDateRange {
                first_day,
                last_day,
            }))
        }
    }
}

/// Returns the value of a variable as an [`OsString`], or `None` if it is unset or empty.
fn non_empty(value: Option<&String>) -> Option<OsString> {
    value.filter(|value| !value.is_empty()).map(OsString::from)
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

    /// 03:00 UTC on 2026-11-29, which is 22:00 on 2026-11-28 in New York, so yesterday there is
    /// 2026-11-27.
    fn now() -> Timestamp {
        "2026-11-29T03:00:00Z"
            .parse()
            .expect("Given a hardcoded RFC 3339 time, parsing should always succeed")
    }

    fn range_variables(units: Option<&str>, from: Option<&str>, to: Option<&str>) -> Variables {
        Variables {
            from: from.map(str::to_owned),
            to: to.map(str::to_owned),
            ..plan_variables(units)
        }
    }

    #[test]
    fn should_list_every_stored_document_when_the_units_are_all() {
        let variables = plan_variables(Some("all"));

        let expected_result = Ok(PlanUnits::All);

        let result = plan_units(&variables, now());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_the_window_when_no_variable_of_the_units_is_set() {
        let variables = plan_variables(None);

        let expected_result = Ok(PlanUnits::Window);

        let result = plan_units(&variables, now());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_the_window_when_the_range_variables_are_empty() {
        let variables = range_variables(None, Some(""), Some(""));

        let expected_result = Ok(PlanUnits::Window);

        let result = plan_units(&variables, now());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_units_are_not_all() {
        let variables = plan_variables(Some("new"));

        let expected_result = Err(SettingError::InvalidSetting {
            variable: "ARKAD_UNITS",
            value: "new".to_owned(),
        });

        let result = plan_units(&variables, now());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_the_range_from_the_first_date_through_yesterday_when_to_is_unset() {
        let variables = range_variables(None, Some("2026-11-20"), None);

        let expected_result = Ok(PlanUnits::Range(FiledDateRange {
            first_day: jiff::civil::date(2026, 11, 20),
            last_day: jiff::civil::date(2026, 11, 27),
        }));

        let result = plan_units(&variables, now());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_the_range_of_the_keywords_when_from_and_to_name_days_before_yesterday() {
        let variables = range_variables(None, Some("yesterday-29"), Some("yesterday-1"));

        let expected_result = Ok(PlanUnits::Range(FiledDateRange {
            first_day: jiff::civil::date(2026, 10, 29),
            last_day: jiff::civil::date(2026, 11, 26),
        }));

        let result = plan_units(&variables, now());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_conflicting_settings_when_the_units_are_all_and_a_range_is_set() {
        let variables = range_variables(Some("all"), Some("2026-11-20"), None);

        let expected_result = Err(SettingError::ConflictingSettings {
            variable: "ARKAD_UNITS",
            other: "ARKAD_FROM",
        });

        let result = plan_units(&variables, now());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_to_when_the_units_are_all_and_only_to_is_set() {
        let variables = range_variables(Some("all"), None, Some("yesterday"));

        let expected_result = Err(SettingError::ConflictingSettings {
            variable: "ARKAD_UNITS",
            other: "ARKAD_TO",
        });

        let result = plan_units(&variables, now());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_inner_error_unchanged_for_an_invalid_range() {
        let error = SettingError::InvalidRange(InvalidRunDates::MissingStartDate);

        let expected_result = "[MissingStartDate] ARKAD_FROM is unset or empty, set ARKAD_FROM and optionally ARKAD_TO to a date (YYYY-MM-DD), 'yesterday' or 'yesterday-N'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_missing_start_date_when_only_to_is_set() {
        let variables = range_variables(None, None, Some("2026-11-20"));

        let expected_result = Err(SettingError::InvalidRange(
            InvalidRunDates::MissingStartDate,
        ));

        let result = plan_units(&variables, now());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_date_order_when_from_comes_after_to() {
        let variables = range_variables(None, Some("2026-11-21"), Some("2026-11-20"));

        let expected_result = Err(SettingError::InvalidRange(
            InvalidRunDates::InvalidDateOrder {
                from: jiff::civil::date(2026, 11, 21),
                to: jiff::civil::date(2026, 11, 20),
            },
        ));

        let result = plan_units(&variables, now());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_both_variables_when_the_settings_conflict() {
        let error = SettingError::ConflictingSettings {
            variable: "ARKAD_UNITS",
            other: "ARKAD_FROM",
        };

        let expected_result = "[ConflictingSettings] Variables 'ARKAD_UNITS' and 'ARKAD_FROM' are both set, set only one";

        let result = error.to_string();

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
    fn should_pass_the_range_variables_of_the_binary_for_silver_daily() {
        let workflow = include_str!("../../../../deploy/workflows/silver-daily.yaml");

        let expected_result = (true, true);

        let result = (
            workflow.contains(&format!(r#""name": "{FROM_ENV_VAR}""#)),
            workflow.contains(&format!(r#""name": "{TO_ENV_VAR}""#)),
        );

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
