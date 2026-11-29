//! # Constants
//!
//! Provides the environment variables of the binary, the defaults of its roots, and the settings of
//! the worker step of `transform-notes`.

use std::num::{NonZeroU32, NonZeroUsize};

use jiff::SignedDuration;

/// The environment variable that names the step: `plan` or `work`.
pub const JOB_STEP_ENV_VAR: &str = "ARKAD_JOB_STEP";

/// The environment variable that names the plan of the worker step.
pub const PLAN_ENV_VAR: &str = "ARKAD_PLAN";

/// The environment variable that names the units of the plan step: `all`, or unset. The Notes
/// listing hands out every stored Notes file, so the value changes no plan of `transform-notes`.
pub const UNITS_ENV_VAR: &str = "ARKAD_UNITS";

/// The environment variable of Cloud Run that names the index of the task, from 0.
pub const TASK_INDEX_ENV_VAR: &str = "CLOUD_RUN_TASK_INDEX";

/// The environment variable of Cloud Run that names the number of tasks of the execution.
pub const TASK_COUNT_ENV_VAR: &str = "CLOUD_RUN_TASK_COUNT";

/// The environment variable of Cloud Run that names the attempt of the task, from 0.
pub const TASK_ATTEMPT_ENV_VAR: &str = "CLOUD_RUN_TASK_ATTEMPT";

/// The environment variable that names the root directory of the datasets.
pub const DATASET_ROOT_ENV_VAR: &str = "ARKAD_DATASET_ROOT";

/// The root directory of the datasets when `ARKAD_DATASET_ROOT` is unset or empty.
pub const DEFAULT_DATASET_ROOT: &str = "datasets";

/// The environment variable that names the root directory of the plans and the leases.
pub const CONTROL_ROOT_ENV_VAR: &str = "ARKAD_CONTROL_ROOT";

/// The root directory of the plans and the leases when `ARKAD_CONTROL_ROOT` is unset or empty.
pub const DEFAULT_CONTROL_ROOT: &str = "control";

/// The job kind of the binary.
pub const JOB_KIND: &str = "transform-notes";

/// The number of tasks of the worker step that run at once.
pub const PARALLEL_TASKS: NonZeroUsize =
    NonZeroUsize::new(10).expect("Given the literal ten, the value should never be zero");

/// The time after which Cloud Run stops an attempt of a task.
pub const TASK_TIMEOUT: SignedDuration = SignedDuration::from_hours(1);

/// The number of attempts of each task: the first and one retry.
pub const ATTEMPTS_PER_TASK: NonZeroU32 =
    NonZeroU32::new(2).expect("Given the literal two, the value should never be zero");
