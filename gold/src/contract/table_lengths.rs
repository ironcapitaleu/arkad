//! # Table Lengths
//!
//! Provides [`check_table_lengths`], which checks that all arrays of each table of a file have
//! the same length.
//!
//! A file stores a table as an object of arrays: entry `i` of each array belongs to row `i`.
//! JSON Schema cannot compare the lengths of two arrays, so this check does.

use serde_json::Value;

use super::{CheckFailure, FileCheck, FileKind};

/// One table: its name and its arrays. The first array sets the length of the table.
type Table<'a> = (String, Vec<(String, &'a Value)>);

/// Checks that all arrays of each table of the body have the same length.
///
/// The tables of a list file are the arrays of `columns`. The tables of a company file are
/// `financials.annual` and `financials.quarterly` (`period_ends` and every array of `lines`,
/// `derived`, and `metrics`), `shares` (`period_ends`, `shares_outstanding`, `split_factor`, and
/// the `shares_outstanding` of each class), each entry of `share_counts.counts` (`period_ends`,
/// `values`, `filed`, and `period_starts` unless it is null), `segments` (`fiscal_year_ends` and the `revenue` and
/// `operating_income` of each segment), `filings`, and the tables of `provenance`: `facts`,
/// `segments`, `shares`, and each entry of `share_counts`. `layouts.json` holds no table.
///
/// Run it on a body that passed its schema: an absent array counts as empty.
///
/// # Errors
///
/// Returns a [`CheckFailure`] of [`FileCheck::TableLengths`] that names the table and the first
/// array whose length differs from the first array of the table.
pub fn check_table_lengths(kind: FileKind, body: &Value) -> Result<(), CheckFailure> {
    tables(kind, body)
        .iter()
        .try_for_each(|(table, arrays)| check_table(table, arrays))
}

/// Returns the tables of the body of the kind.
fn tables(kind: FileKind, body: &Value) -> Vec<Table<'_>> {
    match kind {
        FileKind::Companies | FileKind::Screener => {
            vec![("columns".to_owned(), columns(&body["columns"], "cik"))]
        }
        FileKind::Company => {
            let mut tables = Vec::new();
            for block in ["annual", "quarterly"] {
                let periods = &body["financials"][block];
                let mut arrays = vec![("period_ends".to_owned(), &periods["period_ends"])];
                for group in ["lines", "derived", "metrics"] {
                    arrays.extend(entries(&periods[group], group));
                }
                tables.push((format!("financials.{block}"), arrays));
            }
            let shares = &body["shares"];
            let mut arrays = vec![("period_ends".to_owned(), &shares["period_ends"])];
            for column in ["shares_outstanding", "split_factor"] {
                arrays.push((column.to_owned(), &shares[column]));
            }
            let classes = shares["classes"].as_array().into_iter().flatten();
            for (index, class) in classes.enumerate() {
                arrays.push((
                    format!("classes.{index}.shares_outstanding"),
                    &class["shares_outstanding"],
                ));
            }
            tables.push(("shares".to_owned(), arrays));
            let counts = body["share_counts"]["counts"].as_array();
            for (index, count) in counts.into_iter().flatten().enumerate() {
                let arrays = ["period_ends", "period_starts", "values", "filed"]
                    .into_iter()
                    .filter(|column| *column != "period_starts" || !count[*column].is_null())
                    .map(|column| (column.to_owned(), &count[column]))
                    .collect();
                tables.push((format!("share_counts.counts.{index}"), arrays));
            }
            let segments = &body["segments"];
            let mut arrays = vec![("fiscal_year_ends".to_owned(), &segments["fiscal_year_ends"])];
            let entries = segments["segments"].as_array().into_iter().flatten();
            for (index, segment) in entries.enumerate() {
                arrays.push((format!("segments.{index}.revenue"), &segment["revenue"]));
                arrays.push((
                    format!("segments.{index}.operating_income"),
                    &segment["operating_income"],
                ));
            }
            tables.push(("segments".to_owned(), arrays));
            tables.push((
                "filings".to_owned(),
                columns(&body["filings"], "accession_number"),
            ));
            tables.push((
                "provenance.facts".to_owned(),
                columns(&body["provenance"]["facts"], "element"),
            ));
            tables.push((
                "provenance.segments".to_owned(),
                columns(&body["provenance"]["segments"], "axis"),
            ));
            tables.push((
                "provenance.shares".to_owned(),
                columns(&body["provenance"]["shares"], "period_end"),
            ));
            let counts = body["provenance"]["share_counts"].as_array();
            for (index, count) in counts.into_iter().flatten().enumerate() {
                let arrays = ["period_ends", "period_starts", "accession_numbers"]
                    .map(|column| (column.to_owned(), &count[column]));
                tables.push((format!("provenance.share_counts.{index}"), arrays.to_vec()));
            }
            tables
        }
        FileKind::Layouts => Vec::new(),
    }
}

