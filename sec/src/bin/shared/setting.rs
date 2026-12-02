//! # Setting
//!
//! Provides the [`SettingError`] of an environment variable that is unset or does not parse, and
//! the helpers that read a variable from its value.

use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

/// Error of a variable that is unset or does not parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingError {
    /// A required variable is unset.
    MissingSetting {
        /// The name of the variable.
        variable: &'static str,
    },
    /// A variable holds a value that does not parse.
    InvalidSetting {
        /// The name of the variable.
        variable: &'static str,
        /// The value of the variable.
        value: String,
    },
}

impl Display for SettingError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingSetting { variable } => {
                write!(f, "[MissingSetting] Variable '{variable}' is unset")
            }
            Self::InvalidSetting { variable, value } => write!(
                f,
                "[InvalidSetting] Variable '{variable}' holds no valid value, Input: '{value}'"
            ),
        }
    }
}

impl std::error::Error for SettingError {}

/// Returns the value of a required variable.
pub fn required<'v>(
    variable: &'static str,
    value: Option<&'v String>,
) -> Result<&'v str, SettingError> {
    value
        .map(String::as_str)
        .ok_or(SettingError::MissingSetting { variable })
}

/// Returns the parsed value of a required variable.
pub fn parsed<T>(
    variable: &'static str,
    value: Option<&String>,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<T, SettingError> {
    let value = required(variable, value)?;
    parse(value).ok_or_else(|| invalid(variable, value))
}

/// Returns the number in a required variable.
pub fn number<T: FromStr>(
    variable: &'static str,
    value: Option<&String>,
) -> Result<T, SettingError> {
    parsed(variable, value, |value| value.parse().ok())
}

/// Returns the error of a variable whose value does not parse.
pub fn invalid(variable: &'static str, value: &str) -> SettingError {
    SettingError::InvalidSetting {
        variable,
        value: value.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_print_the_value_when_the_setting_is_invalid() {
        let error = invalid("ARKAD_JOB_STEP", "run");

        let expected_result =
            "[InvalidSetting] Variable 'ARKAD_JOB_STEP' holds no valid value, Input: 'run'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_say_that_the_variable_is_unset_when_the_setting_is_missing() {
        let error = SettingError::MissingSetting {
            variable: "ARKAD_PLAN",
        };

        let expected_result = "[MissingSetting] Variable 'ARKAD_PLAN' is unset";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}
