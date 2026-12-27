//! # Columns
//!
//! Provides [`Columns`], the position of each column a row type of `xbrl` needs in the header of its
//! table, and one function per table that builds the row type from a [`TableRow`].

use xbrl::adapter::edgar::notes::row::{
    CalRow, DimRow, MemberTagRow, NumRow, SubRow, TagRow, TxtRow,
};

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

/// The columns of `tag.tsv` that [`member_tag_row`] reads, in the order of its fields.
pub(super) const MEMBER_TAG_COLUMNS: [&str; 4] = ["tag", "version", "custom", "tlabel"];

/// The columns of `cal.tsv` that [`cal_row`] takes, in its order.
pub(super) const CAL_COLUMNS: [&str; 8] = [
    "adsh", "grp", "arc", "negative", "ptag", "pversion", "ctag", "cversion",
];

/// The columns of `pre.tsv` that give a [`LineLabelRow`](xbrl::adapter::edgar::notes::row::LineLabelRow), after the
/// filing and the statement.
pub(super) const PRE_COLUMNS: [&str; 5] = ["adsh", "stmt", "tag", "version", "plabel"];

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

    /// Returns the text of the first column of the row: the `adsh` of a `num` or `txt` row.
    pub(super) fn first<'r>(&self, row: &'r TableRow) -> &'r str {
        row.get(self.0[0]).unwrap_or_default()
    }

    /// Returns the text of each column of the row. The table reader checks that each row has as
    /// many fields as the header, so every position holds a field.
    fn fields(&self, row: &TableRow) -> [String; N] {
        self.texts(row).map(str::to_owned)
    }

    /// Borrows the text of each column of the row.
    pub(super) fn texts<'r>(&self, row: &'r TableRow) -> [&'r str; N] {
        self.0.map(|position| row.get(position).unwrap_or_default())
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

/// Builds the [`MemberTagRow`] of one row of `tag.tsv`.
pub(super) fn member_tag_row(columns: &Columns<4>, row: &TableRow) -> MemberTagRow {
    let [tag, version, custom, tlabel] = columns.fields(row);
    MemberTagRow {
        tag,
        version,
        custom,
        tlabel,
    }
}

/// Builds the [`CalRow`] of the texts of [`CAL_COLUMNS`] in one row of `cal.tsv`.
pub(super) fn cal_row(
    [_, grp, arc, negative, ptag, pversion, ctag, cversion]: [&str; 8],
) -> CalRow {
    CalRow {
        grp: grp.to_owned(),
        arc: arc.to_owned(),
        negative: negative.to_owned(),
        ptag: ptag.to_owned(),
        pversion: pversion.to_owned(),
        ctag: ctag.to_owned(),
        cversion: cversion.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::shared::notes_archive::NotesArchive;
    use crate::tests::fixtures::sample_notes_archive::{
        CAL_HEADER, NUM_HEADER, NotesZipBuilder, SUB_HEADER, TAG_HEADER, TXT_HEADER, sample_tsv,
    };

    /// Reads the only row of a sample whose table `table` holds one row with the given fields.
    fn only_row(
        table: NotesTable,
        header: &str,
        fields: &[(&str, &str)],
    ) -> (Vec<String>, TableRow) {
        let mut builder = NotesZipBuilder::sample();
        builder.member_mut(table.member_name()).content =
            sample_tsv(header, &[fields]).into_bytes();
        let archive = NotesArchive::open(&Bytes::from(builder.build()))
            .expect("Given the sample members, the container checks should always pass");
        let mut rows = archive
            .table(table)
            .expect("Given the header of the sample, the header check should always pass");
        let header = rows.columns().to_vec();
        let row = rows
            .next()
            .expect("Given a table of one row, the reader should always return a row")
            .expect("Given a valid sample row, the read should always succeed");
        (header, row)
    }

    /// The fields of a row whose text in each of the given columns is the name of the column.
    fn named_fields<'a>(names: &[&'a str]) -> Vec<(&'a str, &'a str)> {
        names.iter().map(|&name| (name, name)).collect()
    }

    #[test]
    fn should_build_the_sub_row_from_the_columns_of_the_header_when_every_column_has_text() {
        let (header, row) = only_row(
            NotesTable::Sub,
            SUB_HEADER,
            &[
                ("adsh", "0000320193-24-000006"),
                ("cik", "320193"),
                ("name", "APPLE INC"),
                ("sic", "3571"),
                ("countryba", "US"),
                ("fye", "0930"),
                ("form", "10-Q"),
                ("period", "20231231"),
                ("fy", "2024"),
                ("fp", "Q1"),
                ("filed", "20240202"),
                ("accepted", "2024-02-01 18:03:00.0"),
                ("prevrpt", "0"),
            ],
        );
        let columns = Columns::new(NotesTable::Sub, &header, SUB_COLUMNS)
            .expect("Given the header of the sample, every column should always exist");

        let expected_result = SubRow {
            adsh: "0000320193-24-000006".to_owned(),
            cik: "320193".to_owned(),
            name: "APPLE INC".to_owned(),
            sic: "3571".to_owned(),
            fye: "0930".to_owned(),
            form: "10-Q".to_owned(),
            period: "20231231".to_owned(),
            fy: "2024".to_owned(),
            fp: "Q1".to_owned(),
            filed: "20240202".to_owned(),
            accepted: "2024-02-01 18:03:00.0".to_owned(),
        };

        let result = sub_row(&columns, &row);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_build_the_tag_row_from_the_columns_of_the_header_when_the_header_holds_more_columns()
    {
        let (header, row) = only_row(
            NotesTable::Tag,
            TAG_HEADER,
            &[
                ("tag", "EarningsPerShareBasic"),
                ("version", "us-gaap/2024"),
                ("datatype", "perShare"),
                ("tlabel", "Earnings Per Share, Basic"),
            ],
        );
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
    fn should_build_the_member_tag_row_from_the_columns_of_the_header_when_the_header_holds_more_columns()
     {
        let (header, row) = only_row(
            NotesTable::Tag,
            TAG_HEADER,
            &[
                ("tag", "AmericasSegmentMember"),
                ("version", "0000320193-24-000006"),
                ("custom", "1"),
                ("abstract", "1"),
                ("tlabel", "Americas"),
            ],
        );
        let columns = Columns::new(NotesTable::Tag, &header, MEMBER_TAG_COLUMNS)
            .expect("Given the header of the sample, every column should always exist");

        let expected_result = MemberTagRow {
            tag: "AmericasSegmentMember".to_owned(),
            version: "0000320193-24-000006".to_owned(),
            custom: "1".to_owned(),
            tlabel: "Americas".to_owned(),
        };

        let result = member_tag_row(&columns, &row);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_build_the_num_row_from_the_columns_of_the_header_when_each_column_holds_its_name() {
        let (header, row) = only_row(NotesTable::Num, NUM_HEADER, &named_fields(&NUM_COLUMNS));
        let columns = Columns::new(NotesTable::Num, &header, NUM_COLUMNS)
            .expect("Given the header of the sample, every column should always exist");

        let expected_result = (
            "adsh".to_owned(),
            NumRow {
                tag: "tag".to_owned(),
                version: "version".to_owned(),
                ddate: "ddate".to_owned(),
                qtrs: "qtrs".to_owned(),
                uom: "uom".to_owned(),
                dimh: "dimh".to_owned(),
                iprx: "iprx".to_owned(),
                value: "value".to_owned(),
                footnote: "footnote".to_owned(),
                coreg: "coreg".to_owned(),
                durp: "durp".to_owned(),
                datp: "datp".to_owned(),
                dcml: "dcml".to_owned(),
            },
        );

        let result = num_row(&columns, &row);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_build_the_txt_row_from_the_columns_of_the_header_when_each_column_holds_its_name() {
        let (header, row) = only_row(NotesTable::Txt, TXT_HEADER, &named_fields(&TXT_COLUMNS));
        let columns = Columns::new(NotesTable::Txt, &header, TXT_COLUMNS)
            .expect("Given the header of the sample, every column should always exist");

        let expected_result = (
            "adsh".to_owned(),
            TxtRow {
                tag: "tag".to_owned(),
                version: "version".to_owned(),
                ddate: "ddate".to_owned(),
                qtrs: "qtrs".to_owned(),
                dimh: "dimh".to_owned(),
                iprx: "iprx".to_owned(),
                value: "value".to_owned(),
                srclen: "srclen".to_owned(),
                footnote: "footnote".to_owned(),
                coreg: "coreg".to_owned(),
                durp: "durp".to_owned(),
                datp: "datp".to_owned(),
            },
        );

        let result = txt_row(&columns, &row);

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

    #[test]
    fn should_build_the_cal_row_from_the_columns_of_the_header_when_every_column_has_text() {
        let (header, row) = only_row(NotesTable::Cal, CAL_HEADER, &named_fields(&CAL_COLUMNS));
        let columns = Columns::new(NotesTable::Cal, &header, CAL_COLUMNS)
            .expect("Given the header of the sample, every column should always exist");

        let expected_result = CalRow {
            grp: "grp".to_owned(),
            arc: "arc".to_owned(),
            negative: "negative".to_owned(),
            ptag: "ptag".to_owned(),
            pversion: "pversion".to_owned(),
            ctag: "ctag".to_owned(),
            cversion: "cversion".to_owned(),
        };

        let result = cal_row(columns.texts(&row));

        assert_eq!(result, expected_result);
    }
}
