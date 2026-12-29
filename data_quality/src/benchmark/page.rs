//! # Page
//!
//! Provides [`BenchmarkReport::write_html`], which shows a run of the benchmark to a person.

use std::io::{self, Write};

use serde_json::{Value, json};

use super::{BenchmarkReport, FigureResult, FigureSource, FiledFact};

/// The page with `{{DATA}}` in the place of the figures. Its script draws the tables.
const TEMPLATE: &str = include_str!("page.html");

impl BenchmarkReport {
    /// Writes one HTML page with the scores, the goals of the key, the figures that fail, and the source of each figure. The page loads
    /// nothing from the network. `name` is the name of the benchmark in the title, such as `D1`.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if `writer` cannot take the text.
    pub fn write_html(&self, name: &str, mut writer: impl Write) -> io::Result<()> {
        let rows: Vec<_> = self.figures().iter().map(row).collect();
        let data = json!({"name": name, "release": self.release, "rows": rows});
        // A text with `</script>` would end the script, so the page holds no `<` of the data.
        let data = data.to_string().replace('<', "\\u003c");
        writer.write_all(TEMPLATE.replacen("{{DATA}}", &data, 1).as_bytes())
    }
}

/// Returns the values of a figure that the script of the page reads.
fn row(figure: &FigureResult) -> Value {
    let FigureResult {
        entry,
        company,
        our_value,
        source,
    } = figure;
    let (rules, added, subtracted, left_out) = source.as_ref().map_or_else(Default::default, lists);
    json!({
        "part": entry.part,
        "goal": entry.goal,
        "ticker": entry.ticker,
        "company": company.as_ref().unwrap_or(&entry.ticker),
        "figure": entry.figure,
        "period": entry.period,
        "period_kind": entry.period_kind.to_string(),
        "accession": entry.accession,
        "answer": entry.answer.to_string(),
        "filed": entry.answer.filed_value(),
        "ours": our_value,
        "outcome": figure.outcome().to_string(),
        "note": entry.note,
        "rules": rules,
        "added": added,
        "subtracted": subtracted,
        "left_out": left_out,
    })
}

/// Returns the rules and the added, the subtracted, and the left out facts of `source`.
fn lists(source: &FigureSource) -> (Vec<Value>, Vec<Value>, Vec<Value>, Vec<Value>) {
    let fact = |fact: &FiledFact, reason: &str| {
        json!({
            "element": fact.element,
            "value": fact.value,
            "accession": fact.accession,
            "reason": reason,
        })
    };
    let rules = source.rules.iter();
    let left_out = source.left_out.iter();
    (
        rules
            .map(|rule| json!({"id": rule.id, "formula": rule.formula, "reason": rule.reason}))
            .collect(),
        source.added.iter().map(|added| fact(added, "")).collect(),
        source
            .subtracted
            .iter()
            .map(|subtracted| fact(subtracted, ""))
            .collect(),
        left_out
            .map(|(left_out, reason)| fact(left_out, &reason.replace('_', " ")))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::benchmark::AnswerKey;

    /// Returns the report of one made-up figure with `note`, before it reads a company file.
    fn report(note: &str) -> BenchmarkReport {
        let key = AnswerKey::from_csv(&format!(
            "ticker,cik,accession,period,figure,answer,filed_value,note,part,goal\n\
             TEST,1,0000000001-26-000001,2025-12-31,Revenue,filed,1000,{note},Years,99.5\n"
        ))
        .expect("Given a key with every column, the read should always succeed");
        BenchmarkReport::new(&key)
    }

    /// Returns the text of the page from the data on.
    fn page_from_data(page: &[u8]) -> String {
        let page = String::from_utf8_lossy(page);
        let (_, data) = page
            .split_once("const { name: benchmark, release, rows } = ")
            .expect("Given the template, the page should always hold the data");
        data.to_owned()
    }

    /// Returns the data of the page.
    fn data_of(page: &[u8]) -> Value {
        serde_json::Deserializer::from_str(&page_from_data(page))
            .into_iter()
            .next()
            .and_then(Result::ok)
            .expect("Given data that serde_json wrote, the read should always succeed")
    }

    #[test]
    fn should_hold_the_release_and_the_source_for_each_figure() {
        let company = json!({
            "as_of": "2026-01-31",
            "company": {"name": "Test Inc."},
            "financials": {"annual": {
                "period_ends": ["2025-12-31"],
                "lines": {"Revenue": [900]},
            }},
            "provenance": {
                "rules": [{"rule": "us-gaap/alias/revenue@1", "formula": "F", "reason": "R"}],
                "facts": {
                    "element": ["Sales", "Taxes"], "value": [900, 100], "accession_number": ["A", "B"],
                },
                "values": [{
                    "block": "annual", "concept": "Revenue", "period_end": "2025-12-31",
                    "rules": ["us-gaap/alias/revenue@1"], "add": [0], "subtract": [],
                    "left_out": [{"fact": 1, "reason": "excise_tax"}],
                }],
            },
        });
        let mut report = report("Check");
        report.add_company(1, &company);
        let mut page = Vec::new();

        let expected_result = json!({"name": "D1", "release": "2026-01-31", "rows": [{
            "part": "Years",
            "goal": 99.5,
            "ticker": "TEST",
            "company": "Test Inc.",
            "figure": "Revenue",
            "period": "2025-12-31",
            "period_kind": "annual",
            "accession": "0000000001-26-000001",
            "answer": "filed",
            "filed": 1_000.0,
            "ours": 900.0,
            "outcome": "wrong",
            "note": "Check",
            "rules": [{"id": "us-gaap/alias/revenue@1", "formula": "F", "reason": "R"}],
            "added": [{"element": "Sales", "value": 900.0, "accession": "A", "reason": ""}],
            "subtracted": [],
            "left_out": [
                {"element": "Taxes", "value": 100.0, "accession": "B", "reason": "excise tax"},
            ],
        }]});

        report
            .write_html("D1", &mut page)
            .expect("Given a vector, the write should always succeed");
        let result = data_of(&page);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_show_the_ticker_as_the_name_when_there_is_no_company_file() {
        let report = report("");
        let mut page = Vec::new();

        let expected_result = json!({"name": "D1", "release": null, "rows": [{
            "part": "Years",
            "goal": 99.5,
            "ticker": "TEST",
            "company": "TEST",
            "figure": "Revenue",
            "period": "2025-12-31",
            "period_kind": "annual",
            "accession": "0000000001-26-000001",
            "answer": "filed",
            "filed": 1_000.0,
            "ours": null,
            "outcome": "missing",
            "note": "",
            "rules": [],
            "added": [],
            "subtracted": [],
            "left_out": [],
        }]});

        report
            .write_html("D1", &mut page)
            .expect("Given a vector, the write should always succeed");
        let result = data_of(&page);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_escape_the_tags_of_a_note_when_the_note_ends_the_script() {
        let report = report("</script><b>");
        let mut page = Vec::new();

        let expected_result = Some(r"\u003c/script>\u003cb>".to_owned());

        report
            .write_html("D1", &mut page)
            .expect("Given a vector, the write should always succeed");
        let result = page_from_data(&page)
            .split_once(r#""note":""#)
            .and_then(|(_, rest)| Some(rest.split_once('"')?.0.to_owned()));

        assert_eq!(result, expected_result);
    }
}
