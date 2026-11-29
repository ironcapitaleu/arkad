//! # Plan
//!
//! Provides the storage of the plans that the jobs share: the key of a plan and of the done object
//! of a unit, [`write_plan`] and [`read_plan`] through a write-once store, the lookups
//! [`latest_plan_id`] and [`is_unit_done`], the write [`record_unit_done`], and the [`LeaseTerms`]
//! that give the expiry of the lease of a plan. A plan is named by a [`PlanId`], which this module
//! re-exports from [`shared::plan_id`](crate::shared::plan_id).
//!
//! A plan step writes one plan per run under `plans/<job kind>/<plan id>.json`. A worker task
//! writes `plans/<job kind>/<plan id>/done/<unit key>` once its unit is written or skipped. The
//! store writes each key once, so a plan never changes after its write.
//!
//! ## Modules
//!
//! - [`plan_error`]: The [`PlanError`] of a write, a read, a lookup, or a lease expiry.
//! - [`constants`]: The folder of the plans, and the margin of a lease.

use std::num::{NonZeroU32, NonZeroUsize};

use futures_util::StreamExt;
use jiff::{SignedDuration, Timestamp};
use serde::Serialize;
use serde::de::DeserializeOwned;
use storage::implementations::repository::filesystem::{
    DocumentKey, InvalidDocumentKey, KeyPrefix,
};
use storage::implementations::repository::write_once::Blob;
use storage::shared::JobKind;
use storage::{ListRepository, ReadRepository, WriteError, WriteRepository};

use constants::{LEASE_MARGIN, PLANS_FOLDER};

pub mod constants;
pub mod plan_error;

pub use crate::shared::plan_id::PlanId;
pub use plan_error::PlanError;

/// Returns the key `plans/<job kind>/<plan id>.json` of a plan.
///
/// # Panics
///
/// Never panics: a [`JobKind`] holds only lower-case letters, digits, and `-`, and a [`PlanId`]
/// holds no path separator, so the key path is always valid.
#[must_use]
pub fn plan_key(kind: &JobKind, plan_id: PlanId) -> DocumentKey {
    DocumentKey::new(format!("{PLANS_FOLDER}/{kind}/{plan_id}.json")).expect(
        "Given a job kind and a plan ID without a path separator, the key should always build",
    )
}

/// Returns the key `plans/<job kind>/<plan id>/done/<unit key>` of the done object of a unit.
///
/// # Errors
///
/// Returns [`InvalidDocumentKey`] if the unit key makes the path invalid, for example `..`.
pub fn done_key(
    kind: &JobKind,
    plan_id: PlanId,
    unit_key: &str,
) -> Result<DocumentKey, InvalidDocumentKey> {
    DocumentKey::new(format!("{PLANS_FOLDER}/{kind}/{plan_id}/done/{unit_key}"))
}

/// Writes `plan` as JSON to the key that [`plan_key`] gives.
///
/// # Errors
///
/// Returns [`PlanError::FailedPlanEncoding`] if `serde_json` rejects the plan, or
/// [`PlanError::FailedPlanWrite`] if the store rejects the write, for example because the plan
/// exists.
pub async fn write_plan<S, P>(
    store: &S,
    kind: &JobKind,
    plan_id: PlanId,
    plan: &P,
) -> Result<(), PlanError>
where
    S: WriteRepository<Record = Blob>,
    P: Serialize + Sync,
{
    let key = plan_key(kind, plan_id);
    let bytes = serde_json::to_vec(plan).map_err(|error| PlanError::FailedPlanEncoding {
        reason: error.to_string(),
    })?;
    let key_text = key.as_path().display().to_string();
    store
        .persist(Blob::new(key, bytes))
        .await
        .map_err(|source| PlanError::FailedPlanWrite {
            key: key_text,
            source,
        })
}

