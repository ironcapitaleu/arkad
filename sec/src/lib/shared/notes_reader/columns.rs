//! # Columns
//!
//! Provides [`Columns`], the position of each column a row type of `xbrl` needs in the header of its
//! table, and one function per table that builds the row type from a [`TableRow`].

use xbrl::adapter::edgar::notes::row::{DimRow, NumRow, SubRow, TagRow, TxtRow};

use super::notes_reader_error::NotesReaderError;
use crate::shared::notes_archive::{NotesTable, TableRow};

/// The columns of `sub.tsv` that [`sub_row`] reads, in the order of its fields.
pub(super) const SUB_COLUMNS: [&str; 11] = [
    "adsh", "cik", "name", "sic", "fye", "form", "period", "fy", "fp", "filed", "accepted",
];

/// The columns of `num.tsv` that [`num_row`] reads, in the order of its fields.
pub(super) const NUM_COLUMNS: [&str; 14] = [
    "adsh", "tag", "version", "ddate", "qtrs", "uom", "dimh", "iprx", "value", "footnote", "coreg",
    "durp", "datp", "dcml",
];

/// The columns of `txt.tsv` that [`txt_row`] reads, in the order of its fields.
pub(super) const TXT_COLUMNS: [&str; 13] = [
    "adsh", "tag", "version", "ddate", "qtrs", "dimh", "iprx", "value", "srclen", "footnote",
    "coreg", "durp", "datp",
];

/// The columns of `dim.tsv` that [`dim_row`] reads, as the header names them.
pub(super) const DIM_COLUMNS: [&str; 3] = ["dimhash", "segments", "segt"];

/// The columns of `tag.tsv` that [`tag_row`] reads, in the order of its fields.
pub(super) const TAG_COLUMNS: [&str; 3] = ["tag", "version", "datatype"];

/// The position in the header of each of `N` columns, in the order of the names they came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Columns<const N: usize>([usize; N]);

impl<const N: usize> Columns<N> {
    /// Finds each name of `names` in the header of `table`.
    ///
    /// # Errors
    ///
    /// Returns [`NotesReaderError::MissingColumn`] for the first name the header lacks.
    pub(super) fn new(
        table: NotesTable,
        header: &[String],
        names: [&str; N],
    ) -> Result<Self, NotesReaderError> {
        let mut positions = [0; N];
        for (position, name) in positions.iter_mut().zip(names) {
            *position = header
                .iter()
                .position(|column| column == name)
                .ok_or_else(|| NotesReaderError::MissingColumn {
                    table,
                    column: name.to_owned(),
                })?;
        }
        Ok(Self(positions))
    }

    /// Returns the text of each column of the row. The table reader checks that each row has as
    /// many fields as the header, so every position holds a field.
    fn fields(&self, row: &TableRow) -> [String; N] {
        self.0
            .map(|position| row.get(position).unwrap_or_default().to_owned())
    }
}

/// Builds the [`SubRow`] of one row of `sub.tsv`.
pub(super) fn sub_row(columns: &Columns<11>, row: &TableRow) -> SubRow {
    let [
        adsh,
        cik,
        name,
        sic,
        fye,
        form,
        period,
        fy,
        fp,
        filed,
        accepted,
    ] = columns.fields(row);
    SubRow {
        adsh,
        cik,
        name,
        sic,
        fye,
        form,
        period,
        fy,
        fp,
        filed,
        accepted,
    }
}

/// Builds the `adsh` and the [`NumRow`] of one row of `num.tsv`.
pub(super) fn num_row(columns: &Columns<14>, row: &TableRow) -> (String, NumRow) {
    let [
        adsh,
        tag,
        version,
        ddate,
        qtrs,
        uom,
        dimh,
        iprx,
        value,
        footnote,
        coreg,
        durp,
        datp,
        dcml,
    ] = columns.fields(row);
    let num = NumRow {
        tag,
        version,
        ddate,
        qtrs,
        uom,
        dimh,
        iprx,
        value,
        footnote,
        coreg,
        durp,
        datp,
        dcml,
    };
    (adsh, num)
}

