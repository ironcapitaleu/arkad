//! # Benchmark Report
//!
//! Provides the [`BenchmarkReport`], which holds our figure next to each entry of the answer key,
//! and its [`Scores`].

use std::fmt::{self, Display, Formatter};
use std::io::{self, Write};

use jiff::civil::Date;
use serde_json::Value;

use super::answer_key::{PeriodKind, is_same_period_end};
use super::{Answer, AnswerKey, AppliedRule, FigureSource, FiledFact, KeyEntry};
use crate::values::numbers_by_date;

/// The result of each figure of the answer key in one release.
#[derive(Debug, Clone, PartialEq)]
pub struct BenchmarkReport {
    figures: Vec<FigureResult>,
    /// The date of the release in the last company file, or `None` if that file names none.
    pub(super) release: Option<String>,
}

/// An entry of the answer key with our figure.
#[derive(Debug, Clone, PartialEq)]
pub struct FigureResult {
    /// The entry of the answer key.
    pub entry: KeyEntry,
    /// The name in the company file, or `None` if there is no file or the file names none.
    pub company: Option<String>,
    /// The figure of the company file, or `None` if the file shows none.
    pub our_value: Option<f64>,
    /// The filed facts and the rules behind our figure, or `None` if the company file names none or
    /// lacks one of the facts or rules.
    pub source: Option<FigureSource>,
}

/// How our figure compares with the answer key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Outcome {
    /// Our figure equals the key.
    Correct,
    /// Our figure differs from the key.
    Wrong,
    /// We show no figure, or nobody has read the figure of the key yet.
    Missing,
    /// The report has no such line or no single value, so no score counts the figure.
    LeftOut,
}

/// The counts behind the two scores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Scores {
    /// The figures that equal the key.
    pub correct: usize,
    /// The figures that we show and the key covers.
    pub shown: usize,
    /// The figures of the key that count.
    pub in_key: usize,
}

impl Scores {
    /// Returns true if the key has a figure that counts, and each such figure is correct.
    #[must_use]
    pub const fn is_all_correct(&self) -> bool {
        self.in_key > 0 && self.correct == self.in_key
    }
}

impl BenchmarkReport {
    /// Creates a new [`BenchmarkReport`] in which we show no figure.
    ///
    /// # Examples
    ///
    /// ```
    /// use data_quality::benchmark::{AnswerKey, BenchmarkReport};
    ///
    /// let key = AnswerKey::from_csv(
    ///     "ticker,cik,accession,period,figure,answer,filed_value\n\
    ///      TEST,1,0000000001-26-000001,2025-12-31,Revenue,filed,1000\n",
    /// )?;
    /// let company = serde_json::json!({"financials": {"annual": {
    ///     "period_ends": ["2025-12-31"],
    ///     "lines": {"Revenue": [1_000]},
    /// }}});
    /// let mut report = BenchmarkReport::new(&key);
    ///
    /// let expected_result = "correct 1 of 1, complete 1 of 1";
    ///
    /// report.add_company(1, &company);
    /// let result = report.scores().to_string();
    ///
    /// assert_eq!(result, expected_result);
    /// # Ok::<(), data_quality::benchmark::AnswerKeyError>(())
    /// ```
    #[must_use]
    pub fn new(key: &AnswerKey) -> Self {
        let figures = key
            .entries()
            .iter()
            .map(|entry| FigureResult {
                entry: entry.clone(),
                company: None,
                our_value: None,
                source: None,
            })
            .collect();
        Self {
            figures,
            release: None,
        }
    }

    /// Takes our figures of the company from its company file. A company that the key does not
    /// cover changes nothing.
    pub fn add_company(&mut self, cik: u64, body: &Value) {
        for figure in self
            .figures
            .iter_mut()
            .filter(|figure| figure.entry.cik == cik)
        {
            figure.company = body["company"]["name"].as_str().map(str::to_owned);
            self.release = body["as_of"].as_str().map(str::to_owned);
            let name = &figure.entry.figure;
            let kind = figure.entry.period_kind;
            let ours = figure_of(body, kind, name, figure.entry.period);
            figure.our_value = ours.map(|(_, value)| value);
            figure.source = ours.and_then(|(end, _)| FigureSource::of(body, kind, name, end));
        }
    }

    /// Returns the result of each figure, in the order of the key.
    #[must_use]
    pub fn figures(&self) -> &[FigureResult] {
        &self.figures
    }

    /// Returns the counts of the two scores.
    #[must_use]
    pub fn scores(&self) -> Scores {
        let count = |outcome| {
            let outcomes = self.figures.iter().map(FigureResult::outcome);
            outcomes.filter(|other| *other == outcome).count()
        };
        let correct = count(Outcome::Correct);
        let shown = correct + count(Outcome::Wrong);
        Scores {
            correct,
            shown,
            in_key: shown + count(Outcome::Missing),
        }
    }

