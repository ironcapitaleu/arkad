//! # Get Segments
//!
//! Provides [`get_segments`], which returns the revenue and the operating income of the segments of
//! one company.

use std::cmp::Reverse;

use jiff::civil::Date;
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use super::ToolError;
use super::answer_header::{
    AnswerHeader, EMPTY_FIGURE_NOTE, OLD_YEAR_MONTHS, has_an_empty_figure, latest,
    old_figures_note, period_count,
};
use crate::shared::company_file::{CompanyFile, Figures, Segment, SegmentAxis};

/// The most entries that one answer holds.
pub const MAX_ENTRIES: usize = 40;

/// Says which entries overlap.
const OVERLAP_NOTE: &str = "Never add entries of two axes. \
    Never add an entry with part_of to one without it. \
    Entries of one axis can overlap too, so their sum can differ from the revenue of the company.";

/// Says what an answer without an entry means.
const NO_ENTRY_NOTE: &str =
    "We have no entry for this call. It does not mean that the company reports none.";

/// The input of the tool `get_segments`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
pub struct GetSegmentsInput {
    /// The company: its ticker in capital letters, such as `AAPL`, its full name, such as
    /// `Apple Inc.`, or its CIK, such as `320193`.
    // The input also accepts the name `cik`. A doc comment here shows in the schema of the tool.
    #[serde(alias = "cik")]
    pub company: String,
    /// How many fiscal years to return, counted back from the latest one: 1 to 12. Default 5.
    pub periods: Option<u32>,
    /// The only axis to return. Default: every axis.
    pub axis: Option<SegmentAxis>,
}

/// The answer of the tool `get_segments`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GetSegmentsAnswer {
    /// The company, the currency, and the date of the data.
    #[serde(flatten)]
    pub header: AnswerHeader,
    /// The end of each fiscal year, oldest first.
    pub fiscal_year_ends: Vec<Date>,
    /// The entries with a figure in one of the years.
    pub segments: Vec<SegmentFigures>,
    /// What the reader of the figures must know.
    pub notes: Vec<String>,
}

/// The figures of one segment, product, or region.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SegmentFigures {
    /// How the entry splits the company.
    pub axis: SegmentAxis,
    /// The name of the entry.
    pub name: String,
    /// The name of the business segment that holds the entry, if one does. The figures of the entry
    /// are already in the figures of that segment.
    pub part_of: Option<String>,
    /// The revenue of each fiscal year.
    pub revenue: Figures,
    /// The operating income of each fiscal year.
    pub operating_income: Figures,
}

/// Returns the segments in `file` that `input` asks for, [`MAX_ENTRIES`] at most.
///
/// An entry without a figure in the years of the answer is left out. If more entries remain than the
/// answer holds, the ones with the largest revenue in the latest year stay, and a note gives the
/// number of the others. If the answer has an entry and the latest
/// year is old, the first note says so. The caller checks that the plan of the account holds segments.
///
/// # Errors
///
/// Returns [`ToolError::InvalidPeriods`] if the call asks for a number of years outside 1 to 12.
pub fn get_segments(
    file: &CompanyFile,
    input: &GetSegmentsInput,
    site_url: &str,
) -> Result<GetSegmentsAnswer, ToolError> {
    let years = period_count(input.periods)?;
    let all = &file.segments.segments;
    let mut segments: Vec<_> = all
        .iter()
        .filter(|segment| input.axis.is_none_or(|axis| axis == segment.axis))
        .map(|segment| segment_figures(segment, all, years))
        .filter(has_a_figure)
        .collect();

    let year_ends = &file.segments.fiscal_year_ends;
    let mut notes = Vec::new();
    if segments.is_empty() {
        notes.push(NO_ENTRY_NOTE.to_owned());
    } else {
        notes.extend(old_figures_note(year_ends, OLD_YEAR_MONTHS, file.as_of));
        notes.push(OVERLAP_NOTE.to_owned());
    }
    if let Some(left_out) = segments.len().checked_sub(MAX_ENTRIES).filter(|&n| n > 0) {
        let has_two_axes = segments.iter().any(|entry| entry.axis != segments[0].axis);
        segments.sort_by_key(|segment| Reverse(latest_revenue(segment)));
        segments.truncate(MAX_ENTRIES);
        let advice = if has_two_axes {
            " Ask for one axis to see more of them."
        } else {
            ""
        };
        notes.push(format!(
            "{left_out} entries are left out. Their revenue in the latest year is smaller or has no \
             value.{advice}"
        ));
    }
    let is_empty = |segment: &SegmentFigures| {
        has_an_empty_figure(&segment.revenue) || has_an_empty_figure(&segment.operating_income)
    };
    if segments.iter().any(is_empty) {
        notes.push(EMPTY_FIGURE_NOTE.to_owned());
    }
    Ok(GetSegmentsAnswer {
        header: AnswerHeader::new(file, site_url),
        fiscal_year_ends: latest(year_ends, years).to_vec(),
        segments,
        notes,
    })
}

