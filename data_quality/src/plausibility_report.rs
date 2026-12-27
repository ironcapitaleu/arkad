//! # Plausibility Report
//!
//! Provides the [`PlausibilityReport`] of a release, and the [`CountRise`] of a check that hits
//! more companies than in the last release.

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

/// A check that hits more companies than in the last release.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CountRise {
    /// The name of the check.
    pub check: String,
    /// The number of companies in this release.
    pub count: usize,
    /// The number of companies in the last release.
    pub last_count: usize,
    /// The CIKs of the companies that the check did not hit in the last release.
    pub new_companies: Vec<String>,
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

    /// Returns each check that hits more companies than in the last report.
    ///
    /// Skips a check that the last report does not hold, or holds with another version of the rule.
    #[must_use]
    pub fn rises_since(&self, last: &Self) -> Vec<CountRise> {
        self.checks
            .iter()
            .filter_map(|(check, hits)| {
                let last_hits = last.checks.get(check)?;
                let is_rise = hits.version == last_hits.version && hits.count > last_hits.count;
                is_rise.then(|| CountRise {
                    check: check.clone(),
                    count: hits.count,
                    last_count: last_hits.count,
                    new_companies: hits
                        .companies
                        .keys()
                        .filter(|cik| !last_hits.companies.contains_key(*cik))
                        .cloned()
                        .collect(),
                })
            })
            .collect()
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

    /// Returns a report of the check `missing_buyback` with the companies.
    fn report(version: u32, ciks: &[&str]) -> PlausibilityReport {
        let companies: BTreeMap<String, String> = ciks
            .iter()
            .map(|cik| ((*cik).to_owned(), "2025-12-31".to_owned()))
            .collect();
        let hits = CheckHits {
            version,
            count: companies.len(),
            companies,
        };
        PlausibilityReport {
            checks: BTreeMap::from([("missing_buyback".to_owned(), hits)]),
        }
    }

    #[test]
    fn should_name_the_new_companies_when_the_count_rises() {
        let last = report(1, &["0000000001", "0000000002"]);
        let current = report(1, &["0000000002", "0000000003", "0000000004"]);

        let expected_result = vec![CountRise {
            check: "missing_buyback".to_owned(),
            count: 3,
            last_count: 2,
            new_companies: vec!["0000000003".to_owned(), "0000000004".to_owned()],
        }];

        let result = current.rises_since(&last);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_rise_when_the_count_stays_the_same() {
        let last = report(1, &["0000000001"]);
        let current = report(1, &["0000000002"]);

        let expected_result: Vec<CountRise> = vec![];

        let result = current.rises_since(&last);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_rise_when_the_version_of_the_rule_changed() {
        let last = report(1, &[]);
        let current = report(2, &["0000000001"]);

        let expected_result: Vec<CountRise> = vec![];

        let result = current.rises_since(&last);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_rise_when_the_last_report_does_not_hold_the_check() {
        let last = PlausibilityReport {
            checks: BTreeMap::new(),
        };
        let current = report(1, &["0000000001"]);

        let expected_result: Vec<CountRise> = vec![];

        let result = current.rises_since(&last);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_an_entry_with_no_company_when_a_check_has_no_hit() {
        let mut report = PlausibilityReport::new();
        report.add_company("0000320193", &json!({}));

        let expected_result = json!({"checks": {
            "issued_shown_as_outstanding": {"version": 1, "count": 0, "companies": {}},
            "missing_buyback": {"version": 1, "count": 0, "companies": {}},
            "missing_newest_period": {"version": 1, "count": 0, "companies": {}},
            "operating_income_above_revenue": {"version": 1, "count": 0, "companies": {}},
            "balance_mismatch": {"version": 1, "count": 0, "companies": {}},
            "gross_profit_mismatch": {"version": 1, "count": 0, "companies": {}},
            "cash_flow_mismatch": {"version": 1, "count": 0, "companies": {}},
            "comprehensive_income_mismatch": {"version": 1, "count": 0, "companies": {}},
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
            "operating_income_above_revenue": {"version": 1, "count": 0, "companies": {}},
            "balance_mismatch": {"version": 1, "count": 0, "companies": {}},
            "gross_profit_mismatch": {"version": 1, "count": 0, "companies": {}},
            "cash_flow_mismatch": {"version": 1, "count": 0, "companies": {}},
            "comprehensive_income_mismatch": {"version": 1, "count": 0, "companies": {}},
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

    #[test]
    const fn should_implement_auto_traits_for_count_rise() {
        implements_auto_traits::<CountRise>();
    }
}
