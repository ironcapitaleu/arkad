//! # Notes Reader Error
//!
//! Provides [`NotesReaderError`], the error of a read of the tables of one Notes file into filings.

use thiserror::Error;

use crate::shared::notes_archive::{NotesTable, TableReadError};

/// Enum representing the reason why the tables of a Notes file could not be read into filings.
///
/// Every variant fails the whole Notes file, not one filing.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NotesReaderError {
    /// A table failed its table format checks. This layer adds no fact, so it prints the table
    /// read error.
    #[error(transparent)]
    FailedTableRead(#[from] TableReadError),

    /// The header of a table lacks a column that the row type of the table needs.
    #[error("[MissingColumn] Required column '{column}' not found in the table '{table}'")]
    MissingColumn {
        /// The table.
        table: NotesTable,
        /// The name of the column.
        column: String,
    },

    /// Two rows of `sub.tsv` hold one accession number.
    #[error("[DuplicateSubRow] Two rows of 'sub.tsv' hold the accession number '{adsh}'")]
    DuplicateSubRow {
        /// The accession number.
        adsh: String,
    },

    /// The reader cannot send a filing, because the receiver of the channel of the filings is gone,
    /// or it cannot send the restart message, because the writer is gone.
    #[error(
        "[ClosedChannel] Failed to send a filing or the restart message, the receiver of the channel is gone"
    )]
    ClosedChannel,
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_notes_reader_error() {
        implements_auto_traits::<NotesReaderError>();
    }

    #[test]
    fn should_display_the_table_and_the_column_when_a_column_is_missing() {
        let error = NotesReaderError::MissingColumn {
            table: NotesTable::Num,
            column: "dcml".to_owned(),
        };

        let expected_result =
            "[MissingColumn] Required column 'dcml' not found in the table 'num.tsv'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_display_the_action_when_the_receiver_of_the_channel_is_gone() {
        let error = NotesReaderError::ClosedChannel;

        let expected_result = "[ClosedChannel] Failed to send a filing or the restart message, the receiver of the channel is gone";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_display_the_inner_error_when_a_table_read_fails() {
        let error = NotesReaderError::FailedTableRead(TableReadError::InvalidUtf8 {
            table: NotesTable::Sub,
            line: 3,
        });

        let expected_result = "[InvalidUtf8] The row is not valid UTF-8, Table: 'sub.tsv', Line: 3";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}
