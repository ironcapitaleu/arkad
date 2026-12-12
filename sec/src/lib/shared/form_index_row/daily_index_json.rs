//! # JSON Daily Index
//!
//! Provides [`parse_daily_index_json`], which reads the JSON daily index `index.YYYYMMDD.json` of
//! one day into one [`FormIndexRow`] per entry.
//!
//! The file is a JSON list with one object per filer of a filing:
//! `[{"cik":"320193","companyName":"APPLE INC","formType":"10-K","dateFiled":"20261030",
//! "fileName":"edgar/data/320193/0000320193-26-000106.txt","url":"http://…"},…]`. The parser reads
//! `cik`, `formType`, `dateFiled`, and `fileName`, and ignores every other field.

use serde::Deserialize;

use super::{FormIndexError, FormIndexRow, InvalidFormIndexLineReason};
use super::{accession_number_of, filed_date_of};
use crate::shared::cik::Cik;

/// One entry of a JSON daily index, with the fields the parser reads.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    cik: String,
    form_type: String,
    date_filed: String,
    file_name: String,
}

/// Parses the bytes of a JSON daily index `index.YYYYMMDD.json` into one [`FormIndexRow`] per
/// entry, in list order.
///
/// # Errors
///
/// Returns [`FormIndexError::InvalidJsonIndex`] if the bytes are not a JSON list of objects that
/// each hold the string fields `cik`, `formType`, `dateFiled`, and `fileName`.
/// Returns [`FormIndexError::InvalidJsonIndexCik`] with the entry number and the
/// [`CikError`](crate::shared::cik::CikError) for the first entry whose CIK fails validation.
/// Returns [`FormIndexError::InvalidJsonIndexEntry`] with the entry number for the first entry
/// whose date filed or file name has the wrong shape.
///
/// # Examples
///
/// ```
/// use sec::shared::form_index_row::parse_daily_index_json;
///
/// let index = br#"[{"cik":"320193","companyName":"APPLE INC","formType":"10-K",
///     "dateFiled":"20261030","fileName":"edgar/data/320193/0000320193-26-000106.txt"}]"#;
///
/// let expected_result = "0000320193-26-000106";
///
/// let rows = parse_daily_index_json(index)
///     .expect("Given a hardcoded well-formed entry, parsing should always succeed");
/// let result = rows[0].accession_number().to_string();
///
/// assert_eq!(result, expected_result);
/// ```
pub fn parse_daily_index_json(index: &[u8]) -> Result<Vec<FormIndexRow>, FormIndexError> {
    let entries: Vec<Entry> =
        serde_json::from_slice(index).map_err(|error| FormIndexError::InvalidJsonIndex {
            reason: error.to_string(),
        })?;
    entries
        .into_iter()
        .enumerate()
        .map(|(index, entry)| entry.into_row(index + 1))
        .collect()
}

