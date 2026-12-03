//! # Sample Plan Limits
//!
//! Provides [`SAMPLE_PLAN_LIMITS_JSON`], a valid value of `PLAN_LIMITS` with made-up numbers, and
//! [`sample_plan_limits`], the [`PlanLimits`] it holds.

use crate::config::PlanLimits;

/// A valid value of `PLAN_LIMITS` for all four plans. Every number is made up.
///
/// Each plan has other limits, so a test can tell the plans apart. API Developer has no API
/// access, and the depth of its login channel differs from the depth of its API keys.
pub const SAMPLE_PLAN_LIMITS_JSON: &str = r#"{
  "login": { "daily_limit": 40, "minute_limit": 4 },
  "plans": {
    "free": {
      "api_access": true,
      "api_key": { "daily_limit": 11, "minute_limit": 2, "depth": { "kind": "recent", "fiscal_years": 3 } },
      "login": { "depth": { "kind": "full" } }
    },
    "screener_pro": {
      "api_access": true,
      "api_key": { "daily_limit": 20, "minute_limit": 3, "depth": { "kind": "recent", "fiscal_years": 3 } },
      "login": { "depth": { "kind": "full" } }
    },
    "api_developer": {
      "api_access": false,
      "api_key": { "daily_limit": 30, "minute_limit": 6, "depth": { "kind": "full" } },
      "login": { "depth": { "kind": "recent", "fiscal_years": 2 } }
    },
    "api_business": {
      "api_access": true,
      "api_key": { "daily_limit": 50, "minute_limit": 7, "depth": { "kind": "full" } },
      "login": { "depth": { "kind": "full" } }
    }
  }
}"#;

/// Returns the [`PlanLimits`] of [`SAMPLE_PLAN_LIMITS_JSON`].
///
/// # Panics
///
/// Never panics: the sample value names every plan with valid limits.
#[must_use]
pub fn sample_plan_limits() -> PlanLimits {
    PlanLimits::from_json(SAMPLE_PLAN_LIMITS_JSON)
        .expect("Given the sample value, which names every plan with valid limits, parsing should always succeed")
}
