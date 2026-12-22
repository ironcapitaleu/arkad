//! # Sample Notes Filings
//!
//! Provides [`write_notes_filings`], which writes a Notes unit of `filings` to a dataset store,
//! and [`notes_industry`], the SIC that such a unit gives.

use jiff::Timestamp;
use jiff::civil::Date;
use storage::implementations::repository::filesystem::{DocumentKey, IngestionMode, InputDocument};
use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
use storage::shared::Sha256Digest;
use uuid::Uuid;
use xbrl::core::filing::{CompanyAttributes, EntityId, Filing, FilingId, IndustryCode};
use xbrl::core::form::Form;

use crate::datasets::implementations::{UnitInput, UnitKind};
use crate::datasets::{
    FilingRow, Provenance, RunColumns, SourceKind, TaskAttempt, TaskLocation, UnitSpec, UnitStart,
    UnitWriter, write_task_manifest,
};
use crate::shared::filing_input::StoredIndustry;

/// The fetch time of the Notes file that [`notes_industry`] names.
pub const FETCHED_AT: Timestamp = Timestamp::UNIX_EPOCH;

/// One filing of a sample Notes unit: a 10-K with its SIC, if it has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleNotesFiling {
    /// The CIK with ten digits.
    pub cik: &'static str,
    /// The accession number.
    pub accession: &'static str,
    /// The filed date.
    pub filed: Date,
    /// The acceptance time, if the filing has one.
    pub accepted: Option<Timestamp>,
    /// The SIC with four digits.
    pub sic: Option<&'static str>,
}

/// Writes one Notes unit of `filings` with the rows of `filings` to `datasets`. The one input of
/// the unit is the Notes file of `unit_key`, fetched at `fetched_at`.
///
/// # Panics
///
/// Panics if the store holds a unit of `unit_key`, or rejects a write.
pub async fn write_notes_filings(
    datasets: &WriteOnceFilesystemRepository,
    unit_key: &str,
    fetched_at: Option<Timestamp>,
    filings: &[SampleNotesFiling],
) {
    let source = notes_file(unit_key);
    let execution_id = Uuid::new_v4();
    let attempt = TaskAttempt {
        number: 0,
        is_bucket_split: false,
    };
    let spec = UnitSpec {
        source: Some(SourceKind::Notes),
        unit_kind: UnitKind::NotesFile,
        unit_key: unit_key.to_owned(),
        inputs: vec![UnitInput {
            key: source.key().as_path().display().to_string(),
            sha256: source.sha256().clone(),
            requested_url: None,
            produced_at: fetched_at,
        }],
        transform_version: 1,
        split: None,
        computed_at: None,
        run_tasks: None,
        execution_id,
        attempt,
        ingestion_mode: IngestionMode::Backfill,
    };
    let UnitStart::Write(mut writer) = UnitWriter::<FilingRow, _>::start(datasets, spec)
        .await
        .expect("Given a readable store, the start should always succeed")
    else {
        panic!("Given a store without a unit of the key, the writer should not skip");
    };
    let rows = filings
        .iter()
        .map(|filing| filing_row(filing, &source, execution_id))
        .collect();
    writer
        .push_groups(rows)
        .await
        .expect("Given filings with distinct accession numbers, the push should always succeed");
    let unit = writer
        .finish(Vec::new(), Vec::new())
        .await
        .expect("Given a writable store, the finish should always succeed");
    let task = TaskLocation {
        execution_id,
        task_index: 0,
        attempt,
    };
    write_task_manifest(datasets, &task, vec![unit], Timestamp::UNIX_EPOCH)
        .await
        .expect("Given a new execution, the list file should always be new");
}

/// Returns the SIC `sic` as the Notes file of `unit_key` gives it.
///
/// # Panics
///
/// Panics if `sic` breaks a rule of an industry code.
#[must_use]
pub fn notes_industry(unit_key: &str, sic: &str) -> StoredIndustry {
    StoredIndustry {
        code: industry_code(sic),
        source: notes_file(unit_key),
        retrieved_at: FETCHED_AT,
    }
}

fn notes_file(unit_key: &str) -> InputDocument {
    let key = DocumentKey::new(format!("sec/notes/{unit_key}_notes.zip"))
        .expect("Given a hardcoded unit key, the key should always build");
    InputDocument::new(key, Sha256Digest::of(unit_key))
}

fn industry_code(sic: &str) -> IndustryCode {
    IndustryCode::new(IndustryCode::SIC_SCHEME, sic)
        .expect("Given a hardcoded SIC of four digits, the code should always build")
}

fn filing_row(sample: &SampleNotesFiling, source: &InputDocument, execution_id: Uuid) -> FilingRow {
    FilingRow {
        filing: Filing {
            id: FilingId::new("sec", sample.accession)
                .expect("Given a hardcoded accession number, the ID should always build"),
            entity: EntityId::new("http://www.sec.gov/CIK", sample.cik)
                .expect("Given a hardcoded CIK, the entity should always build"),
            form: Form::new("10-K").expect("Given a hardcoded form, the form should always build"),
            is_amendment: false,
            filed: sample.filed,
            accepted: sample.accepted,
            period_of_report: None,
            fiscal_year: None,
            fiscal_period: None,
            company: CompanyAttributes {
                industry: sample.sic.map(industry_code),
                ..CompanyAttributes::default()
            },
        },
        sic_source: None,
        provenance: Provenance {
            source_kind: SourceKind::Notes,
            source_key: source.key().as_path().display().to_string(),
            source_sha256: source.sha256().clone(),
            ingestion_mode: IngestionMode::Backfill,
            run: RunColumns {
                transform_version: 1,
                execution_id,
                loaded_at: Timestamp::UNIX_EPOCH,
            },
        },
    }
}
