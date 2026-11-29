//! # Duplicate Row Key
//!
//! Provides [`DuplicateRowKey`], the error raised when two new rows of a compare have one row key.

use std::fmt::Write;

use thiserror::Error;

/// Error indicating that two new rows of one compare have the same row key.
///
/// A key has one current row, so the compare cannot tell which of the two rows to write.
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[error("[DuplicateRowKey] Two new rows have the row key '{row_key}'")]
pub struct DuplicateRowKey {
    /// The byte form of the row key, as lowercase hex characters.
    pub row_key: String,
}

impl DuplicateRowKey {
    /// Creates a new [`DuplicateRowKey`] for the byte form of the row key.
    #[must_use]
    pub fn new(row_key: &[u8]) -> Self {
        let row_key =
            row_key
                .iter()
                .fold(String::with_capacity(row_key.len() * 2), |mut hex, byte| {
                    // Deviation: the result is ignored. Writing to a `String` never fails.
                    let _ = write!(hex, "{byte:02x}");
                    hex
                });
        Self { row_key }
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;
    use std::hash::Hash;

    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_duplicate_row_key() {
        implements_auto_traits::<DuplicateRowKey>();
    }

    const fn implements_value_traits<
        T: Debug + Clone + PartialEq + Eq + PartialOrd + Ord + Hash + std::error::Error,
    >() {
    }
    #[test]
    const fn should_implement_value_traits_for_duplicate_row_key() {
        implements_value_traits::<DuplicateRowKey>();
    }

    #[test]
    fn should_format_display_as_expected_for_a_duplicate_row_key() {
        let row_key = [0x01, 0, 0, 0, 1, b'a'];
        let error = DuplicateRowKey::new(&row_key);

        let expected_result = "[DuplicateRowKey] Two new rows have the row key '010000000161'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}
