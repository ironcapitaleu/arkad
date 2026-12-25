//! # Sample Filing Day
//!
//! Provides [`store_day`] and [`store_day_of`], which store one day in filesystem raw stores
//! under a temp root, and [`day_stores`], the readers of those stores.

use std::path::Path;

use jiff::civil::{Date, date};
use storage::implementations::repository::filesystem::{FilesystemRepository, Read};

use crate::implementations::states::extract::store_daily_index::daily_index_key;
use crate::jobs::transform::FilingDayStores;
use crate::shared::accession_number::AccessionNumber;
use crate::shared::cik::Cik;
use crate::shared::filing_documents_ref::instance_key;
use crate::shared::filing_ref::FilingRef;
use crate::shared::form::{Form, ParsedForm};
use crate::shared::raw_document::RawDocument;
use crate::shared::raw_source::{
    RawDailyIndex, RawSource, RawSubmissions, RawXbrlCalculations, RawXbrlInstance, RawXbrlLabels,
};
use crate::shared::stored_submissions::submissions_key;
use crate::tests::fixtures::sample_raw_store::{store_raw_document, store_raw_file};

/// The filed date of the sample day.
pub const DAY: Date = date(2026, 10, 29);

/// The `submissions` file of the CIK 1048911 that [`store_day`] stores.
pub const SUBMISSIONS: &[u8] = br#"{"cik":"1048911","sic":"4213"}"#;

/// The filesystem readers of the five raw stores of a day.
pub type DayStores = FilingDayStores<
    FilesystemRepository<Read, RawDocument<RawDailyIndex>>,
    FilesystemRepository<Read, RawDocument<RawXbrlInstance>>,
    FilesystemRepository<Read, RawDocument<RawXbrlLabels>>,
    FilesystemRepository<Read, RawDocument<RawXbrlCalculations>>,
    FilesystemRepository<Read, RawDocument<RawSubmissions>>,
>;

/// Returns the readers of the raw stores under `root`.
#[must_use]
pub fn day_stores(root: &Path) -> DayStores {
    FilingDayStores {
        daily_indexes: reader(root),
        instances: reader(root),
        labels: reader(root),
        calculations: reader(root),
        submissions: reader(root),
    }
}

/// Returns the 10-Q of the CIK 1048911 with the accession number `0001628280-26-0683NN`.
///
/// # Panics
///
/// Panics if `number` has more than two digits.
#[must_use]
pub fn filing(number: usize) -> FilingRef {
    FilingRef::new(
        Cik::new("1048911").expect("Given a hardcoded valid CIK, parsing should always succeed"),
        AccessionNumber::new(format!("0001628280-26-0683{number:02}"))
            .expect("Given an accession number of the right shape, parsing should always succeed"),
        ParsedForm::new(Form::TenQ, false),
        DAY,
    )
}

/// Stores the day [`DAY`] under `root`: `count` 10-Q filings of the CIK 1048911, each with
/// `instance` as its instance, an 8-K that is not selected, and [`SUBMISSIONS`].
///
/// # Panics
///
/// Panics if a write under `root` fails.
pub async fn store_day(root: &Path, count: usize, instance: &[u8]) {
    store_day_of(root, &vec![instance; count]).await;
}

/// Stores the day [`DAY`] under `root`, as [`store_day`] does, with one 10-Q filing per item of
/// `instances`, and the item as its instance.
///
/// # Panics
///
/// Panics if a write under `root` fails.
pub async fn store_day_of(root: &Path, instances: &[&[u8]]) {
    let mut entries = Vec::new();
    for (number, instance) in instances.iter().enumerate() {
        entries.push(daily_index_entry(
            "1048911",
            "10-Q",
            &format!("edgar/data/1048911/0001628280-26-0683{number:02}.txt"),
        ));
        store_raw_file::<RawXbrlInstance>(root, instance_key(&filing(number)), instance).await;
    }
    entries.push(daily_index_entry(
        "1170010",
        "8-K",
        "edgar/data/1170010/0001170010-26-000104.txt",
    ));
    let index = serde_json::Value::from(entries).to_string();
    store_raw_file::<RawDailyIndex>(root, daily_index_key(DAY), index.as_bytes()).await;
    let cik =
        Cik::new("1048911").expect("Given a hardcoded valid CIK, parsing should always succeed");
    store_raw_document::<RawSubmissions>(root, submissions_key(&cik), SUBMISSIONS).await;
}

/// Returns one entry of the JSON daily index of [`DAY`].
#[must_use]
pub fn daily_index_entry(cik: &str, form_type: &str, file_name: &str) -> serde_json::Value {
    serde_json::json!({
        "cik": cik,
        "companyName": "SAMPLE CORP",
        "formType": form_type,
        "dateFiled": "20261029",
        "fileName": file_name,
    })
}

/// Returns a reader of the raw documents of the source `S` under `root`.
fn reader<S: RawSource>(root: &Path) -> FilesystemRepository<Read, RawDocument<S>> {
    FilesystemRepository::builder()
        .reader()
        .document_type::<RawDocument<S>>()
        .root(root)
        .build()
}
