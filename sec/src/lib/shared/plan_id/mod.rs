//! # Plan ID
//!
//! Provides [`PlanId`], the name of one plan of a job, its form [`PLAN_ID_FORMAT`], and
//! [`InvalidPlanId`], the error when a text names no plan.

use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

/// The `strftime` form of a [`PlanId`]: `YYYY-MM-DDTHHMMSS.mmmZ`.
pub const PLAN_ID_FORMAT: &str = "%Y-%m-%dT%H%M%S%.3fZ";

/// The name of one plan: the time of the plan in UTC, to the millisecond, as
/// `YYYY-MM-DDTHHMMSS.mmmZ`, for example `2026-11-29T111500.250Z`.
///
/// The text has no `:`, so it can be a file name on every system. Its JSON form is the same text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlanId {
    planned_at: Timestamp,
}

impl PlanId {
    /// Creates the [`PlanId`] of a plan made at `planned_at`. Drops the part below one
    /// millisecond.
    ///
    /// # Panics
    ///
    /// Never panics: a whole number of milliseconds of a valid [`Timestamp`] is a valid
    /// [`Timestamp`].
    ///
    /// # Examples
    ///
    /// ```
    /// use jiff::Timestamp;
    /// use sec::shared::plan_id::PlanId;
    ///
    /// let planned_at: Timestamp = "2026-11-29T11:15:00.250999Z"
    ///     .parse()
    ///     .expect("A hardcoded RFC 3339 time should always parse");
    ///
    /// let expected_result = "2026-11-29T111500.250Z";
    ///
    /// let result = PlanId::at(planned_at).to_string();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn at(planned_at: Timestamp) -> Self {
        let planned_at = Timestamp::from_millisecond(planned_at.as_millisecond()).expect(
            "Given the milliseconds of a valid timestamp, the timestamp should always build",
        );
        Self { planned_at }
    }

    /// Parses the text of a [`PlanId`], for example the value of the variable that names the plan
    /// of a worker step.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidPlanId`] if `text` is not a time in the form `YYYY-MM-DDTHHMMSS.mmmZ`.
    pub fn new(text: &str) -> Result<Self, InvalidPlanId> {
        let invalid = || InvalidPlanId {
            text: text.to_owned(),
        };
        let planned_at = DateTime::strptime(PLAN_ID_FORMAT, text)
            .and_then(|time| TimeZone::UTC.to_timestamp(time))
            .map_err(|_| invalid())?;
        let plan_id = Self::at(planned_at);
        // `strptime` accepts a fraction of any length, so the text must print back the same.
        if plan_id.to_string() == text {
            Ok(plan_id)
        } else {
            Err(invalid())
        }
    }

    /// Returns the time of the plan.
    #[must_use]
    pub const fn planned_at(&self) -> Timestamp {
        self.planned_at
    }
}

/// Formats as `YYYY-MM-DDTHHMMSS.mmmZ`.
impl Display for PlanId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let time = TimeZone::UTC.to_datetime(self.planned_at);
        write!(f, "{}", time.strftime(PLAN_ID_FORMAT))
    }
}

/// Writes the text of [`Display`].
impl Serialize for PlanId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// Reads the text that [`PlanId::new`] accepts.
impl<'de> Deserialize<'de> for PlanId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::new(&text).map_err(serde::de::Error::custom)
    }
}

/// Error when a text names no plan.
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[error("[InvalidPlanId] Plan ID '{text}' is not a time in the form 'YYYY-MM-DDTHHMMSS.mmmZ'")]
pub struct InvalidPlanId {
    /// The text that names no plan.
    pub text: String,
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_plan_id() {
        implements_auto_traits::<PlanId>();
    }

    #[test]
    fn should_return_the_plan_id_when_the_text_has_three_fraction_digits() {
        let text = "2026-11-29T111500.250Z";

        let expected_result = Ok(PlanId::at(
            "2026-11-29T11:15:00.250Z"
                .parse()
                .expect("A hardcoded RFC 3339 time should always parse"),
        ));

        let result = PlanId::new(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_three_zero_digits_when_the_plan_is_at_a_whole_second() {
        let planned_at: Timestamp = "2026-11-29T11:15:00Z"
            .parse()
            .expect("A hardcoded RFC 3339 time should always parse");

        let expected_result = "2026-11-29T111500.000Z";

        let result = PlanId::at(planned_at).to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_plan_id_when_the_text_has_six_fraction_digits() {
        let text = "2026-11-29T111500.250000Z";

        let expected_result = Err(InvalidPlanId {
            text: "2026-11-29T111500.250000Z".to_owned(),
        });

        let result = PlanId::new(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_plan_id_when_the_text_has_colons() {
        let text = "2026-11-29T11:15:00.250Z";

        let expected_result = Err(InvalidPlanId {
            text: "2026-11-29T11:15:00.250Z".to_owned(),
        });

        let result = PlanId::new(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_serialize_the_plan_id_as_its_text() {
        let plan_id = PlanId::new("2026-11-29T111500.250Z")
            .expect("Given a hardcoded valid plan ID, parsing should always succeed");

        let expected_result = "\"2026-11-29T111500.250Z\"".to_owned();

        let result = serde_json::to_string(&plan_id)
            .expect("Given a plan ID that prints as text, serialization should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_the_text_when_deserializing_a_plan_id_with_colons() {
        let json = "\"2026-11-29T11:15:00.250Z\"";

        let expected_result = true;

        // `serde_json` appends the line and column after the message, so the test checks the start.
        let result = serde_json::from_str::<PlanId>(json)
            .is_err_and(|error| error.to_string().starts_with("[InvalidPlanId]"));

        assert_eq!(result, expected_result);
    }
}
