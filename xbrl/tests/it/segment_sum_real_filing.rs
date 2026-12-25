//! # Segment Sum of a Real Filing
//!
//! Runs [`standardize_series`] on the KKR 10-K for fiscal year 2025. KKR files its balance sheet per
//! business segment: asset management and insurance. It reports `Assets` for the company, but its
//! cash, goodwill, and lease assets only per segment.
//!
//! ## External Dependencies
//!
//! None. The fixtures live in `src/tests/fixtures/data/`.

use pretty_assertions::assert_eq;
use xbrl::core::series::standardize_series;
use xbrl::core::taxonomy::registry::{Plugin, Registry};
use xbrl::tests::fixtures::data::resolved::resolve_fixture_filings;
use xbrl::us_gaap::UsGaap;

/// The accession of the KKR 10-K for fiscal year 2025.
const KKR_10_K_2025: &str = "0001404912-26-000007";

#[test]
fn should_sum_the_balances_that_kkr_reports_only_per_segment_for_the_10_k_of_2025() {
    let resolved = resolve_fixture_filings(&[KKR_10_K_2025]);
    let us_gaap = UsGaap::new();
    let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
        .expect("Given one plug-in with distinct families, the registry should always start");

    let expected_result = vec![
        "CashAndEquivalents 2024-12-31 14878493000.0000".to_owned(),
        "CashAndEquivalents 2025-12-31 16892147000.0000".to_owned(),
        "Goodwill 2024-12-31 1019533000.0000".to_owned(),
        "Goodwill 2025-12-31 1029554000.0000".to_owned(),
        "OperatingLeaseAssets 2024-12-31 866478000.0000".to_owned(),
        "OperatingLeaseAssets 2025-12-31 863997000.0000".to_owned(),
    ];

    let result: Vec<String> = standardize_series(
        &resolved.candidates,
        &resolved.filings,
        &[],
        Vec::new(),
        &[],
        &registry,
    )
    .series
    .facts
    .iter()
    .filter(|fact| fact.rule.as_str().starts_with("core/segment-sum/"))
    .map(|fact| format!("{} {} {}", fact.concept.name(), fact.period, fact.value))
    .collect();

    assert_eq!(result, expected_result);
}
