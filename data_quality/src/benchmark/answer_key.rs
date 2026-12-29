//! # Answer Key
//!
//! Provides the [`AnswerKey`], the yearly and quarterly figures that a person or an agent read from the original
//! reports.

use std::collections::HashMap;
use std::fmt::{self, Display, Formatter};

use jiff::civil::Date;
use serde::de::Error;
use serde::{Deserialize, Deserializer};

use super::AnswerKeyError;

/// The most days between two dates that end the same period. A year of 52 or 53 weeks always ends
/// on the same day of the week, near the end of a month. Two sources can name either date.
const MAX_DAYS_APART: i32 = 7;

/// The figures that the benchmark expects. It holds at least one entry, and one entry per company,
/// period, and figure.
#[derive(Debug, Clone, PartialEq)]
pub struct AnswerKey {
    entries: Vec<KeyEntry>,
}

/// One figure of one company for one period.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyEntry {
    /// The part of the benchmark, such as `Quarters`, or a blank text if the row has no part.
    pub part: String,
    /// The percent that both scores of the part must reach, if the part has a goal.
    pub goal: Option<f64>,
    /// The short name of the company at the exchange.
    pub ticker: String,
    /// The CIK of the company.
    pub cik: u64,
    /// The accession number of the report that holds the figure, or of the later report if two filed
    /// amounts give it.
    pub accession: String,
    /// The end of the period. Two entries are of the same period if they have the same kind and their
    /// dates are at most 7 days apart.
    pub period: Date,
    /// Whether the period is a fiscal year or a quarter.
    pub period_kind: PeriodKind,
    /// The line of the company file, such as `Revenue`.
    pub figure: String,
    /// What the report says about the figure.
    pub answer: Answer,
    /// A remark for the person who reads the report of a run, or a blank text.
    pub note: String,
}

/// The length of the period of a figure.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeriodKind {
    /// A fiscal year, or the balance at its end.
    #[default]
    Annual,
    /// A fiscal quarter, or the balance at its end.
    Quarterly,
}

impl PeriodKind {
    /// Returns the name in the key, which is also the name of the block of a company file.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Annual => "annual",
            Self::Quarterly => "quarterly",
        }
    }
}

impl Display for PeriodKind {
    /// Writes the name as in the key, such as `quarterly`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What the report says about a figure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Answer {
    /// The report holds the figure, or two filed amounts give it. The amount is in full units of the currency of the report, not
    /// in thousands or millions.
    Filed(f64),
    /// Nobody has read the figure yet.
    Open,
    /// The report has no such line.
    NoSuchLine,
    /// The report allows more than one figure, and none is the right one. Or no two filed amounts of
    /// one basis give the quarter.
    NoSingleValue,
}

impl Answer {
    /// Returns the amount of the report, or `None` if the answer holds none.
    #[must_use]
    pub const fn filed_value(self) -> Option<f64> {
        match self {
            Self::Filed(amount) => Some(amount),
            Self::Open | Self::NoSuchLine | Self::NoSingleValue => None,
        }
    }
}

impl Display for Answer {
    /// Writes the name of the answer as in the key, such as `no_such_line`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Filed(_) => "filed",
            Self::Open => "open",
            Self::NoSuchLine => "no_such_line",
            Self::NoSingleValue => "no_single_value",
        })
    }
}

/// A row of the CSV text.
#[derive(Deserialize)]
struct KeyRow {
    #[serde(default, deserialize_with = "trimmed_text")]
    part: String,
    #[serde(default, deserialize_with = "valid_percent")]
    goal: Option<f64>,
    #[serde(deserialize_with = "filled_text")]
    ticker: String,
    cik: u64,
    #[serde(deserialize_with = "filled_text")]
    accession: String,
    period: Date,
    #[serde(default)]
    period_kind: PeriodKind,
    #[serde(deserialize_with = "filled_text")]
    figure: String,
    answer: AnswerName,
    #[serde(deserialize_with = "finite_amount")]
    filed_value: Option<f64>,
    #[serde(default)]
    note: String,
}

/// The values of the column `answer`.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum AnswerName {
    Filed,
    Open,
    NoSuchLine,
    NoSingleValue,
}