/// Reads the plan at the key that [`plan_key`] gives.
///
/// # Returns
///
/// The plan, or `None` if the store holds no plan of that ID.
///
/// # Errors
///
/// Returns [`PlanError::FailedPlanRead`] if the store fails to read the plan, or
/// [`PlanError::InvalidPlanJson`] if the stored bytes are no JSON of the plan type.
pub async fn read_plan<S, P>(
    store: &S,
    kind: &JobKind,
    plan_id: PlanId,
) -> Result<Option<P>, PlanError>
where
    S: ReadRepository<Key = DocumentKey, Record = Blob>,
    P: DeserializeOwned,
{
    let key = plan_key(kind, plan_id);
    let key_text = key.as_path().display().to_string();
    let Some(blob) = store
        .get(key)
        .await
        .map_err(|source| PlanError::FailedPlanRead {
            key: key_text.clone(),
            source,
        })?
    else {
        return Ok(None);
    };
    serde_json::from_slice(&blob.bytes)
        .map(Some)
        .map_err(|error| PlanError::InvalidPlanJson {
            key: key_text,
            reason: error.to_string(),
        })
}

/// Returns the ID of the latest plan of the job kind: the greatest [`PlanId`] of the keys
/// `plans/<job kind>/<plan id>.json`.
///
/// # Returns
///
/// The ID, or `None` if the store holds no plan of the job kind. A key below `plans/<job kind>/`
/// that names no plan, such as a done object, does not count.
///
/// # Performance
///
/// Walks every key under `plans/<job kind>/`, done objects included, so the cost grows with the
/// number of units of all past plans.
///
/// # Errors
///
/// Returns [`PlanError::FailedPlanListing`] if the store fails to list the plans.
///
/// # Panics
///
/// Never panics: a [`JobKind`] holds only lower-case letters, digits, and `-`, so the folder path
/// is always valid.
pub async fn latest_plan_id<S>(store: &S, kind: &JobKind) -> Result<Option<PlanId>, PlanError>
where
    S: ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    let folder = format!("{PLANS_FOLDER}/{kind}");
    let prefix = DocumentKey::new(&folder)
        .expect("Given a job kind without a path separator, the folder should always build");
    let mut keys = store.list_keys(KeyPrefix::from(prefix));
    let mut latest = None;
    while let Some(key) = keys.next().await {
        let key = key.map_err(|source| PlanError::FailedPlanListing {
            folder: folder.clone(),
            source,
        })?;
        let plan_id = key
            .as_path()
            .strip_prefix(&folder)
            .ok()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".json"))
            .and_then(|name| PlanId::new(name).ok());
        latest = latest.max(plan_id);
    }
    Ok(latest)
}

/// Returns whether the store holds the done object of the unit, which [`done_key`] names.
///
/// # Errors
///
/// Returns [`PlanError::InvalidUnitKey`] if the unit key makes the key path invalid, or
/// [`PlanError::FailedDoneObjectRead`] if the store fails to read the done object.
pub async fn is_unit_done<S>(
    store: &S,
    kind: &JobKind,
    plan_id: PlanId,
    unit_key: &str,
) -> Result<bool, PlanError>
where
    S: ReadRepository<Key = DocumentKey, Record = Blob>,
{
    let key = done_key(kind, plan_id, unit_key).map_err(|source| PlanError::InvalidUnitKey {
        unit_key: unit_key.to_owned(),
        source,
    })?;
    let key_text = key.as_path().display().to_string();
    store
        .get(key)
        .await
        .map(|blob| blob.is_some())
        .map_err(|source| PlanError::FailedDoneObjectRead {
            key: key_text,
            source,
        })
}

/// Writes the done object of the unit, which [`done_key`] names, with no bytes.
///
/// A worker task calls it after rule 4 of a write, or after a skip by rule 2. If the done object
/// exists, the result counts as recorded, and the function returns `Ok`.
///
/// # Errors
///
/// Returns [`PlanError::InvalidUnitKey`] if the unit key makes the key path invalid, or
/// [`PlanError::FailedDoneObjectWrite`] if the store rejects the write for another reason than an
/// existing done object.
pub async fn record_unit_done<S>(
    store: &S,
    kind: &JobKind,
    plan_id: PlanId,
    unit_key: &str,
) -> Result<(), PlanError>
where
    S: WriteRepository<Record = Blob>,
{
    let key = done_key(kind, plan_id, unit_key).map_err(|source| PlanError::InvalidUnitKey {
        unit_key: unit_key.to_owned(),
        source,
    })?;
    let key_text = key.as_path().display().to_string();
    match store.persist(Blob::new(key, Vec::new())).await {
        Ok(()) | Err(WriteError::ConflictingWrite { .. }) => Ok(()),
        Err(source) => Err(PlanError::FailedDoneObjectWrite {
            key: key_text,
            source,
        }),
    }
}

