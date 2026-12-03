//! # Raw Document Reference
//!
//! Provides [`RawDocumentRef`], one reference that a
//! [`RawDocumentSource`](crate::jobs::transform::RawDocumentSource) hands out, and the unit key it
//! names.

use jiff::civil::Date;

use crate::shared::filing_documents_ref::FilingDocumentsRef;
use crate::shared::notes_archive_ref::NotesArchiveRef;

/// A reference to stored raw documents: one Notes file, or the files of one filing.
///
/// A reference only names a unit key. The worker task builds the unit from every stored document
/// of that key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RawDocumentRef {
    /// One stored Notes file.
    Notes(NotesArchiveRef),
    /// The stored instance and label file of one filing, and the day of the daily index that
    /// lists it.
    Filing {
        /// The day of the stored daily index that lists the filing.
        index_day: Date,
        /// The stored files of the filing.
        documents: FilingDocumentsRef,
    },
}

impl RawDocumentRef {
    /// Returns the unit key of the reference: the period of a Notes file, for example `2024q1`,
    /// or the day of the daily index that lists a filing, for example `2026-10-27`.
    ///
    /// The worker of a filing day reads the daily index of its unit key. The SEC can list a late
    /// filing in the index of a later day, with its earlier filed date. So the unit key of a
    /// filing is the day of its index, not its filed date.
    ///
    /// # Examples
    ///
    /// ```
    /// use sec::jobs::transform::RawDocumentRef;
    /// use sec::shared::notes_archive_ref::NotesArchiveRef;
    /// use sec::shared::notes_period::NotesPeriod;
    /// use storage::Sha256Digest;
    /// use storage::implementations::repository::filesystem::DocumentKey;
    ///
    /// let period = NotesPeriod::new("2024q1")
    ///     .expect("Given a hardcoded published quarter, parsing should always succeed");
    /// let key = DocumentKey::new("sec/notes/2024q1_notes.zip")
    ///     .expect("Given a hardcoded valid relative path, the key should always build");
    /// let reference = RawDocumentRef::Notes(NotesArchiveRef::new(period, key, 2, Sha256Digest::of(b"PK")));
    ///
    /// let expected_result = "2024q1";
    ///
    /// let result = reference.unit_key();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn unit_key(&self) -> String {
        match self {
            Self::Notes(archive) => archive.period().to_string(),
            Self::Filing { index_day, .. } => index_day.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::shared::accession_number::AccessionNumber;
    use crate::shared::cik::Cik;
    use crate::shared::filing_ref::FilingRef;
    use crate::shared::form::{Form, ParsedForm};

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_raw_document_ref() {
        implements_auto_traits::<RawDocumentRef>();
    }

    /// Returns the 10-K of the CIK 3545 with the filed date `filed_date`.
    fn filing(filed_date: Date) -> FilingDocumentsRef {
        let filing = FilingRef::new(
            Cik::new("3545").expect("Given a hardcoded valid CIK, parsing should always succeed"),
            AccessionNumber::new("0000003545-26-000047")
                .expect("Given a hardcoded valid accession number, parsing should always succeed"),
            ParsedForm::new(Form::TenK, false),
            filed_date,
        );
        FilingDocumentsRef::new(filing, true)
    }

    #[test]
    fn should_name_the_index_day_for_the_unit_key_of_a_filing() {
        let reference = RawDocumentRef::Filing {
            index_day: date(2026, 10, 27),
            documents: filing(date(2026, 10, 27)),
        };

        let expected_result = "2026-10-27";

        let result = reference.unit_key();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_index_day_for_the_unit_key_when_the_index_lists_an_earlier_filed_date() {
        let reference = RawDocumentRef::Filing {
            index_day: date(2026, 12, 1),
            documents: filing(date(2025, 8, 26)),
        };

        let expected_result = "2026-12-01";

        let result = reference.unit_key();

        assert_eq!(result, expected_result);
    }
}
