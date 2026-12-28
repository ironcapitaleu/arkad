//! # Export Constants
//!
//! Provides the paths of the list files and the names and headers of the objects of a release
//! and of a benchmark run.

/// The path of the list of companies, which also gives the `as_of` date of the release.
pub const COMPANIES_PATH: &str = "companies.json";

/// The path of the screener.
pub const SCREENER_PATH: &str = "screener.json";

/// The path of the statement rows of each industry template.
pub const LAYOUTS_PATH: &str = "layouts.json";

/// The folder that holds each release, as `releases/<as_of>-<build_id>/`.
pub const RELEASES_FOLDER: &str = "releases";

// Deviation: the name of the archive names the storage layer, because the frontend reads the
// archive by this name.
/// The name of the archive of all files in the folder of a release.
pub const ARCHIVE_NAME: &str = "gold.tar.gz";

/// The name of the manifest in the folder of a release.
pub const MANIFEST_NAME: &str = "manifest.json";

/// The name of the plausibility report in the folder of a release.
pub const PLAUSIBILITY_NAME: &str = "plausibility.json";

/// The name of the pointer to the current release, at the root of the store.
pub const POINTER_NAME: &str = "latest.json";

/// The folder of the benchmark in the store of the benchmarks.
pub const BENCHMARK_FOLDER: &str = "benchmark-1";

/// The name of the answer key in the folder of a benchmark.
pub const ANSWER_KEY_NAME: &str = "template.csv";

/// The name of the benchmark report as a table in the folder of a run.
pub const BENCHMARK_CSV_NAME: &str = "report.csv";

/// The name of the benchmark report as a page in the folder of a run.
pub const BENCHMARK_PAGE_NAME: &str = "report.html";

/// The media type of the archive.
pub const ARCHIVE_CONTENT_TYPE: &str = "application/gzip";

/// The media type of the manifest and the pointer.
pub const JSON_CONTENT_TYPE: &str = "application/json";

/// The media type of the benchmark report as a table.
pub const CSV_CONTENT_TYPE: &str = "text/csv; charset=utf-8";

/// The media type of the benchmark report as a page.
pub const HTML_CONTENT_TYPE: &str = "text/html; charset=utf-8";

/// The `Cache-Control` of the pointer. A reader always gets the current pointer, never a copy of
/// a cache.
pub const POINTER_CACHE_CONTROL: &str = "no-store";

/// The permissions of each file in the archive: the owner reads and writes, others read.
pub const ARCHIVE_FILE_MODE: u32 = 0o644;
