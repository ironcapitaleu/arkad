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
//! A global allocator applies to a whole test binary, so this file holds one test.
//!
//! ## External Dependencies
//!
//! - A writable system temp directory. The test creates its stores there and deletes them at the
//!   end.

use std::num::{NonZeroU32, NonZeroUsize};

use jiff::SignedDuration;
use pretty_assertions::assert_eq;
use storage::JobKind;
use storage::implementations::repository::lease::FilesystemLeaseRepository;
use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
use tempfile::TempDir;

use sec::jobs::plan::LeaseTerms;
use sec::jobs::series::plan_series;
use sec::tests::fixtures::sample_series_store::{SeriesHistory, write_series_history};

#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

/// The units of the first store. The second store holds four times the units of each kind.
///
/// The list files of the older series units are the largest. The first store holds as many of them
/// as the reader reads at once, so both stores reach the same bytes in flight.
/// If `LIST_FILES_IN_FLIGHT` changes, set `older_series_units` to the same value.
const HISTORY: SeriesHistory = SeriesHistory {
    candidates_units: 6,
    entities_per_unit: 2_000,
    older_series_units: 16,
    inputs_per_unit: 1_000,
};

/// A data store and a control store with the lease repository of the control store.
struct Stores {
    _data_root: TempDir,
    _control_root: TempDir,
    data: WriteOnceFilesystemRepository,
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
        data: WriteOnceFilesystemRepository::new(data_root.path()),
        control: WriteOnceFilesystemRepository::new(control_root.path()),
        leases: FilesystemLeaseRepository::new(control_root.path()),
        _data_root: data_root,
        _control_root: control_root,
    };
    write_series_history(&stores.data, &stores.control, &series(), history).await;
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
    let warm_up = stores(HISTORY).await;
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
