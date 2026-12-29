//! # Benchmark Run
//!
//! Provides the two ends of a benchmark run on a release: [`new_benchmark_report()`] reads the
//! answer key, and [`write_benchmark_report()`] writes the filled report.
//!
//! The key and the reports are private, and anyone can read the store of the releases. So the caller
//! must pass another store, whose bucket is private.
//!
//! ## Modules
//!
//! - [`benchmark`]: The [`Benchmark`]s that score a release.
//! - [`benchmark_run_error`]: The [`BenchmarkRunError`] of a failed read of the answer key.

use bytes::Bytes;
use data_quality::benchmark::{AnswerKey, BenchmarkReport};
use jiff::civil::Date;

use super::constants::{
    ANSWER_KEY_NAME, BENCHMARK_CSV_NAME, BENCHMARK_PAGE_NAME, CSV_CONTENT_TYPE, HTML_CONTENT_TYPE,
};
use crate::release_store::{ReleaseObject, ReleaseReader, ReleaseStore, ReleaseStoreError};
use crate::shared::BuildId;

pub mod benchmark;
pub mod benchmark_run_error;

pub use benchmark::Benchmark;
pub use benchmark_run_error::BenchmarkRunError;

/// The number of characters of the build ID in the folder of a run.
const BUILD_ID_CHARACTERS: usize = 8;

/// Reads the answer key of the benchmark, and returns a report that holds no figure of ours yet.
///
/// Pass the report to [`export()`](super::export), which fills it.
///
/// # Errors
///
/// Returns:
/// - [`BenchmarkRunError::FailedObjectRead`] if the store cannot read the key.
/// - [`BenchmarkRunError::MissingAnswerKey`] if the store has no key.
/// - [`BenchmarkRunError::InvalidText`] if the key is not UTF-8.
/// - [`BenchmarkRunError::InvalidAnswerKey`] if a row of the key is not valid.
pub async fn new_benchmark_report<R>(
    store: &R,
    benchmark: Benchmark,
) -> Result<BenchmarkReport, BenchmarkRunError>
where
    R: ReleaseReader + ?Sized,
{
    let object = format!("{}/{ANSWER_KEY_NAME}", benchmark.folder());
    let Some(bytes) = store.get(&object).await? else {
        return Err(BenchmarkRunError::MissingAnswerKey { object });
    };
    let text = std::str::from_utf8(&bytes).map_err(|error| BenchmarkRunError::InvalidText {
        object,
        reason: error.to_string(),
    })?;
    Ok(BenchmarkReport::new(&AnswerKey::from_csv(text)?))
}

