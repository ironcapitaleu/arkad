//! # Notes Industries
//!
//! Provides [`NotesIndustries`], the latest SIC of each company in the Notes filings of the dataset
//! store, and [`read_notes_industries`], which reads it from the current Notes units of `filings`.
//!
//! An XBRL instance holds no SIC, so an earlier Notes filing of the company can give it.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use jiff::Timestamp;
use jiff::civil::Date;
use storage::ReadRepository;
use storage::implementations::repository::filesystem::{DocumentKey, InputDocument};
use storage::implementations::repository::write_once::Blob;
use xbrl::core::filing::FilingId;

use crate::datasets::current_facts::UnitPreference;
use crate::datasets::{
    ArrowRow, FilingRow, RowFilter, SourceKind, UnitManifestRow, UnitReadError, UnitSnapshot,
    read_rows,
};
use crate::shared::cik::Cik;
use crate::shared::filing_input::StoredIndustry;

/// The latest SIC of each company in the Notes filings up to one date.
///
/// The source of each SIC is the Notes file of the filing that gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NotesIndustries(BTreeMap<Cik, StoredIndustry>);

impl NotesIndustries {
    /// Returns the SIC of the company, or `None` if no Notes filing up to the date has one.
    #[must_use]
    pub fn get(&self, cik: &Cik) -> Option<&StoredIndustry> {
        self.0.get(cik)
    }
}

impl FromIterator<(Cik, StoredIndustry)> for NotesIndustries {
    fn from_iter<T: IntoIterator<Item = (Cik, StoredIndustry)>>(industries: T) -> Self {
        Self(industries.into_iter().collect())
    }
}

/// The place of a Notes filing in the order of its company. The greatest place gives the SIC: the
/// latest filed date, then the latest accepted time, then the greatest filing ID. If two units hold
/// the filing, the unit of the quarterly Notes file wins.
type Place = (Date, Option<Timestamp>, FilingId, Reverse<UnitPreference>);

/// Reads the Notes units of `filings` in the snapshot, and returns the latest SIC of each company
/// among the filings with a filed date on or before `date`.
///
/// The snapshot must keep each current Notes unit of `filings`. A company of a dropped unit can miss
/// its SIC.
///
/// A filing without a SIC does not count, so an earlier filing of the company gives the SIC. A
/// filing whose unit names no fetch time of its Notes file does not count either.
///
/// # Errors
///
/// Returns the [`UnitReadError`] of the first part that the function cannot read.
pub async fn read_notes_industries<W>(
    datasets: &W,
    snapshot: &UnitSnapshot,
    date: Date,
) -> Result<NotesIndustries, UnitReadError>
where
    W: ReadRepository<Key = DocumentKey, Record = Blob>,
{
    let mut latest: BTreeMap<Cik, (Place, StoredIndustry)> = BTreeMap::new();
    let units = snapshot.units(FilingRow::DATASET, Some(SourceKind::Notes));
    for unit in units.into_iter().flat_map(BTreeMap::values) {
        let preference = Reverse(UnitPreference::of(SourceKind::Notes, &unit.unit_key));
        let rows: Vec<FilingRow> = read_rows(datasets, unit, &RowFilter::All).await?;
        for row in rows.into_iter().filter(|row| row.filing.filed <= date) {
            let Some((cik, industry)) = company_industry(unit, &row) else {
                continue;
            };
            let filing = row.filing;
            let place = (filing.filed, filing.accepted, filing.id, preference);
            if latest.get(&cik).is_none_or(|(known, _)| *known < place) {
                latest.insert(cik, (place, industry));
            }
        }
    }
    Ok(latest
        .into_iter()
        .map(|(cik, (_, industry))| (cik, industry))
        .collect())
}

