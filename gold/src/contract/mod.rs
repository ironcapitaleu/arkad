//! # Contract
//!
//! Provides the [`Contract`] that checks the body of a file against the contract of its kind.
//!
//! The frontend reads the files without a server in between, so a file that breaks the contract
//! breaks a page. The contract is the JSON Schema of each kind, compiled into the binary, plus
//! three checks that JSON Schema cannot express: the lengths of the arrays of a table, the
//! fiscal years of the segments, and the sums of the provenance.
//!
//! ## Modules
//!
//! - [`file_check`]: The [`FileCheck`] that names a check, and the [`CheckFailure`] of a file.
//! - [`file_kind`]: The [`FileKind`] of a file.
//! - [`provenance`]: The check that the filed facts of a value give the value.
//! - [`table_lengths`]: The check of the lengths of the arrays of each table.

use std::collections::BTreeSet;

use jsonschema::Validator;
use serde_json::Value;

pub mod file_check;
pub mod file_kind;
pub mod provenance;
pub mod table_lengths;

pub use file_check::{CheckFailure, FileCheck};
pub use file_kind::FileKind;
pub use provenance::check_provenance;
pub use table_lengths::check_table_lengths;

/// The JSON Schema of the list of companies.
pub const COMPANIES_SCHEMA: &str = include_str!("../../contract/companies.schema.json");

/// The JSON Schema of the screener.
pub const SCREENER_SCHEMA: &str = include_str!("../../contract/screener.schema.json");

/// The JSON Schema of a company file.
pub const COMPANY_SCHEMA: &str = include_str!("../../contract/company.schema.json");

/// The JSON Schema of the statement layouts.
pub const LAYOUTS_SCHEMA: &str = include_str!("../../contract/layouts.schema.json");

/// The number of characters of a schema error that a [`CheckFailure`] keeps. The text of a
/// schema error holds the failing value, which can be a whole table.
pub const MAX_SCHEMA_ERROR_CHARACTERS: usize = 500;

/// Checks the body of a file against the contract of its kind.
///
/// Creating a [`Contract`] compiles the four schemas once. The schemas check each `format`, so
/// a date such as `2026-02-30` fails.
#[derive(Debug)]
pub struct Contract {
    companies: Validator,
    screener: Validator,
    company: Validator,
    layouts: Validator,
}

impl Contract {
    /// Creates a [`Contract`] from the schemas compiled into the binary.
    ///
    /// # Panics
    ///
    /// Panics if a compiled-in schema is not a valid JSON Schema. A unit test compiles each
    /// schema, so a release build never holds an invalid one.
    #[must_use]
    pub fn new() -> Self {
        Self {
            companies: validator(COMPANIES_SCHEMA),
            screener: validator(SCREENER_SCHEMA),
            company: validator(COMPANY_SCHEMA),
            layouts: validator(LAYOUTS_SCHEMA),
        }
    }

    /// Checks the body against the schema of the kind, then the lengths of its tables, then, for
    /// a company file, the fiscal years of its segments and its provenance.
    ///
    /// # Errors
    ///
    /// Returns the [`CheckFailure`] of the first check that fails: [`FileCheck::Schema`],
    /// [`FileCheck::TableLengths`], [`FileCheck::SegmentYears`], or [`FileCheck::Provenance`].
    pub fn check(&self, kind: FileKind, body: &Value) -> Result<(), CheckFailure> {
        let validator = match kind {
            FileKind::Companies => &self.companies,
            FileKind::Screener => &self.screener,
            FileKind::Company => &self.company,
            FileKind::Layouts => &self.layouts,
        };
        validator.validate(body).map_err(|error| {
            let reason = format!("At '{}': {error}", error.instance_path());
            CheckFailure::new(
                FileCheck::Schema,
                reason
                    .chars()
                    .take(MAX_SCHEMA_ERROR_CHARACTERS)
                    .collect::<String>(),
            )
        })?;
        check_table_lengths(kind, body)?;
        if kind == FileKind::Company {
            check_segment_years(body)?;
            check_provenance(body)?;
        }
        Ok(())
    }
}

impl Default for Contract {
    fn default() -> Self {
        Self::new()
    }
}

/// Compiles the JSON Schema text, with the check of each `format`.
fn validator(schema: &str) -> Validator {
    let schema: Value = serde_json::from_str(schema)
        .expect("Given a schema compiled into the binary, which a unit test parses, the parse should always succeed");
    jsonschema::draft202012::options()
        .should_validate_formats(true)
        .build(&schema)
        .expect("Given a schema compiled into the binary, which a unit test compiles, the build should always succeed")
}

