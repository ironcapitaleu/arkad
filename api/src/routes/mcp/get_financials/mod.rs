//! # Get Financials
//!
//! Provides [`get_financials`], which returns lines of the statements and metrics of one company.

use std::collections::BTreeSet;

use jiff::civil::Date;
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use super::ToolError;
use super::answer_header::{
    AnswerHeader, EMPTY_FIGURE_NOTE, OLD_QUARTER_MONTHS, OLD_YEAR_MONTHS, has_an_empty_figure,
    latest, old_figures_note, period_count,
};
use crate::shared::company_file::{CompanyFile, Figures, Financials, StatementTable};
use crate::shared::depth::Depth;

/// The most lines that one call can ask for.
pub const MAX_LINES: usize = 15;

/// The lines and metrics of an answer if the call names none.
pub const MAIN_LINES: [&str; 10] = [
    "Revenue",
    "GrossProfit",
    "OperatingIncome",
    "NetIncome",
    "EarningsPerShareDiluted",
    "OperatingCashFlow",
    "CapitalExpenditures",
    "free_cash_flow",
    "Assets",
    "Equity",
];

/// The lines whose figures are amounts per share. Every other line holds amounts.
const PER_SHARE_LINES: [&str; 2] = ["EarningsPerShareBasic", "EarningsPerShareDiluted"];

/// The metrics whose figures are amounts. Every other metric is a ratio.
const AMOUNT_METRICS: [&str; 3] = [
    "cash_and_investments",
    "free_cash_flow",
    "shareholder_returns",
];

const QUARTERS_PER_YEAR: usize = 4;

/// The input of the tool `get_financials`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
pub struct GetFinancialsInput {
    /// One company: its ticker in capital letters, such as `AAPL`, its full name, such as
    /// `Apple Inc.`, or its CIK, such as `320193`. Leave it out if you give `companies`.
    // The input also accepts the name `cik`. A doc comment here shows in the schema of the tool.
    #[serde(alias = "cik")]
    pub company: Option<String>,
    /// 1 to 10 companies, each one written as in `company`. Use this in place of `company` for two
    /// or more companies. Companies times lines times periods can be 600 at most.
    pub companies: Option<Vec<String>>,
    /// Fiscal years or fiscal quarters. Default `annual`.
    #[serde(default)]
    pub period: PeriodKind,
    /// How many periods to return, counted back from the latest one: 1 to 12. Default 5.
    pub periods: Option<u32>,
    /// The names of 1 to 15 lines or metrics, such as `Revenue` or `gross_margin`. Default: the main
    /// lines. A wrong name gives an error with every name that this company has
    /// for the kind of period.
    pub lines: Option<Vec<String>>,
}

/// The length of the periods of an answer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PeriodKind {
    /// One figure per fiscal year.
    #[default]
    Annual,
    /// One figure per fiscal quarter.
    Quarterly,
}

/// The answer of the tool `get_financials`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GetFinancialsAnswer {
    /// The company, the currency, and the date of the data.
    #[serde(flatten)]
    pub header: AnswerHeader,
    /// The length of each period.
    pub period: PeriodKind,
    /// The end of each period, oldest first.
    pub period_ends: Vec<Date>,
    /// The lines and metrics, in the order of the call.
    pub lines: Vec<LineFigures>,
    /// What the reader of the figures must know.
    pub notes: Vec<String>,
}

/// The figures of one line or metric.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LineFigures {
    /// The name of the line or the metric.
    pub name: String,
    /// The unit of each figure: the currency, the currency per share, or `ratio`.
    pub unit: String,
    /// The figure of each period.
    pub values: Figures,
    /// `true` for each period whose figure comes from other filed figures. The key is absent if no
    /// figure does, and for each metric.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub derived: Option<Vec<bool>>,
}

