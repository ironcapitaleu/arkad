//! # Notes Reader
//!
//! Provides [`NotesMaps`], the `sub`, `dim`, and `tag` tables of one Notes file as maps and the
//! selection of its filings. Provides [`stream_filings`] and [`bucket_filings`], which send one
//! filing at a time to a channel.
//!
//! The reader reads the small tables whole, keeps the filings of
//! [`SELECTED_FORMS`] and their amendments, and builds one [`NotesFiling`] from the `num` and `txt`
//! rows of each selected filing.
//!
//! ## Modules
//!
//! - [`mod@bucket_count`]: The number K of buckets of the bucket split, [`bucket_count()`].
//! - [`bucket_split`]: The bucket split by hash buckets of `adsh`, [`bucket_of`], and its
//!   [`BucketEnd`].
//! - [`notes_reader_error`]: The [`NotesReaderError`] of a read.
//! - [`stream_split`]: The stream split by `adsh`, its channel message [`SplitFiling`], and its
//!   [`StreamEnd`].

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use xbrl::adapter::edgar::notes::NotesFiling;
use xbrl::adapter::edgar::notes::row::{DimRow, NumRow, SubRow, TagRow, TxtRow};

use crate::shared::form::{Form, SELECTED_FORMS};
use crate::shared::notes_archive::{NotesArchive, NotesTable};
use crate::shared::source_counts::DropReason;

pub mod bucket_count;
pub mod bucket_split;
mod columns;
pub mod notes_reader_error;
pub mod stream_split;

pub use bucket_count::{BUCKET_TEXT_BYTES, bucket_count};
pub use bucket_split::{BucketEnd, bucket_filings, bucket_of};
pub use notes_reader_error::NotesReaderError;
pub use stream_split::{OutOfOrderRow, SplitFiling, StreamEnd, stream_filings};

use columns::{Columns, DIM_COLUMNS, SUB_COLUMNS, TAG_COLUMNS, dim_row, sub_row, tag_row};

/// The `sub` rows of one Notes file by `adsh`, its `dim` rows by `dimh`, and its `tag` rows by
/// `tag` and `version`.
///
/// The `sub` rows split into the selected filings, whose form is in [`SELECTED_FORMS`] or an
/// amendment of one, and the accession numbers of the other filings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotesMaps {
    selected: BTreeMap<String, SubRow>,
    not_selected: HashSet<String>,
    dims: HashMap<String, DimRow>,
    tags: HashMap<(String, String), TagRow>,
}

impl NotesMaps {
    /// Reads `sub.tsv`, `dim.tsv`, and `tag.tsv` of the archive whole, and selects the filings.
    ///
    /// If two rows of `dim.tsv` hold one `dimh`, or two rows of `tag.tsv` one `tag` and `version`,
    /// the first row counts.
    ///
    /// # Errors
    ///
    /// Returns [`NotesReaderError::DuplicateSubRow`] if two rows of `sub.tsv` hold one `adsh`,
    /// [`NotesReaderError::MissingColumn`] if a header lacks a column of its row type, and
    /// [`NotesReaderError::FailedTableRead`] if a table fails its table format checks.
    pub fn read(archive: &NotesArchive) -> Result<Self, NotesReaderError> {
        let mut maps = Self::default();
        let subs = archive.table(NotesTable::Sub)?;
        let columns = Columns::new(NotesTable::Sub, subs.columns(), SUB_COLUMNS)?;
        for row in subs {
            maps.insert_sub(sub_row(&columns, &row?))?;
        }
        let dims = archive.table(NotesTable::Dim)?;
        let columns = Columns::new(NotesTable::Dim, dims.columns(), DIM_COLUMNS)?;
        for row in dims {
            let dim = dim_row(&columns, &row?);
            maps.dims.entry(dim.dimh.clone()).or_insert(dim);
        }
        let tags = archive.table(NotesTable::Tag)?;
        let columns = Columns::new(NotesTable::Tag, tags.columns(), TAG_COLUMNS)?;
        for row in tags {
            let tag = tag_row(&columns, &row?);
            maps.tags
                .entry((tag.tag.clone(), tag.version.clone()))
                .or_insert(tag);
        }
        Ok(maps)
    }

