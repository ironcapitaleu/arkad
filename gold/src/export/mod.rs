//! # Export
//!
//! Provides [`export()`], which reads every file of the files table, adds the statement layouts,
//! checks each file, and writes one release, and the [`Manifest`] of a release.
//!
//! A release is three objects, written in this order:
//!
//! 1. `releases/<as_of>-<build_id>/gold.tar.gz`: the archive of all files.
//! 2. `releases/<as_of>-<build_id>/manifest.json`: the [`Manifest`].
//! 3. `latest.json`: the pointer, with the fields of the manifest, read with no cache.
//!
//! The export writes nothing until every file has passed every check. If a check or a write fails,
//! the export writes no pointer, so `latest.json` keeps naming the last good release.
//!
//! After the export, [`write_plausibility_report`] writes the [`PlausibilityReport`] next to the
//! manifest, as `plausibility.json`.
//!
//! The export also fills each [`BenchmarkReport`] of its caller with the company files.
//!
//! ## Modules
//!
//! - [`benchmark_run`]: The read of the answer key and the write of the benchmark report.
//! - [`constants`]: The paths of the list files and the names of the objects of a release.
//! - [`export_error`]: The [`ExportError`] of a failed export.
//! - [`last_report`](mod@last_report): The read of the plausibility report of the last release.
//! - [`release_archive`]: The [`ReleaseArchive`] that holds the files.
//! - `segment_excess`: The report on companies whose segments exceed their revenue.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use bytes::Bytes;
use data_quality::PlausibilityReport;
use data_quality::benchmark::BenchmarkReport;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use storage::shared::Sha256Digest;

use crate::contract::{CheckFailure, Contract, FileCheck, FileKind};
use crate::file_source::{FileRow, FileSource};
use crate::layouts::layouts_row;
use crate::release_store::{ReleaseObject, ReleaseStore, ReleaseStoreError};
use crate::shared::BuildId;
use constants::{
    ARCHIVE_CONTENT_TYPE, ARCHIVE_NAME, COMPANIES_PATH, JSON_CONTENT_TYPE, LAYOUTS_PATH,
    MANIFEST_NAME, PLAUSIBILITY_NAME, POINTER_CACHE_CONTROL, POINTER_NAME, RELEASES_FOLDER,
    SCREENER_PATH,
};
use segment_excess::axes_with_excess;

pub mod benchmark_run;
pub mod constants;
pub mod export_error;
pub mod last_report;
pub mod release_archive;
mod segment_excess;

pub use benchmark_run::{
    Benchmark, BenchmarkRunError, new_benchmark_report, write_benchmark_report,
};
pub use export_error::ExportError;
pub use last_report::{LastReportError, last_report};
pub use release_archive::ReleaseArchive;

/// The description of one release. The manifest of the release and the pointer hold it as JSON.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Manifest {
    /// The schema version of each kind of file, such as `{"company": 2}`.
    pub schema_versions: BTreeMap<String, i64>,
    /// The date of the data of the files, from the `as_of` of `companies.json`.
    pub as_of: String,
    /// The ID of the build that wrote the files.
    pub build_id: String,
    /// The object name of the archive, such as `releases/2026-12-04-<build_id>/gold.tar.gz`.
    pub archive: String,
    /// The SHA-256 digest of the archive.
    pub sha256: Sha256Digest,
    /// The number of files in the archive.
    pub files: usize,
    /// The number of companies per segment axis whose segments add up to more than 105 % of the
    /// company revenue, such as `{"business": 12}`. The latest fiscal year with a segment revenue
    /// on the axis decides. A higher number than in the last release can point to segments that
    /// count twice. It fails no check.
    pub companies_with_segment_excess: BTreeMap<String, usize>,
}

