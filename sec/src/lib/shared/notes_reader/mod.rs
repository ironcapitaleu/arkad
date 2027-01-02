//! # Notes Reader
//!
//! Provides [`NotesMaps`], the `sub`, `dim`, and `tag` tables, the filed sums of `cal`, and the labels of their
//! totals and lines in `pre` of one Notes file as maps, and the selection of its filings. Provides [`stream_filings`] and
//! [`bucket_filings`], which send one filing at a time to a channel.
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

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use xbrl::adapter::edgar::labels::LABELED_ELEMENTS;
use xbrl::adapter::edgar::notes::NotesFiling;
use xbrl::adapter::edgar::notes::row::{
    CalRow, DimRow, LineLabelRow, MemberTagRow, NumRow, SubRow, TagRow, TxtRow,
};
use xbrl::core::member_label::member_name;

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

use columns::{
    CAL_COLUMNS, Columns, DIM_COLUMNS, MEMBER_TAG_COLUMNS, PRE_COLUMNS, SUB_COLUMNS, TAG_COLUMNS,
    cal_row, dim_row, member_tag_row, sub_row, tag_row,
};

/// The start of the name of each US GAAP total of the investing cash flow, with and without the
/// discontinued operations. An element of the filer with this start counts too.
const INVESTING_TOTAL_PREFIX: &str = "NetCashProvidedByUsedInInvestingActivities";

/// The start of the name of each US GAAP total of the operating cash flow. The sum of the whole cash flow
/// statement has such a line. Another measure of the filer can have one too.
const OPERATING_TOTAL_PREFIX: &str = "NetCashProvidedByUsedInOperatingActivities";

/// The US GAAP element of the operating income. The sums of the income statement lead to it.
const OPERATING_INCOME: &str = "OperatingIncomeLoss";

/// The start of the name of each US GAAP element of the pretax income. Such a sum can hold a filed revenue as a line.
const PRETAX_INCOME_PREFIX: &str = "IncomeLossFromContinuingOperationsBeforeIncomeTaxes";

/// The US GAAP element of the income tax. The sum of the net income has it as a line.
const INCOME_TAX: &str = "IncomeTaxExpenseBenefit";

/// The start of the name of each US GAAP element that holds cash with restricted cash. Some filers use it for the cash
/// line of the balance sheet, so a sum of the balance sheet has such a line.
const CASH_WITH_RESTRICTED_CASH_PREFIX: &str = "CashCashEquivalentsRestrictedCash";

/// The US GAAP totals of the balance sheet that can hold the cash line.
const TOTALS_WITH_CASH: [&str; 2] = ["AssetsCurrent", "Assets"];

/// The US GAAP element of the net income that is available to common shareholders. Its sum subtracts the shares
/// of other owners and the preferred dividends from the net income.
const INCOME_FOR_COMMON_SHAREHOLDERS: &str = "NetIncomeLossAvailableToCommonStockholdersBasic";

/// The start of the name of each element of a net income. An element of the filer with this start counts too.
const NET_INCOME_PREFIX: &str = "NetIncome";

/// The US GAAP elements that can hold the net income of all owners. Another net income whose sum has such a line can be the net
/// income of the parent. The second element is the net income of the parent itself, so its own sum does not count.
const INCOMES_OF_ALL_OWNERS: [&str; 2] = ["ProfitLoss", NET_INCOME_OF_THE_PARENT];

/// The US GAAP element of the net income of the parent.
const NET_INCOME_OF_THE_PARENT: &str = "NetIncomeLoss";

/// The US GAAP element of the total of the liabilities and the equity. Its sum shows which line is the equity of the parent.
const LIABILITIES_AND_EQUITY: &str = "LiabilitiesAndStockholdersEquity";

/// The texts of the column `stmt` of the rows with labels that a rule reads: the cash flow statement, the income
/// statement, the statement of comprehensive income, and the balance sheet.
const LABELED_STATEMENTS: [&str; 4] = ["CF", "IS", "CI", "BS"];

