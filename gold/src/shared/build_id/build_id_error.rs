//! # Build ID Error
//!
//! Provides the [`BuildIdError`] for a text that is not a [`BuildId`](super::BuildId).

use std::fmt::{self, Display, Formatter};

use thiserror::Error;

/// The error for a text that is not a [`BuildId`](super::BuildId).
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[error("[InvalidBuildId] Invalid build ID, Reason: '{reason}', Input: '{invalid_input}'")]
pub struct BuildIdError {
    /// The rule that the text breaks.
    pub reason: InvalidBuildIdReason,
    /// The text that is not a build ID.
    pub invalid_input: String,
}

impl BuildIdError {
    /// Creates a [`BuildIdError`] for the input and the rule it breaks.
    #[must_use]
    pub fn new(reason: InvalidBuildIdReason, invalid_input: impl Into<String>) -> Self {
        Self {
            reason,
            invalid_input: invalid_input.into(),
        }
    }
}

/// The rule of a build ID that a text breaks.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InvalidBuildIdReason {
    /// The text is empty.
    Empty,
    /// The text holds the character, which is not an ASCII letter, a digit, `-`, or `_`.
    ForbiddenCharacter(char),
}

impl Display for InvalidBuildIdReason {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("The text is empty"),
            Self::ForbiddenCharacter(character) => write!(
                f,
                "The text holds a character other than an ASCII letter, a digit, a hyphen, or an underscore: {character}"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_name_the_character_and_the_input_when_displaying_a_forbidden_character() {
        let error = BuildIdError::new(InvalidBuildIdReason::ForbiddenCharacter('/'), "run/1");

        let expected_result = "[InvalidBuildId] Invalid build ID, Reason: 'The text holds a character other than an ASCII letter, a digit, a hyphen, or an underscore: /', Input: 'run/1'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_build_id_error() {
        implements_auto_traits::<BuildIdError>();
    }
}