/// Reads every row of the source, adds `layouts.json`, checks each file, and writes the release to
/// the store.
///
/// The checks of each file, in this order: the kind, the path, a unique path, JSON text, the
/// schema of the kind, the schema version of the row, the lengths of the arrays of each table,
/// and, for a company file, the fiscal years of the segments and the CIK of the body. After the
/// last page, `companies.json` and `screener.json` must exist, and `companies.json` must list each
/// company file and no other company.
///
/// It also runs the plausibility checks on each company file. Their hits go into the report and fail
/// no file. [`write_plausibility_report`] writes the report.
///
/// The export adds each company file to each [`BenchmarkReport`] of `benchmarks`. No score stops the
/// release. If the export fails, a report can lack companies, so do not write it.
///
/// Returns the [`Manifest`] and the [`PlausibilityReport`] of the written release.
///
/// # Errors
///
/// Returns:
/// - [`ExportError::FailedFileRead`] if the source cannot read a page.
/// - [`ExportError::FailedFileCheck`] with the path of the file and the check, if a file fails
///   a check.
/// - [`ExportError::MissingFile`] if `companies.json` or `screener.json` has no row.
/// - [`ExportError::FailedArchiveWrite`] if the archive cannot take a file.
/// - [`ExportError::FailedReleaseWrite`] if the store cannot write an object. The objects after
///   it stay unwritten.
///
/// # Panics
///
/// Panics if [`layouts_row`] panics. The serialization of the manifest never panics, because the
/// manifest holds only strings, numbers, and maps with string keys.
pub async fn export<S, R>(
    source: &S,
    store: &R,
    build_id: &BuildId,
    benchmarks: &mut [BenchmarkReport],
) -> Result<(Manifest, PlausibilityReport), ExportError>
where
    S: FileSource + ?Sized,
    R: ReleaseStore + ?Sized,
{
    let mut files = ReleaseFiles::new(benchmarks);
    files.add(&layouts_row())?;
    let mut page_token: Option<String> = None;
    loop {
        let page = source.page(page_token.as_deref()).await?;
        for row in page.rows {
            files.add(&row)?;
        }
        match page.next_page_token {
            Some(next) => page_token = Some(next),
            None => break,
        }
    }
    let (manifest, report, archive) = files.finish(build_id)?;
    let manifest_bytes = Bytes::from(serde_json::to_vec_pretty(&manifest).expect(
        "Given a manifest of strings, numbers, and maps with string keys, the serialization should always succeed",
    ));
    store
        .put(ReleaseObject {
            name: manifest.archive.clone(),
            bytes: archive,
            content_type: ARCHIVE_CONTENT_TYPE,
            cache_control: None,
        })
        .await?;
    store
        .put(ReleaseObject {
            name: release_object_name(&manifest.as_of, &manifest.build_id, MANIFEST_NAME),
            bytes: manifest_bytes.clone(),
            content_type: JSON_CONTENT_TYPE,
            cache_control: None,
        })
        .await?;
    store
        .put(ReleaseObject {
            name: POINTER_NAME.to_owned(),
            bytes: manifest_bytes,
            content_type: JSON_CONTENT_TYPE,
            cache_control: Some(POINTER_CACHE_CONTROL),
        })
        .await?;
    Ok((manifest, report))
}

/// Writes the plausibility report into the folder of the release, as
/// `releases/<as_of>-<build_id>/plausibility.json`.
///
/// [`export`] does not write the report, so a failed write stops no release.
///
/// # Errors
///
/// Returns a [`ReleaseStoreError`] if the store cannot write the object.
///
/// # Panics
///
/// The serialization of the report never panics, because the report holds only strings, numbers,
/// and maps with string keys.
pub async fn write_plausibility_report<R>(
    store: &R,
    manifest: &Manifest,
    report: &PlausibilityReport,
) -> Result<(), ReleaseStoreError>
where
    R: ReleaseStore + ?Sized,
{
    let bytes = Bytes::from(serde_json::to_vec_pretty(report).expect(
        "Given a report of strings, numbers, and maps with string keys, the serialization should always succeed",
    ));
    store
        .put(ReleaseObject {
            name: release_object_name(&manifest.as_of, &manifest.build_id, PLAUSIBILITY_NAME),
            bytes,
            content_type: JSON_CONTENT_TYPE,
            cache_control: None,
        })
        .await
}

/// The files of a release while the export reads them: the archive, and what the checks across
/// files need.
struct ReleaseFiles<'report> {
    contract: Contract,
    archive: ReleaseArchive,
    paths: HashSet<String>,
    company_ciks: BTreeSet<String>,
    listed_ciks: Option<BTreeSet<String>>,
    as_of: Option<String>,
    has_screener: bool,
    schema_versions: BTreeMap<String, i64>,
    companies_with_segment_excess: BTreeMap<String, usize>,
    report: PlausibilityReport,
    benchmarks: &'report mut [BenchmarkReport],
}