/// Checks that each fiscal year end of the segments of a company file is an annual period end
/// of its financials.
///
/// # Errors
///
/// Returns a [`CheckFailure`] of [`FileCheck::SegmentYears`] that names the first fiscal year end
/// that is not an annual period end.
pub fn check_segment_years(body: &Value) -> Result<(), CheckFailure> {
    let dates = |value: &Value| -> Vec<String> {
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    };
    let period_ends: BTreeSet<String> = dates(&body["financials"]["annual"]["period_ends"])
        .into_iter()
        .collect();
    dates(&body["segments"]["fiscal_year_ends"])
        .into_iter()
        .find(|date| !period_ends.contains(date))
        .map_or(Ok(()), |date| {
            Err(CheckFailure::new(
                FileCheck::SegmentYears,
                format!("The fiscal year end '{date}' of the segments is not an annual period end"),
            ))
        })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    #[test]
    fn should_compile_each_schema_when_creating_the_contract() {
        let _contract = Contract::new();
    }

    #[test]
    fn should_fail_the_schema_check_when_a_date_does_not_exist() {
        let contract = Contract::new();
        let body = json!({"schema_version": 2, "as_of": "2026-02-30", "columns": {"cik": [], "name": [], "tickers": []}});

        let expected_result = Some(FileCheck::Schema);

        let result = contract
            .check(FileKind::Companies, &body)
            .err()
            .map(|failure| failure.check);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_the_schema_check_when_an_other_row_has_no_terms() {
        let contract = Contract::new();
        let row = json!({"kind": "other", "concept": "Revenue", "label": "Other revenue", "depth": 1, "weight": 1});
        let layout = json!({"income_statement": [row], "balance_sheet": [row], "cash_flow": [row]});
        let body = json!({"schema_version": 1, "layouts": {
            "industrial": layout, "bank": layout, "insurer": layout,
            "broker_dealer": layout, "real_estate": layout
        }});

        let expected_result = Some(FileCheck::Schema);

        let result = contract
            .check(FileKind::Layouts, &body)
            .err()
            .map(|failure| failure.check);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_the_schema_check_when_a_concept_row_has_terms() {
        let contract = Contract::new();
        let row = json!({"kind": "concept", "concept": "Revenue", "label": "Total revenue", "depth": 0, "weight": 1, "terms": [{"concept": "PremiumsEarned", "weight": 1, "start": false, "children": []}]});
        let layout = json!({"income_statement": [row], "balance_sheet": [row], "cash_flow": [row]});
        let body = json!({"schema_version": 1, "layouts": {
            "industrial": layout, "bank": layout, "insurer": layout,
            "broker_dealer": layout, "real_estate": layout
        }});

        let expected_result = Some(FileCheck::Schema);

        let result = contract
            .check(FileKind::Layouts, &body)
            .err()
            .map(|failure| failure.check);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_date_when_a_segment_year_is_no_annual_period_end() {
        let body = json!({
            "financials": {"annual": {"period_ends": ["2024-12-31", "2025-12-31"]}},
            "segments": {"fiscal_year_ends": ["2024-12-31", "2025-06-30"]}
        });

        let expected_result = Err(CheckFailure::new(
            FileCheck::SegmentYears,
            "The fiscal year end '2025-06-30' of the segments is not an annual period end",
        ));

        let result = check_segment_years(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pass_when_the_company_has_no_segments() {
        let body = json!({
            "financials": {"annual": {"period_ends": ["2025-12-31"]}},
            "segments": {"fiscal_year_ends": []}
        });

        let expected_result = Ok(());

        let result = check_segment_years(&body);

        assert_eq!(result, expected_result);
    }

    /// Returns the Apple fixture with an operating cash flow of 90, and a section `provenance` with the
    /// filed amount.
    fn body_with_provenance(filed: i64) -> Value {
        let mut body: Value = serde_json::from_str(include_str!(
            "../../fixtures/companies/0000320193.json"
        ))
        .expect("Given the Apple fixture, which is valid JSON, the parse should always succeed");
        let period_end = body["financials"]["annual"]["period_ends"][0].clone();
        body["financials"]["annual"]["lines"]["OperatingCashFlow"][0] = json!(90);
        body["provenance"] = json!({
            "rules": [{"rule": "us-gaap/alias/operating-cash-flow@1", "formula": "As filed", "reason": "The filing reports it."}],
            "facts": {
                "element": ["NetCashProvidedByUsedInOperatingActivities", "PaymentsForPurchaseOfOtherAssets1"],
                "value": [filed, 80],
                "period_start": [null, null],
                "period_end": [period_end, period_end],
                "accession_number": ["0000320193-25-000079", "0000320193-25-000079"]
            },
            "values": [{
                "concept": "OperatingCashFlow",
                "block": "annual",
                "period_end": period_end,
                "rules": ["us-gaap/alias/operating-cash-flow@1"],
                "add": [0],
                "subtract": [],
                "left_out": [{"fact": 1, "reason": "part_of_counted_fact"}]
            }]
        });
        body
    }

    #[test]
    fn should_pass_when_the_provenance_gives_the_value() {
        let contract = Contract::new();
        let body = body_with_provenance(90);

        let expected_result = Ok(());

        let result = contract.check(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_the_provenance_check_when_a_value_differs_from_its_facts() {
        let contract = Contract::new();
        let body = body_with_provenance(100);

        let expected_result = Some(FileCheck::Provenance);

        let result = contract
            .check(FileKind::Company, &body)
            .err()
            .map(|failure| failure.check);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_the_schema_check_when_a_segment_entry_has_no_parent_member() {
        let contract = Contract::new();
        let mut body: Value = serde_json::from_str(include_str!(
            "../../fixtures/companies/0000320193.json"
        ))
        .expect("Given the Apple fixture, which is valid JSON, the parse should always succeed");
        body["segments"]["segments"][0]
            .as_object_mut()
            .expect("Given the Apple fixture, each segment entry should always be an object")
            .remove("parent_member");

        let expected_result = Some(FileCheck::Schema);

        let result = contract
            .check(FileKind::Company, &body)
            .err()
            .map(|failure| failure.check);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_the_schema_check_when_the_screener_has_no_active_column() {
        let contract = Contract::new();
        let mut body: Value = serde_json::from_str(include_str!("../../fixtures/screener.json"))
            .expect(
                "Given the screener fixture, which is valid JSON, the parse should always succeed",
            );
        body["columns"]
            .as_object_mut()
            .expect("Given the screener fixture, its columns should always be an object")
            .remove("active");

        let expected_result = Some(FileCheck::Schema);

        let result = contract
            .check(FileKind::Screener, &body)
            .err()
            .map(|failure| failure.check);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pass_the_schema_check_when_a_part_names_its_parent_member() {
        let contract = Contract::new();
        let mut body: Value = serde_json::from_str(include_str!(
            "../../fixtures/companies/0000320193.json"
        ))
        .expect("Given the Apple fixture, which is valid JSON, the parse should always succeed");
        let mut part = body["segments"]["segments"][0].clone();
        part["axis"] = json!("subsegment");
        part["member"] = json!("WearablesMember");
        part["name"] = json!("Wearables");
        part["parent_member"] = json!("AmericasSegment");
        body["segments"]["segments"]
            .as_array_mut()
            .expect("Given the Apple fixture, the segment entries should always be an array")
            .push(part);

        let expected_result = Ok(());

        let result = contract.check(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_the_schema_check_when_a_parent_member_is_empty() {
        let contract = Contract::new();
        let mut body: Value = serde_json::from_str(include_str!(
            "../../fixtures/companies/0000320193.json"
        ))
        .expect("Given the Apple fixture, which is valid JSON, the parse should always succeed");
        body["segments"]["segments"][0]["parent_member"] = json!("");

        let expected_result = Some(FileCheck::Schema);

        let result = contract
            .check(FileKind::Company, &body)
            .err()
            .map(|failure| failure.check);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pass_the_schema_check_when_the_file_holds_share_counts() {
        let contract = Contract::new();
        let mut body: Value = serde_json::from_str(include_str!(
            "../../fixtures/companies/0000320193.json"
        ))
        .expect("Given the Apple fixture, which is valid JSON, the parse should always succeed");
        body["share_counts"] = json!({
            "counts": [{
                "concept": "SharesBoughtBack",
                "kind": null,
                "measure": "bought_back",
                "place": "class",
                "member": "CommonClassA",
                "name": "Class A",
                "period_starts": [null, "2025-04-01"],
                "period_ends": ["2025-03-31", "2025-06-30"],
                "values": [-20.5, 10],
                "filed": ["2025-05-01", "2025-08-01"]
            }],
            "splits": [{"filed": "2020-08-01", "ratio": 4}]
        });

        let expected_result = Ok(());

        let result = contract.check(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pass_the_schema_check_when_a_share_class_has_a_negative_count() {
        let contract = Contract::new();
        let mut body: Value = serde_json::from_str(include_str!(
            "../../fixtures/companies/0000320193.json"
        ))
        .expect("Given the Apple fixture, which is valid JSON, the parse should always succeed");
        body["shares"] = json!({
            "period_ends": ["2014-12-31"],
            "shares_outstanding": [37_448_310],
            "split_factor": [1],
            "classes": [
                {"member": "CommonStock", "name": "Common Stock", "shares_outstanding": [62_081_391]},
                {"member": "TreasuryStock", "name": "Treasury Stock", "shares_outstanding": [-24_633_081]}
            ]
        });

        let expected_result = Ok(());

        let result = contract.check(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_the_schema_check_when_a_share_count_has_an_unknown_place() {
        let contract = Contract::new();
        let mut body: Value = serde_json::from_str(include_str!(
            "../../fixtures/companies/0000320193.json"
        ))
        .expect("Given the Apple fixture, which is valid JSON, the parse should always succeed");
        body["share_counts"] = json!({
            "counts": [{
                "concept": "SharesBoughtBack",
                "kind": null,
                "measure": "bought_back",
                "place": "series",
                "member": "CommonClassA",
                "name": "Class A",
                "period_starts": [null, "2025-04-01"],
                "period_ends": ["2025-03-31", "2025-06-30"],
                "values": [-20.5, 10],
                "filed": ["2025-05-01", "2025-08-01"]
            }],
            "splits": [{"filed": "2020-08-01", "ratio": 4}]
        });

        let expected_result = Some(FileCheck::Schema);

        let result = contract
            .check(FileKind::Company, &body)
            .err()
            .map(|failure| failure.check);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pass_the_schema_check_when_the_file_holds_customers_in_both_directions() {
        let contract = Contract::new();
        let mut body: Value = serde_json::from_str(include_str!(
            "../../fixtures/companies/0000320193.json"
        ))
        .expect("Given the Apple fixture, which is valid JSON, the parse should always succeed");
        body["large_customers"] = json!([{
            "fiscal_year": 2025,
            "fiscal_year_end": "2025-12-31",
            "member": "CustomerA",
            "name": "Customer A",
            "share": 0.12,
            "customer_cik": null,
            "is_group": false,
            "accession_number": "0000000011-26-000001"
        }]);
        body["dependent_companies"] = json!({"count": 11, "companies": [dependent_company()]});

        let expected_result = Ok(());

        let result = contract.check(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pass_the_schema_check_when_a_large_customer_has_no_group_mark() {
        let contract = Contract::new();
        let mut body: Value = serde_json::from_str(include_str!(
            "../../fixtures/companies/0000320193.json"
        ))
        .expect("Given the Apple fixture, which is valid JSON, the parse should always succeed");
        body["large_customers"] = json!([{
            "fiscal_year": 2025,
            "fiscal_year_end": "2025-12-31",
            "member": "CustomerA",
            "name": "Customer A",
            "share": 0.12,
            "customer_cik": null,
            "accession_number": "0000000011-26-000001"
        }]);

        let expected_result = Ok(());

        let result = contract.check(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pass_the_schema_check_when_the_file_names_a_concept_without_a_line() {
        let contract = Contract::new();
        let mut body: Value = serde_json::from_str(include_str!(
            "../../fixtures/companies/0000320193.json"
        ))
        .expect("Given the Apple fixture, which is valid JSON, the parse should always succeed");
        body["not_reported"] = json!([{
            "concept": "OperatingIncome",
            "accession_number": "0000034088-24-000018"
        }]);

        let expected_result = Ok(());

        let result = contract.check(FileKind::Company, &body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_the_schema_check_when_a_concept_without_a_line_has_no_proof() {
        let contract = Contract::new();
        let mut body: Value = serde_json::from_str(include_str!(
            "../../fixtures/companies/0000320193.json"
        ))
        .expect("Given the Apple fixture, which is valid JSON, the parse should always succeed");
        body["not_reported"] = json!([{"concept": "OperatingIncome"}]);

        let expected_result = Some(FileCheck::Schema);

        let result = contract
            .check(FileKind::Company, &body)
            .err()
            .map(|failure| failure.check);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_the_schema_check_when_the_file_holds_more_than_ten_dependent_companies() {
        let contract = Contract::new();
        let mut body: Value = serde_json::from_str(include_str!(
            "../../fixtures/companies/0000320193.json"
        ))
        .expect("Given the Apple fixture, which is valid JSON, the parse should always succeed");
        body["dependent_companies"] =
            json!({"count": 11, "companies": vec![dependent_company(); 11]});

        let expected_result = Some(FileCheck::Schema);

        let result = contract
            .check(FileKind::Company, &body)
            .err()
            .map(|failure| failure.check);

        assert_eq!(result, expected_result);
    }

    /// Returns an entry of `dependent_companies.companies`.
    fn dependent_company() -> Value {
        json!({
            "cik": "0000000012",
            "name": "Supplier 12",
            "fiscal_year": 2025,
            "fiscal_year_end": "2025-12-31",
            "share": 0.38,
            "accession_number": "0000000012-26-000001"
        })
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_contract() {
        implements_auto_traits::<Contract>();
    }
}
