//! # Benchmark Report
//!
//! Provides the [`BenchmarkReport`], which holds our figure next to each entry of the answer key,
//! and its [`Scores`].

use std::fmt::{self, Display, Formatter};

use jiff::civil::Date;
use serde_json::Value;

use super::answer_key::is_same_year_end;
use super::{Answer, AnswerKey, KeyEntry};
use crate::values::numbers_by_date;

/// The result of each figure of the answer key in one release.
#[derive(Debug, Clone, PartialEq)]
pub struct BenchmarkReport {
    figures: Vec<FigureResult>,
}

/// An entry of the answer key with our figure.
#[derive(Debug, Clone, PartialEq)]
pub struct FigureResult {
    /// The entry of the answer key.
    pub entry: KeyEntry,
    /// The yearly figure of the company file, or `None` if the file shows none.
    pub our_value: Option<f64>,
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
                our_value: None,
            })
            .collect();
        Self { figures }
    }

    /// Takes our figures of the company from its company file. A company that the key does not
    /// cover changes nothing.
    pub fn add_company(&mut self, cik: u64, body: &Value) {
        for figure in self
            .figures
            .iter_mut()
            .filter(|figure| figure.entry.cik == cik)
        {
            figure.our_value = annual_figure(body, &figure.entry.figure, figure.entry.period);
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

/// Returns the yearly figure of the fiscal year that ends closest to `period`, or `None` if no year
/// matches it or the year has no figure.
fn annual_figure(body: &Value, figure: &str, period: Date) -> Option<f64> {
    let annual = &body["financials"]["annual"];
    numbers_by_date(&annual["period_ends"], &annual["lines"][figure])
        .filter_map(|(end, number)| {
            let end = end.parse::<Date>().ok()?;
            is_same_year_end(end, period).then(|| ((end - period).get_days().abs(), number))
        })
        .min_by_key(|(days_apart, _)| *days_apart)
        .and_then(|(_, number)| number)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    /// Returns a made-up company file. The answer key of the benchmark is not public.
    fn company() -> Value {
        json!({"financials": {"annual": {
            "period_ends": ["2024-12-28", "2025-12-27"],
            "lines": {"Revenue": [900, 1_000], "Assets": [5_000, null]},
        }}})
    }

    fn result_of(answer: Answer, our_value: Option<f64>) -> FigureResult {
        FigureResult {
            entry: KeyEntry {
                ticker: "TEST".to_owned(),
                cik: 1,
                accession: "0000000001-26-000001".to_owned(),
                period: date(2025, 12, 31),
                figure: "Revenue".to_owned(),
                answer,
            },
            our_value,
        }
    }

    #[test]
    fn should_find_the_year_when_its_end_differs_by_seven_days() {
        let period = date(2026, 1, 3);

        let expected_result = Some(1_000.0);

        let result = annual_figure(&company(), "Revenue", period);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_no_year_when_its_end_differs_by_eight_days() {
        let period = date(2026, 1, 4);

        let expected_result = None;

        let result = annual_figure(&company(), "Revenue", period);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_no_figure_when_the_year_has_none() {
        let period = date(2025, 12, 31);

        let expected_result = None;

        let result = annual_figure(&company(), "Assets", period);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_closest_year_when_two_years_end_within_seven_days() {
        let company = json!({"financials": {"annual": {
            "period_ends": ["2025-12-27", "2025-12-31"],
            "lines": {"Revenue": [900, 1_000]},
        }}});
        let period = date(2025, 12, 31);

        let expected_result = Some(1_000.0);

        let result = annual_figure(&company, "Revenue", period);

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