impl<'report> ReleaseFiles<'report> {
    fn new(benchmarks: &'report mut [BenchmarkReport]) -> Self {
        Self {
            contract: Contract::new(),
            archive: ReleaseArchive::new(),
            paths: HashSet::new(),
            company_ciks: BTreeSet::new(),
            listed_ciks: None,
            as_of: None,
            has_screener: false,
            schema_versions: BTreeMap::new(),
            companies_with_segment_excess: BTreeMap::new(),
            report: PlausibilityReport::new(),
            benchmarks,
        }
    }

    /// Checks the file of the row and adds it to the archive.
    fn add(&mut self, row: &FileRow) -> Result<(), ExportError> {
        self.check(row)
            .map_err(|failure| ExportError::FailedFileCheck {
                path: row.path.clone(),
                check: failure.check,
                reason: failure.reason,
            })?;
        self.archive.append(&row.path, row.body.as_bytes())
    }

    /// Runs the checks of one file, and keeps what the checks across files need.
    fn check(&mut self, row: &FileRow) -> Result<(), CheckFailure> {
        let kind = FileKind::parse(&row.kind).ok_or_else(|| {
            CheckFailure::new(
                FileCheck::Kind,
                format!(
                    "The kind '{}' is not companies, screener, company, or layouts",
                    row.kind
                ),
            )
        })?;
        check_path(kind, row)?;
        if !self.paths.insert(row.path.clone()) {
            return Err(CheckFailure::new(
                FileCheck::UniquePath,
                "Another row has the same path",
            ));
        }
        let body: Value = serde_json::from_str(&row.body)
            .map_err(|error| CheckFailure::new(FileCheck::Json, error.to_string()))?;
        self.contract.check(kind, &body)?;
        let version = body["schema_version"].as_i64();
        if row.schema_version != version {
            return Err(CheckFailure::new(
                FileCheck::SchemaVersion,
                format!(
                    "The row has the schema version {} and the body {}",
                    text_or_null(row.schema_version),
                    text_or_null(version)
                ),
            ));
        }
        if let Some(version) = version {
            self.schema_versions.insert(kind.to_string(), version);
        }
        match kind {
            FileKind::Companies => self.keep_listing(&body)?,
            FileKind::Screener => self.has_screener = true,
            FileKind::Company => self.keep_company(row, &body)?,
            FileKind::Layouts => {}
        }
        Ok(())
    }