/// Returns the lines and metrics in `file` that `input` asks for.
///
/// `depth` can give fewer periods than the call asks for. A note then names the limit. If the
/// latest period is old, the first note says so.
///
/// # Errors
///
/// Returns:
/// - [`ToolError::InvalidPeriods`] if the call asks for a number of periods outside 1 to 12.
/// - [`ToolError::MissingFinancials`] if the company has no figures for any period.
/// - [`ToolError::MissingPeriods`] if the company has figures only for the other kind of period.
/// - [`ToolError::InvalidLineCount`] if the call names no line, or more than [`MAX_LINES`].
/// - [`ToolError::UnknownLine`] if the company has no line and no metric of a name.
pub fn get_financials(
    file: &CompanyFile,
    input: &GetFinancialsInput,
    depth: Depth,
    site_url: &str,
) -> Result<GetFinancialsAnswer, ToolError> {
    let Financials { annual, quarterly } = &file.financials;
    let (table, other, old_months) = match input.period {
        PeriodKind::Annual => (annual, quarterly, OLD_YEAR_MONTHS),
        PeriodKind::Quarterly => (quarterly, annual, OLD_QUARTER_MONTHS),
    };
    let asked = period_count(input.periods)?.min(table.period_ends.len());
    if asked == 0 {
        return Err(if other.period_ends.is_empty() {
            ToolError::MissingFinancials
        } else {
            ToolError::MissingPeriods
        });
    }
    let old_note = old_figures_note(&table.period_ends, old_months, file.as_of);
    let mut notes: Vec<_> = old_note.into_iter().collect();
    let periods = match depth {
        Depth::Full => asked,
        Depth::Recent { fiscal_years } => {
            let years = usize::from(fiscal_years.get());
            let limit = match input.period {
                PeriodKind::Annual => years,
                PeriodKind::Quarterly => years.saturating_mul(QUARTERS_PER_YEAR),
            };
            if limit < asked {
                notes.push(format!(
                    "The plan of the account holds the latest periods only, {limit} at most."
                ));
            }
            asked.min(limit)
        }
    };

    let currency = &file.company.currency;
    line_count(input)?;
    let lines: Vec<_> = line_names(table, input.lines.as_deref())?
        .into_iter()
        .map(|name| line_figures(table, name, currency, periods))
        .collect();
    if lines.iter().any(|line| has_an_empty_figure(&line.values)) {
        notes.push(EMPTY_FIGURE_NOTE.to_owned());
    }
    Ok(GetFinancialsAnswer {
        header: AnswerHeader::new(file, site_url),
        period: input.period,
        period_ends: latest(&table.period_ends, periods).to_vec(),
        lines,
        notes,
    })
}

/// Returns how many lines the call asks for.
///
/// # Errors
///
/// Returns [`ToolError::InvalidLineCount`] if the call names no line, or more than [`MAX_LINES`].
pub fn line_count(input: &GetFinancialsInput) -> Result<usize, ToolError> {
    match input.lines.as_ref().map_or(MAIN_LINES.len(), Vec::len) {
        count @ 1..=MAX_LINES => Ok(count),
        _ => Err(ToolError::InvalidLineCount),
    }
}

/// Returns the names of the call without repeats, or [`MAIN_LINES`] if the call names none.
fn line_names<'a>(
    table: &StatementTable,
    names: Option<&'a [String]>,
) -> Result<Vec<&'a str>, ToolError> {
    let Some(names) = names else {
        return Ok(MAIN_LINES.to_vec());
    };
    let mut seen = BTreeSet::new();
    let mut unique = Vec::new();
    for name in names {
        if !table.lines.contains_key(name) && !table.metrics.contains_key(name) {
            let known = table.lines.keys().chain(table.metrics.keys()).cloned();
            return Err(ToolError::UnknownLine {
                name: name.clone(),
                known: known.collect::<Vec<_>>().join(", "),
            });
        }
        if seen.insert(name) {
            unique.push(name.as_str());
        }
    }
    Ok(unique)
}

/// Returns the latest figures of the line or metric `name`. Each one is empty if `table` has neither.
fn line_figures(table: &StatementTable, name: &str, currency: &str, periods: usize) -> LineFigures {
    let figures = table.lines.get(name).or_else(|| table.metrics.get(name));
    let derived = table.derived.get(name).map(|flags| latest(flags, periods));
    LineFigures {
        name: name.to_owned(),
        unit: unit(table, name, currency),
        values: figures.map_or_else(
            || vec![None; periods],
            |figures| latest(figures, periods).to_vec(),
        ),
        derived: derived
            .filter(|flags| flags.contains(&true))
            .map(<[bool]>::to_vec),
    }
}

