//! # Build ID
//!
//! Provides the [`BuildId`] that names the build of one release.
//!
//! ## Modules
//!
//! - [`build_id_error`]: The [`BuildIdError`] for a text that is not a build ID.

use std::fmt::{self, Display, Formatter};

pub mod build_id_error;

pub use build_id_error::{BuildIdError, InvalidBuildIdReason};

/// The ID of the build that a release holds, such as the execution ID of the workflow that built
/// the files.
///
/// The ID is part of the object names of the release, so it holds only ASCII letters, digits,
/// `-`, and `_`, and at least one of them.
///
/// # Examples
///
/// ```rust
/// use gold::shared::BuildId;
///
/// let text = "5d0f6c1e-8a4b-4f43-9a51-0c6b2f3e7d21";
///
/// let expected_result = "5d0f6c1e-8a4b-4f43-9a51-0c6b2f3e7d21";
///
/// let build_id = BuildId::new(text).expect("Given a UUID, the build ID should always be valid");
/// let result = build_id.as_str();
///
/// assert_eq!(result, expected_result);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BuildId(String);

impl BuildId {
    /// Creates a [`BuildId`] from the text.
    ///
    /// # Errors
    ///
    /// Returns a [`BuildIdError`] if the text is empty ([`InvalidBuildIdReason::Empty`]), or if it
    /// holds a character other than an ASCII letter, a digit, `-`, or `_`
    /// ([`InvalidBuildIdReason::ForbiddenCharacter`]).
    pub fn new(text: &str) -> Result<Self, BuildIdError> {
        if text.is_empty() {
            return Err(BuildIdError::new(InvalidBuildIdReason::Empty, text));
        }
        if let Some(character) = text.chars().find(|character| {
            !(character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
        }) {
            return Err(BuildIdError::new(
                InvalidBuildIdReason::ForbiddenCharacter(character),
                text,
            ));
        }
        Ok(Self(text.to_owned()))
    }

    /// Returns the ID as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Display for BuildId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_create_build_id_when_text_is_a_uuid() {
        let text = "5d0f6c1e-8a4b-4f43-9a51-0c6b2f3e7d21";

        let expected_result = Ok(BuildId("5d0f6c1e-8a4b-4f43-9a51-0c6b2f3e7d21".to_owned()));

        let result = BuildId::new(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_text_is_empty() {
        let text = "";

        let expected_result = Err(BuildIdError::new(InvalidBuildIdReason::Empty, ""));

        let result = BuildId::new(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_text_holds_a_slash() {
        let text = "run/1";

        let expected_result = Err(BuildIdError::new(
            InvalidBuildIdReason::ForbiddenCharacter('/'),
            "run/1",
        ));

        let result = BuildId::new(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_display_the_text_for_a_build_id() {
        let build_id = BuildId("run_1".to_owned());

        let expected_result = "run_1";

        let result = build_id.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_build_id() {
        implements_auto_traits::<BuildId>();
    }
}
