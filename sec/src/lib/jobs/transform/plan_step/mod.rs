//! # Plan Step
//!
//! Provides [`plan_transform`], the plan step of a transform job. It takes the references of a
//! [`RawDocumentSource`], groups them into units, carries over the unfinished units of the latest
//! plan, takes the lease, writes the plan with the ingestion mode and the range of the run, and
//! then acknowledges the references.
//!
//! ## Modules
//!
//! - [`plan_step_error`]: The [`PlanStepError`] of the step.

use std::collections::BTreeMap;

use jiff::Timestamp;
use storage::implementations::repository::filesystem::{DocumentKey, IngestionMode, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::{
    JobKind, LeaseGeneration, LeaseRepository, ListRepository, ReadRepository, WriteRepository,
};

use crate::jobs::plan::{LeaseTerms, PlanId, is_unit_done, latest_plan_id, read_plan, write_plan};
use crate::jobs::transform::{
    FiledDateRange, PlannedUnit, RawDocumentRef, RawDocumentSource, TransformPlan,
};

pub mod plan_step_error;

pub use plan_step_error::PlanStepError;

/// A plan that [`plan_transform`] wrote, and the lease it holds.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WrittenPlan {
    /// The ID of the plan.
    pub plan_id: PlanId,
    /// The generation of the lease, which the workflow needs to delete the lease.
    pub generation: LeaseGeneration,
    /// The units of the plan, in task order, and the ingestion mode of the run.
    pub plan: TransformPlan,
}

/// Writes the plan of one run of the transform job `kind`.
///
/// The step runs in this order:
///
/// 1. It takes the references of `source` and groups them by unit key. Each key is one unit.
/// 2. It adds each unit of the latest plan of `kind` that has no done object.
/// 3. It sorts the units by size, largest first, then by unit key.
/// 4. It reads the system clock. The time names the plan and starts the lease.
/// 5. It takes the lease of `kind` for the new plan, until the expiry that `terms` give.
/// 6. It writes the plan with `ingestion_mode` and `filed_date_range`, and then acknowledges the
///    references of the take.
///
/// `ingestion_mode` is the mode in which the worker step writes every unit, or `None` if each unit
/// takes the mode of its raw documents. `filed_date_range` is the range of the days of the daily
/// indexes that `source` lists, or `None` if it lists no range.
///
/// # Returns
///
/// The [`WrittenPlan`], or `None` if the plan has no unit. Then the step acknowledges the take, and
/// takes no lease and writes no plan.
///
/// # Errors
///
/// Returns:
/// - [`PlanStepError::FailedTake`] if the source does not hand out its references.
/// - [`PlanStepError::FailedPlanStorage`] if the store fails to find or read the latest plan or
///   its done objects, or to write the plan. After a failed write, the lease stays held until it
///   expires.
/// - [`PlanStepError::MissingLatestPlan`] if the store lists the latest plan but holds no plan at
///   its key.
/// - [`PlanStepError::InvalidLeaseTerms`] if `terms` give no valid expiry.
/// - [`PlanStepError::FailedLeaseAcquisition`] if another plan holds the lease, or the lease
///   repository fails. The step then writes and acknowledges nothing.
/// - [`PlanStepError::FailedAcknowledgement`] if the source does not record the acknowledgement
///   after the write. The error holds the [`WrittenPlan`], so the caller can still run the plan or
///   delete the lease.
/// - [`PlanStepError::FailedEmptyRunAcknowledgement`] if the source does not record the
///   acknowledgement of a run without units.
pub async fn plan_transform<D, L, S>(
    source: &D,
    leases: &L,
    store: &S,
    kind: &JobKind,
    terms: LeaseTerms,
    ingestion_mode: Option<IngestionMode>,
    filed_date_range: Option<FiledDateRange>,
) -> Result<Option<WrittenPlan>, PlanStepError>
where
    D: RawDocumentSource,
    L: LeaseRepository,
    S: ReadRepository<Key = DocumentKey, Record = Blob>
        + WriteRepository<Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    let taken = source.take().await.map_err(PlanStepError::FailedTake)?;
    let mut units = group(&taken.references);
    carry_over(store, kind, &mut units).await?;
    let plan = TransformPlan {
        units: ordered(units),
        ingestion_mode,
        filed_date_range,
    };
    if plan.units.is_empty() {
        source
            .acknowledge(taken.receipt)
            .await
            .map_err(|source| PlanStepError::FailedEmptyRunAcknowledgement { source })?;
        return Ok(None);
    }

    let now = Timestamp::now();
    let plan_id = PlanId::at(now);
    let expires_at = terms
        .expires_at(now, plan.units.len())
        .map_err(PlanStepError::InvalidLeaseTerms)?;
    let generation = leases
        .acquire(kind, &plan_id.to_string(), expires_at)
        .await
        .map_err(PlanStepError::FailedLeaseAcquisition)?;
    write_plan(store, kind, plan_id, &plan)
        .await
        .map_err(PlanStepError::FailedPlanStorage)?;
    let written = WrittenPlan {
        plan_id,
        generation,
        plan,
    };
    match source.acknowledge(taken.receipt).await {
        Ok(()) => Ok(Some(written)),
        Err(source) => Err(PlanStepError::FailedAcknowledgement {
            written: Box::new(written),
            source,
        }),
    }
}