/// The settings of a worker step that bound how long its tasks can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LeaseTerms {
    /// The number of tasks that run at once.
    pub parallel_tasks: NonZeroUsize,
    /// The time after which the platform stops an attempt of a task.
    pub task_timeout: SignedDuration,
    /// The number of attempts of each task.
    pub attempts_per_task: NonZeroU32,
}

impl LeaseTerms {
    /// Returns the expiry of a lease taken at `acquired_at` for a plan of `units` units, one task
    /// per unit.
    ///
    /// The expiry is `acquired_at`, plus `ceil(units / parallel tasks)` times the task timeout
    /// times the attempts per task, plus [`LEASE_MARGIN`].
    ///
    /// # Errors
    ///
    /// Returns [`PlanError::InvalidTaskTimeout`] if the task timeout is zero or negative, or
    /// [`PlanError::InvalidLeaseExpiry`] if the expiry is out of the range of a [`Timestamp`].
    ///
    /// # Examples
    ///
    /// ```
    /// use std::num::{NonZeroU32, NonZeroUsize};
    ///
    /// use jiff::{SignedDuration, Timestamp};
    /// use sec::jobs::plan::LeaseTerms;
    ///
    /// let terms = LeaseTerms {
    ///     parallel_tasks: NonZeroUsize::new(10).expect("Ten is not zero"),
    ///     task_timeout: SignedDuration::from_hours(1),
    ///     attempts_per_task: NonZeroU32::new(2).expect("Two is not zero"),
    /// };
    ///
    /// let expected_result = "1970-01-01T16:20:00Z";
    ///
    /// let result = terms
    ///     .expires_at(Timestamp::UNIX_EPOCH, 80)
    ///     .expect("Given 16 hours and 20 minutes after 1970, the expiry should always fit")
    ///     .to_string();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    pub fn expires_at(&self, acquired_at: Timestamp, units: usize) -> Result<Timestamp, PlanError> {
        if !self.task_timeout.is_positive() {
            return Err(PlanError::InvalidTaskTimeout {
                timeout: self.task_timeout.to_string(),
            });
        }
        let waves = i32::try_from(units.div_ceil(self.parallel_tasks.get())).ok();
        let attempts = i32::try_from(self.attempts_per_task.get()).ok();
        waves
            .zip(attempts)
            .and_then(|(waves, attempts)| waves.checked_mul(attempts))
            .and_then(|task_runs| self.task_timeout.checked_mul(task_runs))
            .and_then(|duration| duration.checked_add(LEASE_MARGIN))
            .and_then(|duration| acquired_at.checked_add(duration).ok())
            .ok_or(PlanError::InvalidLeaseExpiry { units })
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::{
        FailedFilesystemOperation, FailedFilesystemOperationReason,
    };
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use storage::{BackendError, ReadError, WriteError};
    use tempfile::TempDir;

    use super::*;

    fn transform_notes() -> JobKind {
        JobKind::new("transform-notes")
            .expect("Given a valid hardcoded job kind, the creation should always succeed")
    }

    fn sample_plan_id() -> PlanId {
        PlanId::new("2026-11-29T111500.250Z")
            .expect("Given a hardcoded valid plan ID, parsing should always succeed")
    }

    fn temp_store() -> (TempDir, WriteOnceFilesystemRepository) {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let store = WriteOnceFilesystemRepository::new(root.path());
        (root, store)
    }

    async fn write_blob(store: &WriteOnceFilesystemRepository, key: &str) {
        let key = DocumentKey::new(key)
            .expect("Given a hardcoded valid relative path, the key should always build");
        store
            .persist(Blob::new(key, Vec::new()))
            .await
            .expect("Given a key the store does not hold, the write should always succeed");
    }

    fn sample_terms() -> LeaseTerms {
        LeaseTerms {
            parallel_tasks: NonZeroUsize::new(10).expect("Given ten, the value is not zero"),
            task_timeout: SignedDuration::from_hours(1),
            attempts_per_task: NonZeroU32::new(2).expect("Given two, the value is not zero"),
        }
    }

