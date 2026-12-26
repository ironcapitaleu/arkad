//! # Plausibility Report
//!
//! Provides the [`PlausibilityReport`] of a release.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::PlausibilityCheck;

/// The hits of each plausibility check in one release.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlausibilityReport {
    /// The hits by the name of the check. A check without a hit has an entry too.
    pub checks: BTreeMap<String, CheckHits>,
}

/// The companies that one check hits.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CheckHits {
    /// The version of the rule that found the hits.
    pub version: u32,
    /// The number of companies.
    pub count: usize,
    /// The latest date with a hit, by the CIK of the company.
    pub companies: BTreeMap<String, String>,
}

impl CheckHits {
    /// Creates the [`CheckHits`] of a check without a hit.
    const fn new(check: PlausibilityCheck) -> Self {
        Self {
            version: check.version(),
            count: 0,
            companies: BTreeMap::new(),
        }
    }
}

impl PlausibilityReport {
    /// Creates a new [`PlausibilityReport`] with every check and no hit.
    #[must_use]
    pub fn new() -> Self {
        let checks = PlausibilityCheck::ALL
            .iter()
            .map(|check| (check.to_string(), CheckHits::new(*check)))
            .collect();
        Self { checks }
    }

    /// Runs every check on the company file and keeps its hits under the CIK. Add each company
    /// once.
    pub fn add_company(&mut self, cik: &str, body: &Value) {
        for check in PlausibilityCheck::ALL {
            let Some(date) = check.latest_hit(body) else {
                continue;
            };
            let hits = self
                .checks
                .entry(check.to_string())
                .or_insert_with(|| CheckHits::new(check));
            hits.companies.insert(cik.to_owned(), date.to_owned());
            hits.count = hits.companies.len();
        }
    }
}

impl Default for PlausibilityReport {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    #[test]
    fn should_keep_an_entry_with_no_company_when_a_check_has_no_hit() {
        let mut report = PlausibilityReport::new();
        report.add_company("0000320193", &json!({}));

        let expected_result = json!({"checks": {
            "issued_shown_as_outstanding": {"version": 1, "count": 0, "companies": {}},
            "missing_buyback": {"version": 1, "count": 0, "companies": {}},
            "missing_newest_period": {"version": 1, "count": 0, "companies": {}},
        }});

        let result = json!(report);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_company_when_a_check_hits_it() {
        let entry = |concept: &str, value: i64| {
            json!({
                "concept": concept,
                "place": "company",
                "period_ends": ["2025-12-31"],
                "values": [value],
                "filed": ["2026-02-19"],
            })
        };
        let body = json!({
            "shares": {"period_ends": ["2025-12-31"], "shares_outstanding": [1_000]},
            "share_counts": {
                "counts": [
                    entry("CommonSharesIssued", 1_000),
                    entry("CommonTreasurySharesHeld", 100),
                ],
                "splits": [],
            },
        });
        let mut report = PlausibilityReport::new();

        let expected_result = json!({"checks": {
            "issued_shown_as_outstanding": {
                "version": 1, "count": 1, "companies": {"0000320193": "2025-12-31"},
            },
            "missing_buyback": {"version": 1, "count": 0, "companies": {}},
            "missing_newest_period": {"version": 1, "count": 0, "companies": {}},
        }});

        report.add_company("0000320193", &body);
        let result = json!(report);

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_plausibility_report() {
        implements_auto_traits::<PlausibilityReport>();
    }
}