impl AnswerKey {
    /// Reads the key from CSV text with a header row. The reader skips a column that it does not
    /// know. The columns `note`, `period_kind`, `part`, and `goal` can be absent. Without `period_kind`, each row
    /// holds a figure of a fiscal year.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`AnswerKeyError::InvalidKeyRow`] if a row is no CSV, lacks a column, has a blank text or
    ///   one with outer spaces, holds a value of the wrong type, or has a goal outside 0 to 100.
    /// - [`AnswerKeyError::UnexpectedKeyValue`] if a filed figure has no value, or another answer
    ///   has one.
    /// - [`AnswerKeyError::DuplicateKeyEntry`] if two rows have the same company, period, and
    ///   figure.
    /// - [`AnswerKeyError::ConflictingGoal`] if the rows of one part do not all have the same goal.
    /// - [`AnswerKeyError::MissingKeyEntries`] if the text has no row below the header.
    ///
    /// # Examples
    ///
    /// ```
    /// use data_quality::benchmark::{Answer, AnswerKey};
    ///
    /// let text = "ticker,cik,accession,period,figure,answer,filed_value\n\
    ///             TEST,1,0000000001-26-000001,2025-12-31,Revenue,filed,1000\n";
    ///
    /// let expected_result = Answer::Filed(1_000.0);
    ///
    /// let result = AnswerKey::from_csv(text)?.entries()[0].answer;
    ///
    /// assert_eq!(result, expected_result);
    /// # Ok::<(), data_quality::benchmark::AnswerKeyError>(())
    /// ```
    pub fn from_csv(text: &str) -> Result<Self, AnswerKeyError> {
        let entries = csv::Reader::from_reader(text.as_bytes())
            .into_deserialize::<KeyRow>()
            .map(|row| {
                row.map_err(|error| AnswerKeyError::InvalidKeyRow {
                    reason: error.to_string(),
                })?
                .try_into()
            })
            .collect::<Result<Vec<KeyEntry>, _>>()?;
        if entries.is_empty() {
            return Err(AnswerKeyError::MissingKeyEntries);
        }
        reject_duplicates(&entries)?;
        reject_conflicting_goals(&entries)?;
        Ok(Self { entries })
    }

    /// Returns the entries in the order of the text.
    #[must_use]
    pub fn entries(&self) -> &[KeyEntry] {
        &self.entries
    }
}

impl TryFrom<KeyRow> for KeyEntry {
    type Error = AnswerKeyError;

    fn try_from(row: KeyRow) -> Result<Self, Self::Error> {
        let answer = match (row.answer, row.filed_value) {
            (AnswerName::Filed, Some(amount)) => Answer::Filed(amount),
            (AnswerName::Open, None) => Answer::Open,
            (AnswerName::NoSuchLine, None) => Answer::NoSuchLine,
            (AnswerName::NoSingleValue, None) => Answer::NoSingleValue,
            _ => {
                return Err(AnswerKeyError::UnexpectedKeyValue {
                    cik: row.cik,
                    period_kind: row.period_kind,
                    period: row.period,
                    figure: row.figure,
                });
            }
        };
        Ok(Self {
            part: row.part,
            goal: row.goal,
            ticker: row.ticker,
            cik: row.cik,
            accession: row.accession,
            period: row.period,
            period_kind: row.period_kind,
            figure: row.figure,
            answer,
            note: row.note,
        })
    }
}

/// Returns true if the two dates end the same period.
pub(super) fn is_same_period_end(one: Date, other: Date) -> bool {
    (one - other).get_days().abs() <= MAX_DAYS_APART
}

/// Returns an error if two entries have the same company, period, and figure.
fn reject_duplicates(entries: &[KeyEntry]) -> Result<(), AnswerKeyError> {
    for (index, entry) in entries.iter().enumerate() {
        let is_duplicate = entries[..index].iter().any(|earlier| {
            earlier.cik == entry.cik
                && earlier.figure == entry.figure
                && earlier.period_kind == entry.period_kind
                && is_same_period_end(earlier.period, entry.period)
        });
        if is_duplicate {
            return Err(AnswerKeyError::DuplicateKeyEntry {
                cik: entry.cik,
                period_kind: entry.period_kind,
                period: entry.period,
                figure: entry.figure.clone(),
            });
        }
    }
    Ok(())
}

/// Returns an error if the entries of one part do not all have the same goal.
fn reject_conflicting_goals(entries: &[KeyEntry]) -> Result<(), AnswerKeyError> {
    let mut goals = HashMap::new();
    for entry in entries {
        if *goals.entry(&entry.part).or_insert(entry.goal) != entry.goal {
            return Err(AnswerKeyError::ConflictingGoal {
                part: entry.part.clone(),
            });
        }
    }
    Ok(())
}