/// Returns the size of each unit key of the references: the sum of the sizes of its Notes files,
/// or 0 for a filing day.
fn group(references: &[RawDocumentRef]) -> BTreeMap<String, u64> {
    let mut units = BTreeMap::new();
    for reference in references {
        let size = match reference {
            RawDocumentRef::Notes(archive) => archive.size_in_bytes(),
            RawDocumentRef::Filing { .. } => 0,
        };
        *units.entry(reference.unit_key()).or_insert(0) += size;
    }
    units
}

/// Adds each unit of the latest plan of `kind` that has no done object, unless a reference of the
/// take already names its key.
async fn carry_over<S>(
    store: &S,
    kind: &JobKind,
    units: &mut BTreeMap<String, u64>,
) -> Result<(), PlanStepError>
where
    S: ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    let Some(latest) = latest_plan_id(store, kind)
        .await
        .map_err(PlanStepError::FailedPlanStorage)?
    else {
        return Ok(());
    };
    let latest_plan: TransformPlan = read_plan(store, kind, latest)
        .await
        .map_err(PlanStepError::FailedPlanStorage)?
        .ok_or(PlanStepError::MissingLatestPlan { plan_id: latest })?;
    for unit in latest_plan.units {
        let done = is_unit_done(store, kind, latest, &unit.unit_key)
            .await
            .map_err(PlanStepError::FailedPlanStorage)?;
        if !done {
            units.entry(unit.unit_key).or_insert(unit.size_in_bytes);
        }
    }
    Ok(())
}