    /// Writes one CSV row per figure of the key, after a row with the names of the columns.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if `writer` cannot take the text.
    pub fn write_csv(&self, writer: impl Write) -> io::Result<()> {
        let mut csv = csv::Writer::from_writer(writer);
        csv.write_record([
            "ticker",
            "cik",
            "figure",
            "outcome",
            "answer",
            "filed_value",
            "our_value",
            "period",
            "period_kind",
            "accession",
            "part",
            "rules",
            "added",
            "subtracted",
            "left_out_facts",
        ])?;
        for figure in &self.figures {
            csv.write_record(figure.csv_cells())?;
        }
        csv.flush()
    }
}

impl FigureResult {
    /// Compares our figure with the key. Two amounts match only if they are equal, with no
    /// tolerance.
    #[must_use]
    pub fn outcome(&self) -> Outcome {
        match (self.entry.answer, self.our_value) {
            (Answer::NoSuchLine | Answer::NoSingleValue, _) => Outcome::LeftOut,
            (Answer::Open, _) | (Answer::Filed(_), None) => Outcome::Missing,
            (Answer::Filed(filed), Some(ours)) if filed.total_cmp(&ours).is_eq() => {
                Outcome::Correct
            }
            (Answer::Filed(_), Some(_)) => Outcome::Wrong,
        }
    }

    /// Returns the cells of the CSV row. A figure without a value or a source has blank cells for them.
    fn csv_cells(&self) -> [String; 15] {
        let number = |value: Option<f64>| value.map_or_else(String::new, |value| value.to_string());
        let list = |facts: fn(&FigureSource) -> &[FiledFact]| {
            let facts = self.source.as_ref().map_or(&[][..], facts);
            facts
                .iter()
                .map(FiledFact::to_string)
                .collect::<Vec<_>>()
                .join("; ")
        };
        let source = self.source.as_ref();
        let left_out = source.map_or(&[][..], |source| &source.left_out);
        let left_out = left_out
            .iter()
            .map(|(fact, reason)| format!("{fact}: {reason}"));
        [
            self.entry.ticker.clone(),
            self.entry.cik.to_string(),
            self.entry.figure.clone(),
            self.outcome().to_string(),
            self.entry.answer.to_string(),
            number(self.entry.answer.filed_value()),
            number(self.our_value),
            self.entry.period.to_string(),
            self.entry.period_kind.to_string(),
            self.entry.accession.clone(),
            self.entry.part.clone(),
            source.map_or_else(String::new, |source| {
                let rules = source.rules.iter().map(AppliedRule::to_string);
                rules.collect::<Vec<_>>().join("; ")
            }),
            list(|source| &source.added),
            list(|source| &source.subtracted),
            left_out.collect::<Vec<_>>().join("; "),
        ]
    }
}

impl Display for Outcome {
    /// Writes the outcome in `snake_case`, such as `left_out`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Correct => "correct",
            Self::Wrong => "wrong",
            Self::Missing => "missing",
            Self::LeftOut => "left_out",
        })
    }
}

impl Display for Scores {
    /// Writes both scores with their counts, such as `correct 9 of 10, complete 9 of 12`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Self {
            correct,
            shown,
            in_key,
        } = self;
        write!(
            f,
            "correct {correct} of {shown}, complete {correct} of {in_key}"
        )
    }
}

