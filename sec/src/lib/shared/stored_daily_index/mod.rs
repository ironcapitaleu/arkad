//! # Stored Daily Index
//!
//! Provides [`DailyIndexFormat`], the two formats of a daily index in the raw store, with the key,
//! the file name, and the parser of each, and [`DAILY_INDEX_KEY_PREFIX`], the folder of both.
//!
//! The extract job stores the daily index of a date as `sec/daily-index/index.YYYYMMDD.json`, the
//! file the SEC publishes for each day. The raw store also holds the days that the job stored as
//! `sec/daily-index/form.YYYYMMDD.idx`, a fixed-width text file. A reader of a day tries the keys
//! in the order of [`DailyIndexFormat::READ_ORDER`], and parses the first stored file with the
//! parser of its format.

use jiff::civil::Date;
use storage::implementations::repository::filesystem::DocumentKey;

use crate::shared::filing_ref::{FilingRef, parse_selected_filings, select_filings};
use crate::shared::form_index_row::{FormIndexError, parse_daily_index_json};

/// The start of the key of a stored daily index, before the SEC file name.
pub const DAILY_INDEX_KEY_PREFIX: &str = "sec/daily-index/";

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

    /// Returns the date of `name` if it is the file name of a daily index in this format,
    /// `index.YYYYMMDD.json` or `form.YYYYMMDD.idx`, or `None` for any other name.
    ///
    /// # Examples
    ///
    /// ```
    /// use jiff::civil::date;
    /// use sec::shared::stored_daily_index::DailyIndexFormat;
    ///
    /// let expected_result = Some(date(2026, 12, 7));
    ///
    /// let result = DailyIndexFormat::Json.date_of("index.20261207.json");
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn date_of(self, name: &str) -> Option<Date> {
        let (prefix, suffix) = self.name_parts();
        let digits = name.strip_prefix(prefix)?.strip_suffix(suffix)?;
        if digits.len() != 8 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        Date::strptime("%Y%m%d", digits).ok()
    }

    /// Returns the file name of the daily index of `date` in this format.
    fn file_name(self, date: Date) -> String {
        let (prefix, suffix) = self.name_parts();
        format!("{prefix}{}{suffix}", date.strftime("%Y%m%d"))
    }

    /// Returns the text before and after the date `YYYYMMDD` in a file name of this format.
    const fn name_parts(self) -> (&'static str, &'static str) {
        match self {
            Self::Json => ("index.", ".json"),
            Self::FormText => ("form.", ".idx"),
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
    use crate::shared::form::{Form, ParsedForm};
    use crate::tests::fixtures::data::daily_index::{SAMPLE_DAILY_INDEX, SAMPLE_DAILY_INDEX_JSON};

    /// Returns the filing of the 27 October 2026 daily index fixtures with the given fields.
    fn filing(cik: &str, accession_number: &str, form: Form) -> FilingRef {
        FilingRef::new(
            Cik::new(cik).expect("Given a hardcoded valid CIK, parsing should always succeed"),
            AccessionNumber::new(accession_number).expect(
                "Given a hardcoded accession number of the right shape, creation should always succeed",
            ),
            ParsedForm::new(form, false),
            date(2026, 10, 27),
        )
    }

    /// The filings that both daily index fixtures of 2026-10-27 select, in index order.
    fn selected_filings_of_2026_10_27() -> Vec<FilingRef> {
        vec![
            filing("1702744", "0001702744-26-000031", Form::TenK),
            filing("1053507", "0001053507-26-000157", Form::TenQ),
            filing("1047127", "0001047127-26-000052", Form::TenQ),
            filing("109563", "0000109563-26-000054", Form::TenQ),
            filing("811156", "0000811156-26-000032", Form::TenQ),
            filing("2113605", "0001213900-26-112626", Form::TwentyF),
        ]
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
    fn should_select_the_filings_of_the_day_when_the_json_format_reads_a_json_daily_index() {
        let index = SAMPLE_DAILY_INDEX_JSON.as_bytes();

        let expected_result = Ok(selected_filings_of_2026_10_27());

        let result = DailyIndexFormat::Json.parse_selected_filings(index);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_select_the_filings_of_the_day_when_the_form_text_format_reads_a_text_daily_index() {
        let index = SAMPLE_DAILY_INDEX.as_bytes();

        let expected_result = Ok(selected_filings_of_2026_10_27());

        let result = DailyIndexFormat::FormText.parse_selected_filings(index);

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

        let result = DailyIndexFormat::Json.date_of(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_date_when_the_file_name_is_a_form_daily_index() {
        let name = "form.20261204.idx";

        let expected_result = Some(date(2026, 12, 4));

        let result = DailyIndexFormat::FormText.date_of(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_file_name_mixes_the_two_formats() {
        let name = "index.20261207.idx";

        let expected_result = None;

        let result = DailyIndexFormat::Json.date_of(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_form_text_format_reads_a_json_file_name() {
        let name = "index.20261207.json";

        let expected_result = None;

        let result = DailyIndexFormat::FormText.date_of(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_date_of_the_file_name_does_not_exist() {
        let name = "index.20260230.json";

        let expected_result = None;

        let result = DailyIndexFormat::Json.date_of(name);

        assert_eq!(result, expected_result);
    }
}