/// Returns the figures of `segment` for the latest `years`. `all` holds the segments of the file, to
/// find the name of the one that holds it.
fn segment_figures(segment: &Segment, all: &[Segment], years: usize) -> SegmentFigures {
    let part_of = segment.parent_member.as_ref().map(|member| {
        all.iter()
            .find(|parent| parent.axis == SegmentAxis::Business && parent.member == *member)
            .map_or(member, full_name)
            .clone()
    });
    SegmentFigures {
        axis: segment.axis,
        name: full_name(segment).clone(),
        part_of,
        revenue: latest(&segment.revenue, years).to_vec(),
        operating_income: latest(&segment.operating_income, years).to_vec(),
    }
}

fn full_name(segment: &Segment) -> &String {
    segment.full_name.as_ref().unwrap_or(&segment.name)
}

fn has_a_figure(segment: &SegmentFigures) -> bool {
    let mut figures = segment.revenue.iter().chain(&segment.operating_income);
    figures.any(Option::is_some)
}

/// Returns the revenue of the latest year as a whole number, to rank the entries. `None` is smaller
/// than each number.
fn latest_revenue(segment: &SegmentFigures) -> Option<i128> {
    let revenue = segment.revenue.last()?.as_ref()?;
    let text = revenue.as_str();
    text.split('.').next().unwrap_or(text).parse().ok()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use serde_json::{Value, json};

    use super::*;
    use crate::tests::fixtures::fake_company_data_source::sample_company_file;

    /// Returns an entry with a made-up revenue of the years 2024 and 2025.
    fn entry(axis: SegmentAxis, member: &str, revenue: [Option<u32>; 2]) -> Segment {
        Segment {
            axis,
            member: member.to_owned(),
            name: member.to_owned(),
            full_name: None,
            parent_member: None,
            revenue: revenue.map(|value| value.map(Into::into)).to_vec(),
            operating_income: vec![None, None],
        }
    }

    fn input() -> GetSegmentsInput {
        GetSegmentsInput {
            company: "1".to_owned(),
            periods: None,
            axis: None,
        }
    }

    fn call(file: &CompanyFile, input: &GetSegmentsInput) -> Result<GetSegmentsAnswer, ToolError> {
        get_segments(file, input, "https://example.com")
    }

    /// Returns the name and the parent of each entry of the answer.
    fn names(file: &CompanyFile, input: &GetSegmentsInput) -> Result<Value, ToolError> {
        let answer = call(file, input)?;
        let segments = answer.segments.iter();
        Ok(json!(
            segments
                .map(|segment| (&segment.name, &segment.part_of))
                .collect::<Vec<_>>()
        ))
    }

    #[test]
    fn should_return_the_header_the_figures_and_the_notes_for_the_latest_year() {
        let file = sample_company_file();
        let input = GetSegmentsInput {
            periods: Some(1),
            ..input()
        };

        let expected_result = Ok(json!({
            "company": { "cik": "0000000001", "name": "Sample Corp", "tickers": ["SMPL"] },
            "currency": "USD",
            "data_date": "2026-12-27",
            "company_page": "https://example.com/companies/0000000001",
            "fiscal_year_ends": ["2025-12-31"],
            "segments": [{
                "axis": "business", "name": "Tools", "part_of": null,
                "revenue": [70], "operating_income": [9]
            }],
            "notes": ["Never add entries of two axes. Never add an entry with part_of to one without it. Entries of one axis can overlap too, so their sum can differ from the revenue of the company."],
        }));

        let result = call(&file, &input).map(|answer| json!(answer));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_empty_figure_and_explain_it_when_a_year_has_no_value() {
        let file = sample_company_file();
        let input = input();

        let expected_result = Ok((
            json!([null, 9]),
            Some("null means that we have no value. It does not mean 0.".to_owned()),
        ));

        let result = call(&file, &input).map(|answer| {
            let figures = json!(answer.segments[0].operating_income);
            (figures, answer.notes.last().cloned())
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_start_with_the_note_on_old_figures_when_the_latest_year_is_old() {
        let mut file = sample_company_file();
        file.as_of = date(2027, 7, 1);
        let input = input();

        let expected_result = Ok(
            "These figures are old. The latest period ends on 2025-12-31, more than 18 months \
             before the date of the data. We have no newer figures of this kind, so do not present \
             these as current."
                .to_owned(),
        );

        let result = call(&file, &input).map(|answer| answer.notes[0].clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_note_on_old_figures_when_the_answer_has_no_entry() {
        let mut file = sample_company_file();
        file.as_of = date(2027, 7, 1);
        let input = GetSegmentsInput {
            axis: Some(SegmentAxis::Product),
            ..input()
        };

        let expected_result = Ok(vec![
            "We have no entry for this call. It does not mean that the company reports none."
                .to_owned(),
        ]);

        let result = call(&file, &input).map(|answer| answer.notes);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_entry_when_it_has_no_figure_in_the_years() {
        let mut file = sample_company_file();
        let ended = entry(SegmentAxis::Business, "Ended", [Some(5), None]);
        file.segments.segments.push(ended);
        let input = GetSegmentsInput {
            periods: Some(1),
            ..input()
        };

        let expected_result = Ok(json!([["Tools", null]]));

        let result = names(&file, &input);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_one_axis_when_the_call_names_it() {
        let mut file = sample_company_file();
        let region = entry(SegmentAxis::Geographic, "Europe", [None, Some(5)]);
        file.segments.segments.push(region);
        let input = GetSegmentsInput {
            axis: Some(SegmentAxis::Geographic),
            ..input()
        };

        let expected_result = Ok(json!([["Europe", null]]));

        let result = names(&file, &input);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_parent_when_a_business_segment_holds_the_entry() {
        let mut file = sample_company_file();
        let mut part = entry(SegmentAxis::Subsegment, "Drills", [None, Some(5)]);
        part.parent_member = Some("ToolsSegment".to_owned());
        file.segments.segments.push(part);
        let input = input();

        let expected_result = Ok(json!([["Tools", null], ["Drills", "Tools"]]));

        let result = names(&file, &input);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_filed_member_when_the_file_has_no_entry_for_the_parent() {
        let mut file = sample_company_file();
        let mut part = entry(SegmentAxis::Subsegment, "Drills", [None, Some(5)]);
        part.parent_member = Some("GoneSegment".to_owned());
        file.segments.segments = vec![part];
        let input = input();

        let expected_result = Ok(json!([["Drills", "GoneSegment"]]));

        let result = names(&file, &input);

        assert_eq!(result, expected_result);
    }

    /// Returns the sample company with 42 products. The last one has the largest revenue, and the
    /// first one has none in the latest year.
    fn file_with_42_products() -> CompanyFile {
        let mut file = sample_company_file();
        let first = entry(SegmentAxis::Product, "0", [Some(1), None]);
        let others = (1..42).map(|n| entry(SegmentAxis::Product, &n.to_string(), [None, Some(n)]));
        file.segments.segments = std::iter::once(first).chain(others).collect();
        file
    }

    #[test]
    fn should_keep_the_largest_entries_when_more_remain_than_the_answer_holds() {
        let file = file_with_42_products();
        let input = input();

        let expected_result = Ok((40, "41".to_owned(), "2".to_owned()));

        let result = call(&file, &input).map(|answer| {
            let names: Vec<_> = answer
                .segments
                .into_iter()
                .map(|entry| entry.name)
                .collect();
            (names.len(), names[0].clone(), names[39].clone())
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_suggest_an_axis_when_the_answer_leaves_out_entries_of_two_axes() {
        let mut file = file_with_42_products();
        let region = entry(SegmentAxis::Geographic, "Europe", [None, Some(50)]);
        file.segments.segments.push(region);
        let input = input();

        let expected_result = Ok(
            "3 entries are left out. Their revenue in the latest year is smaller or has no value. \
             Ask for one axis to see more of them."
                .to_owned(),
        );

        let result = call(&file, &input).map(|answer| answer.notes[1].clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_suggest_no_axis_when_the_entries_have_one_axis() {
        let file = file_with_42_products();
        let input = input();

        let expected_result = Ok(
            "2 entries are left out. Their revenue in the latest year is smaller or has no value."
                .to_owned(),
        );

        let result = call(&file, &input).map(|answer| answer.notes[1].clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_suggest_no_axis_when_the_call_names_one() {
        let mut file = file_with_42_products();
        let region = entry(SegmentAxis::Geographic, "Europe", [None, Some(50)]);
        file.segments.segments.push(region);
        let input = GetSegmentsInput {
            axis: Some(SegmentAxis::Product),
            ..input()
        };

        let expected_result = Ok(
            "2 entries are left out. Their revenue in the latest year is smaller or has no value."
                .to_owned(),
        );

        let result = call(&file, &input).map(|answer| answer.notes[1].clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_explain_the_empty_answer_when_the_file_has_no_entry_for_the_call() {
        let file = sample_company_file();
        let input = GetSegmentsInput {
            axis: Some(SegmentAxis::Product),
            ..input()
        };

        let expected_result = Ok(json!([
            [],
            ["We have no entry for this call. It does not mean that the company reports none."]
        ]));

        let result = call(&file, &input).map(|answer| json!([answer.segments, answer.notes]));

        assert_eq!(result, expected_result);
    }
}
