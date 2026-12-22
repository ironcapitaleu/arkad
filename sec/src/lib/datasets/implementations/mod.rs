//! # Implementations
//!
//! Provides the row types of the datasets, and the [`Provenance`] and [`RunColumns`] they
//! share.
//!
//! ## Modules
//!
//! - [`as_is_fact_row`]: [`AsIsFactRow`], one row of `as_is_facts`.
//! - [`candidate_row`]: [`CandidateRow`], one row of `candidates`.
//! - [`filing_row`]: [`FilingRow`], one row of `filings`.
//! - [`filing_template_row`]: [`FilingTemplateRow`], one row of `filing_templates`.
//! - [`finding_row`]: [`FindingRow`], one row of `findings`.
//! - [`member_label_row`]: [`MemberLabelRow`], one row of `member_labels`.
//! - [`provenance`]: [`Provenance`], the raw document of a row and the run that wrote it.
//! - [`run_columns`]: [`RunColumns`], the version of the output and the run that wrote a row.
//! - [`segment_axis_row`]: [`SegmentAxisRow`], one row of `segment_axes`.
//! - [`standardized_fact_row`]: [`StandardizedFactRow`], one row of `standardized_facts`.
//! - [`taxonomy_element_row`]: [`TaxonomyElementRow`], one row of `taxonomy_elements`.
//! - [`unit_manifest_row`]: [`UnitManifestRow`], one row of `unit_manifests`.

pub mod as_is_fact_row;
pub mod candidate_row;
pub mod filing_row;
pub mod filing_template_row;
pub mod finding_row;
pub mod member_label_row;
pub mod provenance;
pub mod run_columns;
pub mod segment_axis_row;
pub mod standardized_fact_row;
pub mod taxonomy_element_row;
pub mod unit_manifest_row;

pub use as_is_fact_row::AsIsFactRow;
pub use candidate_row::CandidateRow;
pub use filing_row::{FilingRow, SicSource};
pub use filing_template_row::FilingTemplateRow;
pub use finding_row::{FindingChange, FindingKind, FindingPeriod, FindingRow, FindingStep};
pub use member_label_row::MemberLabelRow;
pub use provenance::{Provenance, SourceKind};
pub use run_columns::RunColumns;
pub use segment_axis_row::{ReconciliationMember, SegmentAxisRow};
pub use standardized_fact_row::{FactChange, StandardizedFactRow};
pub use taxonomy_element_row::TaxonomyElementRow;
pub use unit_manifest_row::{
    DroppedRows, NotesSplit, TableRows, UnitFile, UnitInput, UnitKind, UnitManifestRow,
};
