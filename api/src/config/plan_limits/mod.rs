//! # Plan Limits
//!
//! Provides [`PlanLimits`], the limits and the depth of each plan, read from the JSON value of
//! [`PLAN_LIMITS_ENV_VAR`] at start.
//!
//! ## The Shape of the Value
//!
//! The value names every plan by its stored name, such as `screener_pro`. The `login` object at
//! the top holds the daily cap and the per-minute limit of the login channel, for every plan. The
//! numbers below are made up:
//!
//! ```json
//! {
//!   "login": { "daily_limit": 40, "minute_limit": 4 },
//!   "plans": {
//!     "free": {
//!       "api_access": true,
//!       "api_key": {
//!         "daily_limit": 11,
//!         "minute_limit": 2,
//!         "depth": { "kind": "recent", "fiscal_years": 3 }
//!       },
//!       "login": { "depth": { "kind": "full" } }
//!     }
//!   }
//! }
//! ```
//!
//! A real value names all four plans. A depth is `{ "kind": "full" }`, or
//! `{ "kind": "recent", "fiscal_years": N }`.

use std::collections::BTreeMap;
use std::fmt::{self, Formatter};
use std::num::{NonZeroU16, NonZeroU32};
use std::str::FromStr;

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::error::Category;

use super::{ConfigError, PLAN_LIMITS_ENV_VAR};
use crate::shared::account_plan::AccountPlan;
use crate::shared::channel::Channel;
use crate::shared::depth::Depth;

/// The limits and the depth of every plan, for both channels.
///
/// A [`PlanLimits`] holds a valid entry for each plan, so [`PlanLimits::for_call`] cannot fail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanLimits {
    plans: [PlanEntry; 4],
    login: WindowLimits,
}

/// What a plan allows one call on one channel: access, the two limits, and the depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallLimits {
    /// Whether the call can reach `/v1`. The login channel always has access. A plan without API
    /// access blocks the calls of [`Channel::ApiKey`] only.
    pub api_access: bool,
    /// The calls one account can make on the channel per UTC day.
    pub daily_limit: NonZeroU32,
    /// The calls one account can make on the channel per minute.
    pub minute_limit: NonZeroU32,
    /// The data that the call can read.
    pub depth: Depth,
}