/// Reads a text that is not blank and has no outer spaces.
fn filled_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let text = String::deserialize(deserializer)?;
    if text.is_empty() || text.trim() != text {
        return Err(D::Error::custom(
            "a required text is blank or has outer spaces",
        ));
    }
    Ok(text)
}

/// Reads a text that has no outer spaces. The text can be empty.
fn trimmed_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let text = String::deserialize(deserializer)?;
    if text.trim() != text {
        return Err(D::Error::custom("the part has outer spaces"));
    }
    Ok(text)
}

/// Reads a percent or an empty cell. No score can be above 100.
fn valid_percent<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    let percent = Option::<f64>::deserialize(deserializer)?;
    if percent.is_some_and(|percent| !(0.0..=100.0).contains(&percent)) {
        return Err(D::Error::custom("the goal is not a percent from 0 to 100"));
    }
    Ok(percent)
}

/// Reads an amount or an empty cell. The text `NaN` is a valid `f64`, but it equals no figure.
fn finite_amount<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    let amount = Option::<f64>::deserialize(deserializer)?;
    if amount.is_some_and(|amount| !amount.is_finite()) {
        return Err(D::Error::custom("the amount is not finite"));
    }
    Ok(amount)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;

    use super::*;

    const HEADER: &str = "ticker,cik,accession,period,figure,answer,filed_value,note";
    const START: &str = "TEST,1,0000000001-26-000001,2025-12-31";

    fn entry(figure: &str, answer: Answer) -> KeyEntry {
        KeyEntry {
            part: String::new(),
            goal: None,
            ticker: "TEST".to_owned(),
            cik: 1,
            accession: "0000000001-26-000001".to_owned(),
            period: date(2025, 12, 31),
            period_kind: PeriodKind::Annual,
            figure: figure.to_owned(),
            answer,
            note: String::new(),
        }
    }

    #[test]
    fn should_read_each_answer_when_the_rows_are_valid() {
        let text = format!(
            "{HEADER}\n\
             {START},Revenue,filed,1000,a note\n\
             {START},Assets,open,,\n\
             {START},OperatingIncome,no_such_line,,\n\
             {START},CashAndEquivalents,no_single_value,,\n"
        );

        let expected_result = Ok(AnswerKey {
            entries: vec![
                KeyEntry {
                    note: "a note".to_owned(),
                    ..entry("Revenue", Answer::Filed(1_000.0))
                },
                entry("Assets", Answer::Open),
                entry("OperatingIncome", Answer::NoSuchLine),
                entry("CashAndEquivalents", Answer::NoSingleValue),
            ],
        });

        let result = AnswerKey::from_csv(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_error_when_a_filed_figure_has_no_value() {
        let text = format!("{HEADER}\n{START},Revenue,filed,,\n");

        let expected_result = Err(AnswerKeyError::UnexpectedKeyValue {
            cik: 1,
            period_kind: PeriodKind::Annual,
            period: date(2025, 12, 31),
            figure: "Revenue".to_owned(),
        });

        let result = AnswerKey::from_csv(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_error_when_an_open_figure_has_a_value() {
        let text = format!("{HEADER}\n{START},Revenue,open,1000,\n");

        let expected_result = Err(AnswerKeyError::UnexpectedKeyValue {
            cik: 1,
            period_kind: PeriodKind::Annual,
            period: date(2025, 12, 31),
            figure: "Revenue".to_owned(),
        });

        let result = AnswerKey::from_csv(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_error_when_a_figure_has_two_rows() {
        let text = format!("{HEADER}\n{START},Revenue,filed,1000,\n{START},Revenue,filed,1001,\n");

        let expected_result = Err(AnswerKeyError::DuplicateKeyEntry {
            cik: 1,
            period_kind: PeriodKind::Annual,
            period: date(2025, 12, 31),
            figure: "Revenue".to_owned(),
        });

        let result = AnswerKey::from_csv(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_error_when_two_year_ends_differ_by_seven_days() {
        let text = format!(
            "{HEADER}\n{START},Revenue,filed,1000,\n\
             TEST,1,0000000001-26-000001,2025-12-24,Revenue,filed,1000,\n"
        );

        let expected_result = Err(AnswerKeyError::DuplicateKeyEntry {
            cik: 1,
            period_kind: PeriodKind::Annual,
            period: date(2025, 12, 24),
            figure: "Revenue".to_owned(),
        });

        let result = AnswerKey::from_csv(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_both_rows_when_the_same_figure_is_of_two_years() {
        let text = format!(
            "{HEADER}\n{START},Revenue,filed,1000,\n\
             TEST,1,0000000001-25-000001,2024-12-31,Revenue,filed,900,\n"
        );

        let expected_result = Ok(2);

        let result = AnswerKey::from_csv(&text).map(|key| key.entries().len());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_both_kinds_when_a_year_and_a_quarter_end_on_the_same_day() {
        let text = format!(
            "{HEADER},period_kind\n{START},Revenue,filed,1000,,annual\n\
             {START},Revenue,filed,300,,quarterly\n"
        );

        let expected_result = Ok(vec![PeriodKind::Annual, PeriodKind::Quarterly]);

        let result = AnswerKey::from_csv(&text).map(|key| {
            key.entries()
                .iter()
                .map(|entry| entry.period_kind)
                .collect()
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_error_when_a_figure_has_two_rows_for_the_same_quarter() {
        let text = format!(
            "{HEADER},period_kind\n{START},Revenue,filed,300,,quarterly\n\
             {START},Revenue,filed,301,,quarterly\n"
        );

        let expected_result = Err(AnswerKeyError::DuplicateKeyEntry {
            cik: 1,
            period_kind: PeriodKind::Quarterly,
            period: date(2025, 12, 31),
            figure: "Revenue".to_owned(),
        });

        let result = AnswerKey::from_csv(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_both_rows_when_the_same_figure_is_of_two_companies() {
        let text = format!(
            "{HEADER}\n{START},Revenue,filed,1000,\n\
             OTHER,2,0000000002-26-000001,2025-12-31,Revenue,filed,900,\n"
        );

        let expected_result = Ok(2);

        let result = AnswerKey::from_csv(&text).map(|key| key.entries().len());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_error_when_the_text_has_only_a_header() {
        let text = format!("{HEADER}\n");

        let expected_result = Err(AnswerKeyError::MissingKeyEntries);

        let result = AnswerKey::from_csv(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_the_row_when_its_answer_is_unknown() {
        let text = format!("{HEADER}\n{START},Revenue,guess,1000,\n");

        let expected_reason = "unknown variant `guess`";

        let result = AnswerKey::from_csv(&text);

        // Leaves out the text of the CSV reader around the cause.
        assert!(matches!(
            &result,
            Err(AnswerKeyError::InvalidKeyRow { reason }) if reason.contains(expected_reason)
        ));
    }

    #[test]
    fn should_reject_the_row_when_the_amount_is_not_finite() {
        let text = format!("{HEADER}\n{START},Revenue,filed,NaN,\n");

        let expected_reason = "the amount is not finite";

        let result = AnswerKey::from_csv(&text);

        // Leaves out the position that the CSV reader puts before the cause.
        assert!(matches!(
            &result,
            Err(AnswerKeyError::InvalidKeyRow { reason }) if reason.ends_with(expected_reason)
        ));
    }

    #[test]
    fn should_read_the_part_and_the_goal_when_the_key_has_both_columns() {
        let text = format!("{HEADER},part,goal\n{START},Revenue,filed,1000,,Quarters,99.5\n");

        let expected_result = Ok(vec![("Quarters".to_owned(), Some(99.5))]);

        let result = AnswerKey::from_csv(&text).map(|key| {
            let entries = key.entries().iter();
            entries
                .map(|entry| (entry.part.clone(), entry.goal))
                .collect()
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_the_row_when_the_goal_is_above_100() {
        let text = format!("{HEADER},goal\n{START},Revenue,filed,1000,,101\n");

        let expected_reason = "the goal is not a percent from 0 to 100";

        let result = AnswerKey::from_csv(&text);

        // Leaves out the position that the CSV reader puts before the cause.
        assert!(matches!(
            &result,
            Err(AnswerKeyError::InvalidKeyRow { reason }) if reason.ends_with(expected_reason)
        ));
    }

    #[test]
    fn should_reject_the_row_when_the_part_has_an_outer_space() {
        let text = format!("{HEADER},part\n{START},Revenue,filed,1000,,Quarters \n");

        let expected_reason = "the part has outer spaces";

        let result = AnswerKey::from_csv(&text);

        // Leaves out the position that the CSV reader puts before the cause.
        assert!(matches!(
            &result,
            Err(AnswerKeyError::InvalidKeyRow { reason }) if reason.ends_with(expected_reason)
        ));
    }

    #[test]
    fn should_return_an_error_when_only_one_row_of_a_part_has_a_goal() {
        let text = format!(
            "{HEADER},part,goal\n{START},Revenue,filed,1000,,Quarters,99\n\
             {START},Assets,filed,5000,,Quarters,\n"
        );

        let expected_result = Err(AnswerKeyError::ConflictingGoal {
            part: "Quarters".to_owned(),
        });

        let result = AnswerKey::from_csv(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_error_when_a_part_has_two_goals() {
        let text = format!(
            "{HEADER},part,goal\n{START},Revenue,filed,1000,,Quarters,99\n\
             {START},Assets,filed,5000,,Quarters,98\n"
        );

        let expected_result = Err(AnswerKeyError::ConflictingGoal {
            part: "Quarters".to_owned(),
        });

        let result = AnswerKey::from_csv(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_the_row_when_the_figure_is_blank() {
        let text = format!("{HEADER}\n{START}, ,filed,1000,\n");

        let expected_reason = "a required text is blank or has outer spaces";

        let result = AnswerKey::from_csv(&text);

        // Leaves out the position that the CSV reader puts before the cause.
        assert!(matches!(
            &result,
            Err(AnswerKeyError::InvalidKeyRow { reason }) if reason.ends_with(expected_reason)
        ));
    }

    #[test]
    fn should_reject_the_row_when_the_accession_is_blank() {
        let text = format!("{HEADER}\nTEST,1,,2025-12-31,Revenue,filed,1000,\n");

        let expected_reason = "a required text is blank or has outer spaces";

        let result = AnswerKey::from_csv(&text);

        // Leaves out the position that the CSV reader puts before the cause.
        assert!(matches!(
            &result,
            Err(AnswerKeyError::InvalidKeyRow { reason }) if reason.ends_with(expected_reason)
        ));
    }

    #[test]
    fn should_reject_the_row_when_the_figure_has_an_outer_space() {
        let text = format!("{HEADER}\n{START},Revenue ,filed,1000,\n");

        let expected_reason = "a required text is blank or has outer spaces";

        let result = AnswerKey::from_csv(&text);

        // Leaves out the position that the CSV reader puts before the cause.
        assert!(matches!(
            &result,
            Err(AnswerKeyError::InvalidKeyRow { reason }) if reason.ends_with(expected_reason)
        ));
    }

    #[test]
    fn should_reject_the_row_when_the_header_lacks_the_filed_value() {
        let text = format!("ticker,cik,accession,period,figure,answer\n{START},Revenue,open\n");

        let expected_reason = "missing field `filed_value`";

        let result = AnswerKey::from_csv(&text);

        // Leaves out the position that the CSV reader puts before the cause.
        assert!(matches!(
            &result,
            Err(AnswerKeyError::InvalidKeyRow { reason }) if reason.ends_with(expected_reason)
        ));
    }

    #[test]
    fn should_return_an_error_when_the_kind_of_the_period_is_blank() {
        let text = format!("{HEADER},period_kind\n{START},Revenue,filed,1000,,\n");

        let expected_reason = "unknown variant ``, expected `annual` or `quarterly`";

        let result = AnswerKey::from_csv(&text);

        // Leaves out the position that the CSV reader puts before the cause.
        assert!(matches!(
            &result,
            Err(AnswerKeyError::InvalidKeyRow { reason }) if reason.ends_with(expected_reason)
        ));
    }

    #[test]
    fn should_write_the_name_of_the_key_when_displaying_a_quarterly_period() {
        let period_kind = PeriodKind::Quarterly;

        let expected_result = "quarterly";

        let result = period_kind.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_name_of_the_key_when_displaying_an_answer() {
        let answer = Answer::NoSuchLine;

        let expected_result = "no_such_line";

        let result = answer.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_answer_key() {
        implements_auto_traits::<AnswerKey>();
    }

    #[test]
    const fn should_implement_auto_traits_for_period_kind() {
        implements_auto_traits::<PeriodKind>();
    }
}
