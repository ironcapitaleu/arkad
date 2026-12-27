//! # Series Plan Peak Memory Integration Test
//!
//! Runs [`plan_series`] on two stores and compares the peak heap of each. In both, a series run
//! counts. The second store holds four times the `candidates` units and four times the older
//! series units of the first:
//!
//! - Every `candidates` unit holds the same 2,000 entities. The step keeps one set of the entities
//!   of all units, not a set per unit.
//! - Each older series unit names 1,000 parts in its `inputs`. The step reads no `inputs` of a
//!   unit. It holds the bytes of up to 16 list files, and decodes one list file at a time.
//!
//! So the peak of the step grows with the count of entities and with the bytes of at most 16 list
//! files, not with the count of units, and the two peaks stay within 50%. A step that kept a set of
//! entities per unit, or the `inputs` of every unit, has a peak more than twice as high on the
//! second store.
//!
//! The store of the test decides when a read completes. On real files, the threads decide how many
//! of the 16 list files are in memory at the peak, so the peak of one store depends on the load of
//! the machine. The test reads through [`FullGroupReads`], so all 16 are in memory in each run.
//!
//! A global allocator applies to a whole test binary, so this file holds one test.
//!
//! ## External Dependencies
//!
//! - A writable system temp directory. The test creates its stores there and deletes them at the
//!   end.

use std::num::{NonZeroU32, NonZeroUsize};

use async_trait::async_trait;
use futures_core::stream::BoxStream;
use jiff::SignedDuration;
use pretty_assertions::assert_eq;
use storage::implementations::repository::filesystem::{DocumentKey, KeyPrefix};
use storage::implementations::repository::lease::FilesystemLeaseRepository;
use storage::implementations::repository::write_once::{
    Blob, ListedBlob, WriteOnceFilesystemRepository,
};
use storage::{JobKind, ListRepository, ReadError, ReadRepository};
use tempfile::TempDir;

use sec::jobs::plan::LeaseTerms;
use sec::jobs::series::plan_series;
use sec::tests::fixtures::sample_series_store::{SeriesHistory, write_series_history};

#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

/// The units of the first store. The second store holds four times the units of each kind.
///
/// The list files of the older series units are the largest. The step holds the bytes of up to
/// `LIST_FILES_IN_FLIGHT` list files, and [`FullGroupReads`] makes it read them in groups of that
/// size. With twice as many older series units, one group of the first store holds only their
/// files, so both stores reach the same bytes in flight.
/// If `LIST_FILES_IN_FLIGHT` changes, set `older_series_units` to twice its value.
const HISTORY: SeriesHistory = SeriesHistory {
    candidates_units: 6,
    entities_per_unit: 2_000,
    older_series_units: 32,
    inputs_per_unit: 1_000,
};

/// The units of the store that the test plans once before it measures.
const WARM_UP: SeriesHistory = SeriesHistory {
    candidates_units: 1,
    entities_per_unit: 1,
    older_series_units: 1,
    inputs_per_unit: 1,
};

/// A data store in which reads that start together also complete together.
///
/// A read takes the bytes at once on the thread of the caller, and completes only when the runtime
/// polls it again. So a caller that starts 16 reads has the bytes of all 16 in memory before the
/// first read completes. No other thread takes part in a read.
struct FullGroupReads {
    _root: TempDir,
    store: WriteOnceFilesystemRepository,
}

#[async_trait]
impl ReadRepository for FullGroupReads {
    type Record = Blob;
    type Key = DocumentKey;

    async fn get(&self, key: DocumentKey) -> Result<Option<Blob>, ReadError> {
        let bytes = std::fs::read(self.store.blob_path(&key))
            .expect("Given a key that the store listed or named, the read should always succeed");
        tokio::task::yield_now().await;
        Ok(Some(Blob::new(key, bytes)))
    }
}

impl ListRepository for FullGroupReads {
    type Key = DocumentKey;
    type Entry = ListedBlob;
    type Filter = KeyPrefix;

    fn list_keys(&self, filter: KeyPrefix) -> BoxStream<'_, Result<DocumentKey, ReadError>> {
        self.store.list_keys(filter)
    }

    fn list(&self, filter: KeyPrefix) -> BoxStream<'_, Result<ListedBlob, ReadError>> {
        self.store.list(filter)
    }
}

/// A data store and a control store with the lease repository of the control store.
struct Stores {
    _control_root: TempDir,
    data: FullGroupReads,
    control: WriteOnceFilesystemRepository,
    leases: FilesystemLeaseRepository,
}

fn series() -> JobKind {
    JobKind::new("series")
        .expect("Given a valid hardcoded job kind, the creation should always succeed")
}

/// Returns stores in which a series run counts, with the units of `history`.
async fn stores(history: SeriesHistory) -> Stores {
    let data_root = TempDir::new().expect(
        "Given a writable system temp directory, creating a directory in it should always succeed",
    );
    let control_root = TempDir::new().expect(
        "Given a writable system temp directory, creating a directory in it should always succeed",
    );
    let stores = Stores {
        data: FullGroupReads {
            store: WriteOnceFilesystemRepository::new(data_root.path()),
            _root: data_root,
        },
        control: WriteOnceFilesystemRepository::new(control_root.path()),
        leases: FilesystemLeaseRepository::new(control_root.path()),
        _control_root: control_root,
    };
    write_series_history(&stores.data.store, &stores.control, &series(), history).await;
    stores
}

/// Runs the plan step on the stores and returns the peak heap in bytes during the step.
async fn peak_bytes_of_plan(stores: &Stores) -> usize {
    let terms = LeaseTerms {
        parallel_tasks: NonZeroUsize::new(4).expect("Given four, the value is not zero"),
        task_timeout: SignedDuration::from_mins(30),
        attempts_per_task: NonZeroU32::new(2).expect("Given two, the value is not zero"),
    };
    let profiler = dhat::Profiler::builder().testing().build();
    plan_series(
        &stores.control,
        &stores.data,
        &stores.leases,
        &series(),
        terms,
        false,
    )
    .await
    .expect("Given a free lease and stores in which a run counts, the step should always succeed");
    let peak_bytes = dhat::HeapStats::get().max_bytes;
    drop(profiler);
    peak_bytes
}

#[tokio::test]
async fn should_peak_within_half_when_the_store_holds_four_times_the_units() {
    let four_times = SeriesHistory {
        candidates_units: HISTORY.candidates_units * 4,
        older_series_units: HISTORY.older_series_units * 4,
        ..HISTORY
    };
    let warm_up = stores(WARM_UP).await;
    let store = stores(HISTORY).await;
    let store_with_four_times_the_units = stores(four_times).await;
    // Starts the blocking threads of the runtime, so neither measured step pays for them.
    peak_bytes_of_plan(&warm_up).await;

    let expected_result = true;

    let peak_bytes = peak_bytes_of_plan(&store).await;
    let peak_bytes_with_four_times_the_units =
        peak_bytes_of_plan(&store_with_four_times_the_units).await;
    let result = peak_bytes_with_four_times_the_units * 2 <= peak_bytes * 3;

    assert_eq!(
        result, expected_result,
        "peak of the store: {peak_bytes} bytes, peak with four times the units: \
         {peak_bytes_with_four_times_the_units} bytes"
    );
}