impl PlanLimits {
    /// Parses the JSON value of [`PLAN_LIMITS_ENV_VAR`].
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError::InvalidEnvVar`] in these cases:
    ///
    /// - The text is not JSON of the shape in the module docs.
    /// - It names an unknown plan, names a plan twice, or misses a plan.
    /// - A limit or a number of fiscal years is 0.
    /// - A per-minute limit is above its daily limit.
    ///
    /// The reason names no number of the value.
    pub fn from_json(text: &str) -> Result<Self, ConfigError> {
        let raw: RawPlanLimits = serde_json::from_str(text).map_err(|error| shape_error(&error))?;
        let login = window_limits(
            raw.login.daily_limit,
            raw.login.minute_limit,
            "the login channel",
        )?;
        let mut raw_plans = parse_plan_names(raw.plans)?;
        let mut entry = |plan: AccountPlan| {
            let raw_plan = raw_plans
                .remove(&plan)
                .ok_or_else(|| invalid(format!("plan '{plan}' is missing")))?;
            plan_entry(plan, raw_plan)
        };
        // The order follows `plan_index`.
        let plans = [
            entry(AccountPlan::Free)?,
            entry(AccountPlan::ScreenerPro)?,
            entry(AccountPlan::ApiDeveloper)?,
            entry(AccountPlan::ApiBusiness)?,
        ];
        Ok(Self { plans, login })
    }

    /// Returns what the plan allows one call on the channel.
    #[must_use]
    pub const fn for_call(&self, plan: AccountPlan, channel: Channel) -> CallLimits {
        let entry = &self.plans[plan_index(plan)];
        match channel {
            Channel::ApiKey => CallLimits {
                api_access: entry.api_access,
                daily_limit: entry.api_key.daily_limit,
                minute_limit: entry.api_key.minute_limit,
                depth: entry.api_key_depth,
            },
            Channel::Login => CallLimits {
                api_access: true,
                daily_limit: self.login.daily_limit,
                minute_limit: self.login.minute_limit,
                depth: entry.login_depth,
            },
        }
    }
}

/// The checked entry of one plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PlanEntry {
    api_access: bool,
    api_key: WindowLimits,
    api_key_depth: Depth,
    login_depth: Depth,
}

/// A daily limit and a per-minute limit that is not above it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WindowLimits {
    daily_limit: NonZeroU32,
    minute_limit: NonZeroU32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlanLimits {
    login: RawLimits,
    plans: RawPlans,
}

/// The entries of `plans` in the order of the text, with a doubled name kept, so the parse can
/// reject it. A map type of `serde_json` keeps only the last entry of a name.
struct RawPlans(Vec<(String, RawPlan)>);

impl<'de> Deserialize<'de> for RawPlans {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(RawPlansVisitor)
    }
}

struct RawPlansVisitor;

impl<'de> Visitor<'de> for RawPlansVisitor {
    type Value = RawPlans;

    fn expecting(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("an object of plans")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RawPlans, A::Error> {
        let mut entries = Vec::new();
        while let Some(entry) = map.next_entry()? {
            entries.push(entry);
        }
        Ok(RawPlans(entries))
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLimits {
    daily_limit: u32,
    minute_limit: u32,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlan {
    api_access: bool,
    api_key: RawApiKeyChannel,
    login: RawLoginChannel,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawApiKeyChannel {
    daily_limit: u32,
    minute_limit: u32,
    depth: RawDepth,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLoginChannel {
    depth: RawDepth,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum RawDepth {
    Recent { fiscal_years: u16 },
    // A struct variant, because serde skips the other keys of a unit variant of a tagged enum,
    // so `deny_unknown_fields` would not reject `{ "kind": "full", "fiscal_years": 3 }`.
    Full {},
}

/// Returns the position of the plan in [`PlanLimits::plans`].
///
/// A new [`AccountPlan`] variant also needs its name in the reason for an unknown plan name.
const fn plan_index(plan: AccountPlan) -> usize {
    match plan {
        AccountPlan::Free => 0,
        AccountPlan::ScreenerPro => 1,
        AccountPlan::ApiDeveloper => 2,
        AccountPlan::ApiBusiness => 3,
    }
}

fn invalid(reason: impl Into<String>) -> ConfigError {
    ConfigError::invalid_env_var(PLAN_LIMITS_ENV_VAR, reason)
}

/// Names the place of a parse error, but not its message, which can quote a number of the value.
fn shape_error(error: &serde_json::Error) -> ConfigError {
    let problem = match error.classify() {
        Category::Data => "the value does not match the shape of plan limits",
        Category::Io | Category::Syntax | Category::Eof => "the value is not valid JSON",
    };
    invalid(format!(
        "{problem}, at line {}, column {}",
        error.line(),
        error.column()
    ))
}

fn parse_plan_names(raw_plans: RawPlans) -> Result<BTreeMap<AccountPlan, RawPlan>, ConfigError> {
    let mut plans = BTreeMap::new();
    for (name, raw_plan) in raw_plans.0 {
        let plan = AccountPlan::from_str(&name).map_err(|_| {
            invalid(
                "a plan name is unknown, the names are free, screener_pro, api_developer, and api_business",
            )
        })?;
        if plans.insert(plan, raw_plan).is_some() {
            return Err(invalid(format!("plan '{plan}' appears twice")));
        }
    }
    Ok(plans)
}

fn plan_entry(plan: AccountPlan, raw: RawPlan) -> Result<PlanEntry, ConfigError> {
    let api_key_channel = format!("the api_key channel of plan '{plan}'");
    let login_channel = format!("the login channel of plan '{plan}'");
    Ok(PlanEntry {
        api_access: raw.api_access,
        api_key: window_limits(
            raw.api_key.daily_limit,
            raw.api_key.minute_limit,
            &api_key_channel,
        )?,
        api_key_depth: depth(raw.api_key.depth, &api_key_channel)?,
        login_depth: depth(raw.login.depth, &login_channel)?,
    })
}

fn window_limits(daily: u32, minute: u32, channel: &str) -> Result<WindowLimits, ConfigError> {
    let daily_limit = NonZeroU32::new(daily)
        .ok_or_else(|| invalid(format!("the daily limit of {channel} is 0")))?;
    let minute_limit = NonZeroU32::new(minute)
        .ok_or_else(|| invalid(format!("the per-minute limit of {channel} is 0")))?;
    if minute_limit > daily_limit {
        return Err(invalid(format!(
            "the per-minute limit of {channel} is above its daily limit"
        )));
    }
    Ok(WindowLimits {
        daily_limit,
        minute_limit,
    })
}

fn depth(raw: RawDepth, channel: &str) -> Result<Depth, ConfigError> {
    match raw {
        RawDepth::Full {} => Ok(Depth::Full),
        RawDepth::Recent { fiscal_years } => NonZeroU16::new(fiscal_years)
            .map(|fiscal_years| Depth::Recent { fiscal_years })
            .ok_or_else(|| invalid(format!("the depth of {channel} has 0 fiscal years"))),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::{Value, json};

    use super::*;
    use crate::tests::fixtures::sample_plan_limits::SAMPLE_PLAN_LIMITS_JSON;

    fn valid_value() -> Value {
        serde_json::from_str(SAMPLE_PLAN_LIMITS_JSON)
            .expect("Given the hardcoded sample, the text should always be JSON")
    }

    fn non_zero_u32(value: u32) -> NonZeroU32 {
        NonZeroU32::new(value).expect("Given a hardcoded number above 0, it should never be zero")
    }

    fn non_zero_u16(value: u16) -> NonZeroU16 {
        NonZeroU16::new(value).expect("Given a hardcoded number above 0, it should never be zero")
    }

    fn parse(value: &Value) -> Result<PlanLimits, ConfigError> {
        PlanLimits::from_json(&value.to_string())
    }

    fn valid_plan_limits() -> PlanLimits {
        parse(&valid_value())
            .expect("Given the valid made-up value, the parse should always succeed")
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_plan_limits() {
        implements_auto_traits::<PlanLimits>();
    }

    #[test]
    const fn should_implement_auto_traits_for_call_limits() {
        implements_auto_traits::<CallLimits>();
    }

    #[test]
    fn should_return_the_api_key_limits_of_screener_pro_when_the_plan_is_screener_pro() {
        let plan_limits = valid_plan_limits();

        let expected_result = CallLimits {
            api_access: true,
            daily_limit: non_zero_u32(20),
            minute_limit: non_zero_u32(3),
            depth: Depth::Recent {
                fiscal_years: non_zero_u16(3),
            },
        };

        let result = plan_limits.for_call(AccountPlan::ScreenerPro, Channel::ApiKey);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_api_key_limits_of_free_when_the_plan_is_free() {
        let plan_limits = valid_plan_limits();

        let expected_result = CallLimits {
            api_access: true,
            daily_limit: non_zero_u32(11),
            minute_limit: non_zero_u32(2),
            depth: Depth::Recent {
                fiscal_years: non_zero_u16(3),
            },
        };

        let result = plan_limits.for_call(AccountPlan::Free, Channel::ApiKey);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_api_key_limits_of_api_business_when_the_plan_is_api_business() {
        let plan_limits = valid_plan_limits();

        let expected_result = CallLimits {
            api_access: true,
            daily_limit: non_zero_u32(50),
            minute_limit: non_zero_u32(7),
            depth: Depth::Full,
        };

        let result = plan_limits.for_call(AccountPlan::ApiBusiness, Channel::ApiKey);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_api_access_when_the_plan_blocks_the_api_key_channel() {
        let plan_limits = valid_plan_limits();

        let expected_result = CallLimits {
            api_access: false,
            daily_limit: non_zero_u32(30),
            minute_limit: non_zero_u32(6),
            depth: Depth::Full,
        };

        let result = plan_limits.for_call(AccountPlan::ApiDeveloper, Channel::ApiKey);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_shared_login_limits_and_the_login_depth_when_the_channel_is_login() {
        let plan_limits = valid_plan_limits();

        let expected_result = CallLimits {
            api_access: true,
            daily_limit: non_zero_u32(40),
            minute_limit: non_zero_u32(4),
            depth: Depth::Recent {
                fiscal_years: non_zero_u16(2),
            },
        };

        let result = plan_limits.for_call(AccountPlan::ApiDeveloper, Channel::Login);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_plan_is_missing() {
        let mut value = valid_value();
        value["plans"]
            .as_object_mut()
            .expect("Given the valid made-up value, plans should always be an object")
            .remove("api_business");

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "plan 'api_business' is missing",
        ));

        let result = parse(&value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_plan_is_unknown() {
        let mut value = valid_value();
        value["plans"]["enterprise"] = value["plans"]["free"].clone();

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "a plan name is unknown, the names are free, screener_pro, api_developer, and api_business",
        ));

        let result = parse(&value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_plan_appears_twice() {
        let text = SAMPLE_PLAN_LIMITS_JSON.replacen(r#""screener_pro":"#, r#""free":"#, 1);

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "plan 'free' appears twice",
        ));

        let result = PlanLimits::from_json(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_daily_limit_of_an_api_key_channel_is_zero() {
        let mut value = valid_value();
        value["plans"]["free"]["api_key"]["daily_limit"] = json!(0);

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the daily limit of the api_key channel of plan 'free' is 0",
        ));

        let result = parse(&value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_per_minute_limit_of_an_api_key_channel_is_zero() {
        let mut value = valid_value();
        value["plans"]["free"]["api_key"]["minute_limit"] = json!(0);

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the per-minute limit of the api_key channel of plan 'free' is 0",
        ));

        let result = parse(&value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_daily_limit_of_the_login_channel_is_zero() {
        let mut value = valid_value();
        value["login"]["daily_limit"] = json!(0);

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the daily limit of the login channel is 0",
        ));

        let result = parse(&value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_per_minute_limit_of_the_login_channel_is_zero() {
        let mut value = valid_value();
        value["login"]["minute_limit"] = json!(0);

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the per-minute limit of the login channel is 0",
        ));

        let result = parse(&value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_recent_depth_has_zero_fiscal_years() {
        let mut value = valid_value();
        value["plans"]["screener_pro"]["api_key"]["depth"]["fiscal_years"] = json!(0);

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the depth of the api_key channel of plan 'screener_pro' has 0 fiscal years",
        ));

        let result = parse(&value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_recent_login_depth_has_zero_fiscal_years() {
        let mut value = valid_value();
        value["plans"]["api_developer"]["login"]["depth"]["fiscal_years"] = json!(0);

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the depth of the login channel of plan 'api_developer' has 0 fiscal years",
        ));

        let result = parse(&value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_per_minute_limit_of_an_api_key_channel_is_above_its_daily_limit() {
        let mut value = valid_value();
        value["plans"]["api_business"]["api_key"]["minute_limit"] = json!(51);

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the per-minute limit of the api_key channel of plan 'api_business' is above its daily limit",
        ));

        let result = parse(&value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_per_minute_limit_of_the_login_channel_is_above_its_daily_limit() {
        let mut value = valid_value();
        value["login"]["minute_limit"] = json!(41);

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the per-minute limit of the login channel is above its daily limit",
        ));

        let result = parse(&value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_accept_the_value_when_a_per_minute_limit_equals_its_daily_limit() {
        let mut value = valid_value();
        value["login"]["minute_limit"] = json!(40);

        let expected_result = non_zero_u32(40);

        let result = parse(&value)
            .expect("Given a per-minute limit equal to the daily limit, the parse should succeed")
            .for_call(AccountPlan::Free, Channel::Login)
            .minute_limit;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_without_quoting_the_value_when_a_limit_is_not_a_number() {
        let text = r#"{"login": {"daily_limit": "4711", "minute_limit": 4}, "plans": {}}"#;

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the value does not match the shape of plan limits, at line 1, column 32",
        ));

        let result = PlanLimits::from_json(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_field_is_unknown() {
        let text = r#"{"login": {"daily_limit": 40, "hourly_limit": 4}, "plans": {}}"#;

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the value does not match the shape of plan limits, at line 1, column 44",
        ));

        let result = PlanLimits::from_json(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_full_depth_has_fiscal_years() {
        let text = SAMPLE_PLAN_LIMITS_JSON.replacen(
            r#""login": { "depth": { "kind": "full" } }"#,
            r#""login": { "depth": { "kind": "full", "fiscal_years": 3 } }"#,
            1,
        );

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the value does not match the shape of plan limits, at line 7, column 65",
        ));

        let result = PlanLimits::from_json(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_login_limits_have_an_unknown_key() {
        let text = SAMPLE_PLAN_LIMITS_JSON.replacen(
            r#""login": { "daily_limit": 40, "minute_limit": 4 },"#,
            r#""login": { "daily_limit": 40, "minute_limit": 4, "minute_limt": 4 },"#,
            1,
        );

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the value does not match the shape of plan limits, at line 2, column 64",
        ));

        let result = PlanLimits::from_json(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_plan_has_an_unknown_key() {
        let text = SAMPLE_PLAN_LIMITS_JSON.replacen(
            r#""api_access": true,"#,
            r#""api_access": true, "api_acess": true,"#,
            1,
        );

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the value does not match the shape of plan limits, at line 5, column 37",
        ));

        let result = PlanLimits::from_json(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_an_api_key_channel_has_an_unknown_key() {
        let text = SAMPLE_PLAN_LIMITS_JSON.replacen(
            r#""api_key": { "daily_limit": 11, "minute_limit": 2,"#,
            r#""api_key": { "daily_limit": 11, "minute_limit": 2, "minute_limt": 2,"#,
            1,
        );

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the value does not match the shape of plan limits, at line 6, column 70",
        ));

        let result = PlanLimits::from_json(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_login_channel_has_an_unknown_key() {
        let text = SAMPLE_PLAN_LIMITS_JSON.replacen(
            r#""login": { "depth": { "kind": "full" } }"#,
            r#""login": { "depth": { "kind": "full" }, "depht": { "kind": "full" } }"#,
            1,
        );

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the value does not match the shape of plan limits, at line 7, column 53",
        ));

        let result = PlanLimits::from_json(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_recent_depth_has_an_unknown_key() {
        let text = SAMPLE_PLAN_LIMITS_JSON.replacen(
            r#""depth": { "kind": "recent", "fiscal_years": 3 }"#,
            r#""depth": { "kind": "recent", "fiscal_years": 3, "fiscal_yaers": 3 }"#,
            1,
        );

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the value does not match the shape of plan limits, at line 6, column 126",
        ));

        let result = PlanLimits::from_json(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_value_is_not_json() {
        let text = "daily_limit=11";

        let expected_result = Err(ConfigError::invalid_env_var(
            "PLAN_LIMITS",
            "the value is not valid JSON, at line 1, column 1",
        ));

        let result = PlanLimits::from_json(text);

        assert_eq!(result, expected_result);
    }
}