/// Writes the report as `report.csv` and `report.html` into the folder
/// `<benchmark>/runs/<date>-<build>/`, and returns the name of the folder.
///
/// `<benchmark>` is the folder of the benchmark, `<date>` is the day of the run, and `<build>` is the first 8 characters of the build ID.
///
/// The report holds the answer key and the scores, which are private. Pass a store of a private
/// bucket, never the store of the releases.
///
/// # Errors
///
/// Returns a [`ReleaseStoreError`] if the store cannot write an object.
///
/// # Panics
///
/// Never panics, because a write to a vector always succeeds.
pub async fn write_benchmark_report<R>(
    store: &R,
    benchmark: Benchmark,
    build_id: &BuildId,
    date: Date,
    report: &BenchmarkReport,
) -> Result<String, ReleaseStoreError>
where
    R: ReleaseStore + ?Sized,
{
    let build: String = build_id
        .as_str()
        .chars()
        .take(BUILD_ID_CHARACTERS)
        .collect();
    let folder = format!("{}/runs/{date}-{build}", benchmark.folder());
    let (mut csv, mut page) = (Vec::new(), Vec::new());
    report
        .write_csv(&mut csv)
        .expect("Given a vector as the writer, the write of the CSV text should always succeed");
    report
        .write_html(&benchmark.to_string(), &mut page)
        .expect("Given a vector as the writer, the write of the page should always succeed");
    for (name, content_type, bytes) in [
        (BENCHMARK_CSV_NAME, CSV_CONTENT_TYPE, csv),
        (BENCHMARK_PAGE_NAME, HTML_CONTENT_TYPE, page),
    ] {
        store
            .put(ReleaseObject {
                name: format!("{folder}/{name}"),
                bytes: Bytes::from(bytes),
                content_type,
                cache_control: None,
            })
            .await?;
    }
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use data_quality::benchmark::Scores;
    use jiff::civil::date;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::RecordingReleaseStore;

    const KEY: &str = "ticker,cik,accession,period,figure,answer,filed_value\n\
        TEST,1,0000000001-26-000001,2025-12-31,Revenue,filed,1000\n";

    async fn store_with_key(key: &'static [u8]) -> RecordingReleaseStore {
        let store = RecordingReleaseStore::new();
        store
            .put(ReleaseObject {
                name: "benchmark-1/template.csv".to_owned(),
                bytes: Bytes::from_static(key),
                content_type: "text/csv",
                cache_control: None,
            })
            .await
            .expect("Given a recording store, the write should always succeed");
        store
    }

    fn report() -> BenchmarkReport {
        let key = AnswerKey::from_csv(KEY)
            .expect("Given a hardcoded valid key, the parse should always succeed");
        BenchmarkReport::new(&key)
    }

    #[tokio::test]
    async fn should_return_a_report_without_our_figures_when_the_store_has_a_key() {
        let store = store_with_key(KEY.as_bytes()).await;

        let expected_result = Ok(Scores {
            correct: 0,
            shown: 0,
            in_key: 1,
        });

        let result = new_benchmark_report(&store, Benchmark::D1)
            .await
            .map(|report| report.scores());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_object_when_the_store_has_no_key() {
        let store = RecordingReleaseStore::new();

        let expected_result = Err(BenchmarkRunError::MissingAnswerKey {
            object: "benchmark-1/template.csv".to_owned(),
        });

        let result = new_benchmark_report(&store, Benchmark::D1).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_key_of_its_own_folder_when_the_benchmark_is_d2() {
        let store = store_with_key(KEY.as_bytes()).await;

        let expected_result = Err(BenchmarkRunError::MissingAnswerKey {
            object: "benchmark-2/template.csv".to_owned(),
        });

        let result = new_benchmark_report(&store, Benchmark::D2).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_the_store_cannot_read_the_key() {
        let store = RecordingReleaseStore::failing_on("benchmark-1/template.csv");

        let expected_result = Err(BenchmarkRunError::FailedObjectRead(
            ReleaseStoreError::FailedObjectRead {
                object: "benchmark-1/template.csv".to_owned(),
                reason: "Simulated read error".to_owned(),
            },
        ));

        let result = new_benchmark_report(&store, Benchmark::D1).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_the_key_is_not_utf_8() {
        let store = store_with_key(b"\xff").await;

        let expected_result = Err(BenchmarkRunError::InvalidText {
            object: "benchmark-1/template.csv".to_owned(),
            reason: "invalid utf-8 sequence of 1 bytes from index 0".to_owned(),
        });

        let result = new_benchmark_report(&store, Benchmark::D1).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_the_key_has_no_row() {
        let store =
            store_with_key(b"ticker,cik,accession,period,figure,answer,filed_value\n").await;

        let expected_result = Err(BenchmarkRunError::InvalidAnswerKey(
            data_quality::benchmark::AnswerKeyError::MissingKeyEntries,
        ));

        let result = new_benchmark_report(&store, Benchmark::D1).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_benchmark_on_the_page_when_the_benchmark_is_d2() {
        let store = RecordingReleaseStore::new();
        let build_id = BuildId::new("run_1")
            .expect("Given a hardcoded valid build ID, the creation should always succeed");
        let report = report();

        let expected_result = Some(r#"{"name":"D2""#.to_owned());

        write_benchmark_report(
            &store,
            Benchmark::D2,
            &build_id,
            date(2026, 12, 28),
            &report,
        )
        .await
        .expect("Given a recording store, the write should always succeed");
        let result = store
            .objects()
            .into_iter()
            .find(|object| object.name.ends_with("report.html"))
            .and_then(|object| {
                let page = String::from_utf8_lossy(&object.bytes).into_owned();
                let start = page.find(r#"{"name":"#)?;
                Some(page[start..start + 12].to_owned())
            });

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_both_files_into_the_folder_of_the_run_when_the_store_takes_them() {
        let store = RecordingReleaseStore::new();
        let build_id = BuildId::new("5d0f6c1e-8a4b-4f43-9a51-0c6b2f3e7d21")
            .expect("Given a UUID, the build ID should always be valid");
        let day = date(2026, 12, 28);
        let report = report();

        let expected_result = vec![
            (
                "benchmark-1/runs/2026-12-28-5d0f6c1e/report.csv".to_owned(),
                "text/csv; charset=utf-8",
                "ticker,cik,fig".to_owned(),
            ),
            (
                "benchmark-1/runs/2026-12-28-5d0f6c1e/report.html".to_owned(),
                "text/html; charset=utf-8",
                "<!DOCTYPE html".to_owned(),
            ),
        ];

        write_benchmark_report(&store, Benchmark::D1, &build_id, day, &report)
            .await
            .expect("Given a recording store, the write should always succeed");
        // The first 14 bytes tell the two formats apart.
        let result: Vec<_> = store
            .objects()
            .into_iter()
            .map(|object| {
                let start = String::from_utf8_lossy(&object.bytes[..14]).into_owned();
                (object.name, object.content_type, start)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_the_store_cannot_write_the_page() {
        let page = "benchmark-1/runs/2026-12-28-run_1/report.html";
        let store = RecordingReleaseStore::failing_on(page);
        let build_id = BuildId::new("run_1")
            .expect("Given a hardcoded valid build ID, the creation should always succeed");
        let day = date(2026, 12, 28);
        let report = report();

        let expected_result = Err(ReleaseStoreError::FailedObjectWrite {
            object: "benchmark-1/runs/2026-12-28-run_1/report.html".to_owned(),
            reason: "Simulated write error".to_owned(),
        });

        let result = write_benchmark_report(&store, Benchmark::D1, &build_id, day, &report).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_into_its_own_folder_when_the_benchmark_is_d2() {
        let store = RecordingReleaseStore::new();
        let build_id = BuildId::new("run_1")
            .expect("Given a hardcoded valid build ID, the creation should always succeed");
        let day = date(2026, 12, 28);
        let report = report();

        let expected_result = Ok("benchmark-2/runs/2026-12-28-run_1".to_owned());

        let result = write_benchmark_report(&store, Benchmark::D2, &build_id, day, &report).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_folder_when_the_build_id_is_short() {
        let store = RecordingReleaseStore::new();
        let build_id = BuildId::new("run_1")
            .expect("Given a hardcoded valid build ID, the creation should always succeed");
        let day = date(2026, 12, 28);
        let report = report();

        let expected_result = Ok("benchmark-1/runs/2026-12-28-run_1".to_owned());

        let result = write_benchmark_report(&store, Benchmark::D1, &build_id, day, &report).await;

        assert_eq!(result, expected_result);
    }
}
