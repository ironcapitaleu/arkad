//! # Stored Daily Index
//!
//! Provides [`DailyIndexFormat`], the two formats of a daily index in the raw store, with the key
//! and the parser of each.
//!
//! The extract job stores the daily index of a date as `sec/daily-index/index.YYYYMMDD.json`, the
//! file the SEC publishes for each day. The raw store also holds the days that the job stored as
//! `sec/daily-index/form.YYYYMMDD.idx`, a fixed-width text file. A reader of a day tries the keys
//! in the order of [`DailyIndexFormat::READ_ORDER`], and parses the first stored file with the
//! parser of its format.

use jiff::civil::Date;
use storage::implementations::repository::filesystem::DocumentKey;

use crate::implementations::states::extract::store_daily_index::DAILY_INDEX_KEY_PREFIX;
use crate::shared::filing_ref::{FilingRef, parse_selected_filings, select_filings};
use crate::shared::form_index_row::{FormIndexError, parse_daily_index_json};

/// The format of a stored daily index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DailyIndexFormat {
    /// The JSON list `index.YYYYMMDD.json`, which the extract job stores.
    Json,
    /// The fixed-width text `form.YYYYMMDD.idx`, which the raw store holds for earlier days.
    FormText,
}

impl DailyIndexFormat {
    /// The order in which a reader tries the keys of a day.
    pub const READ_ORDER: [Self; 2] = [Self::Json, Self::FormText];

    /// Returns the key of the daily index of `date` in this format.
    ///
    /// # Panics
    ///
    /// Never panics: the file name holds only digits and the fixed parts of the name, so the key
    /// path is always valid.
    ///
    /// # Examples
    ///
    /// ```
    /// use jiff::civil::date;
    /// use sec::shared::stored_daily_index::DailyIndexFormat;
    ///
    /// let expected_result = "sec/daily-index/index.20261207.json";
    ///
    /// let result = DailyIndexFormat::Json.key(date(2026, 12, 7));
    ///
    /// assert_eq!(result.as_path().to_str(), Some(expected_result));
    /// ```
    #[must_use]
    pub fn key(self, date: Date) -> DocumentKey {
        DocumentKey::new(format!("{DAILY_INDEX_KEY_PREFIX}{}", self.file_name(date)))
            .expect("Given a file name of digits without a path separator, the relative key path should always be valid")
    }

    /// Parses a stored daily index of this format, and returns its filings of
    /// [`select_filings`].
    ///
    /// # Errors
    ///
    /// Returns a [`FormIndexError`] if the parser of the format rejects the bytes.
    pub fn parse_selected_filings(self, index: &[u8]) -> Result<Vec<FilingRef>, FormIndexError> {
        match self {
            Self::Json => Ok(select_filings(&parse_daily_index_json(index)?)),
            Self::FormText => parse_selected_filings(index),
        }
    }

    /// Returns the date of a stored daily index from its file name, `index.YYYYMMDD.json` or
    /// `form.YYYYMMDD.idx`, or `None` for any other name.
    #[must_use]
    pub fn date_of_file_name(name: &str) -> Option<Date> {
        let digits = name
            .strip_prefix("index.")
            .and_then(|rest| rest.strip_suffix(".json"))
            .or_else(|| {
                name.strip_prefix("form.")
                    .and_then(|rest| rest.strip_suffix(".idx"))
            })?;
        if digits.len() != 8 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        Date::strptime("%Y%m%d", digits).ok()
    }

    /// Returns the file name of the daily index of `date` in this format.
    fn file_name(self, date: Date) -> String {
        let digits = date.strftime("%Y%m%d");
        match self {
            Self::Json => format!("index.{digits}.json"),
            Self::FormText => format!("form.{digits}.idx"),
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::data::daily_index::{SAMPLE_DAILY_INDEX, SAMPLE_DAILY_INDEX_JSON};

    fn accession_numbers(filings: &[FilingRef]) -> Vec<String> {
        filings
            .iter()
            .map(|filing| filing.accession_number().to_string())
            .collect()
    }

    #[test]
    fn should_return_the_json_key_for_the_json_format() {
        let day = date(2026, 12, 7);

        let expected_result = DocumentKey::new("sec/daily-index/index.20261207.json")
            .expect("Given a hardcoded relative key, the key should always build");

        let result = DailyIndexFormat::Json.key(day);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_form_key_for_the_form_text_format() {
        let day = date(2026, 12, 4);

        let expected_result = DocumentKey::new("sec/daily-index/form.20261204.idx")
            .expect("Given a hardcoded relative key, the key should always build");

        let result = DailyIndexFormat::FormText.key(day);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_select_the_same_filings_from_both_formats_of_one_day() {
        let json_filings = DailyIndexFormat::Json
            .parse_selected_filings(SAMPLE_DAILY_INDEX_JSON.as_bytes())
            .expect("Given the JSON fixture, parsing should always succeed");

        let expected_result = accession_numbers(&json_filings);

        let text_filings = DailyIndexFormat::FormText
            .parse_selected_filings(SAMPLE_DAILY_INDEX.as_bytes())
            .expect("Given the text fixture, parsing should always succeed");
        let result = accession_numbers(&text_filings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_json_index_when_the_json_format_reads_fixed_width_text() {
        let index = SAMPLE_DAILY_INDEX.as_bytes();

        let expected_result = Err(FormIndexError::InvalidJsonIndex {
            reason: "expected value at line 1 column 1".to_string(),
        });

        let result = DailyIndexFormat::Json.parse_selected_filings(index);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_date_when_the_file_name_is_a_json_daily_index() {
        let name = "index.20261207.json";

        let expected_result = Some(date(2026, 12, 7));

        let result = DailyIndexFormat::date_of_file_name(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_date_when_the_file_name_is_a_form_daily_index() {
        let name = "form.20261204.idx";

        let expected_result = Some(date(2026, 12, 4));

        let result = DailyIndexFormat::date_of_file_name(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_file_name_mixes_the_two_formats() {
        let name = "index.20261207.idx";

        let expected_result = None;

        let result = DailyIndexFormat::date_of_file_name(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_date_of_the_file_name_does_not_exist() {
        let name = "index.20260230.json";

        let expected_result = None;

        let result = DailyIndexFormat::date_of_file_name(name);

        assert_eq!(result, expected_result);
    }
}
