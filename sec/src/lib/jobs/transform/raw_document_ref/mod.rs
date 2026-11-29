//! # Raw Document Reference
//!
//! Provides [`RawDocumentRef`], one reference that a
//! [`RawDocumentSource`](crate::jobs::transform::RawDocumentSource) hands out, and the unit key it
//! names.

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
    /// The stored instance and label file of one filing.
    Filing(FilingDocumentsRef),
}

impl RawDocumentRef {
    /// Returns the unit key of the reference: the period of a Notes file, for example `2024q1`,
    /// or the filed date of a filing, for example `2026-10-27`.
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
            Self::Filing(filing) => filing.filing().filed_date().to_string(),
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

    #[test]
    fn should_name_the_filed_date_for_the_unit_key_of_a_filing() {
        let filing = FilingRef::new(
            Cik::new("3545").expect("Given a hardcoded valid CIK, parsing should always succeed"),
            AccessionNumber::new("0000003545-26-000047")
                .expect("Given a hardcoded valid accession number, parsing should always succeed"),
            ParsedForm::new(Form::TenK, false),
            date(2026, 10, 27),
        );
        let reference = RawDocumentRef::Filing(FilingDocumentsRef::new(filing, true));

        let expected_result = "2026-10-27";

        let result = reference.unit_key();

        assert_eq!(result, expected_result);
    }
}