/// Returns the CIK and the SIC of a row of `unit`, with the Notes file of the row as the source.
/// Returns `None` if the row has no SIC, the unit names no fetch time of the Notes file, the CIK is
/// not valid, or the source key of the row is not a valid document key.
fn company_industry(unit: &UnitManifestRow, row: &FilingRow) -> Option<(Cik, StoredIndustry)> {
    let code = row.filing.company.industry.clone()?;
    let provenance = &row.provenance;
    let retrieved_at = unit
        .inputs
        .iter()
        .find(|input| {
            input.key == provenance.source_key && input.sha256 == provenance.source_sha256
        })?
        .produced_at?;
    let key = DocumentKey::new(&provenance.source_key).ok()?;
    let industry = StoredIndustry {
        code,
        source: InputDocument::new(key, provenance.source_sha256.clone()),
        retrieved_at,
    };
    Some((Cik::new(row.filing.entity.id()).ok()?, industry))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use tempfile::TempDir;

    use super::*;
    use crate::datasets::read_unit_snapshot;
    use crate::tests::fixtures::sample_notes_filings::{
        FETCHED_AT, SampleNotesFiling, notes_industry, write_notes_filings,
    };

    const MAYS: &str = "0000054187";

    const DAY: Date = date(2026, 12, 10);

    fn filing(
        accession: &'static str,
        filed: Date,
        sic: Option<&'static str>,
    ) -> SampleNotesFiling {
        SampleNotesFiling {
            cik: MAYS,
            accession,
            filed,
            accepted: None,
            sic,
        }
    }

    fn accepted(time: &str) -> Timestamp {
        time.parse()
            .expect("Given a hardcoded UTC time, the parse should always succeed")
    }

    fn cik() -> Cik {
        Cik::new(MAYS).expect("Given a hardcoded valid CIK, parsing should always succeed")
    }

    async fn snapshot(store: &WriteOnceFilesystemRepository) -> UnitSnapshot {
        read_unit_snapshot(store, |_| true)
            .await
            .expect("Given a store with valid list files, the read should always succeed")
    }

    /// Writes the units to a new store, and returns the industries up to [`DAY`].
    async fn read(units: &[(&str, &[SampleNotesFiling])]) -> NotesIndustries {
        let directory = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let store = WriteOnceFilesystemRepository::new(directory.path());
        for (unit_key, filings) in units {
            write_notes_filings(&store, unit_key, Some(FETCHED_AT), filings).await;
        }
        read_notes_industries(&store, &snapshot(&store).await, DAY)
            .await
            .expect("Given a store with valid units, the read should always succeed")
    }

    #[tokio::test]
    async fn should_return_the_sic_of_the_latest_filing_when_three_units_hold_filings_of_the_company()
     {
        // The units arrive in the order of these keys, so the latest filing is in the middle unit.
        let oldest = [filing(
            "0000054187-25-000009",
            date(2025, 10, 9),
            Some("5311"),
        )];
        let latest = [filing(
            "0000054187-26-000011",
            date(2026, 10, 22),
            Some("6512"),
        )];
        let older = [filing(
            "0000054187-26-000007",
            date(2026, 7, 9),
            Some("5331"),
        )];
        let units: [(&str, &[SampleNotesFiling]); 3] = [
            ("2025q4", &oldest),
            ("2026_10", &latest),
            ("2026q3", &older),
        ];

        let expected_result =
            NotesIndustries::from_iter([(cik(), notes_industry("2026_10", "6512"))]);

        let result = read(&units).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_sic_of_the_last_accepted_filing_when_two_filings_have_one_filed_date()
     {
        let filed = date(2026, 10, 22);
        let morning = SampleNotesFiling {
            accepted: Some(accepted("2026-10-22T14:00:00Z")),
            ..filing("0000054187-26-000012", filed, Some("5311"))
        };
        let evening = SampleNotesFiling {
            accepted: Some(accepted("2026-10-22T20:00:00Z")),
            ..filing("0000054187-26-000011", filed, Some("6512"))
        };
        let units: [(&str, &[SampleNotesFiling]); 2] =
            [("2026_10", &[evening]), ("2026q4", &[morning])];

        let expected_result =
            NotesIndustries::from_iter([(cik(), notes_industry("2026_10", "6512"))]);

        let result = read(&units).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_sic_of_the_greatest_filing_id_when_the_filed_date_and_accepted_time_are_equal()
     {
        let filed = date(2026, 10, 22);
        let greater = [filing("0000054187-26-000012", filed, Some("6512"))];
        let smaller = [filing("0000054187-26-000011", filed, Some("5311"))];
        let units: [(&str, &[SampleNotesFiling]); 2] =
            [("2026_10", &greater), ("2026q4", &smaller)];

        let expected_result =
            NotesIndustries::from_iter([(cik(), notes_industry("2026_10", "6512"))]);

        let result = read(&units).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_leave_out_a_filing_when_its_unit_names_no_fetch_time() {
        let directory = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let store = WriteOnceFilesystemRepository::new(directory.path());
        let filings = [filing(
            "0000054187-26-000011",
            date(2026, 10, 22),
            Some("6512"),
        )];
        write_notes_filings(&store, "2026_10", None, &filings).await;

        let expected_result = Ok(NotesIndustries::default());

        let result = read_notes_industries(&store, &snapshot(&store).await, DAY).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_sic_of_an_earlier_filing_when_the_latest_filing_has_none() {
        let filings = [
            filing("0000054187-26-000002", date(2026, 3, 5), Some("6512")),
            filing("0000054187-26-000005", date(2026, 6, 4), None),
        ];
        let units: [(&str, &[SampleNotesFiling]); 1] = [("2026q2", &filings)];

        let expected_result =
            NotesIndustries::from_iter([(cik(), notes_industry("2026q2", "6512"))]);

        let result = read(&units).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_leave_out_a_filing_when_its_filed_date_is_after_the_date() {
        let filings = [
            filing("0000054187-26-000012", DAY, Some("6512")),
            filing("0000054187-26-000013", date(2026, 12, 11), Some("5311")),
        ];
        let units: [(&str, &[SampleNotesFiling]); 1] = [("2026_12", &filings)];

        let expected_result =
            NotesIndustries::from_iter([(cik(), notes_industry("2026_12", "6512"))]);

        let result = read(&units).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_quarterly_file_when_a_monthly_file_holds_the_same_filing() {
        let filings = [filing(
            "0000054187-26-000011",
            date(2026, 10, 22),
            Some("6512"),
        )];
        let units: [(&str, &[SampleNotesFiling]); 2] =
            [("2026q4", &filings), ("2026_10", &filings)];

        let expected_result =
            NotesIndustries::from_iter([(cik(), notes_industry("2026q4", "6512"))]);

        let result = read(&units).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_no_company_when_the_store_holds_no_notes_unit() {
        let units: [(&str, &[SampleNotesFiling]); 0] = [];

        let expected_result = NotesIndustries::default();

        let result = read(&units).await;

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_notes_industries() {
        implements_auto_traits::<NotesIndustries>();
    }
}
