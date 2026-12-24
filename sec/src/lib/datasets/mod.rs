//! # Datasets
//!
//! Provides [`ArrowRow`], the trait of a row type of one dataset and its Arrow form, the row types
//! of the datasets, the [`UnitWriter`] of a unit and its parts, [`write_task_manifest()`], which
//! makes the units of a task visible, and the reads of the units and their rows, such as
//! [`current_units()`] and [`read_rows()`], and [`compare_series()`], the rows that a series run
//! writes.
//!
//! The Rust row types are the source of each schema. Each row type builds its Arrow arrays column
//! by column, and reads them back. [`schema_text()`] prints a schema for the snapshot tests.
//!
//! ## Modules
//!
//! - [`traits`]: The [`ArrowRow`] contract of a row type, the [`PartOrder`] of its rows in a
//!   part, and the [`SeriesRow`] of a series dataset.
//! - [`implementations`]: The row types, such as [`AsIsFactRow`], [`CandidateRow`],
//!   [`FilingRow`], [`FilingTemplateRow`], [`FindingRow`], [`MemberLabelRow`], [`SegmentAxisRow`], [`StandardizedFactRow`],
//!   [`TaxonomyElementRow`], and [`UnitManifestRow`], and their [`Provenance`] and [`RunColumns`].
//! - [`arrow_row_error`]: The [`ArrowRowError`] of a row type.
//! - [`current_facts`]: [`current_filings_and_candidates()`], which keeps one unit per filing,
//!   [`kept_units()`], the rank of that unit, [`current_templates()`], and [`UnitPreference`].
//! - [`part_writer`]: [`write_part()`] and the [`PartLocation`] of a part.
//! - [`part_write_error`]: The [`PartWriteError`] of [`write_part()`].
//! - [`unit_writer`]: The [`UnitWriter`], its [`UnitSpec`], and [`input_digest()`].
//! - [`task_manifest_writer`]: [`write_task_manifest()`] and the [`TaskLocation`] of a list file.
//! - [`transform_unit_writer`]: The [`TransformUnitWriter`] of the six datasets of a transform
//!   unit, and its [`SourceRows`].
//! - [`taxonomy_elements_writer`]: [`write_release_units()`], which writes the
//!   `taxonomy_elements` unit and the `segment_axes` unit of one release, and their rows.
//! - [`unit_write_error`]: The [`UnitWriteError`] of the writers of a unit and of a list file.
//! - [`unit_reader`]: [`current_units()`], [`current_units_as_of()`], [`series_units()`],
//!   their forms with no `inputs`, [`read_rows()`] with its [`RowFilter`], [`read_entities()`], and
//!   [`read_unit_snapshot()`] with its [`UnitSnapshot`].
//! - [`unit_read_error`]: The [`UnitReadError`] of the reads.
//! - [`schema_text`](mod@schema_text): The text form of a schema.
//! - [`series_compare`]: [`compare_series()`], the rows that a series run writes for one entity.
//! - [`series_compare_error`]: The [`SeriesCompareError`] of [`compare_series()`].
//! - [`series_plan`]: The decisions of the plan of a series run, such as its mode and unit keys.
//! - [`constants`]: The Arrow time zone, the type of the decimal columns, and the folder labels of
//!   the dataset paths.

pub mod arrow_row_error;
mod columns;
pub mod constants;
pub mod current_facts;
#[cfg(test)]
mod fixtures;
pub mod implementations;
pub mod part_write_error;
pub mod part_writer;
pub mod schema_text;
pub mod series_compare;
pub mod series_compare_error;
pub mod series_plan;
pub mod task_manifest_writer;
pub mod taxonomy_elements_writer;
pub mod traits;
pub mod transform_unit_writer;
pub mod unit_read_error;
pub mod unit_reader;
pub mod unit_write_error;
pub mod unit_writer;

pub use arrow_row_error::ArrowRowError;
pub use columns::round_to_decimal_scale;
pub use constants::{FOLDER_LABELS, UNIT_MANIFEST_FOLDER_LABELS, UTC_TIME_ZONE};
pub use current_facts::{
    UnitPreference, current_filings_and_candidates, current_templates, kept_units,
};
pub use implementations::{
    AsIsFactRow, CandidateRow, FactChange, FilingRow, FilingTemplateRow, FindingChange,
    FindingKind, FindingPeriod, FindingRow, FindingStep, MemberLabelRow, Provenance,
    ReconciliationMember, RunColumns, SegmentAxisRow, SicSource, SourceKind, StandardizedFactRow,
    TaxonomyElementRow, UnitManifestRow,
};
pub use part_write_error::PartWriteError;
pub use part_writer::{PartLocation, TaskAttempt, write_part};
pub use schema_text::schema_text;
pub use series_compare::compare_series;
pub use series_compare_error::SeriesCompareError;
pub use task_manifest_writer::{TaskLocation, write_task_manifest};
pub use taxonomy_elements_writer::{
    ReleaseUnitWrite, ReleaseWrite, release_unit_key, segment_axis_rows, taxonomy_element_rows,
    write_release_units,
};
pub use traits::{ArrowRow, PartOrder, SeriesChange, SeriesRow};
pub use transform_unit_writer::{SourceRows, TransformUnitStart, TransformUnitWriter};
pub use unit_read_error::UnitReadError;
pub use unit_reader::{
    CurrentUnits, RowFilter, UnitSnapshot, current_units, current_units_as_of,
    current_units_without_inputs, read_entities, read_files, read_files_with_inputs, read_rows,
    read_unit_snapshot, series_units, series_units_without_inputs,
};
pub use unit_write_error::UnitWriteError;
pub use unit_writer::{UnitSpec, UnitStart, UnitWriter, WrittenUnit, input_digest};