    /// Returns the `sub` rows of the selected filings, in the order of `adsh`.
    pub fn selected(&self) -> impl Iterator<Item = &SubRow> {
        self.selected.values()
    }

    /// Returns the number of `sub` rows whose form is not selected. The reader drops each under
    /// [`DropReason::FormNotSelected`].
    #[must_use]
    pub fn not_selected_sub_rows(&self) -> u64 {
        self.not_selected.len() as u64
    }

    /// Returns why the reader drops a `num` or `txt` row of the filing `adsh`, or `None` if the
    /// filing is selected.
    #[must_use]
    pub fn drop_reason(&self, adsh: &str) -> Option<DropReason> {
        if self.selected.contains_key(adsh) {
            None
        } else if self.not_selected.contains(adsh) {
            Some(DropReason::FormNotSelected)
        } else {
            Some(DropReason::NoSubRow)
        }
    }

    /// Builds the rows of one filing: its `sub` row, its `num` and `txt` rows, the `dim` rows that
    /// the `num` and `txt` rows name through `dimh`, and the `tag` rows that the `num` rows name.
    ///
    /// The `dim` rows follow the order of `dimh`, and the `tag` rows the order of `tag` and
    /// `version`. A `dimh` or a `tag` with no row in the maps adds no row.
    #[must_use]
    pub fn filing(&self, sub: &SubRow, num: Vec<NumRow>, txt: Vec<TxtRow>) -> NotesFiling {
        let dimhs: BTreeSet<&str> = num
            .iter()
            .map(|row| row.dimh.as_str())
            .chain(txt.iter().map(|row| row.dimh.as_str()))
            .collect();
        let tag_keys: BTreeSet<(String, String)> = num
            .iter()
            .map(|row| (row.tag.clone(), row.version.clone()))
            .collect();
        let dim = dimhs
            .into_iter()
            .filter_map(|dimh| self.dims.get(dimh).cloned())
            .collect();
        let tag = tag_keys
            .iter()
            .filter_map(|key| self.tags.get(key).cloned())
            .collect();
        NotesFiling {
            sub: sub.clone(),
            num,
            txt,
            dim,
            tag,
        }
    }

    /// Adds one `sub` row to the selected filings or to the other filings.
    fn insert_sub(&mut self, sub: SubRow) -> Result<(), NotesReaderError> {
        if self.selected.contains_key(&sub.adsh) || self.not_selected.contains(&sub.adsh) {
            return Err(NotesReaderError::DuplicateSubRow { adsh: sub.adsh });
        }
        if is_selected(&sub.form) {
            self.selected.insert(sub.adsh.clone(), sub);
        } else {
            self.not_selected.insert(sub.adsh);
        }
        Ok(())
    }
}