/// Returns the arrays of the object, with the array `first` first.
fn columns<'a>(object: &'a Value, first: &str) -> Vec<(String, &'a Value)> {
    let mut arrays = vec![(first.to_owned(), &object[first])];
    arrays.extend(
        object
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(name, _)| name.as_str() != first)
            .map(|(name, value)| (name.clone(), value)),
    );
    arrays
}

/// Returns the entries of the object, each named `<group>.<key>`.
fn entries<'a>(object: &'a Value, group: &str) -> impl Iterator<Item = (String, &'a Value)> {
    object
        .as_object()
        .into_iter()
        .flatten()
        .map(move |(key, value)| (format!("{group}.{key}"), value))
}

/// Checks that each array of the table has the length of its first array.
fn check_table(table: &str, arrays: &[(String, &Value)]) -> Result<(), CheckFailure> {
    let Some(((first_name, first), rest)) = arrays.split_first() else {
        return Ok(());
    };
    let expected = length(first);
    match rest.iter().find(|(_, array)| length(array) != expected) {
        None => Ok(()),
        Some((name, array)) => Err(CheckFailure::new(
            FileCheck::TableLengths,
            format!(
                "Table '{table}' has {expected} entries in '{first_name}' and {} in '{name}'",
                length(array)
            ),
        )),
    }
}

