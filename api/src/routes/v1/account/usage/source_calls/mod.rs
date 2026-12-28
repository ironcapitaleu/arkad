//! # Source Calls
//!
//! Provides [`SourceCalls`], the calls of one call source in the answer of
//! `GET /v1/account/usage`, and [`source_calls()`], which adds them up.

use std::cmp::Reverse;

use jiff::civil::Date;
use serde::Serialize;
use utoipa::ToSchema;

use crate::shared::api_key_record::ApiKeyRecord;
use crate::shared::call_source::CallSource;
use crate::shared::source_usage::SourceUsage;

/// The kind of a call source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// One API key.
    ApiKey,
    /// All connected apps of the account together, such as Claude or `ChatGPT`.
    ConnectedApps,
}

/// The API calls that came from one API key, or from all connected apps together.
///
/// The counts are for display. Their sum can be lower than the calls of the account, because the
/// server does not repeat a failed count, and has no counts for days before `sources_since`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct SourceCalls {
    /// What the calls came from: `api_key` or `connected_apps`.
    pub kind: SourceKind,
    /// The ID of the API key, or `null` for the connected apps.
    #[schema(required = true, example = "019a5f3c-7e2b-7d4e-8f1a-2b3c4d5e6f70")]
    pub key_id: Option<String>,
    /// The label of the API key, or `null` for the connected apps.
    #[schema(required = true, example = "CI pipeline")]
    pub name: Option<String>,
    /// `true` if the account revoked the API key. Always `false` for the connected apps.
    pub is_revoked: bool,
    /// The calls of today that the API counted.
    #[schema(example = 12)]
    pub calls_today: u32,
    /// The calls of the last 30 days that the API counted.
    #[schema(example = 340)]
    pub calls: u32,
    /// The calls of the last 30 days that the daily limit rejected.
    #[schema(example = 3)]
    pub rejected_by_daily_limit: u32,
    /// The calls of the last 30 days that the per-minute limit rejected.
    #[schema(example = 8)]
    pub rejected_by_minute_limit: u32,
}

/// Returns the calls per call source of an account with the API keys `keys`, the source with the
/// most calls first.
///
/// `usages` holds the counts of the last 30 days, and `today` is the last of them. An active key is
/// always in the list. A revoked key and the connected apps are in it only if they have a count.
#[must_use]
pub fn source_calls(
    keys: &[ApiKeyRecord],
    usages: &[SourceUsage],
    today: Date,
) -> Vec<SourceCalls> {
    let mut sources: Vec<SourceCalls> = keys
        .iter()
        .filter_map(|key| {
            let source = CallSource::ApiKey(key.key_id);
            let is_listed = key.is_active() || has_count(source, usages);
            is_listed.then(|| SourceCalls {
                key_id: Some(key.key_id.to_string()),
                name: Some(key.name.to_string()),
                is_revoked: !key.is_active(),
                ..sum(SourceKind::ApiKey, source, usages, today)
            })
        })
        .collect();
    if has_count(CallSource::ConnectedApp, usages) {
        sources.push(sum(
            SourceKind::ConnectedApps,
            CallSource::ConnectedApp,
            usages,
            today,
        ));
    }
    sources.sort_by_key(|source| Reverse(source.calls));
    sources
}

fn has_count(source: CallSource, usages: &[SourceUsage]) -> bool {
    usages.iter().any(|usage| usage.source == source)
}

