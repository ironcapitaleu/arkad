//! # Fixture Rows
//!
//! Provides the rows of the files table for the eight fixture files: `companies.json`,
//! `screener.json`, and the company files of Apple, Microsoft, Amazon, NVIDIA, Meta, and
//! Alphabet.

use crate::file_source::FileRow;

/// The CIKs of the six fixture companies, with the text of each company file.
const COMPANY_FILES: [(&str, &str); 6] = [
    (
        "0000320193",
        include_str!("../../../fixtures/companies/0000320193.json"),
    ),
    (
        "0000789019",
        include_str!("../../../fixtures/companies/0000789019.json"),
    ),
    (
        "0001018724",
        include_str!("../../../fixtures/companies/0001018724.json"),
    ),
    (
        "0001045810",
        include_str!("../../../fixtures/companies/0001045810.json"),
    ),
    (
        "0001326801",
        include_str!("../../../fixtures/companies/0001326801.json"),
    ),
    (
        "0001652044",
        include_str!("../../../fixtures/companies/0001652044.json"),
    ),
];

/// Returns the eight rows of the fixture files: `companies.json`, `screener.json`, then the six
/// company files in the order of their CIK.
#[must_use]
pub fn fixture_rows() -> Vec<FileRow> {
    let mut rows = vec![
        FileRow {
            path: "companies.json".to_owned(),
            cik: None,
            kind: "companies".to_owned(),
            schema_version: Some(2),
            body: include_str!("../../../fixtures/companies.json").to_owned(),
        },
        FileRow {
            path: "screener.json".to_owned(),
            cik: None,
            kind: "screener".to_owned(),
            schema_version: Some(2),
            body: include_str!("../../../fixtures/screener.json").to_owned(),
        },
    ];
    rows.extend(COMPANY_FILES.iter().map(|(cik, body)| FileRow {
        path: format!("companies/{cik}.json"),
        cik: Some((*cik).to_owned()),
        kind: "company".to_owned(),
        schema_version: Some(3),
        body: (*body).to_owned(),
    }));
    rows
}

/// Returns the rows with the body of the row at the path changed by `change`.
///
/// # Panics
///
/// Panics if no row has the path, or if its body is not JSON. Both are mistakes of the test.
pub fn replace_body(
    mut rows: Vec<FileRow>,
    path: &str,
    change: impl FnOnce(&mut serde_json::Value),
) -> Vec<FileRow> {
    let row = rows
        .iter_mut()
        .find(|row| row.path == path)
        .expect("Given a path of a fixture file, a row should have it");
    let mut body: serde_json::Value = serde_json::from_str(&row.body)
        .expect("Given the body of a fixture file, the body should always be JSON");
    change(&mut body);
    row.body = body.to_string();
    rows
}