/// Returns `true` if the form text is a form of [`SELECTED_FORMS`] or an amendment of one, the
/// same rule as the daily path.
fn is_selected(form: &str) -> bool {
    Form::from_sec_str(form).is_ok_and(|parsed| SELECTED_FORMS.contains(&parsed.form()))
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::sample_notes_archive::{
        NotesZipBuilder, SUB_HEADER, TAG_HEADER, sample_tsv,
    };

    const SELECTED_ADSH: &str = "0000320193-24-000006";
    const AMENDMENT_ADSH: &str = "0000320193-24-000007";
    const NOT_SELECTED_ADSH: &str = "0000320193-24-000008";

    /// Opens a sample archive whose `sub.tsv` holds one row per pair of `adsh` and form.
    fn archive_with_subs(subs: &[(&str, &str)]) -> NotesArchive {
        let rows: Vec<Vec<(&str, &str)>> = subs
            .iter()
            .map(|&(adsh, form)| vec![("adsh", adsh), ("form", form)])
            .collect();
        let rows: Vec<&[(&str, &str)]> = rows.iter().map(Vec::as_slice).collect();
        let mut builder = NotesZipBuilder::sample();
        builder.member_mut("sub.tsv").content = sample_tsv(SUB_HEADER, &rows).into_bytes();
        builder.member_mut("tag.tsv").content = sample_tsv(
            TAG_HEADER,
            &[
                &[
                    ("tag", "Revenues"),
                    ("version", "us-gaap/2024"),
                    ("datatype", "monetary"),
                ],
                &[
                    ("tag", "Assets"),
                    ("version", "us-gaap/2024"),
                    ("datatype", "monetary"),
                ],
            ],
        )
        .into_bytes();
        NotesArchive::open(&Bytes::from(builder.build()))
            .expect("Given the sample members, the container checks should always pass")
    }

    fn sample_maps() -> NotesMaps {
        let archive = archive_with_subs(&[
            (NOT_SELECTED_ADSH, "8-K"),
            (SELECTED_ADSH, "10-Q"),
            (AMENDMENT_ADSH, "10-K/A"),
        ]);
        NotesMaps::read(&archive)
            .expect("Given a sample with one sub row per adsh, the read should always succeed")
    }

    fn num_row(tag: &str, dimh: &str) -> NumRow {
        NumRow {
            tag: tag.to_owned(),
            version: "us-gaap/2024".to_owned(),
            dimh: dimh.to_owned(),
            ..NumRow::default()
        }
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_notes_maps() {
        implements_auto_traits::<NotesMaps>();
    }

    #[test]
    fn should_select_the_filings_of_the_selected_forms_and_their_amendments_when_the_sub_rows_hold_other_forms_too()
     {
        let maps = sample_maps();

        let expected_result = vec![SELECTED_ADSH, AMENDMENT_ADSH];

        let result: Vec<&str> = maps.selected().map(|sub| sub.adsh.as_str()).collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_drop_the_rows_as_form_not_selected_when_the_form_is_not_selected() {
        let maps = sample_maps();

        let expected_result = Some(DropReason::FormNotSelected);

        let result = maps.drop_reason(NOT_SELECTED_ADSH);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_drop_the_rows_as_no_sub_row_when_no_sub_row_holds_the_adsh() {
        let maps = sample_maps();

        let expected_result = Some(DropReason::NoSubRow);

        let result = maps.drop_reason("0000320193-24-000099");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_rows_when_the_filing_is_selected() {
        let maps = sample_maps();

        let expected_result = None;

        let result = maps.drop_reason(SELECTED_ADSH);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_one_sub_row_when_one_sub_row_holds_a_form_not_selected() {
        let maps = sample_maps();

        let expected_result = 1;

        let result = maps.not_selected_sub_rows();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_duplicate_sub_row_when_two_sub_rows_hold_one_adsh() {
        let archive = archive_with_subs(&[(SELECTED_ADSH, "10-Q"), (SELECTED_ADSH, "8-K")]);

        let expected_result = Err(NotesReaderError::DuplicateSubRow {
            adsh: SELECTED_ADSH.to_owned(),
        });

        let result = NotesMaps::read(&archive);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_named_dim_and_tag_rows_in_key_order_when_the_rows_name_them_in_another_order()
    {
        let maps = sample_maps();
        let sub = SubRow {
            adsh: SELECTED_ADSH.to_owned(),
            form: "10-Q".to_owned(),
            ..SubRow::default()
        };
        let num = vec![
            num_row("Revenues", "0x1a2b3c4d"),
            num_row("Assets", "0x1a2b3c4d"),
        ];
        let txt = vec![TxtRow {
            dimh: "0x00000000".to_owned(),
            ..TxtRow::default()
        }];

        let expected_result = NotesFiling {
            sub: sub.clone(),
            num: num.clone(),
            txt: txt.clone(),
            dim: vec![
                DimRow {
                    dimh: "0x00000000".to_owned(),
                    segments: String::new(),
                    segt: "0".to_owned(),
                },
                DimRow {
                    dimh: "0x1a2b3c4d".to_owned(),
                    segments: "Axis=A\tB;".to_owned(),
                    segt: "0".to_owned(),
                },
            ],
            tag: vec![
                TagRow {
                    tag: "Assets".to_owned(),
                    version: "us-gaap/2024".to_owned(),
                    datatype: "monetary".to_owned(),
                },
                TagRow {
                    tag: "Revenues".to_owned(),
                    version: "us-gaap/2024".to_owned(),
                    datatype: "monetary".to_owned(),
                },
            ],
        };

        let result = maps.filing(&sub, num, txt);

        assert_eq!(result, expected_result);
    }
}
