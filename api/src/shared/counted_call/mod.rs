//! # Counted Call
//!
//! Provides [`CountedCall`], one API call with its source and what the limits decided.

use jiff::civil::Date;
use jiff::tz::Offset;

use crate::shared::account_id::AccountId;
use crate::shared::call_source::CallSource;
use crate::shared::quota::{QuotaDecision, QuotaRequest};
use crate::shared::window::Window;

/// One API call with its source, its UTC day, and what the limits decided.
///
/// A [`SourceUsageStore`](crate::traits::source_usage_store::SourceUsageStore) counts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountedCall {
    /// The account that made the call.
    pub account_id: AccountId,
    /// What the call came from.
    pub source: CallSource,
    /// The UTC day on which the quota store decided on the call.
    pub day: Date,
    /// How much the call counts if the limits allowed it.
    pub weight: u32,
    /// The window whose limit rejected the call, or `None` if both limits allowed it.
    pub rejected_by: Option<Window>,
}

impl CountedCall {
    /// Creates the counted call of `request`, which came from `source` and got `decision`.
    #[must_use]
    pub fn new(request: &QuotaRequest, source: CallSource, decision: &QuotaDecision) -> Self {
        let (state, rejected_by) = match decision {
            QuotaDecision::Allowed(state) => (state, None),
            QuotaDecision::Rejected { window, state } => (state, Some(*window)),
        };
        Self {
            account_id: request.account_id,
            source,
            day: Offset::UTC.to_datetime(state.counted_at).date(),
            weight: request.weight.get(),
            rejected_by,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;
    use std::num::NonZeroU32;

    use jiff::Timestamp;
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use uuid::Uuid;

    use super::*;
    use crate::shared::channel::Channel;
    use crate::shared::quota::QuotaState;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_counted_call() {
        implements_auto_traits::<CountedCall>();
    }

    const fn implements_value_traits<T: Debug + Copy + Eq>() {}
    #[test]
    const fn should_implement_value_traits_for_counted_call() {
        implements_value_traits::<CountedCall>();
    }

    #[test]
    fn should_take_the_utc_day_and_the_window_from_the_decision_when_a_limit_rejects_the_call() {
        let account_id = AccountId::from_uuid(Uuid::from_u128(1));
        let request = QuotaRequest {
            account_id,
            channel: Channel::ApiKey,
            weight: NonZeroU32::MIN,
            daily_limit: 11,
            minute_limit: 2,
        };
        let decision = QuotaDecision::Rejected {
            window: Window::Minute,
            state: QuotaState {
                day_calls: 2,
                minute_calls: 2,
                counted_at: "2026-12-28T23:59:59Z"
                    .parse::<Timestamp>()
                    .expect("Given a valid hardcoded time, parsing it should always succeed"),
            },
        };

        let expected_result = CountedCall {
            account_id,
            source: CallSource::ConnectedApp,
            day: date(2026, 12, 28),
            weight: 1,
            rejected_by: Some(Window::Minute),
        };

        let result = CountedCall::new(&request, CallSource::ConnectedApp, &decision);

        assert_eq!(result, expected_result);
    }
}