    /// Keeps the CIKs and the `as_of` date of `companies.json`.
    fn keep_listing(&mut self, body: &Value) -> Result<(), CheckFailure> {
        let ciks: Vec<&str> = body["columns"]["cik"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let listed: BTreeSet<String> = ciks.iter().map(|cik| (*cik).to_owned()).collect();
        if listed.len() != ciks.len() {
            return Err(CheckFailure::new(
                FileCheck::CompanyListing,
                "The list names a CIK more than once",
            ));
        }
        self.listed_ciks = Some(listed);
        self.as_of = body["as_of"].as_str().map(str::to_owned);
        Ok(())
    }

    /// Keeps the CIK of a company file, counts its segment excess, runs the plausibility checks, and
    /// adds the file to each benchmark, after a check that the body names the CIK of the row.
    fn keep_company(&mut self, row: &FileRow, body: &Value) -> Result<(), CheckFailure> {
        let body_cik = body["company"]["cik"].as_str();
        if body_cik != row.cik.as_deref() {
            return Err(CheckFailure::new(
                FileCheck::BodyCik,
                format!(
                    "The body names the CIK '{}', not the CIK of the path",
                    body_cik.unwrap_or_default()
                ),
            ));
        }
        let cik = body_cik.unwrap_or_default();
        self.company_ciks.insert(cik.to_owned());
        self.report.add_company(cik, body);
        // `check_path` accepts only a CIK of ten digits, so the parse always succeeds.
        if let Ok(cik) = cik.parse() {
            for benchmark in self.benchmarks.iter_mut() {
                benchmark.add_company(cik, body);
            }
        }
        for (axis, has_excess) in axes_with_excess(body) {
            *self.companies_with_segment_excess.entry(axis).or_default() += usize::from(has_excess);
        }
        Ok(())
    }

    /// Runs the checks across files, ends the archive, and returns the manifest, the plausibility
    /// report, and the archive.
    fn finish(
        self,
        build_id: &BuildId,
    ) -> Result<(Manifest, PlausibilityReport, Bytes), ExportError> {
        let (Some(listed), Some(as_of)) = (self.listed_ciks, self.as_of) else {
            return Err(ExportError::MissingFile {
                path: COMPANIES_PATH.to_owned(),
            });
        };
        if !self.has_screener {
            return Err(ExportError::MissingFile {
                path: SCREENER_PATH.to_owned(),
            });
        }
        if let Some(cik) = self.company_ciks.difference(&listed).next() {
            return Err(ExportError::FailedFileCheck {
                path: format!("companies/{cik}.json"),
                check: FileCheck::CompanyListing,
                reason: format!("The list '{COMPANIES_PATH}' does not name the CIK"),
            });
        }
        if let Some(cik) = listed.difference(&self.company_ciks).next() {
            return Err(ExportError::FailedFileCheck {
                path: COMPANIES_PATH.to_owned(),
                check: FileCheck::CompanyListing,
                reason: format!("The list names the CIK '{cik}', which has no company file"),
            });
        }
        let files = self.paths.len();
        let archive = self.archive.finish()?;
        let manifest = Manifest {
            schema_versions: self.schema_versions,
            archive: release_object_name(&as_of, &build_id.to_string(), ARCHIVE_NAME),
            as_of,
            build_id: build_id.to_string(),
            sha256: Sha256Digest::of(&archive),
            files,
            companies_with_segment_excess: self.companies_with_segment_excess,
        };
        Ok((manifest, self.report, archive))
    }
}

/// Returns the name of an object in the folder of the release, `releases/<as_of>-<build_id>/`.
fn release_object_name(as_of: &str, build_id: &str, object: &str) -> String {
    format!("{RELEASES_FOLDER}/{as_of}-{build_id}/{object}")
}

/// Checks that the path of the row is the path of its kind, and that a company file has a CIK of
/// ten digits.
fn check_path(kind: FileKind, row: &FileRow) -> Result<(), CheckFailure> {
    let expected = match (kind, row.cik.as_deref()) {
        (FileKind::Companies, None) => Some(COMPANIES_PATH.to_owned()),
        (FileKind::Screener, None) => Some(SCREENER_PATH.to_owned()),
        (FileKind::Layouts, None) => Some(LAYOUTS_PATH.to_owned()),
        (FileKind::Company, Some(cik))
            if cik.len() == 10 && cik.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            Some(format!("companies/{cik}.json"))
        }
        _ => None,
    };
    if expected.as_deref() == Some(row.path.as_str()) {
        return Ok(());
    }
    Err(CheckFailure::new(
        FileCheck::Path,
        format!(
            "The path does not fit the kind '{kind}' and the CIK '{}'",
            row.cik.as_deref().unwrap_or("null")
        ),
    ))
}

/// Writes the number, or `null` for `None`.
fn text_or_null(value: Option<i64>) -> String {
    value.map_or_else(|| "null".to_owned(), |value| value.to_string())
}

#[cfg(test)]
mod tests {
    use data_quality::benchmark::{AnswerKey, Scores};
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;
    use crate::file_source::FileSourceError;
    use crate::tests::fixtures::{
        AlwaysFailingFileSource, FakeFileSource, RecordingReleaseStore, fixture_rows, replace_body,
    };

    const APPLE_PATH: &str = "companies/0000320193.json";