fn unit(table: &StatementTable, name: &str, currency: &str) -> String {
    if PER_SHARE_LINES.contains(&name) {
        format!("{currency}/shares")
    } else if table.metrics.contains_key(name) && !AMOUNT_METRICS.contains(&name) {
        "ratio".to_owned()
    } else {
        currency.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;
    use crate::tests::fixtures::fake_company_data_source::sample_company_file;

    fn input(lines: &[&str]) -> GetFinancialsInput {
        GetFinancialsInput {
            company: Some("1".to_owned()),
            companies: None,
            period: PeriodKind::Annual,
            periods: None,
            lines: Some(lines.iter().map(|&line| line.to_owned()).collect()),
        }
    }

    fn call(input: &GetFinancialsInput, depth: Depth) -> Result<GetFinancialsAnswer, ToolError> {
        get_financials(&sample_company_file(), input, depth, "https://example.com")
    }

    /// The depth of a plan with the latest fiscal year only.
    const ONE_YEAR: Depth = Depth::Recent {
        fiscal_years: NonZeroU16::MIN,
    };

    #[test]
    fn should_return_the_header_and_the_figures_for_a_line_and_a_metric() {
        let input = input(&["Revenue", "gross_margin"]);

        let expected_result = Ok(json!({
            "company": { "cik": "0000000001", "name": "Sample Corp", "tickers": ["SMPL"] },
            "currency": "USD",
            "data_date": "2026-12-27",
            "company_page": "https://example.com/companies/0000000001",
            "period": "annual",
            "period_ends": ["2024-12-31", "2025-12-31"],
            "lines": [
                { "name": "Revenue", "unit": "USD", "values": [100, 120] },
                { "name": "gross_margin", "unit": "ratio", "values": [0.25, 0.5] }
            ],
            "notes": [],
        }));

        let result = call(&input, Depth::Full).map(|answer| json!(answer));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_empty_figure_and_explain_it_when_a_year_has_no_value() {
        let input = input(&["Goodwill"]);

        let expected_result = Ok(json!([
            [null, 7],
            ["null means that we have no value. It does not mean 0."]
        ]));

        let result =
            call(&input, Depth::Full).map(|answer| json!([answer.lines[0].values, answer.notes]));

        assert_eq!(result, expected_result);
    }

    /// Returns the sample company with data of 2027-07-01. Its latest year ends on 2025-12-31, and
    /// its latest quarter on 2026-09-30.
    fn file_with_old_figures() -> CompanyFile {
        let mut file = sample_company_file();
        file.as_of = date(2027, 7, 1);
        file
    }

    #[test]
    fn should_start_with_the_note_on_old_figures_when_the_latest_year_is_old() {
        let file = file_with_old_figures();
        let input = GetFinancialsInput {
            period: PeriodKind::Annual,
            ..input(&["Revenue", "Goodwill"])
        };

        let expected_result = Ok(vec![
            "These figures are old. The latest period ends on 2025-12-31, more than 18 months \
             before the date of the data. We have no newer figures of this kind, so do not present \
             these as current."
                .to_owned(),
            "null means that we have no value. It does not mean 0.".to_owned(),
        ]);

        let result = get_financials(&file, &input, Depth::Full, "https://example.com")
            .map(|answer| answer.notes);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_start_with_the_note_on_old_figures_when_the_latest_quarter_is_old() {
        let file = file_with_old_figures();
        let input = GetFinancialsInput {
            period: PeriodKind::Quarterly,
            ..input(&["Revenue", "gross_margin"])
        };

        let expected_result = Ok(vec![
            "These figures are old. The latest period ends on 2026-09-30, more than 9 months \
             before the date of the data. We have no newer figures of this kind, so do not present \
             these as current."
                .to_owned(),
            "null means that we have no value. It does not mean 0.".to_owned(),
        ]);

        let result = get_financials(&file, &input, Depth::Full, "https://example.com")
            .map(|answer| answer.notes);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_the_derived_figure_when_the_call_asks_for_quarters() {
        let input = GetFinancialsInput {
            period: PeriodKind::Quarterly,
            ..input(&["Revenue"])
        };

        let expected_result = Ok(json!([
            { "name": "Revenue", "unit": "USD", "values": [31], "derived": [true] }
        ]));

        let result = call(&input, Depth::Full).map(|answer| json!(answer.lines));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_mark_when_only_an_older_quarter_is_derived() {
        let mut file = sample_company_file();
        let quarterly = &mut file.financials.quarterly;
        quarterly.period_ends = vec![quarterly.period_ends[0]; 2];
        quarterly.lines = [("Revenue".to_owned(), vec![Some(1.into()); 2])].into();
        quarterly.derived = [("Revenue".to_owned(), vec![true, false])].into();
        let input = GetFinancialsInput {
            period: PeriodKind::Quarterly,
            periods: Some(1),
            ..input(&["Revenue"])
        };

        let expected_result = Ok(None);

        let result = get_financials(&file, &input, Depth::Full, "https://example.com")
            .map(|answer| answer.lines[0].derived.clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_currency_as_unit_when_the_metric_is_an_amount() {
        let mut file = sample_company_file();
        let figures = vec![Some(1.into()), Some(2.into())];
        file.financials.annual.metrics = [
            ("cash_and_investments".to_owned(), figures.clone()),
            ("free_cash_flow".to_owned(), figures.clone()),
            ("shareholder_returns".to_owned(), figures),
        ]
        .into();
        let input = input(&[
            "cash_and_investments",
            "free_cash_flow",
            "shareholder_returns",
        ]);

        let expected_result = Ok(json!(["USD", "USD", "USD"]));

        let result =
            get_financials(&file, &input, Depth::Full, "https://example.com").map(|answer| {
                json!([
                    answer.lines[0].unit,
                    answer.lines[1].unit,
                    answer.lines[2].unit
                ])
            });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ask_for_the_other_kind_of_period_when_the_company_has_no_fiscal_year() {
        let mut file = sample_company_file();
        let annual = &mut file.financials.annual;
        annual.period_ends.clear();
        annual.lines.clear();
        annual.metrics.clear();
        let input = input(&["Revenue"]);

        let expected_result = Err(ToolError::MissingPeriods);

        let result = get_financials(&file, &input, Depth::Full, "https://example.com");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ask_for_the_other_kind_of_period_when_the_company_has_no_fiscal_quarter() {
        let mut file = sample_company_file();
        file.financials.quarterly.period_ends.clear();
        let input = GetFinancialsInput {
            period: PeriodKind::Quarterly,
            ..input(&["Revenue"])
        };

        let expected_result = Err(ToolError::MissingPeriods);

        let result = get_financials(&file, &input, Depth::Full, "https://example.com");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_other_kind_of_period_when_the_company_has_no_figures() {
        let mut file = sample_company_file();
        file.financials.annual.period_ends.clear();
        file.financials.quarterly.period_ends.clear();
        let input = input(&["Revenue"]);

        let expected_result = Err(ToolError::MissingFinancials);

        let result = get_financials(&file, &input, Depth::Full, "https://example.com");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_ten_main_lines_when_the_call_names_no_line() {
        let input = GetFinancialsInput {
            lines: None,
            ..input(&[])
        };

        let expected_result = Ok(10);

        let result = call(&input, Depth::Full).map(|answer| answer.lines.len());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_main_line_empty_when_the_company_does_not_have_it() {
        let input = GetFinancialsInput {
            lines: None,
            ..input(&[])
        };

        let expected_result = Ok(json!({
            "name": "EarningsPerShareDiluted", "unit": "USD/shares", "values": [null, null]
        }));

        let result = call(&input, Depth::Full).map(|answer| json!(answer.lines[4]));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_limit_when_the_plan_holds_fewer_years() {
        let input = input(&["Revenue"]);

        let expected_result = Ok(json!([
            ["2025-12-31"],
            [120],
            ["The plan of the account holds the latest periods only, 1 at most."]
        ]));

        let result = call(&input, ONE_YEAR)
            .map(|answer| json!([answer.period_ends, answer.lines[0].values, answer.notes]));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_four_quarters_when_the_plan_holds_one_year() {
        let mut file = sample_company_file();
        let quarterly = &mut file.financials.quarterly;
        quarterly.period_ends = vec![quarterly.period_ends[0]; 6];
        quarterly.lines = [("Revenue".to_owned(), vec![Some(1.into()); 6])].into();
        quarterly.derived.clear();
        quarterly.metrics.clear();
        let input = GetFinancialsInput {
            period: PeriodKind::Quarterly,
            ..input(&["Revenue"])
        };

        let expected_result = Ok(4);

        let result = get_financials(&file, &input, ONE_YEAR, "https://example.com")
            .map(|answer| answer.period_ends.len());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_line_once_when_the_call_names_it_twice() {
        let input = input(&["Revenue", "Revenue"]);

        let expected_result = Ok(1);

        let result = call(&input, Depth::Full).map(|answer| answer.lines.len());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_every_line_when_the_company_has_no_line_of_the_name() {
        let input = input(&["Sales"]);

        let expected_result = Err(ToolError::UnknownLine {
            name: "Sales".to_owned(),
            known: "Goodwill, Revenue, gross_margin".to_owned(),
        });

        let result = call(&input, Depth::Full);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_call_names_an_empty_list_of_lines() {
        let input = input(&[]);

        let expected_result = Err(ToolError::InvalidLineCount);

        let result = call(&input, Depth::Full);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_call_names_sixteen_lines() {
        let input = input(&["Revenue"; 16]);

        let expected_result = Err(ToolError::InvalidLineCount);

        let result = call(&input, Depth::Full);

        assert_eq!(result, expected_result);
    }
}
