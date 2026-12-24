//! # Statement Layouts
//!
//! Provides [`layouts_row`], the file `layouts.json`: the rows of each statement for each
//! industry template.
//!
//! The rows come from [`statement_layout`] of the crate `xbrl`, so gold holds no second list of
//! lines. Gold adds the label of each row. The file holds no data of a company, so every release of
//! one build of the binary holds the same bytes.
//!
//! ## Modules
//!
//! - [`labels`]: The label of each row.

use serde_json::{Map, Value, json};
use xbrl::core::elements::Weight;
use xbrl::core::statement::StatementKind;
use xbrl::core::statement::layout::{LayoutLine, LayoutRow, Term, statement_layout};
use xbrl::core::template::Template;

use crate::contract::FileKind;
use crate::export::constants::LAYOUTS_PATH;
use crate::file_source::FileRow;
use labels::{concept_label, other_label};

pub mod labels;

/// The schema version of `layouts.json`.
pub const LAYOUTS_SCHEMA_VERSION: i64 = 1;

/// The statements of a layout, each with its key in the file.
const STATEMENTS: [(&str, StatementKind); 3] = [
    ("income_statement", StatementKind::IncomeStatement),
    ("balance_sheet", StatementKind::BalanceSheet),
    ("cash_flow", StatementKind::CashFlow),
];

/// Returns `layouts.json` in the form of a row of the files table, so the export checks it like
/// every other file.
///
/// # Panics
///
/// Panics if a row of a layout has no label, or if `xbrl` gives a kind of line or a weight that the
/// file cannot hold. A unit test builds every layout, so it fails before a release does.
#[must_use]
pub fn layouts_row() -> FileRow {
    FileRow {
        path: LAYOUTS_PATH.to_owned(),
        cik: None,
        kind: FileKind::Layouts.to_string(),
        schema_version: Some(LAYOUTS_SCHEMA_VERSION),
        body: layouts().to_string(),
    }
}

/// Returns the body of `layouts.json`.
fn layouts() -> Value {
    let layouts: Map<String, Value> = Template::ALL
        .iter()
        .map(|template| (template.as_str().to_owned(), layout(*template)))
        .collect();
    json!({ "schema_version": LAYOUTS_SCHEMA_VERSION, "layouts": layouts })
}

/// Returns the rows of the three statements of the template.
fn layout(template: Template) -> Value {
    STATEMENTS
        .iter()
        .map(|(key, kind)| {
            let rows: Vec<Value> = statement_layout(*kind, template)
                .iter()
                .map(|layout_row| row(layout_row, template))
                .collect();
            ((*key).to_owned(), Value::from(rows))
        })
        .collect::<Map<String, Value>>()
        .into()
}

/// Returns one row of a statement.
fn row(row: &LayoutRow, template: Template) -> Value {
    let depth = row.depth();
    let weight = factor(row.weight());
    match row.line() {
        LayoutLine::Standard(concept) => json!({
            "kind": "concept",
            "concept": concept.name(),
            "label": concept_label(*concept, template)
                .expect("Given a unit test that builds every layout, each concept should have a label"),
            "depth": depth,
            "weight": weight,
        }),
        LayoutLine::Other { parent, terms } => json!({
            "kind": "other",
            "concept": parent.name(),
            "label": other_label(*parent)
                .expect("Given a unit test that builds every layout, each other line should have a label"),
            "depth": depth,
            "weight": weight,
            "terms": terms.iter().map(term).collect::<Vec<Value>>(),
        }),
        line => unreachable!("The file has no row for the line {line:?}"),
    }
}

/// Returns one member that an other line subtracts, with the terms that stand for it.
fn term(term: &Term) -> Value {
    json!({
        "concept": term.concept().name(),
        "weight": factor(term.weight()),
        "start": term.is_start(),
        "children": term.children().iter().map(self::term).collect::<Vec<Value>>(),
    })
}

/// Returns the weight as the number that a reader multiplies a value by.
fn factor(weight: Weight) -> i64 {
    match weight {
        Weight::Plus => 1,
        Weight::Minus => -1,
        weight => unreachable!("The file has no number for the weight {weight:?}"),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn labels(body: &Value, template: &str, statement: &str) -> Vec<String> {
        body["layouts"][template][statement]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| row["label"].as_str())
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn should_equal_the_fixture_for_the_layouts_of_every_template() {
        let fixture = include_str!("../../fixtures/layouts.json");

        let expected_result: Value = serde_json::from_str(fixture)
            .expect("Given a fixture that the example `layouts` wrote, it should always be JSON");

        let result = layouts();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_start_with_the_interest_income_for_the_income_statement_of_a_bank() {
        let body = layouts();

        let expected_result = vec![
            "Interest income",
            "Interest expense",
            "Net interest income",
            "Noninterest income",
            "Net revenue",
            "Provision for credit losses",
            "Noninterest expense",
            "Salaries and benefits",
            "Occupancy",
            "Other noninterest expense",
            "Income before tax",
            "Income tax",
            "Other items after tax",
            "Net income",
            "Attributable to the parent",
            "Attributable to noncontrolling interests",
            "Other comprehensive income",
            "Comprehensive income",
        ];

        let result = labels(&body, "bank", "income_statement");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_five_templates_for_the_file() {
        let body = layouts();

        let expected_result = vec![
            "bank",
            "broker_dealer",
            "industrial",
            "insurer",
            "real_estate",
        ];

        let result: Vec<&str> = body["layouts"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(template, _)| template.as_str())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_the_start_for_the_other_line_of_operating_cash_flow() {
        let body = layouts();

        let expected_result = json!([
            {"concept": "NetIncome", "weight": 1, "start": true, "children": []},
            {"concept": "DepreciationAmortization", "weight": 1, "start": false, "children": []},
            {"concept": "ShareBasedCompensation", "weight": 1, "start": false, "children": []},
        ]);

        let rows = body["layouts"]["industrial"]["cash_flow"].as_array();
        let result = rows
            .into_iter()
            .flatten()
            .find(|row| row["kind"] == "other" && row["concept"] == "OperatingCashFlow")
            .map(|row| row["terms"].clone())
            .unwrap_or_default();

        assert_eq!(result, expected_result);
    }
}