/// Returns the length of an array, or 0 for a value that is not an array.
fn length(value: &Value) -> usize {
    value.as_array().map_or(0, Vec::len)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    #[test]
    fn should_pass_when_all_columns_have_the_same_length() {
        let body = json!({"columns": {"cik": ["0000320193"], "name": ["Apple Inc."], "tickers": [["AAPL"]]}});

        let expected_result = Ok(());

        let result = check_table_lengths(FileKind::Companies, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_table_and_the_short_array_when_a_column_is_shorter() {
        let body = json!({"columns": {"cik": ["0000320193", "0000789019"], "name": ["Apple Inc."], "tickers": [["AAPL"], ["MSFT"]]}});

        let expected_result = Err(CheckFailure::new(
            FileCheck::TableLengths,
            "Table 'columns' has 2 entries in 'cik' and 1 in 'name'",
        ));

        let result = check_table_lengths(FileKind::Companies, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_facts_when_a_fact_has_no_accession_number() {
        let body = json!({"provenance": {"facts": {
            "element": ["PaymentsForSoftware", "PaymentsToDevelopSoftware"],
            "accession_number": ["0001640147-26-000010"]
        }}});

        let expected_result = Err(CheckFailure::new(
            FileCheck::TableLengths,
            "Table 'provenance.facts' has 2 entries in 'element' and 1 in 'accession_number'",
        ));

        let result = check_table_lengths(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_share_facts_when_one_has_no_value() {
        let body = json!({"provenance": {"shares": {
            "period_end": ["2025-12-31", "2026-03-31"],
            "value": [120]
        }}});

        let expected_result = Err(CheckFailure::new(
            FileCheck::TableLengths,
            "Table 'provenance.shares' has 2 entries in 'period_end' and 1 in 'value'",
        ));

        let result = check_table_lengths(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_share_count_when_a_period_has_no_filing() {
        let body = json!({"provenance": {"share_counts": [{
            "period_ends": ["2025-12-31", "2026-03-31"],
            "period_starts": [null, null],
            "accession_numbers": ["0001640147-26-000010"]
        }]}});

        let expected_result = Err(CheckFailure::new(
            FileCheck::TableLengths,
            "Table 'provenance.share_counts.0' has 2 entries in 'period_ends' and 1 in 'accession_numbers'",
        ));

        let result = check_table_lengths(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_segment_facts_when_one_has_no_value() {
        let body = json!({"provenance": {"segments": {
            "axis": ["business", "business"],
            "value": [120]
        }}});

        let expected_result = Err(CheckFailure::new(
            FileCheck::TableLengths,
            "Table 'provenance.segments' has 2 entries in 'axis' and 1 in 'value'",
        ));

        let result = check_table_lengths(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_segment_when_a_segment_has_fewer_values_than_fiscal_years() {
        let body = json!({
            "financials": {
                "annual": {"period_ends": [], "lines": {}, "derived": {}, "metrics": {}},
                "quarterly": {"period_ends": [], "lines": {}, "derived": {}, "metrics": {}}
            },
            "shares": {"period_ends": [], "shares_outstanding": [], "split_factor": []},
            "segments": {
                "fiscal_year_ends": ["2024-12-31", "2025-12-31"],
                "segments": [{"revenue": [1, 2], "operating_income": [null]}]
            },
            "filings": {"accession_number": [], "form": []}
        });

        let expected_result = Err(CheckFailure::new(
            FileCheck::TableLengths,
            "Table 'segments' has 2 entries in 'fiscal_year_ends' and 1 in 'segments.0.operating_income'",
        ));

        let result = check_table_lengths(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_class_when_a_class_has_fewer_counts_than_period_ends() {
        let body = json!({
            "financials": {
                "annual": {"period_ends": [], "lines": {}, "derived": {}, "metrics": {}},
                "quarterly": {"period_ends": [], "lines": {}, "derived": {}, "metrics": {}}
            },
            "shares": {
                "period_ends": ["2025-06-30", "2025-09-30"],
                "shares_outstanding": [1500, 1510],
                "split_factor": [1, 1],
                "classes": [
                    {"member": "A", "name": "Class A", "shares_outstanding": [1000, null]},
                    {"member": "B", "name": "Class B", "shares_outstanding": [500]}
                ]
            },
            "segments": {"fiscal_year_ends": [], "segments": []},
            "filings": {"accession_number": [], "form": []}
        });

        let expected_result = Err(CheckFailure::new(
            FileCheck::TableLengths,
            "Table 'shares' has 2 entries in 'period_ends' and 1 in 'classes.1.shares_outstanding'",
        ));

        let result = check_table_lengths(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_share_count_when_it_has_fewer_values_than_period_ends() {
        let body = json!({"share_counts": {"counts": [
            {"period_ends": ["2025-06-30"], "period_starts": null, "values": [7], "filed": ["2025-08-01"]},
            {
                "period_ends": ["2025-06-30", "2025-06-30"],
                "period_starts": [null, "2025-04-01"],
                "values": [30],
                "filed": ["2025-08-01", "2025-08-01"]
            }
        ]}});

        let expected_result = Err(CheckFailure::new(
            FileCheck::TableLengths,
            "Table 'share_counts.counts.1' has 2 entries in 'period_ends' and 1 in 'values'",
        ));

        let result = check_table_lengths(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_share_count_when_it_has_no_values() {
        let body = json!({"share_counts": {"counts": [
            {"period_ends": ["2025-06-30"], "period_starts": null, "filed": ["2025-08-01"]}
        ]}});

        let expected_result = Err(CheckFailure::new(
            FileCheck::TableLengths,
            "Table 'share_counts.counts.0' has 1 entries in 'period_ends' and 0 in 'values'",
        ));

        let result = check_table_lengths(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pass_when_a_share_count_has_no_period_starts() {
        let body = json!({"share_counts": {"counts": [
            {"period_ends": ["2025-06-30"], "period_starts": null, "values": [7], "filed": ["2025-08-01"]}
        ]}});

        let expected_result = Ok(());

        let result = check_table_lengths(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }
}