    fn row_with_path<'rows>(rows: &'rows mut [FileRow], path: &str) -> &'rows mut FileRow {
        rows.iter_mut()
            .find(|row| row.path == path)
            .expect("Given a path of a fixture file, a row should have it")
    }

    fn build_id() -> BuildId {
        BuildId::new("run_1")
            .expect("Given a hardcoded valid build ID, the creation should always succeed")
    }

    #[tokio::test]
    async fn should_write_the_archive_then_the_manifest_then_the_pointer_when_every_check_passes() {
        let source = FakeFileSource::new(fixture_rows(), 3);
        let store = RecordingReleaseStore::new();
        export(&source, &store, &build_id(), &mut []).await.expect(
            "Given the fixture files, which follow the contract, the export should always succeed",
        );

        let expected_result = vec![
            "releases/2026-12-04-run_1/gold.tar.gz".to_owned(),
            "releases/2026-12-04-run_1/manifest.json".to_owned(),
            "latest.json".to_owned(),
        ];

        let result = store.names();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_describe_the_release_in_the_manifest_when_every_check_passes() {
        let source = FakeFileSource::new(fixture_rows(), 100);
        let store = RecordingReleaseStore::new();

        let expected_result = (
            BTreeMap::from([
                ("companies".to_owned(), 2),
                ("company".to_owned(), 4),
                ("layouts".to_owned(), 1),
                ("screener".to_owned(), 4),
            ]),
            "2026-12-04".to_owned(),
            "run_1".to_owned(),
            "releases/2026-12-04-run_1/gold.tar.gz".to_owned(),
            9,
        );

        let (manifest, _) = export(&source, &store, &build_id(), &mut []).await.expect(
            "Given the fixture files, which follow the contract, the export should always succeed",
        );
        let result = (
            manifest.schema_versions,
            manifest.as_of,
            manifest.build_id,
            manifest.archive,
            manifest.files,
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_the_company_in_the_manifest_when_its_segments_exceed_its_revenue() {
        let rows = replace_body(fixture_rows(), APPLE_PATH, |body| {
            body["segments"]["fiscal_year_ends"] = json!(["2026-09-26"]);
            body["segments"]["segments"] = json!([{
                "axis": "business",
                "member": "Total",
                "name": "Total",
                "full_name": "Total",
                "parent_member": null,
                "template": null,
                "revenue": [900_000_000_000_i64],
                "operating_income": [null],
            }]);
        });
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Some(1);

        let (manifest, _) = export(&source, &store, &build_id(), &mut []).await.expect(
            "Given a company file that follows the contract, the export should always succeed",
        );
        let result = manifest
            .companies_with_segment_excess
            .get("business")
            .copied();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_report_into_the_folder_of_the_release_when_the_store_takes_it() {
        let source = FakeFileSource::new(fixture_rows(), 100);
        let store = RecordingReleaseStore::new();
        let (manifest, report) = export(&source, &store, &build_id(), &mut [])
            .await
            .expect("Given files that follow the contract, the export should always succeed");

        // The fixtures are real files. Meta has two totals of 2016-09-30 from two filings. Microsoft and
        // Amazon have a quarter without an exchange rate effect. The comprehensive income of Microsoft for the
        // quarter to 2016-06-30 is 6,817 million, but its parts give 3,076 million.
        let expected_result = Some((
            "releases/2026-12-04-run_1/plausibility.json".to_owned(),
            json!({"checks": {
                "issued_shown_as_outstanding": {"version": 1, "count": 0, "companies": {}},
                "missing_buyback": {"version": 1, "count": 0, "companies": {}},
                "missing_newest_period": {"version": 1, "count": 0, "companies": {}},
                "operating_income_above_revenue": {"version": 1, "count": 0, "companies": {}},
                "balance_mismatch": {
                    "version": 1,
                    "count": 1,
                    "companies": {"0001326801": "2016-09-30"},
                },
                "gross_profit_mismatch": {"version": 1, "count": 0, "companies": {}},
                "cash_flow_mismatch": {
                    "version": 1,
                    "count": 2,
                    "companies": {"0000789019": "2019-09-30", "0001018724": "2020-09-30"},
                },
                "comprehensive_income_mismatch": {
                    "version": 1,
                    "count": 1,
                    "companies": {"0000789019": "2016-06-30"},
                },
            }}),
        ));

        write_plausibility_report(&store, &manifest, &report)
            .await
            .expect("Given a recording store, the write should always succeed");
        let result = store.objects().pop().map(|object| {
            let body: Value = serde_json::from_slice(&object.bytes)
                .expect("Given a report that the store wrote, the object should always be JSON");
            (object.name, body)
        });

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_score_our_figure_in_each_report_when_the_caller_passes_two_benchmarks() {
        let source = FakeFileSource::new(fixture_rows(), 100);
        let store = RecordingReleaseStore::new();
        let key = AnswerKey::from_csv(
            "ticker,cik,accession,period,figure,answer,filed_value\n\
             AAPL,320193,0000000001-26-000001,2026-09-26,Revenue,filed,478834000000\n\
             NONE,1,0000000001-26-000002,2026-09-26,Revenue,filed,1000\n",
        )
        .expect("Given a hardcoded valid key, the parse should always succeed");
        let mut benchmarks = [BenchmarkReport::new(&key), BenchmarkReport::new(&key)];

        let expected_result = [Scores {
            correct: 1,
            shown: 1,
            in_key: 2,
        }; 2];

        export(&source, &store, &build_id(), &mut benchmarks)
            .await
            .expect("Given files that follow the contract, the export should always succeed");
        let result = benchmarks.map(|report| report.scores());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_back_the_report_when_the_export_wrote_it() {
        let source = FakeFileSource::new(fixture_rows(), 100);
        let store = RecordingReleaseStore::new();
        let (manifest, report) = export(&source, &store, &build_id(), &mut [])
            .await
            .expect("Given files that follow the contract, the export should always succeed");
        write_plausibility_report(&store, &manifest, &report)
            .await
            .expect("Given a recording store, the write should always succeed");

        let expected_result = Ok(Some(report));

        let result = last_report(&store).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_company_in_the_report_when_a_plausibility_check_hits_it() {
        let rows = replace_body(fixture_rows(), APPLE_PATH, |body| {
            body["shares"] = json!({
                "period_ends": ["2026-09-26"],
                "shares_outstanding": [1_000],
                "split_factor": [1],
                "classes": [],
            });
            let entry = |concept: &str, kind: &str, measure: &str, value: i64| {
                json!({
                    "concept": concept,
                    "kind": kind,
                    "measure": measure,
                    "place": "company",
                    "member": null,
                    "name": null,
                    "period_starts": null,
                    "period_ends": ["2026-09-26"],
                    "values": [value],
                    "filed": ["2026-10-30"],
                })
            };
            body["share_counts"] = json!({
                "counts": [
                    entry("CommonSharesIssued", "common", "issued", 1_000),
                    entry("CommonTreasurySharesHeld", "treasury", "held", 300),
                ],
                "splits": [],
            });
        });
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = BTreeMap::from([("0000320193".to_owned(), "2026-09-26".to_owned())]);

        let (_, report) = export(&source, &store, &build_id(), &mut []).await.expect(
            "Given a company file that follows the contract, the export should always succeed",
        );
        let result = report.checks["issued_shown_as_outstanding"]
            .companies
            .clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_digest_of_the_archive_into_the_pointer_when_every_check_passes() {
        let source = FakeFileSource::new(fixture_rows(), 100);
        let store = RecordingReleaseStore::new();
        export(&source, &store, &build_id(), &mut []).await.expect(
            "Given the fixture files, which follow the contract, the export should always succeed",
        );
        let objects = store.objects();

        let expected_result = Sha256Digest::of(&objects[0].bytes);

        let pointer: Manifest = serde_json::from_slice(&objects[2].bytes).expect(
            "Given a pointer that the export wrote, the pointer should always be a manifest",
        );
        let result = pointer.sha256;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_pointer_with_no_store_cache_control_when_every_check_passes() {
        let source = FakeFileSource::new(fixture_rows(), 100);
        let store = RecordingReleaseStore::new();
        export(&source, &store, &build_id(), &mut []).await.expect(
            "Given the fixture files, which follow the contract, the export should always succeed",
        );
        let pointer = &store.objects()[2];

        let expected_result = (Some("no-store"), "application/json");

        let result = (pointer.cache_control, pointer.content_type);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_same_release_when_the_pages_hold_one_row() {
        let one_page = FakeFileSource::new(fixture_rows(), 100);
        let one_page_store = RecordingReleaseStore::new();
        let many_pages = FakeFileSource::new(fixture_rows(), 1);
        let many_pages_store = RecordingReleaseStore::new();

        let expected_result = export(&one_page, &one_page_store, &build_id(), &mut [])
            .await
            .expect("Given the fixture files in one page, the export should always succeed");

        let result = export(&many_pages, &many_pages_store, &build_id(), &mut [])
            .await
            .expect(
                "Given the fixture files in pages of one row, the export should always succeed",
            );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_file_and_the_schema_check_when_a_body_breaks_its_schema() {
        let rows = replace_body(fixture_rows(), APPLE_PATH, |body| {
            body["filings"]
                .as_object_mut()
                .expect("Given the Apple fixture, filings should always be an object")
                .remove("form");
        });
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Some((APPLE_PATH.to_owned(), FileCheck::Schema));

        // The reason holds the text of the schema validator, so the test leaves it out.
        let result = match export(&source, &store, &build_id(), &mut []).await {
            Err(ExportError::FailedFileCheck { path, check, .. }) => Some((path, check)),
            _ => None,
        };

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_table_and_the_arrays_when_a_line_is_shorter_than_its_periods() {
        let rows = replace_body(fixture_rows(), APPLE_PATH, |body| {
            body["financials"]["annual"]["lines"]["Revenue"]
                .as_array_mut()
                .expect(
                    "Given the Apple fixture, the annual Revenue line should always be an array",
                )
                .pop();
        });
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Err(ExportError::FailedFileCheck {
            path: APPLE_PATH.to_owned(),
            check: FileCheck::TableLengths,
            reason: "Table 'financials.annual' has 13 entries in 'period_ends' and 12 in 'lines.Revenue'"
                .to_owned(),
        });

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_no_object_when_a_check_fails() {
        let rows = replace_body(fixture_rows(), APPLE_PATH, |body| {
            body["shares"]["split_factor"]
                .as_array_mut()
                .expect("Given the Apple fixture, split_factor should always be an array")
                .pop();
        });
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();
        let _ = export(&source, &store, &build_id(), &mut []).await;

        let expected_result: Vec<String> = vec![];

        let result = store.names();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_no_pointer_when_the_write_of_the_manifest_fails() {
        let source = FakeFileSource::new(fixture_rows(), 100);
        let store = RecordingReleaseStore::failing_on("releases/2026-12-04-run_1/manifest.json");
        let _ = export(&source, &store, &build_id(), &mut []).await;

        let expected_result = vec!["releases/2026-12-04-run_1/gold.tar.gz".to_owned()];

        let result = store.names();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_error_of_the_store_when_the_write_of_the_pointer_fails() {
        let source = FakeFileSource::new(fixture_rows(), 100);
        let store = RecordingReleaseStore::failing_on("latest.json");

        let expected_result = Err(ExportError::FailedReleaseWrite(
            ReleaseStoreError::FailedObjectWrite {
                object: "latest.json".to_owned(),
                reason: "Simulated write error".to_owned(),
            },
        ));

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_date_when_a_segment_year_is_no_annual_period_end() {
        let rows = replace_body(fixture_rows(), APPLE_PATH, |body| {
            body["segments"]["fiscal_year_ends"][0] = Value::from("2015-06-30");
        });
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Err(ExportError::FailedFileCheck {
            path: APPLE_PATH.to_owned(),
            check: FileCheck::SegmentYears,
            reason: "The fiscal year end '2015-06-30' of the segments is not an annual period end"
                .to_owned(),
        });

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_list_when_a_listed_company_has_no_file() {
        let mut rows = fixture_rows();
        rows.retain(|row| row.path != "companies/0001652044.json");
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Err(ExportError::FailedFileCheck {
            path: "companies.json".to_owned(),
            check: FileCheck::CompanyListing,
            reason: "The list names the CIK '0001652044', which has no company file".to_owned(),
        });

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_company_file_when_the_list_does_not_name_its_cik() {
        let rows = replace_body(fixture_rows(), "companies.json", |body| {
            body["columns"]["cik"][5] = Value::from("0001652045");
        });
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Err(ExportError::FailedFileCheck {
            path: "companies/0001652044.json".to_owned(),
            check: FileCheck::CompanyListing,
            reason: "The list 'companies.json' does not name the CIK".to_owned(),
        });

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_the_list_names_a_cik_twice() {
        let rows = replace_body(fixture_rows(), "companies.json", |body| {
            body["columns"]["cik"][5] = Value::from("0000320193");
        });
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Err(ExportError::FailedFileCheck {
            path: "companies.json".to_owned(),
            check: FileCheck::CompanyListing,
            reason: "The list names a CIK more than once".to_owned(),
        });

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_the_screener_has_no_row() {
        let mut rows = fixture_rows();
        rows.retain(|row| row.path != "screener.json");
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Err(ExportError::MissingFile {
            path: "screener.json".to_owned(),
        });

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_the_list_of_companies_has_no_row() {
        let mut rows = fixture_rows();
        rows.retain(|row| row.path != "companies.json");
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Err(ExportError::MissingFile {
            path: "companies.json".to_owned(),
        });

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_the_path_check_when_the_cik_of_a_company_row_leaves_the_folder() {
        let mut rows = fixture_rows();
        let row = row_with_path(&mut rows, APPLE_PATH);
        row.cik = Some("../../etc".to_owned());
        row.path = "companies/../../etc.json".to_owned();
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Err(ExportError::FailedFileCheck {
            path: "companies/../../etc.json".to_owned(),
            check: FileCheck::Path,
            reason: "The path does not fit the kind 'company' and the CIK '../../etc'".to_owned(),
        });

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_the_body_cik_check_when_the_body_names_another_cik() {
        let rows = replace_body(fixture_rows(), APPLE_PATH, |body| {
            body["company"]["cik"] = Value::from("0000789019");
        });
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Err(ExportError::FailedFileCheck {
            path: APPLE_PATH.to_owned(),
            check: FileCheck::BodyCik,
            reason: "The body names the CIK '0000789019', not the CIK of the path".to_owned(),
        });

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_two_rows_have_the_same_path() {
        let mut rows = fixture_rows();
        let apple = row_with_path(&mut rows, APPLE_PATH).clone();
        rows.push(apple);
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Err(ExportError::FailedFileCheck {
            path: APPLE_PATH.to_owned(),
            check: FileCheck::UniquePath,
            reason: "Another row has the same path".to_owned(),
        });

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_a_row_of_the_table_has_the_path_of_the_layouts() {
        let mut rows = fixture_rows();
        rows.push(layouts_row());
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Err(ExportError::FailedFileCheck {
            path: "layouts.json".to_owned(),
            check: FileCheck::UniquePath,
            reason: "Another row has the same path".to_owned(),
        });

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_the_kind_is_unknown() {
        let mut rows = fixture_rows();
        row_with_path(&mut rows, "screener.json").kind = "segments".to_owned();
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Err(ExportError::FailedFileCheck {
            path: "screener.json".to_owned(),
            check: FileCheck::Kind,
            reason: "The kind 'segments' is not companies, screener, company, or layouts"
                .to_owned(),
        });

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_the_body_is_not_json() {
        let mut rows = fixture_rows();
        row_with_path(&mut rows, "screener.json").body = "{".to_owned();
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Some((String::from("screener.json"), FileCheck::Json));

        // The reason holds the text of the JSON parser, so the test leaves it out.
        let result = match export(&source, &store, &build_id(), &mut []).await {
            Err(ExportError::FailedFileCheck { path, check, .. }) => Some((path, check)),
            _ => None,
        };

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_the_schema_version_of_the_row_differs_from_the_body() {
        let mut rows = fixture_rows();
        row_with_path(&mut rows, "screener.json").schema_version = Some(5);
        let source = FakeFileSource::new(rows, 100);
        let store = RecordingReleaseStore::new();

        let expected_result = Err(ExportError::FailedFileCheck {
            path: "screener.json".to_owned(),
            check: FileCheck::SchemaVersion,
            reason: "The row has the schema version 5 and the body 4".to_owned(),
        });

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_error_of_the_source_when_a_page_read_fails() {
        let source = AlwaysFailingFileSource;
        let store = RecordingReleaseStore::new();

        let expected_result = Err(ExportError::FailedFileRead(
            FileSourceError::FailedTableRead {
                table: "project.dataset.files".to_owned(),
                reason: "Simulated network error".to_owned(),
            },
        ));

        let result = export(&source, &store, &build_id(), &mut []).await;

        assert_eq!(result, expected_result);
    }
}