/// Builds the `adsh` and the [`TxtRow`] of one row of `txt.tsv`.
pub(super) fn txt_row(columns: &Columns<13>, row: &TableRow) -> (String, TxtRow) {
    let [
        adsh,
        tag,
        version,
        ddate,
        qtrs,
        dimh,
        iprx,
        value,
        srclen,
        footnote,
        coreg,
        durp,
        datp,
    ] = columns.fields(row);
    let txt = TxtRow {
        tag,
        version,
        ddate,
        qtrs,
        dimh,
        iprx,
        value,
        srclen,
        footnote,
        coreg,
        durp,
        datp,
    };
    (adsh, txt)
}

/// Builds the [`DimRow`] of one row of `dim.tsv`.
pub(super) fn dim_row(columns: &Columns<3>, row: &TableRow) -> DimRow {
    let [dimh, segments, segt] = columns.fields(row);
    DimRow {
        dimh,
        segments,
        segt,
    }
}

/// Builds the [`TagRow`] of one row of `tag.tsv`.
pub(super) fn tag_row(columns: &Columns<3>, row: &TableRow) -> TagRow {
    let [tag, version, datatype] = columns.fields(row);
    TagRow {
        tag,
        version,
        datatype,
    }
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::shared::notes_archive::NotesArchive;
    use crate::tests::fixtures::sample_notes_archive::{NotesZipBuilder, TAG_HEADER, sample_tsv};

    /// Reads the first row of `tag.tsv` of a sample whose `tag.tsv` holds one row.
    fn first_tag_row() -> (Vec<String>, TableRow) {
        let mut builder = NotesZipBuilder::sample();
        let content = sample_tsv(
            TAG_HEADER,
            &[&[
                ("tag", "EarningsPerShareBasic"),
                ("version", "us-gaap/2024"),
                ("datatype", "perShare"),
                ("tlabel", "Earnings Per Share, Basic"),
            ]],
        );
        builder.member_mut("tag.tsv").content = content.into_bytes();
        let archive = NotesArchive::open(&Bytes::from(builder.build()))
            .expect("Given the sample members, the container checks should always pass");
        let mut table = archive
            .table(NotesTable::Tag)
            .expect("Given the header of the sample, the header check should always pass");
        let header = table.columns().to_vec();
        let row = table
            .next()
            .expect("Given a table of one row, the reader should always return a row")
            .expect("Given a valid sample row, the read should always succeed");
        (header, row)
    }

    #[test]
    fn should_build_the_tag_row_from_the_columns_of_the_header_when_the_header_holds_more_columns()
    {
        let (header, row) = first_tag_row();
        let columns = Columns::new(NotesTable::Tag, &header, TAG_COLUMNS)
            .expect("Given the header of the sample, every column should always exist");

        let expected_result = TagRow {
            tag: "EarningsPerShareBasic".to_owned(),
            version: "us-gaap/2024".to_owned(),
            datatype: "perShare".to_owned(),
        };

        let result = tag_row(&columns, &row);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_column_when_the_header_lacks_a_column() {
        let header = vec!["adsh".to_owned(), "tag".to_owned()];

        let expected_result = Err(NotesReaderError::MissingColumn {
            table: NotesTable::Sub,
            column: "cik".to_owned(),
        });

        let result = Columns::new(NotesTable::Sub, &header, SUB_COLUMNS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_each_column_at_its_position_in_the_header_when_the_order_differs() {
        let header = vec![
            "datatype".to_owned(),
            "custom".to_owned(),
            "version".to_owned(),
            "tag".to_owned(),
        ];

        let expected_result = Ok(Columns([3, 2, 0]));

        let result = Columns::new(NotesTable::Tag, &header, TAG_COLUMNS);

        assert_eq!(result, expected_result);
    }
}
