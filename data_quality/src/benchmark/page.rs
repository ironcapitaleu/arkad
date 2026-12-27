//! # Page
//!
//! Provides [`BenchmarkReport::write_html`], which shows a run of the benchmark to a person.

use std::io::{self, Write};

use serde_json::{Value, json};

use super::{BenchmarkReport, FigureResult, FigureSource, FiledFact};

/// The page with `{{DATA}}` in the place of the figures. Its script draws the tables.
const TEMPLATE: &str = include_str!("page.html");

impl BenchmarkReport {
    /// Writes one HTML page with the scores, the figures that fail, and the source of each figure. The page loads
    /// nothing from the network.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if `writer` cannot take the text.
    pub fn write_html(&self, mut writer: impl Write) -> io::Result<()> {
        let rows: Vec<_> = self.figures().iter().map(row).collect();
        let data = json!({"release": self.release, "rows": rows});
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
        "ticker": entry.ticker,
        "company": company.as_ref().unwrap_or(&entry.ticker),
        "figure": entry.figure,
        "period": entry.period,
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

    /// Returns the data of the page for one made-up figure with `note`.
    fn data_of(note: &str) -> String {
        let key = AnswerKey::from_csv(&format!(
            "ticker,cik,accession,period,figure,answer,filed_value,note\n\
             TEST,1,0000000001-26-000001,2025-12-31,Revenue,filed,1000,{note}\n"
        ))
        .expect("Given a key with every column, the read should always succeed");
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
        let mut report = BenchmarkReport::new(&key);
        report.add_company(1, &company);
        let mut page = Vec::new();
        report
            .write_html(&mut page)
            .expect("Given a vector, the write should always succeed");
        let page = String::from_utf8_lossy(&page);
        let data = page.lines().find_map(|line| {
            let data = line.strip_prefix("const { release, rows } = ")?;
            data.strip_suffix(';').map(str::to_owned)
        });
        data.expect("Given the template, one line should always hold the data")
    }

    #[test]
    fn should_hold_the_release_and_the_source_for_each_figure() {
        let note = "Check";

        let expected_result = json!({"release": "2026-01-31", "rows": [{
            "ticker": "TEST",
            "company": "Test Inc.",
            "figure": "Revenue",
            "period": "2025-12-31",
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

        let result: Value = serde_json::from_str(&data_of(note))
            .expect("Given data that serde_json wrote, the read should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_no_tag_of_a_note_when_the_note_ends_the_script() {
        let note = "</script><b>";

        let expected_result = false;

        let result = data_of(note).contains('<');

        assert_eq!(result, expected_result);
    }
}