impl Entry {
    /// Converts the entry with the number `entry_number` into a [`FormIndexRow`].
    fn into_row(self, entry_number: usize) -> Result<FormIndexRow, FormIndexError> {
        let invalid_entry = |reason| FormIndexError::InvalidJsonIndexEntry {
            entry_number,
            reason,
        };
        let cik = Cik::new(&self.cik).map_err(|source| FormIndexError::InvalidJsonIndexCik {
            entry_number,
            source,
        })?;
        let filed_date = filed_date_of(&self.date_filed).ok_or_else(|| {
            invalid_entry(InvalidFormIndexLineReason::InvalidFiledDate {
                filed_date: self.date_filed.clone(),
            })
        })?;
        let accession_number = accession_number_of(&self.file_name).ok_or_else(|| {
            invalid_entry(InvalidFormIndexLineReason::InvalidFileName {
                file_name: self.file_name.clone(),
            })
        })?;
        Ok(FormIndexRow::new(
            self.form_type,
            cik,
            filed_date,
            accession_number,
        ))
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::shared::accession_number::AccessionNumber;
    use crate::shared::cik::{CikError, InvalidCikReason};

    /// Returns a JSON daily index with one entry of the given fields.
    fn index_of(cik: &str, date_filed: &str, file_name: &str) -> Vec<u8> {
        serde_json::json!([{
            "cik": cik,
            "companyName": "ACME CORP",
            "formType": "10-Q",
            "dateFiled": date_filed,
            "fileName": file_name,
            "url": "http://www.sec.gov/Archives/edgar/data/74046/0001628280-26-077703-index.htm",
        }])
        .to_string()
        .into_bytes()
    }

    #[test]
    fn should_return_one_row_with_the_read_fields_when_the_index_has_one_entry() {
        let index = index_of(
            "74046",
            "20261207",
            "edgar/data/74046/0001628280-26-077703.txt",
        );

        let expected_result = Ok(vec![FormIndexRow::new(
            "10-Q".to_string(),
            Cik::new("74046").expect("Given a hardcoded valid CIK, parsing should always succeed"),
            date(2026, 12, 7),
            AccessionNumber::new("0001628280-26-077703")
                .expect("Given a hardcoded valid accession number, parsing should always succeed"),
        )]);

        let result = parse_daily_index_json(&index);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_rows_when_the_index_is_an_empty_list() {
        let index = b"[]";

        let expected_result = Ok(Vec::new());

        let result = parse_daily_index_json(index);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_json_index_when_an_entry_has_no_file_name() {
        let index = br#"[{"cik":"74046","formType":"10-Q","dateFiled":"20261207"}]"#;

        let expected_result = Err(FormIndexError::InvalidJsonIndex {
            reason: "missing field `fileName` at line 1 column 57".to_string(),
        });

        let result = parse_daily_index_json(index);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_entry_when_its_company_name_holds_a_byte_outside_utf8() {
        // 0xC9 is the Latin-1 'É', which is not valid UTF-8. The parser skips `companyName`
        // without a check of its bytes.
        let index = b"[{\"cik\":\"320193\",\"companyName\":\"SOCI\xC9T\xC9\",\"formType\":\"10-K\",\"dateFiled\":\"20261030\",\"fileName\":\"edgar/data/320193/0000320193-26-000106.txt\"}]";

        let expected_result = Ok(vec![FormIndexRow::new(
            "10-K".to_string(),
            Cik::new("320193").expect("Given a hardcoded valid CIK, parsing should always succeed"),
            date(2026, 10, 30),
            AccessionNumber::new("0000320193-26-000106")
                .expect("Given a hardcoded valid accession number, parsing should always succeed"),
        )]);

        let result = parse_daily_index_json(index);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_json_index_when_a_read_field_holds_a_byte_outside_utf8() {
        let index = b"[{\"cik\":\"320193\",\"formType\":\"10-K\xC9\",\"dateFiled\":\"20261030\",\"fileName\":\"edgar/data/320193/0000320193-26-000106.txt\"}]";

        let expected_result = Err(FormIndexError::InvalidJsonIndex {
            reason: "invalid unicode code point at line 1 column 34".to_string(),
        });

        let result = parse_daily_index_json(index);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_json_index_when_the_index_is_fixed_width_text() {
        let index =
            b"Description:           Daily Index of EDGAR Dissemination Feed by Form Type\n";

        let expected_result = Err(FormIndexError::InvalidJsonIndex {
            reason: "expected value at line 1 column 1".to_string(),
        });

        let result = parse_daily_index_json(index);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_json_index_cik_with_the_entry_number_when_the_cik_is_not_numeric() {
        let index = index_of("12A", "20261207", "edgar/data/12/0001628280-26-077703.txt");

        let expected_result = Err(FormIndexError::InvalidJsonIndexCik {
            entry_number: 1,
            source: CikError::new(InvalidCikReason::ContainsNonNumericCharacters, "12A"),
        });

        let result = parse_daily_index_json(&index);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_json_index_entry_when_the_date_filed_has_dashes_in_the_wrong_place() {
        let index = index_of(
            "74046",
            "2026-1207",
            "edgar/data/74046/0001628280-26-077703.txt",
        );

        let expected_result = Err(FormIndexError::InvalidJsonIndexEntry {
            entry_number: 1,
            reason: InvalidFormIndexLineReason::InvalidFiledDate {
                filed_date: "2026-1207".to_string(),
            },
        });

        let result = parse_daily_index_json(&index);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_json_index_entry_when_the_file_name_has_no_accession_number() {
        let index = index_of("74046", "20261207", "edgar/data/74046/index.htm");

        let expected_result = Err(FormIndexError::InvalidJsonIndexEntry {
            entry_number: 1,
            reason: InvalidFormIndexLineReason::InvalidFileName {
                file_name: "edgar/data/74046/index.htm".to_string(),
            },
        });

        let result = parse_daily_index_json(&index);

        assert_eq!(result, expected_result);
    }
}