    #[test]
    fn should_name_the_job_kind_and_the_plan_id_for_the_plan_key() {
        let kind = transform_notes();

        let expected_result = "plans/transform-notes/2026-11-29T111500.250Z.json";

        let result = plan_key(&kind, sample_plan_id())
            .as_path()
            .display()
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_unit_key_under_done_for_the_done_key() {
        let unit_key = "2024q1";

        let expected_result = "plans/transform-notes/2026-11-29T111500.250Z/done/2024q1";

        let result = done_key(&transform_notes(), sample_plan_id(), unit_key)
            .expect("Given a unit key without a path separator, the key should always build")
            .as_path()
            .display()
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_back_the_plan_when_the_plan_was_written() {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let store = WriteOnceFilesystemRepository::new(root.path());
        let plan = vec!["2024q1".to_owned(), "2024q2".to_owned()];
        write_plan(&store, &transform_notes(), sample_plan_id(), &plan)
            .await
            .expect("Given an empty store, the write of the plan should always succeed");

        let expected_result = Ok(Some(vec!["2024q1".to_owned(), "2024q2".to_owned()]));

        let result = read_plan(&store, &transform_notes(), sample_plan_id()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_none_when_the_store_holds_no_plan_of_the_id() {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let store = WriteOnceFilesystemRepository::new(root.path());

        let expected_result: Result<Option<Vec<String>>, PlanError> = Ok(None);

        let result = read_plan(&store, &transform_notes(), sample_plan_id()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_plan_write_when_the_plan_exists() {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let store = WriteOnceFilesystemRepository::new(root.path());
        write_plan(&store, &transform_notes(), sample_plan_id(), &["2024q1"])
            .await
            .expect("Given an empty store, the write of the plan should always succeed");
        let second_plan = ["2024q2"];

        let expected_result = Err(PlanError::FailedPlanWrite {
            key: "plans/transform-notes/2026-11-29T111500.250Z.json".to_owned(),
            source: WriteError::conflicting_write(
                "Blob 'plans/transform-notes/2026-11-29T111500.250Z.json' exists",
            ),
        });

        let result = write_plan(&store, &transform_notes(), sample_plan_id(), &second_plan).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_greatest_plan_id_when_the_job_kind_has_plans() {
        let (_root, store) = temp_store();
        write_blob(&store, "plans/transform-notes/2026-11-29T111500.250Z.json").await;
        write_blob(&store, "plans/transform-notes/2026-11-30T080000.000Z.json").await;
        write_blob(&store, "plans/transform-notes/2026-11-28T235959.999Z.json").await;
        write_blob(&store, "plans/transform-days/2026-12-01T000000.000Z.json").await;
        let kind = transform_notes();

        let expected_result = Ok(Some(
            PlanId::new("2026-11-30T080000.000Z")
                .expect("Given a hardcoded valid plan ID, parsing should always succeed"),
        ));

        let result = latest_plan_id(&store, &kind).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_none_when_the_folder_of_the_job_kind_holds_no_plan_key() {
        let (_root, store) = temp_store();
        write_blob(
            &store,
            "plans/transform-notes/2026-11-29T111500.250Z/done/2027-01-01T000000.000Z.json",
        )
        .await;
        write_blob(&store, "plans/transform-notes/notes.json").await;
        let kind = transform_notes();

        let expected_result = Ok(None);

        let result = latest_plan_id(&store, &kind).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_none_when_the_store_holds_no_plan_folder() {
        let (_root, store) = temp_store();
        let kind = transform_notes();

        let expected_result = Ok(None);

        let result = latest_plan_id(&store, &kind).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_plan_listing_when_the_root_is_missing() {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let missing_root = root.path().join("missing");
        let store = WriteOnceFilesystemRepository::new(&missing_root);
        let kind = transform_notes();

        let expected_result = Err(PlanError::FailedPlanListing {
            folder: "plans/transform-notes".to_owned(),
            source: ReadError::Backend(BackendError::from(FailedFilesystemOperation::new(
                FailedFilesystemOperationReason::MissingRoot,
                &missing_root,
            ))),
        });

        let result = latest_plan_id(&store, &kind).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_true_when_the_store_holds_the_done_object_of_the_unit() {
        let (_root, store) = temp_store();
        write_blob(
            &store,
            "plans/transform-notes/2026-11-29T111500.250Z/done/2024q1",
        )
        .await;
        let unit_key = "2024q1";

        let expected_result = Ok(true);

        let result = is_unit_done(&store, &transform_notes(), sample_plan_id(), unit_key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_false_when_the_store_holds_no_done_object_of_the_unit() {
        let (_root, store) = temp_store();
        write_blob(
            &store,
            "plans/transform-notes/2026-11-29T111500.250Z/done/2024q1",
        )
        .await;
        let unit_key = "2024q2";

        let expected_result = Ok(false);

        let result = is_unit_done(&store, &transform_notes(), sample_plan_id(), unit_key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_unit_key_when_the_unit_key_leaves_the_folder() {
        let (_root, store) = temp_store();
        let unit_key = "../../escape";

        let expected_result = Err(PlanError::InvalidUnitKey {
            unit_key: "../../escape".to_owned(),
            source: DocumentKey::new(
                "plans/transform-notes/2026-11-29T111500.250Z/done/../../escape",
            )
            .expect_err("Given a path with `..`, the key should always fail"),
        });

        let result = is_unit_done(&store, &transform_notes(), sample_plan_id(), unit_key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_store_the_done_object_when_the_unit_is_recorded() {
        let (_root, store) = temp_store();
        let unit_key = "2024q1";
        record_unit_done(&store, &transform_notes(), sample_plan_id(), unit_key)
            .await
            .expect("Given an empty store, the write of the done object should always succeed");

        let expected_result = Ok(true);

        let result = is_unit_done(&store, &transform_notes(), sample_plan_id(), unit_key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_the_result_as_recorded_when_the_done_object_exists() {
        let (_root, store) = temp_store();
        write_blob(
            &store,
            "plans/transform-notes/2026-11-29T111500.250Z/done/2024q1",
        )
        .await;
        let unit_key = "2024q1";

        let expected_result = Ok(());

        let result = record_unit_done(&store, &transform_notes(), sample_plan_id(), unit_key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_done_object_write_when_the_root_is_missing() {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let missing_root = root.path().join("missing");
        let store = WriteOnceFilesystemRepository::new(&missing_root);
        let unit_key = "2024q1";

        let expected_result = Err(PlanError::FailedDoneObjectWrite {
            key: "plans/transform-notes/2026-11-29T111500.250Z/done/2024q1".to_owned(),
            source: WriteError::Backend(BackendError::from(FailedFilesystemOperation::new(
                FailedFilesystemOperationReason::MissingRoot,
                &missing_root,
            ))),
        });

        let result = record_unit_done(&store, &transform_notes(), sample_plan_id(), unit_key).await;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_task_timeout_when_the_task_timeout_is_negative() {
        let terms = LeaseTerms {
            task_timeout: SignedDuration::from_hours(-1),
            ..sample_terms()
        };

        let expected_result = Err(PlanError::InvalidTaskTimeout {
            timeout: "-PT1H".to_owned(),
        });

        let result = terms.expires_at(Timestamp::UNIX_EPOCH, 80);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_task_timeout_when_the_task_timeout_is_zero() {
        let terms = LeaseTerms {
            task_timeout: SignedDuration::ZERO,
            ..sample_terms()
        };

        let expected_result = Err(PlanError::InvalidTaskTimeout {
            timeout: "PT0S".to_owned(),
        });

        let result = terms.expires_at(Timestamp::UNIX_EPOCH, 80);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_cover_only_the_margin_when_the_plan_has_no_unit() {
        let acquired_at = Timestamp::UNIX_EPOCH;

        let expected_result = Ok(Timestamp::UNIX_EPOCH + SignedDuration::from_mins(20));

        let result = sample_terms().expires_at(acquired_at, 0);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_whole_wave_when_the_units_do_not_fill_the_last_wave() {
        let acquired_at = jiff::tz::TimeZone::UTC
            .to_timestamp(date(2026, 11, 29).at(0, 0, 0, 0))
            .expect("Given a hardcoded date in range, the time should always build");

        let expected_result = Ok(acquired_at + SignedDuration::from_mins(4 * 60 + 20));

        let result = sample_terms().expires_at(acquired_at, 11);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_lease_expiry_when_the_expiry_passes_the_last_timestamp() {
        let acquired_at = Timestamp::MAX;

        let expected_result = Err(PlanError::InvalidLeaseExpiry { units: 1 });

        let result = sample_terms().expires_at(acquired_at, 1);

        assert_eq!(result, expected_result);
    }
}