/// Adds up the counts of `source`, without the ID and the name of a key.
fn sum(kind: SourceKind, source: CallSource, usages: &[SourceUsage], today: Date) -> SourceCalls {
    let empty = SourceCalls {
        kind,
        key_id: None,
        name: None,
        is_revoked: false,
        calls_today: 0,
        calls: 0,
        rejected_by_daily_limit: 0,
        rejected_by_minute_limit: 0,
    };
    usages
        .iter()
        .filter(|usage| usage.source == source)
        .fold(empty, |total, usage| SourceCalls {
            calls_today: total.calls_today + if usage.day == today { usage.calls } else { 0 },
            calls: total.calls + usage.calls,
            rejected_by_daily_limit: total.rejected_by_daily_limit + usage.day_rejected,
            rejected_by_minute_limit: total.rejected_by_minute_limit + usage.minute_rejected,
            ..total
        })
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use uuid::Uuid;

    use super::*;
    use crate::shared::account_id::AccountId;
    use crate::shared::api_key::ApiKey;
    use crate::shared::api_key_id::ApiKeyId;
    use crate::shared::api_key_name::ApiKeyName;
    use crate::shared::key_environment::KeyEnvironment;

    /// The last day of the counts.
    const TODAY: Date = date(2026, 12, 28);

    const fn key_id(number: u128) -> ApiKeyId {
        ApiKeyId::from_uuid(Uuid::from_u128(number))
    }

    /// Returns the API key `number` with the name `name`, revoked at `revoked_at`.
    fn key(number: u128, name: &str, revoked_at: Option<Timestamp>) -> ApiKeyRecord {
        let api_key = ApiKey::generate(KeyEnvironment::Test)
            .expect("Given the random source of the system, creating a key should always succeed");
        ApiKeyRecord {
            key_id: key_id(number),
            account_id: AccountId::from_uuid(Uuid::from_u128(1)),
            name: ApiKeyName::new(name)
                .expect("Given a short hardcoded name, the creation should always succeed"),
            digest: api_key.digest(),
            display_prefix: api_key.display_prefix().to_owned(),
            environment: api_key.environment(),
            created_at: Timestamp::UNIX_EPOCH,
            last_used_at: None,
            revoked_at,
        }
    }

    /// Returns the counts of `source` on `day`: `calls`, 1 call that the daily limit rejected, and 2
    /// that the per-minute limit rejected.
    const fn counts(source: CallSource, day: Date, calls: u32) -> SourceUsage {
        SourceUsage {
            source,
            day,
            calls,
            day_rejected: 1,
            minute_rejected: 2,
        }
    }

    #[test]
    fn should_add_up_the_days_and_keep_today_apart_when_a_key_has_calls_on_two_days() {
        let keys = [key(1, "laptop", None)];
        let source = CallSource::ApiKey(key_id(1));
        let usages = [
            counts(source, date(2026, 12, 27), 5),
            counts(source, TODAY, 3),
        ];

        let expected_result = vec![SourceCalls {
            kind: SourceKind::ApiKey,
            key_id: Some("00000000-0000-0000-0000-000000000001".to_owned()),
            name: Some("laptop".to_owned()),
            is_revoked: false,
            calls_today: 3,
            calls: 8,
            rejected_by_daily_limit: 2,
            rejected_by_minute_limit: 4,
        }];

        let result = source_calls(&keys, &usages, TODAY);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_connected_apps_without_a_key_when_they_have_calls() {
        let usages = [counts(CallSource::ConnectedApp, TODAY, 4)];

        let expected_result = vec![SourceCalls {
            kind: SourceKind::ConnectedApps,
            key_id: None,
            name: None,
            is_revoked: false,
            calls_today: 4,
            calls: 4,
            rejected_by_daily_limit: 1,
            rejected_by_minute_limit: 2,
        }];

        let result = source_calls(&[], &usages, TODAY);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_0_calls_when_an_active_key_has_no_count() {
        let keys = [key(1, "laptop", None)];

        let expected_result = vec![SourceCalls {
            kind: SourceKind::ApiKey,
            key_id: Some("00000000-0000-0000-0000-000000000001".to_owned()),
            name: Some("laptop".to_owned()),
            is_revoked: false,
            calls_today: 0,
            calls: 0,
            rejected_by_daily_limit: 0,
            rejected_by_minute_limit: 0,
        }];

        let result = source_calls(&keys, &[], TODAY);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_a_revoked_key_when_it_has_no_count() {
        let keys = [key(1, "old", Some(Timestamp::UNIX_EPOCH))];

        let expected_result: Vec<SourceCalls> = Vec::new();

        let result = source_calls(&keys, &[], TODAY);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_a_revoked_key_when_it_has_a_count() {
        let keys = [key(1, "old", Some(Timestamp::UNIX_EPOCH))];
        let usages = [counts(CallSource::ApiKey(key_id(1)), TODAY, 1)];

        let expected_result = vec![true];

        let result: Vec<bool> = source_calls(&keys, &usages, TODAY)
            .iter()
            .map(|source| source.is_revoked)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_start_with_the_most_calls_when_sources_have_different_counts() {
        let keys = [key(1, "laptop", None), key(2, "server", None)];
        let usages = [
            counts(CallSource::ApiKey(key_id(1)), TODAY, 1),
            counts(CallSource::ApiKey(key_id(2)), TODAY, 9),
            counts(CallSource::ConnectedApp, TODAY, 5),
        ];

        let expected_result = vec![9, 5, 1];

        let result: Vec<u32> = source_calls(&keys, &usages, TODAY)
            .iter()
            .map(|source| source.calls)
            .collect();

        assert_eq!(result, expected_result);
    }
}
