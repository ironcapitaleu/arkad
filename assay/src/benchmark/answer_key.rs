//! # Answer Key
//!
//! Provides the [`AnswerKey`], the yearly figures that a person or an agent read from the original
//! reports.

use jiff::civil::Date;
use serde::Deserialize;

use super::AnswerKeyError;

/// The figures that the benchmark expects.
#[derive(Debug, Clone, PartialEq)]
pub struct AnswerKey {
    entries: Vec<KeyEntry>,
}

/// One figure of one company for one fiscal year.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct KeyEntry {
    /// The short name of the company at the exchange.
    pub ticker: String,
    /// The CIK of the company, without leading zeros.
    pub cik: u64,
    /// The accession number of the report that holds the figure.
    pub accession: String,
    /// The end of the fiscal year.
    pub period: Date,
    /// The line of the company file, such as `Revenue`.
    pub figure: String,
    /// What the report says about the figure.
    pub answer: Answer,
    /// The amount in the report, in the currency of the report. Only [`Answer::Filed`] has one.
    pub filed_value: Option<f64>,
}

/// What the report says about a figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// The report holds the figure.
    Filed,
    /// Nobody has read the figure yet.
    Open,
    /// The report has no such line.
    NoSuchLine,
    /// The report allows more than one figure, and none is the right one.
    NoSingleValue,
}

impl AnswerKey {
    /// Reads the key from CSV text with a header row. The columns have the names of the fields of
    /// [`KeyEntry`], and the reader skips other columns.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`AnswerKeyError::InvalidKeyRow`] if a row is no CSV, lacks a column, or holds a value of
    ///   the wrong type.
    /// - [`AnswerKeyError::UnexpectedKeyValue`] if a filed figure has no value, or another answer
    ///   has one.
    pub fn from_csv(text: &str) -> Result<Self, AnswerKeyError> {
        let entries = csv::Reader::from_reader(text.as_bytes())
            .into_deserialize()
            .map(|row| {
                let entry = row.map_err(|error| AnswerKeyError::InvalidKeyRow {
                    reason: error.to_string(),
                })?;
                with_fitting_value(entry)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { entries })
    }

    /// Returns the entries in the order of the text.
    #[must_use]
    pub fn entries(&self) -> &[KeyEntry] {
        &self.entries
    }
}

/// Returns the entry if it has a value exactly when its answer is [`Answer::Filed`].
fn with_fitting_value(entry: KeyEntry) -> Result<KeyEntry, AnswerKeyError> {
    if entry.filed_value.is_some() == (entry.answer == Answer::Filed) {
        Ok(entry)
    } else {
        Err(AnswerKeyError::UnexpectedKeyValue {
            cik: entry.cik,
            figure: entry.figure,
        })
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;

    use super::*;

    const HEADER: &str = "ticker,cik,accession,period,figure,answer,filed_value,note\n";

    #[test]
    fn should_read_the_entry_when_the_report_holds_the_figure() {
        let text =
            format!("{HEADER}TEST,1,0000000001-26-000001,2025-12-31,Revenue,filed,1000,a note\n");

        let expected_result = Ok(AnswerKey {
            entries: vec![KeyEntry {
                ticker: "TEST".to_owned(),
                cik: 1,
                accession: "0000000001-26-000001".to_owned(),
                period: date(2025, 12, 31),
                figure: "Revenue".to_owned(),
                answer: Answer::Filed,
                filed_value: Some(1000.0),
            }],
        });

        let result = AnswerKey::from_csv(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_error_when_a_filed_figure_has_no_value() {
        let text =
            format!("{HEADER}TEST,1,0000000001-26-000001,2025-12-31,Revenue,filed,,a note\n");

        let expected_result = Err(AnswerKeyError::UnexpectedKeyValue {
            cik: 1,
            figure: "Revenue".to_owned(),
        });

        let result = AnswerKey::from_csv(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_error_when_an_open_figure_has_a_value() {
        let text =
            format!("{HEADER}TEST,1,0000000001-26-000001,2025-12-31,Revenue,open,1000,a note\n");

        let expected_result = Err(AnswerKeyError::UnexpectedKeyValue {
            cik: 1,
            figure: "Revenue".to_owned(),
        });

        let result = AnswerKey::from_csv(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_error_when_a_row_has_an_unknown_answer() {
        let text =
            format!("{HEADER}TEST,1,0000000001-26-000001,2025-12-31,Revenue,guess,1000,a note\n");

        let result = AnswerKey::from_csv(&text);

        assert!(matches!(result, Err(AnswerKeyError::InvalidKeyRow { .. })));
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_answer_key() {
        implements_auto_traits::<AnswerKey>();
    }
}