/// The `sub` rows of one Notes file by `adsh`, its `dim` rows by `dimh`, its `tag` rows by `tag`
/// and `version`, the `tag` rows of its members, and the filed sums of its selected filings.
///
/// It also holds the labels of the totals and lines of these sums, and of [`LABELED_ELEMENTS`]. They come from the cash flow statement, the income statement,
/// the statement of comprehensive income, and the balance sheet.
///
/// The `sub` rows split into the selected filings, whose form is in [`SELECTED_FORMS`] or an
/// amendment of one, and the accession numbers of the other filings.
///
/// The filed sums hold a group of `cal.tsv` if one of these is true:
///
/// - A parent is an investing total, the operating income, the pretax income, the net income available to common
///   shareholders, or the total of the liabilities and the equity.
/// - A parent is an element other than `NetIncomeLoss` whose name starts with `NetIncome`, and a child is `ProfitLoss` or
///   `NetIncomeLoss`.
/// - A child is an operating total, the income tax, or cash with restricted cash.
/// - The parent is `AssetsCurrent` or `Assets`, and a child has `Cash` in its name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotesMaps {
    selected: BTreeMap<String, SubRow>,
    not_selected: HashSet<String>,
    dims: HashMap<String, DimRow>,
    tags: HashMap<(String, String), TagRow>,
    /// The custom member rows by member name and `version`, the accession number of the filing.
    custom_members: HashMap<(String, String), MemberTagRow>,
    /// The standard member row of the latest taxonomy year by member name.
    standard_members: HashMap<String, MemberTagRow>,
    /// The `cal` rows by `adsh`. [`NotesMaps`] says which groups they hold.
    filed_sums: HashMap<String, Vec<CalRow>>,
    /// The labels of the totals and lines of the filed sums, and of [`LABELED_ELEMENTS`], in [`LABELED_STATEMENTS`] by `adsh`.
    line_labels: HashMap<String, Vec<LineLabelRow>>,
}