/// Returns the figure of the period of this kind that ends closest to `period`, with the end of that period in the
/// file. Returns `None` if no period matches it or the period has no figure.
fn figure_of<'a>(
    body: &'a Value,
    kind: PeriodKind,
    figure: &str,
    period: Date,
) -> Option<(&'a str, f64)> {
    let periods = &body["financials"][kind.name()];
    numbers_by_date(&periods["period_ends"], &periods["lines"][figure])
        .filter_map(|(end, number)| {
            let date = end.parse::<Date>().ok()?;
            let days_apart = (date - period).get_days().abs();
            is_same_period_end(date, period).then_some((days_apart, end, number))
        })
        .min_by_key(|(days_apart, ..)| *days_apart)
        .and_then(|(_, end, number)| Some((end, number?)))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    #[test]
    fn should_be_all_correct_when_each_figure_is_correct() {
        let scores = Scores {
            correct: 10,
            shown: 10,
            in_key: 10,
        };

        let expected_result = true;

        let result = scores.is_all_correct();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_be_all_correct_when_a_figure_is_wrong() {
        let scores = Scores {
            correct: 9,
            shown: 10,
            in_key: 10,
        };

        let expected_result = false;

        let result = scores.is_all_correct();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_be_all_correct_when_a_figure_is_missing() {
        let scores = Scores {
            correct: 9,
            shown: 9,
            in_key: 10,
        };

        let expected_result = false;

        let result = scores.is_all_correct();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_be_all_correct_when_no_figure_counts() {
        let scores = Scores {
            correct: 0,
            shown: 0,
            in_key: 0,
        };

        let expected_result = false;

        let result = scores.is_all_correct();

        assert_eq!(result, expected_result);
    }

    /// Returns a made-up company file. The answer key of the benchmark is not public.
    fn company() -> Value {
        json!({"financials": {"annual": {
            "period_ends": ["2024-12-28", "2025-12-27"],
            "lines": {"Revenue": [900, 1_000], "Assets": [5_000, null]},
        }}})
    }

    fn rule(id: &str) -> AppliedRule {
        AppliedRule {
            id: id.to_owned(),
            formula: "As filed".to_owned(),
            reason: "None.".to_owned(),
        }
    }

    fn result_of(answer: Answer, our_value: Option<f64>) -> FigureResult {
        FigureResult {
            entry: KeyEntry {
                part: "Years".to_owned(),
                goal: None,
                ticker: "TEST".to_owned(),
                cik: 1,
                accession: "0000000001-26-000001".to_owned(),
                period: date(2025, 12, 31),
                period_kind: PeriodKind::Annual,
                figure: "Revenue".to_owned(),
                answer,
                note: String::new(),
            },
            company: None,
            our_value,
            source: None,
        }
    }

    #[test]
    fn should_find_the_year_when_its_end_differs_by_seven_days() {
        let company = company();
        let period = date(2026, 1, 3);

        let expected_result = Some(("2025-12-27", 1_000.0));

        let result = figure_of(&company, PeriodKind::Annual, "Revenue", period);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_no_year_when_its_end_differs_by_eight_days() {
        let company = company();
        let period = date(2026, 1, 4);

        let expected_result = None;

        let result = figure_of(&company, PeriodKind::Annual, "Revenue", period);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_no_figure_when_the_year_has_none() {
        let company = company();
        let period = date(2025, 12, 31);

        let expected_result = None;

        let result = figure_of(&company, PeriodKind::Annual, "Assets", period);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_closest_year_when_two_years_end_within_seven_days() {
        let company = json!({"financials": {"annual": {
            "period_ends": ["2025-12-27", "2025-12-31"],
            "lines": {"Revenue": [900, 1_000]},
        }}});
        let period = date(2025, 12, 31);

        let expected_result = Some(("2025-12-31", 1_000.0));

        let result = figure_of(&company, PeriodKind::Annual, "Revenue", period);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_be_wrong_when_the_amounts_differ_by_one() {
        let figure = result_of(Answer::Filed(1_001.0), Some(1_000.0));

        let expected_result = Outcome::Wrong;

        let result = figure.outcome();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_be_missing_when_nobody_has_read_the_figure_yet() {
        let figure = result_of(Answer::Open, Some(1_000.0));

        let expected_result = Outcome::Missing;

        let result = figure.outcome();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_our_figure_as_correct_when_the_company_file_holds_the_filed_value() {
        let key = AnswerKey::from_csv(
            "ticker,cik,accession,period,figure,answer,filed_value\n\
             TEST,1,0000000001-26-000001,2025-12-31,Revenue,filed,1000\n",
        )
        .expect("Given a key with every column, the read should always succeed");
        let mut report = BenchmarkReport::new(&key);

        let expected_result = Scores {
            correct: 1,
            shown: 1,
            in_key: 1,
        };

        report.add_company(1, &company());
        let result = report.scores();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_no_figure_when_the_file_is_of_another_company() {
        let mut report = BenchmarkReport {
            figures: vec![result_of(Answer::Filed(1_000.0), None)],
            release: None,
        };

        let expected_result = vec![result_of(Answer::Filed(1_000.0), None)];

        report.add_company(2, &company());
        let result = report.figures();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_missing_figure_only_in_the_complete_score() {
        let report = BenchmarkReport {
            figures: vec![
                result_of(Answer::Filed(1.0), Some(1.0)),
                result_of(Answer::Filed(1.0), Some(2.0)),
                result_of(Answer::Filed(1.0), None),
                result_of(Answer::NoSuchLine, Some(1.0)),
                result_of(Answer::NoSingleValue, Some(1.0)),
            ],
            release: None,
        };

        let expected_result = Scores {
            correct: 1,
            shown: 2,
            in_key: 3,
        };

        let result = report.scores();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_name_in_snake_case_when_displaying_an_outcome() {
        let outcome = Outcome::LeftOut;

        let expected_result = "left_out";

        let result = outcome.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_both_scores_with_their_counts_when_displaying_scores() {
        let scores = Scores {
            correct: 9,
            shown: 10,
            in_key: 12,
        };

        let expected_result = "correct 9 of 10, complete 9 of 12";

        let result = scores.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_source_of_the_year_in_the_file_when_its_end_differs_from_the_key() {
        let mut company = company();
        company["provenance"] = json!({
            "rules": [{"rule": "us-gaap/alias/revenue@1", "formula": "As filed", "reason": "None."}],
            "facts": {"element": ["Revenues"], "value": [1_000], "accession_number": ["A"]},
            "values": [{
                "block": "annual", "concept": "Revenue", "period_end": "2025-12-27",
                "rules": ["us-gaap/alias/revenue@1"], "add": [0], "subtract": [], "left_out": [],
            }],
        });
        let mut report = BenchmarkReport {
            figures: vec![result_of(Answer::Filed(1_000.0), None)],
            release: None,
        };

        let expected_result = Some(FigureSource {
            rules: vec![rule("us-gaap/alias/revenue@1")],
            added: vec![FiledFact {
                element: "Revenues".to_owned(),
                value: 1_000.0,
                accession: "A".to_owned(),
            }],
            subtracted: vec![],
            left_out: vec![],
        });

        report.add_company(1, &company);
        let result = report.figures()[0].source.clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_figure_and_the_source_of_the_quarter_when_the_year_ends_on_the_same_day() {
        let source = |block: &str, fact: u32| {
            json!({
                "block": block, "concept": "Revenue", "period_end": "2025-12-31",
                "rules": [], "add": [fact], "subtract": [], "left_out": [],
            })
        };
        let company = json!({
            "financials": {
                "annual": {"period_ends": ["2025-12-31"], "lines": {"Revenue": [1_000]}},
                "quarterly": {"period_ends": ["2025-12-31"], "lines": {"Revenue": [300]}},
            },
            "provenance": {
                "rules": [],
                "facts": {
                    "element": ["Revenues", "Revenues"],
                    "value": [1_000, 300],
                    "accession_number": ["A", "B"],
                },
                "values": [source("annual", 0), source("quarterly", 1)],
            },
        });
        let mut figure = result_of(Answer::Filed(300.0), None);
        figure.entry.period_kind = PeriodKind::Quarterly;
        let mut report = BenchmarkReport {
            figures: vec![figure.clone()],
            release: None,
        };

        let expected_result = FigureResult {
            our_value: Some(300.0),
            source: Some(FigureSource {
                rules: vec![],
                added: vec![FiledFact {
                    element: "Revenues".to_owned(),
                    value: 300.0,
                    accession: "B".to_owned(),
                }],
                subtracted: vec![],
                left_out: vec![],
            }),
            ..figure
        };

        report.add_company(1, &company);
        let result = report.figures()[0].clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_a_row_with_the_source_and_a_row_with_blank_cells_when_one_figure_is_missing() {
        let fact = |element: &str, value| FiledFact {
            element: element.to_owned(),
            value,
            accession: "A".to_owned(),
        };
        let mut wrong = result_of(Answer::Filed(1_000.0), Some(900.0));
        wrong.source = Some(FigureSource {
            rules: vec![rule("us-gaap/total/revenue@1")],
            added: vec![fact("Sales", 700.0), fact("Rent", 250.0)],
            subtracted: vec![fact("Discounts", 50.0)],
            left_out: vec![(fact("Taxes", 100.0), "excise_tax".to_owned())],
        });
        let report = BenchmarkReport {
            figures: vec![wrong, result_of(Answer::Open, None)],
            release: None,
        };

        let expected_result = "ticker,cik,figure,outcome,answer,filed_value,our_value,period,period_kind,accession,part,rules,added,subtracted,left_out_facts\n\
             TEST,1,Revenue,wrong,filed,1000,900,2025-12-31,annual,0000000001-26-000001,Years,us-gaap/total/revenue@1,\
             Sales 700 (A); Rent 250 (A),Discounts 50 (A),Taxes 100 (A): excise_tax\n\
             TEST,1,Revenue,missing,open,,,2025-12-31,annual,0000000001-26-000001,Years,,,,\n";

        let mut csv = Vec::new();
        report
            .write_csv(&mut csv)
            .expect("Given a vector, the write should always succeed");
        let result = String::from_utf8_lossy(&csv);

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_benchmark_report() {
        implements_auto_traits::<BenchmarkReport>();
    }

    #[test]
    const fn should_implement_auto_traits_for_figure_result() {
        implements_auto_traits::<FigureResult>();
    }

    #[test]
    const fn should_implement_auto_traits_for_outcome() {
        implements_auto_traits::<Outcome>();
    }

    #[test]
    const fn should_implement_auto_traits_for_scores() {
        implements_auto_traits::<Scores>();
    }
}