/// Returns the units, largest first, then by unit key, so the largest Notes files get the lowest
/// task indexes.
fn ordered(units: BTreeMap<String, u64>) -> Vec<PlannedUnit> {
    let mut units: Vec<PlannedUnit> = units
        .into_iter()
        .map(|(unit_key, size_in_bytes)| PlannedUnit {
            unit_key,
            size_in_bytes,
        })
        .collect();
    units.sort_by(|left, right| {
        right
            .size_in_bytes
            .cmp(&left.size_in_bytes)
            .then_with(|| left.unit_key.cmp(&right.unit_key))
    });
    units
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU32, NonZeroUsize};
    use std::sync::Mutex;

    use async_trait::async_trait;
    use jiff::SignedDuration;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::{
        FailedFilesystemOperation, FailedFilesystemOperationReason,
    };
    use storage::implementations::repository::lease::FilesystemLeaseRepository;
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use storage::{BackendError, LeaseError, ReadError, Sha256Digest};
    use tempfile::TempDir;

    use super::*;
    use crate::jobs::plan::{PlanError, done_key};
    use crate::jobs::transform::{RawDocumentSourceError, Taken};
    use crate::shared::notes_archive_ref::NotesArchiveRef;
    use crate::shared::notes_period::NotesPeriod;

    /// A source that hands out fixed references and records each receipt it gets back.
    #[derive(Debug, Default)]
    struct FixedSource {
        references: Vec<RawDocumentRef>,
        acknowledged: Mutex<Vec<u32>>,
        rejects_acknowledgement: bool,
    }

    #[async_trait]
    impl RawDocumentSource for FixedSource {
        type Receipt = u32;

        async fn take(&self) -> Result<Taken<u32>, RawDocumentSourceError> {
            Ok(Taken {
                references: self.references.clone(),
                receipt: 7,
            })
        }

        async fn acknowledge(&self, receipt: u32) -> Result<(), RawDocumentSourceError> {
            if self.rejects_acknowledgement {
                // The step treats every error of the source alike, so any variant serves here.
                return Err(RawDocumentSourceError::FailedListing {
                    folder: "queue".to_owned(),
                    source: ReadError::Backend(BackendError::from(FailedFilesystemOperation::new(
                        FailedFilesystemOperationReason::MissingRoot,
                        "queue",
                    ))),
                });
            }
            self.acknowledged
                .lock()
                .expect(
                    "Given no test panics while it holds the lock, the lock should never poison",
                )
                .push(receipt);
            Ok(())
        }
    }

    struct Stores {
        _root: TempDir,
        leases: FilesystemLeaseRepository,
        store: WriteOnceFilesystemRepository,
    }

    fn stores() -> Stores {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let leases = FilesystemLeaseRepository::new(root.path());
        let store = WriteOnceFilesystemRepository::new(root.path());
        Stores {
            _root: root,
            leases,
            store,
        }
    }

    fn transform_notes() -> JobKind {
        JobKind::new("transform-notes")
            .expect("Given a valid hardcoded job kind, the creation should always succeed")
    }

    fn terms() -> LeaseTerms {
        LeaseTerms {
            parallel_tasks: NonZeroUsize::new(10).expect("Given ten, the value is not zero"),
            task_timeout: SignedDuration::from_hours(1),
            attempts_per_task: NonZeroU32::new(2).expect("Given two, the value is not zero"),
        }
    }

    fn notes(file_name: &str, size_in_bytes: u64) -> RawDocumentRef {
        let period = NotesPeriod::from_file_name(file_name)
            .expect("Given a hardcoded Notes file name, the period should always parse");
        let key = DocumentKey::new(format!("sec/notes/{file_name}"))
            .expect("Given a hardcoded valid relative path, the key should always build");
        RawDocumentRef::Notes(NotesArchiveRef::new(
            period,
            key,
            size_in_bytes,
            Sha256Digest::of(b"PK"),
        ))
    }

    fn unit(unit_key: &str, size_in_bytes: u64) -> PlannedUnit {
        PlannedUnit {
            unit_key: unit_key.to_owned(),
            size_in_bytes,
        }
    }

    /// Writes an earlier plan of `transform-notes` with the units, and a done object for each key
    /// of `done`.
    async fn write_earlier_plan(
        store: &WriteOnceFilesystemRepository,
        units: &[&str],
        done: &[&str],
    ) {
        let kind = transform_notes();
        let plan_id = PlanId::new("2026-11-28T080000.000Z")
            .expect("Given a hardcoded valid plan ID, parsing should always succeed");
        let plan = TransformPlan {
            units: units.iter().map(|key| unit(key, 100)).collect(),
            ingestion_mode: None,
            filed_date_range: None,
        };
        write_plan(store, &kind, plan_id, &plan)
            .await
            .expect("Given an empty store, the write of the plan should always succeed");
        for unit_key in done {
            let key = done_key(&kind, plan_id, unit_key)
                .expect("Given a unit key without a path separator, the key should always build");
            store
                .persist(Blob::new(key, Vec::new()))
                .await
                .expect("Given a new done key, the write should always succeed");
        }
    }

    async fn run(
        source: &FixedSource,
        stores: &Stores,
    ) -> Result<Option<WrittenPlan>, PlanStepError> {
        plan_transform(
            source,
            &stores.leases,
            &stores.store,
            &transform_notes(),
            terms(),
            None,
            None,
        )
        .await
    }

    fn one_notes_file() -> FixedSource {
        FixedSource {
            references: vec![notes("2024q1_notes.zip", 10)],
            ..FixedSource::default()
        }
    }

    async fn planned(source: &FixedSource, stores: &Stores) -> WrittenPlan {
        run(source, stores)
            .await
            .expect("Given a free lease and a readable store, the step should always succeed")
            .expect("Given at least one unit, the step should always write a plan")
    }

    async fn hold_lease(stores: &Stores) {
        let held_until = Timestamp::now() + SignedDuration::from_hours(1);
        stores
            .leases
            .acquire(&transform_notes(), "2026-11-29T080000.000Z", held_until)
            .await
            .expect("Given a job kind without a lease, the acquire should always succeed");
    }

    fn acknowledged(source: &FixedSource) -> Vec<u32> {
        source
            .acknowledged
            .lock()
            .expect("Given no test panics while it holds the lock, the lock should never poison")
            .clone()
    }

    #[tokio::test]
    async fn should_leave_a_unit_out_of_the_next_plan_when_its_done_object_exists() {
        let stores = stores();
        write_earlier_plan(&stores.store, &["2024q1", "2024q2"], &["2024q1"]).await;
        let source = FixedSource::default();

        let expected_result = TransformPlan {
            units: vec![unit("2024q2", 100)],
            ingestion_mode: None,
            filed_date_range: None,
        };

        let result = planned(&source, &stores).await.plan;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_a_unit_in_the_next_plan_when_it_has_no_done_object() {
        let stores = stores();
        write_earlier_plan(&stores.store, &["2024q1"], &[]).await;
        let source = FixedSource::default();

        let expected_result = TransformPlan {
            units: vec![unit("2024q1", 100)],
            ingestion_mode: None,
            filed_date_range: None,
        };

        let result = planned(&source, &stores).await.plan;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_size_of_the_take_when_the_take_names_a_carried_key() {
        let stores = stores();
        write_earlier_plan(&stores.store, &["2024q1"], &[]).await;
        let source = FixedSource {
            references: vec![notes("2024q1_notes.zip", 10)],
            ..FixedSource::default()
        };

        let expected_result = TransformPlan {
            units: vec![unit("2024q1", 10)],
            ingestion_mode: None,
            filed_date_range: None,
        };

        let result = planned(&source, &stores).await.plan;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_no_plan_when_another_plan_holds_the_lease() {
        let stores = stores();
        hold_lease(&stores).await;
        let source = FixedSource {
            references: vec![notes("2024q1_notes.zip", 10)],
            ..FixedSource::default()
        };
        let _ = run(&source, &stores).await;

        let expected_result = Ok(None);

        let result = latest_plan_id(&stores.store, &transform_notes()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_acknowledge_nothing_when_another_plan_holds_the_lease() {
        let stores = stores();
        hold_lease(&stores).await;
        let source = FixedSource {
            references: vec![notes("2024q1_notes.zip", 10)],
            ..FixedSource::default()
        };
        let _ = run(&source, &stores).await;

        let expected_result: Vec<u32> = Vec::new();

        let result = acknowledged(&source);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_make_one_unit_when_notes_files_share_a_period() {
        let stores = stores();
        let source = FixedSource {
            references: vec![
                notes("2010q1_notes_1.zip", 30),
                notes("2010q1_notes_2.zip", 20),
                notes("2010q2_notes.zip", 40),
            ],
            ..FixedSource::default()
        };

        let expected_result = TransformPlan {
            units: vec![unit("2010q1", 50), unit("2010q2", 40)],
            ingestion_mode: None,
            filed_date_range: None,
        };

        let result = planned(&source, &stores).await.plan;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_put_the_largest_units_first_when_units_are_carried_over() {
        let stores = stores();
        write_earlier_plan(&stores.store, &["2023q4"], &[]).await;
        let source = FixedSource {
            references: vec![
                notes("2024q1_notes.zip", 50),
                notes("2024q2_notes.zip", 300),
                notes("2024q3_notes.zip", 50),
            ],
            ..FixedSource::default()
        };

        let expected_result = TransformPlan {
            units: vec![
                unit("2024q2", 300),
                unit("2023q4", 100),
                unit("2024q1", 50),
                unit("2024q3", 50),
            ],
            ingestion_mode: None,
            filed_date_range: None,
        };

        let result = planned(&source, &stores).await.plan;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_store_the_returned_plan_under_its_plan_id() {
        let stores = stores();
        let source = FixedSource {
            references: vec![notes("2024q1_notes.zip", 10)],
            ..FixedSource::default()
        };
        let plan_id = planned(&source, &stores).await.plan_id;

        let expected_result = Ok(Some(TransformPlan {
            units: vec![unit("2024q1", 10)],
            ingestion_mode: None,
            filed_date_range: None,
        }));

        let result = read_plan(&stores.store, &transform_notes(), plan_id).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_acknowledge_the_receipt_of_the_take_when_the_plan_is_written() {
        let stores = stores();
        let source = FixedSource {
            references: vec![notes("2024q1_notes.zip", 10)],
            ..FixedSource::default()
        };
        planned(&source, &stores).await;

        let expected_result = vec![7];

        let result = acknowledged(&source);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_no_plan_when_the_run_has_no_unit() {
        let stores = stores();
        let source = FixedSource::default();

        let expected_result = Ok(None);

        let result = run(&source, &stores).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_take_no_lease_when_the_run_has_no_unit() {
        let stores = stores();
        let source = FixedSource::default();
        run(&source, &stores)
            .await
            .expect("Given an empty source and an empty store, the step should always succeed");

        let expected_result = Ok(None);

        let result = stores.leases.current(&transform_notes()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_acknowledge_the_take_when_the_run_has_no_unit() {
        let stores = stores();
        let source = FixedSource::default();
        run(&source, &stores)
            .await
            .expect("Given an empty source and an empty store, the step should always succeed");

        let expected_result = vec![7];

        let result = acknowledged(&source);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_lease_acquisition_when_another_plan_holds_the_lease() {
        let stores = stores();
        hold_lease(&stores).await;
        let source = one_notes_file();

        let expected_result = true;

        let result = matches!(
            run(&source, &stores).await,
            Err(PlanStepError::FailedLeaseAcquisition(
                LeaseError::LeaseHeld { .. }
            ))
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_lease_terms_when_the_task_timeout_is_zero() {
        let stores = stores();
        let source = one_notes_file();
        let zero_timeout = LeaseTerms {
            task_timeout: SignedDuration::ZERO,
            ..terms()
        };

        let expected_result = Err(PlanStepError::InvalidLeaseTerms(
            PlanError::InvalidTaskTimeout {
                timeout: "PT0S".to_owned(),
            },
        ));

        let result = plan_transform(
            &source,
            &stores.leases,
            &stores.store,
            &transform_notes(),
            zero_timeout,
            None,
            None,
        )
        .await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_written_plan_in_the_error_when_the_acknowledgement_fails() {
        let stores = stores();
        let source = FixedSource {
            rejects_acknowledgement: true,
            ..one_notes_file()
        };

        let expected_result = Some(TransformPlan {
            units: vec![unit("2024q1", 10)],
            ingestion_mode: None,
            filed_date_range: None,
        });

        let result = match run(&source, &stores).await {
            Err(PlanStepError::FailedAcknowledgement { written, .. }) => Some(written.plan),
            _ => None,
        };

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_store_the_ingestion_mode_of_the_run_in_the_plan() {
        let stores = stores();
        let source = one_notes_file();
        let plan_id = plan_transform(
            &source,
            &stores.leases,
            &stores.store,
            &transform_notes(),
            terms(),
            Some(IngestionMode::Backfill),
            None,
        )
        .await
        .expect("Given a free lease and a readable store, the step should always succeed")
        .expect("Given one Notes file, the step should always write a plan")
        .plan_id;

        let expected_result = Ok(Some(TransformPlan {
            units: vec![unit("2024q1", 10)],
            ingestion_mode: Some(IngestionMode::Backfill),
            filed_date_range: None,
        }));

        let result = read_plan(&stores.store, &transform_notes(), plan_id).await;

        assert_eq!(result, expected_result);
    }
}