impl NotesMaps {
    /// Reads `sub.tsv`, `dim.tsv`, and `tag.tsv` of the archive whole, and selects the filings. Of
    /// `cal.tsv`, it keeps the groups that [`NotesMaps`] names. Of `pre.tsv`, it keeps the labels of their totals and lines,
    /// and of [`LABELED_ELEMENTS`].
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
        let member_columns = Columns::new(NotesTable::Tag, tags.columns(), MEMBER_TAG_COLUMNS)?;
        for row in tags {
            let row = row?;
            let tag = tag_row(&columns, &row);
            if let Some(member) = member_name(&tag.tag) {
                maps.insert_member(member.to_owned(), member_tag_row(&member_columns, &row));
            }
            maps.tags
                .entry((tag.tag.clone(), tag.version.clone()))
                .or_insert(tag);
        }
        maps.filed_sums = filed_sums(archive, &maps.selected)?;
        maps.line_labels = line_labels(archive, &maps.selected, &maps.filed_sums)?;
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
    /// the `num` and `txt` rows name through `dimh`, the `tag` rows that the `num` rows name, the
    /// `tag` row of each member that the `dim` rows name, and the `cal` rows of its filed sums.
    ///
    /// The `dim` rows follow the order of `dimh`, the `tag` rows the order of `tag` and `version`,
    /// and the member rows the order of the member. A `dimh`, a `tag`, or a member with no row in
    /// the maps adds no row. A member takes the `tag` row of the filing if one exists, else the
    /// standard `tag` row of the latest taxonomy year.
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
        let dim: Vec<DimRow> = dimhs
            .into_iter()
            .filter_map(|dimh| self.dims.get(dimh).cloned())
            .collect();
        let tag = tag_keys
            .iter()
            .filter_map(|key| self.tags.get(key).cloned())
            .collect();
        let members = self.member_rows(&dim, &sub.adsh);
        NotesFiling {
            sub: sub.clone(),
            num,
            txt,
            dim,
            tag,
            members,
            cal: self.filed_sums.get(&sub.adsh).cloned().unwrap_or_default(),
            line_labels: self.line_labels.get(&sub.adsh).cloned().unwrap_or_default(),
        }
    }

    /// Returns the row of each member that the `dim` rows name, in the order of the member. A
    /// `dim` row whose segments the SEC truncated names no member.
    fn member_rows(&self, dim: &[DimRow], adsh: &str) -> Vec<MemberTagRow> {
        let members: BTreeSet<&str> = dim
            .iter()
            .filter_map(|row| row.pairs().ok())
            .flatten()
            .map(|(_, member)| member)
            .collect();
        members
            .into_iter()
            .filter_map(|member| self.member_row(member, adsh).cloned())
            .collect()
    }

    /// Returns the row of the member `member` for the filing `adsh`: the tag of the filing if one
    /// exists, else the standard tag of the latest taxonomy year. A tag of another filing never
    /// counts.
    fn member_row(&self, member: &str, adsh: &str) -> Option<&MemberTagRow> {
        self.custom_members
            .get(&(member.to_owned(), adsh.to_owned()))
            .or_else(|| self.standard_members.get(member))
    }

    /// Adds one member row under `member`, the name that the `dim` rows hold. A custom row goes
    /// under its `version`. A standard row replaces the row of the member only if its taxonomy
    /// year is later. So of two rows with one `tag` and `version`, the first row counts.
    fn insert_member(&mut self, member: String, row: MemberTagRow) {
        if row.is_custom() {
            self.custom_members
                .entry((member, row.version.clone()))
                .or_insert(row);
            return;
        }
        match self.standard_members.entry(member) {
            Entry::Vacant(entry) => {
                entry.insert(row);
            }
            Entry::Occupied(mut entry) => {
                if taxonomy_year(&row.version) > taxonomy_year(&entry.get().version) {
                    entry.insert(row);
                }
            }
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

/// Returns the `cal` rows of each selected filing by `adsh`, of the groups that
/// [`NotesMaps`] names. The rows of a filing follow the order of `grp` and `arc`.
///
/// Reads `cal.tsv` twice, because the row with the total can follow the other rows of its group.
///
/// # Errors
///
/// Returns [`NotesReaderError::MissingColumn`] if the header lacks a column of [`CalRow`], and
/// [`NotesReaderError::FailedTableRead`] if the table fails its table format checks.
fn filed_sums(
    archive: &NotesArchive,
    selected: &BTreeMap<String, SubRow>,
) -> Result<HashMap<String, Vec<CalRow>>, NotesReaderError> {
    let mut groups: HashMap<String, HashSet<String>> = HashMap::new();
    for_each_cal_row(archive, |[adsh, grp, _, _, ptag, _, ctag, _]| {
        let has_total = ptag.starts_with(INVESTING_TOTAL_PREFIX)
            || ptag == OPERATING_INCOME
            || ptag.starts_with(PRETAX_INCOME_PREFIX)
            || ptag == INCOME_FOR_COMMON_SHAREHOLDERS
            || (ptag.starts_with(NET_INCOME_PREFIX)
                && ptag != NET_INCOME_OF_THE_PARENT
                && INCOMES_OF_ALL_OWNERS.contains(&ctag))
            || ptag == LIABILITIES_AND_EQUITY
            || ctag.starts_with(OPERATING_TOTAL_PREFIX)
            || ctag == INCOME_TAX
            || ctag.starts_with(CASH_WITH_RESTRICTED_CASH_PREFIX)
            || (TOTALS_WITH_CASH.contains(&ptag) && ctag.contains("Cash"));
        if has_total && selected.contains_key(adsh) {
            groups
                .entry(adsh.to_owned())
                .or_default()
                .insert(grp.to_owned());
        }
    })?;
    let mut sums: HashMap<String, Vec<CalRow>> = HashMap::new();
    for_each_cal_row(archive, |texts @ [adsh, grp, ..]| {
        if groups.get(adsh).is_some_and(|kept| kept.contains(grp)) {
            sums.entry(adsh.to_owned())
                .or_default()
                .push(cal_row(texts));
        }
    })?;
    for rows in sums.values_mut() {
        rows.sort_by_key(|row| (number(&row.grp), number(&row.arc)));
    }
    Ok(sums)
}

/// Returns the `pre` rows of [`LABELED_STATEMENTS`] whose tag is a total or a line of the filed sums `sums`, or one of
/// [`LABELED_ELEMENTS`] in a filing of `selected`, by `adsh`.
///
/// # Errors
///
/// Returns [`NotesReaderError::MissingColumn`] if the header lacks a column of [`PRE_COLUMNS`], and
/// [`NotesReaderError::FailedTableRead`] if the table fails its table format checks.
fn line_labels(
    archive: &NotesArchive,
    selected: &BTreeMap<String, SubRow>,
    sums: &HashMap<String, Vec<CalRow>>,
) -> Result<HashMap<String, Vec<LineLabelRow>>, NotesReaderError> {
    let rows = archive.table(NotesTable::Pre)?;
    let columns = Columns::new(NotesTable::Pre, rows.columns(), PRE_COLUMNS)?;
    let mut labels: HashMap<String, Vec<LineLabelRow>> = HashMap::new();
    for row in rows {
        let row = row?;
        let [adsh, stmt, tag, version, plabel] = columns.texts(&row);
        let is_in_a_sum = || {
            sums.get(adsh).is_some_and(|sums| {
                sums.iter()
                    .flat_map(|arc| [(&arc.ptag, &arc.pversion), (&arc.ctag, &arc.cversion)])
                    .any(|(name, name_version)| name == tag && name_version == version)
            })
        };
        let is_labeled = || selected.contains_key(adsh) && LABELED_ELEMENTS.contains(&tag);
        if LABELED_STATEMENTS.contains(&stmt) && (is_labeled() || is_in_a_sum()) {
            labels
                .entry(adsh.to_owned())
                .or_default()
                .push(LineLabelRow {
                    tag: tag.to_owned(),
                    version: version.to_owned(),
                    plabel: plabel.to_owned(),
                });
        }
    }
    Ok(labels)
}

/// Calls `visit` with the texts of [`CAL_COLUMNS`] in each row of `cal.tsv`.
fn for_each_cal_row(
    archive: &NotesArchive,
    mut visit: impl FnMut([&str; 8]),
) -> Result<(), NotesReaderError> {
    let rows = archive.table(NotesTable::Cal)?;
    let columns = Columns::new(NotesTable::Cal, rows.columns(), CAL_COLUMNS)?;
    for row in rows {
        visit(columns.texts(&row?));
    }
    Ok(())
}

/// Returns the number that `text` holds, or the highest number if it holds none, so that such a row
/// goes last.
fn number(text: &str) -> u32 {
    text.parse().unwrap_or(u32::MAX)
}

/// Returns the year of the taxonomy version `version`, the part after `/`, as in `2024` of
/// `us-gaap/2024`. `dim.tsv` drops the prefix of a member, so the year alone orders the versions of
/// two taxonomies.
fn taxonomy_year(version: &str) -> &str {
    version.rsplit_once('/').map_or(version, |(_, year)| year)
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
        CAL_HEADER, DIM_HEADER, NotesZipBuilder, PRE_HEADER, SUB_HEADER, TAG_HEADER, sample_tsv,
    };

    const SELECTED_ADSH: &str = "0000320193-24-000006";
    const AMENDMENT_ADSH: &str = "0000320193-24-000007";
    const NOT_SELECTED_ADSH: &str = "0000320193-24-000008";
    const OTHER_FILER_ADSH: &str = "0000789019-24-000010";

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
            members: vec![],
            cal: vec![],
            line_labels: vec![],
        };

        let result = maps.filing(&sub, num, txt);

        assert_eq!(result, expected_result);
    }

    /// Reads a sample with one 10-K, a second 10-K of another filer, one 8-K, and one `cal.tsv` row
    /// per tuple of `adsh`, `grp`, `arc`, parent, and child.
    fn maps_with_cal(rows: &[(&str, &str, &str, &str, &str)]) -> NotesMaps {
        maps_with_cal_and_pre(rows, &[])
    }

    /// Reads the sample of [`maps_with_cal`] with one `pre.tsv` row per tuple of `adsh`, `stmt`, tag, and label.
    fn maps_with_cal_and_pre(
        rows: &[(&str, &str, &str, &str, &str)],
        labels: &[(&str, &str, &str, &str)],
    ) -> NotesMaps {
        let pre: Vec<[(&str, &str); 4]> = labels
            .iter()
            .map(|&(adsh, stmt, tag, plabel)| {
                [
                    ("adsh", adsh),
                    ("stmt", stmt),
                    ("tag", tag),
                    ("plabel", plabel),
                ]
            })
            .collect();
        let pre: Vec<&[(&str, &str)]> = pre.iter().map(<[_; 4]>::as_slice).collect();
        let fields: Vec<[(&str, &str); 5]> = rows
            .iter()
            .map(|&(adsh, grp, arc, ptag, ctag)| {
                [
                    ("adsh", adsh),
                    ("grp", grp),
                    ("arc", arc),
                    ("ptag", ptag),
                    ("ctag", ctag),
                ]
            })
            .collect();
        let fields: Vec<&[(&str, &str)]> = fields.iter().map(<[_; 5]>::as_slice).collect();
        let mut builder = NotesZipBuilder::sample();
        builder.member_mut("sub.tsv").content = sample_tsv(
            SUB_HEADER,
            &[
                &[("adsh", SELECTED_ADSH), ("form", "10-K")],
                &[("adsh", OTHER_FILER_ADSH), ("form", "10-K")],
                &[("adsh", NOT_SELECTED_ADSH), ("form", "8-K")],
            ],
        )
        .into_bytes();
        builder.member_mut("cal.tsv").content = sample_tsv(CAL_HEADER, &fields).into_bytes();
        builder.member_mut("pre.tsv").content = sample_tsv(PRE_HEADER, &pre).into_bytes();
        let archive = NotesArchive::open(&Bytes::from(builder.build()))
            .expect("Given the sample members, the container checks should always pass");
        NotesMaps::read(&archive)
            .expect("Given a sample with one sub row per adsh, the read should always succeed")
    }

    fn selected_sub() -> SubRow {
        SubRow {
            adsh: SELECTED_ADSH.to_owned(),
            ..SubRow::default()
        }
    }

    /// Returns the kept labels of the selected filing with one filed sum, for one `pre.tsv` row.
    fn labels_of_row(row: (&str, &str, &str, &str)) -> Vec<String> {
        let maps = maps_with_cal_and_pre(
            &[(
                SELECTED_ADSH,
                "2",
                "1",
                INVESTING_TOTAL_PREFIX,
                "CapitalExpenditures",
            )],
            &[row],
        );
        maps.filing(&selected_sub(), vec![], vec![])
            .line_labels
            .into_iter()
            .map(|label| label.plabel)
            .collect()
    }

    #[test]
    fn should_keep_the_label_when_the_cash_flow_statement_shows_a_line_of_the_sum() {
        let row = (
            SELECTED_ADSH,
            "CF",
            "CapitalExpenditures",
            "Capital spending",
        );

        let expected_result = vec!["Capital spending"];

        let result = labels_of_row(row);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_label_when_the_balance_sheet_shows_a_line_of_the_sum() {
        let row = (
            SELECTED_ADSH,
            "BS",
            "CapitalExpenditures",
            "Capital spending",
        );

        let expected_result = vec!["Capital spending"];

        let result = labels_of_row(row);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_label_when_the_income_statement_shows_a_line_of_the_sum() {
        let row = (
            SELECTED_ADSH,
            "IS",
            "CapitalExpenditures",
            "Capital spending",
        );

        let expected_result = vec!["Capital spending"];

        let result = labels_of_row(row);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_label_when_the_statement_shows_the_total_of_the_sum() {
        let row = (SELECTED_ADSH, "CF", INVESTING_TOTAL_PREFIX, "Cash used");

        let expected_result = vec!["Cash used"];

        let result = labels_of_row(row);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_label_when_an_unclassified_statement_shows_the_line() {
        let row = (
            SELECTED_ADSH,
            "UN",
            "CapitalExpenditures",
            "Capital spending",
        );

        let expected_result: Vec<String> = vec![];

        let result = labels_of_row(row);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_label_when_the_tag_is_no_line_of_the_sum() {
        let row = (SELECTED_ADSH, "CF", "NetIncomeLoss", "Net income");

        let expected_result: Vec<String> = vec![];

        let result = labels_of_row(row);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_label_when_the_income_statement_shows_an_amount_per_share() {
        let row = (
            SELECTED_ADSH,
            "IS",
            "EarningsPerShareBasic",
            "Basic and diluted",
        );

        let expected_result = vec!["Basic and diluted"];

        let result = labels_of_row(row);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_label_when_the_income_statement_shows_an_amount_per_unit() {
        let elements = [
            "NetIncomeLossPerOutstandingLimitedPartnershipUnitBasicNetOfTax",
            "NetIncomeLossPerOutstandingLimitedPartnershipAndGeneralPartnershipUnitBasic",
            "NetIncomeLossNetOfTaxPerOutstandingLimitedPartnershipUnitDiluted",
        ];

        let expected_result = vec![vec!["Basic and diluted".to_owned()]; 3];

        let result: Vec<Vec<String>> = elements
            .into_iter()
            .map(|element| labels_of_row((SELECTED_ADSH, "IS", element, "Basic and diluted")))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_label_of_an_amount_per_share_when_the_filing_is_not_selected() {
        let row = (
            "0000000000-24-000001",
            "IS",
            "EarningsPerShareBasic",
            "Basic",
        );
        let maps = maps_with_cal_and_pre(&[], &[row]);

        let expected_result: HashMap<String, Vec<LineLabelRow>> = HashMap::new();

        let result = maps.line_labels;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_label_when_the_row_belongs_to_another_filing() {
        let row = (
            OTHER_FILER_ADSH,
            "CF",
            "CapitalExpenditures",
            "Capital spending",
        );

        let expected_result: Vec<String> = vec![];

        let result = labels_of_row(row);

        assert_eq!(result, expected_result);
    }

    /// Returns the child of each row.
    fn children(rows: Vec<CalRow>) -> Vec<String> {
        rows.into_iter().map(|row| row.ctag).collect()
    }

    #[test]
    fn should_keep_the_whole_group_in_the_order_of_the_arcs_when_the_investing_total_comes_last() {
        let maps = maps_with_cal(&[
            (
                SELECTED_ADSH,
                "2",
                "10",
                "CashPeriodIncrease",
                "InvestingCashFlow",
            ),
            (
                SELECTED_ADSH,
                "2",
                "9",
                INVESTING_TOTAL_PREFIX,
                "CapitalExpenditures",
            ),
        ]);

        let expected_result = vec!["CapitalExpenditures", "InvestingCashFlow"];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_group_when_its_total_covers_only_the_continuing_operations() {
        let maps = maps_with_cal(&[(
            SELECTED_ADSH,
            "2",
            "1",
            "NetCashProvidedByUsedInInvestingActivitiesContinuingOperations",
            "CapitalExpenditures",
        )]);

        let expected_result = vec!["CapitalExpenditures"];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_order_the_rows_by_group_first_when_two_groups_hold_an_investing_total() {
        let maps = maps_with_cal(&[
            (
                SELECTED_ADSH,
                "10",
                "1",
                INVESTING_TOTAL_PREFIX,
                "LaterGroup",
            ),
            (
                SELECTED_ADSH,
                "9",
                "2",
                INVESTING_TOTAL_PREFIX,
                "EarlierGroup",
            ),
        ]);

        let expected_result = vec!["EarlierGroup", "LaterGroup"];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_group_when_the_operating_total_is_one_of_its_lines() {
        let maps = maps_with_cal(&[(
            SELECTED_ADSH,
            "2",
            "1",
            "CashPeriodIncrease",
            OPERATING_TOTAL_PREFIX,
        )]);

        let expected_result = vec![OPERATING_TOTAL_PREFIX];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_whole_group_when_the_operating_income_is_one_of_its_sums() {
        let maps = maps_with_cal(&[
            (SELECTED_ADSH, "4", "1", "RevenuesNet", "Revenues"),
            (SELECTED_ADSH, "4", "2", OPERATING_INCOME, "RevenuesNet"),
        ]);

        let expected_result = vec!["Revenues", "RevenuesNet"];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_whole_group_when_the_pretax_income_is_one_of_its_sums() {
        let pretax_income = "IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest";
        let maps = maps_with_cal(&[
            (SELECTED_ADSH, "35", "1", pretax_income, "Revenues"),
            (SELECTED_ADSH, "35", "2", pretax_income, "CostsAndExpenses"),
        ]);

        let expected_result = vec!["Revenues", "CostsAndExpenses"];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_whole_group_when_the_income_for_common_shareholders_is_its_sum() {
        let maps = maps_with_cal(&[
            (
                SELECTED_ADSH,
                "7",
                "1",
                INCOME_FOR_COMMON_SHAREHOLDERS,
                "ProfitLoss",
            ),
            (
                SELECTED_ADSH,
                "7",
                "2",
                INCOME_FOR_COMMON_SHAREHOLDERS,
                "PreferredStockDividends",
            ),
        ]);

        let expected_result = vec!["ProfitLoss", "PreferredStockDividends"];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_group_when_its_sum_is_a_net_income_that_the_filer_named_itself() {
        let maps = maps_with_cal(&[(
            SELECTED_ADSH,
            "7",
            "1",
            "NetIncomeAvailableToCompanyShareholders",
            "ProfitLoss",
        )]);

        let expected_result = vec!["ProfitLoss"];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_group_when_the_net_income_of_the_filer_has_no_income_of_all_owners() {
        let maps = maps_with_cal(&[
            (
                SELECTED_ADSH,
                "7",
                "1",
                "NetIncomeLossAllocatedToGeneralPartners",
                "IncomeLossIncludingPortionAttributableToNoncontrollingInterest",
            ),
            (
                SELECTED_ADSH,
                "8",
                "1",
                INVESTING_TOTAL_PREFIX,
                "CapitalExpenditures",
            ),
        ]);

        let expected_result = vec!["CapitalExpenditures"];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_group_when_its_sum_is_the_filed_net_income_of_the_parent() {
        let maps = maps_with_cal(&[
            (SELECTED_ADSH, "7", "1", "NetIncomeLoss", "ProfitLoss"),
            (
                SELECTED_ADSH,
                "8",
                "1",
                INVESTING_TOTAL_PREFIX,
                "CapitalExpenditures",
            ),
        ]);

        let expected_result = vec!["CapitalExpenditures"];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_whole_group_when_the_liabilities_and_the_equity_are_its_sum() {
        let maps = maps_with_cal(&[
            (
                SELECTED_ADSH,
                "2",
                "1",
                LIABILITIES_AND_EQUITY,
                "Liabilities",
            ),
            (
                SELECTED_ADSH,
                "2",
                "2",
                LIABILITIES_AND_EQUITY,
                "CommonEquity",
            ),
            (SELECTED_ADSH, "2", "3", "CommonEquity", "RetainedEarnings"),
        ]);

        let expected_result = vec!["Liabilities", "CommonEquity", "RetainedEarnings"];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_group_when_the_income_tax_is_one_of_its_lines() {
        let maps = maps_with_cal(&[
            (SELECTED_ADSH, "4", "1", "ProfitLoss", "IncomeBeforeTax"),
            (SELECTED_ADSH, "4", "2", "ProfitLoss", INCOME_TAX),
        ]);

        let expected_result = vec!["IncomeBeforeTax", INCOME_TAX];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_group_when_cash_with_restricted_cash_is_one_of_its_lines() {
        let line = "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents";
        let maps = maps_with_cal(&[
            (SELECTED_ADSH, "4", "1", "AssetsCurrent", line),
            (SELECTED_ADSH, "4", "2", "AssetsCurrent", "InventoryNet"),
        ]);

        let expected_result = vec![line, "InventoryNet"];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_group_when_a_total_of_the_balance_sheet_has_a_cash_line() {
        let line = "CashCashEquivalentsAndShortTermInvestments";
        let maps = maps_with_cal(&[
            (SELECTED_ADSH, "4", "1", "AssetsCurrent", line),
            (SELECTED_ADSH, "4", "2", "AssetsCurrent", "InventoryNet"),
        ]);

        let expected_result = vec![line, "InventoryNet"];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_put_a_row_last_when_its_arc_is_no_number() {
        let maps = maps_with_cal(&[
            (SELECTED_ADSH, "2", "x", INVESTING_TOTAL_PREFIX, "NoNumber"),
            (SELECTED_ADSH, "2", "1", INVESTING_TOTAL_PREFIX, "Number"),
        ]);

        let expected_result = vec!["Number", "NoNumber"];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_a_group_when_it_has_no_total_that_a_rule_reads() {
        let maps = maps_with_cal(&[
            (SELECTED_ADSH, "1", "1", "Assets", "AssetsCurrent"),
            (
                SELECTED_ADSH,
                "2",
                "1",
                INVESTING_TOTAL_PREFIX,
                "CapitalExpenditures",
            ),
        ]);

        let expected_result = vec!["CapitalExpenditures"];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_a_group_when_only_the_same_group_of_another_filing_has_the_total() {
        let maps = maps_with_cal(&[
            (
                OTHER_FILER_ADSH,
                "2",
                "1",
                INVESTING_TOTAL_PREFIX,
                "CapitalExpenditures",
            ),
            (SELECTED_ADSH, "2", "1", "Assets", "AssetsCurrent"),
        ]);

        let expected_result: Vec<String> = vec![];

        let result = children(maps.filing(&selected_sub(), vec![], vec![]).cal);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_no_sums_when_the_form_of_the_filing_is_not_selected() {
        let maps = maps_with_cal(&[(
            NOT_SELECTED_ADSH,
            "2",
            "1",
            INVESTING_TOTAL_PREFIX,
            "CapitalExpenditures",
        )]);

        let expected_result = HashMap::new();

        let result = maps.filed_sums;

        assert_eq!(result, expected_result);
    }

    /// Reads a sample archive whose `dim.tsv` names the members of the selected filing in four
    /// rows, one of them truncated. Its `tag.tsv` holds rows of these members for this filing, a
    /// second row of one `tag` and `version`, rows for another filing, and rows of two versions of
    /// a standard taxonomy and of two taxonomies.
    fn maps_with_members() -> NotesMaps {
        let mut builder = NotesZipBuilder::sample();
        builder.member_mut("sub.tsv").content =
            sample_tsv(SUB_HEADER, &[&[("adsh", SELECTED_ADSH), ("form", "10-K")]]).into_bytes();
        builder.member_mut("dim.tsv").content = sample_tsv(
            DIM_HEADER,
            &[
                &[
                    ("dimhash", "0xaa"),
                    (
                        "segments",
                        "BusinessSegments=AmericasSegment;ConsolidationItems=OperatingSegments;",
                    ),
                    ("segt", "0"),
                ],
                &[
                    ("dimhash", "0xbb"),
                    ("segments", "BusinessSegments=EuropeSegment;"),
                    ("segt", "0"),
                ],
                &[
                    ("dimhash", "0xcc"),
                    ("segments", "BusinessSegments=AsiaSegment;"),
                    ("segt", "1"),
                ],
                &[
                    ("dimhash", "0xdd"),
                    (
                        "segments",
                        "ProductOrService=Product;ConsolidationItems=CorporateNonSegment;",
                    ),
                    ("segt", "0"),
                ],
            ],
        )
        .into_bytes();
        let member = |tag, version, custom, tlabel| {
            [
                ("tag", tag),
                ("version", version),
                ("custom", custom),
                ("tlabel", tlabel),
            ]
        };
        builder.member_mut("tag.tsv").content = sample_tsv(
            TAG_HEADER,
            &[
                &member(
                    "AmericasSegmentMember",
                    OTHER_FILER_ADSH,
                    "1",
                    "Americas, other",
                ),
                &member("AmericasSegmentMember", SELECTED_ADSH, "1", "Americas"),
                &member(
                    "AmericasSegmentMember",
                    SELECTED_ADSH,
                    "1",
                    "Americas, second",
                ),
                &member("AsiaSegmentMember", SELECTED_ADSH, "1", "Asia"),
                &member("ProductDomain", SELECTED_ADSH, "1", "Product"),
                &member(
                    "CorporateNonSegmentMember",
                    "us-gaap/2017",
                    "0",
                    "Corporate, 2017",
                ),
                &member(
                    "CorporateNonSegmentMember",
                    "srt/2024",
                    "0",
                    "Corporate, Non-Segment [Member]",
                ),
                &member(
                    "OperatingSegmentsMember",
                    "us-gaap/2024",
                    "0",
                    "Operating Segments",
                ),
                &member(
                    "OperatingSegmentsMember",
                    "us-gaap/2023",
                    "0",
                    "Operating, 2023",
                ),
                &member("EuropeSegmentMember", OTHER_FILER_ADSH, "1", "Europe"),
            ],
        )
        .into_bytes();
        let archive = NotesArchive::open(&Bytes::from(builder.build()))
            .expect("Given the sample members, the container checks should always pass");
        NotesMaps::read(&archive)
            .expect("Given a sample with one sub row per adsh, the read should always succeed")
    }

    #[test]
    fn should_add_the_tag_of_the_filing_or_the_latest_standard_tag_when_the_dim_rows_name_members()
    {
        let maps = maps_with_members();
        let sub = SubRow {
            adsh: SELECTED_ADSH.to_owned(),
            form: "10-K".to_owned(),
            ..SubRow::default()
        };
        let num = vec![num_row("Revenues", "0xaa"), num_row("Revenues", "0xbb")];

        let expected_result = vec![
            MemberTagRow {
                tag: "AmericasSegmentMember".to_owned(),
                version: SELECTED_ADSH.to_owned(),
                custom: "1".to_owned(),
                tlabel: "Americas".to_owned(),
            },
            MemberTagRow {
                tag: "OperatingSegmentsMember".to_owned(),
                version: "us-gaap/2024".to_owned(),
                custom: "0".to_owned(),
                tlabel: "Operating Segments".to_owned(),
            },
        ];

        let result = maps.filing(&sub, num, Vec::new()).members;

        assert_eq!(result, expected_result);
    }

    /// Returns the member rows of the selected filing of [`maps_with_members`] for `num` rows on
    /// the `dimh` values `dimhs`.
    fn selected_member_rows(dimhs: &[&str]) -> Vec<MemberTagRow> {
        let maps = maps_with_members();
        let sub = SubRow {
            adsh: SELECTED_ADSH.to_owned(),
            form: "10-K".to_owned(),
            ..SubRow::default()
        };
        let num = dimhs.iter().map(|dimh| num_row("Revenues", dimh)).collect();
        maps.filing(&sub, num, Vec::new()).members
    }

    #[test]
    fn should_add_no_member_row_when_the_dim_rows_name_no_member() {
        let dimhs = ["0x00000000"];

        let expected_result: Vec<MemberTagRow> = Vec::new();

        let result = selected_member_rows(&dimhs);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_no_member_row_when_the_sec_truncated_the_segments_of_the_dim_row() {
        let dimhs = ["0xcc"];

        let expected_result: Vec<MemberTagRow> = Vec::new();

        let result = selected_member_rows(&dimhs);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_domain_tag_and_the_standard_tag_of_the_latest_year_when_the_dim_rows_name_them()
     {
        let dimhs = ["0xdd"];

        let expected_result = vec![
            MemberTagRow {
                tag: "CorporateNonSegmentMember".to_owned(),
                version: "srt/2024".to_owned(),
                custom: "0".to_owned(),
                tlabel: "Corporate, Non-Segment [Member]".to_owned(),
            },
            MemberTagRow {
                tag: "ProductDomain".to_owned(),
                version: SELECTED_ADSH.to_owned(),
                custom: "1".to_owned(),
                tlabel: "Product".to_owned(),
            },
        ];

        let result = selected_member_rows(&dimhs);

        assert_eq!(result, expected_result);
    }
}
