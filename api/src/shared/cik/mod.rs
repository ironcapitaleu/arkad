//! # CIK
//!
//! Provides [`Cik`], the number that the SEC gives a company.
//!
//! ## Modules
//!
//! - [`invalid_cik`]: The [`InvalidCik`] for a string that is not a CIK.

use std::fmt::{self, Display, Formatter};

use serde::{Deserialize, Serialize};

pub mod invalid_cik;

pub use invalid_cik::InvalidCik;

/// How many digits the text of a [`Cik`] has.
const CIK_LENGTH: usize = 10;

/// The number that the SEC gives a company, with leading zeros to ten digits.
///
/// It stays the same when the name or the ticker of the company changes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct Cik(String);

impl Cik {
    /// Creates a [`Cik`] from 1 to 10 digits. It ignores spaces at both ends.
    ///
    /// # Errors
    ///
    /// Returns an [`InvalidCik`] if the text holds another character than a digit, no digit, or
    /// more than ten digits.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use api::shared::cik::Cik;
    ///
    /// let value = "320193";
    ///
    /// let expected_result = Ok("0000320193".to_owned());
    ///
    /// let result = Cik::parse(value).map(|cik| cik.to_string());
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    pub fn parse(value: &str) -> Result<Self, InvalidCik> {
        let digits = value.trim();
        let is_cik = (1..=CIK_LENGTH).contains(&digits.len())
            && digits.bytes().all(|byte| byte.is_ascii_digit());
        if is_cik {
            Ok(Self(format!("{digits:0>CIK_LENGTH$}")))
        } else {
            Err(InvalidCik::new(value))
        }
    }

    /// Returns the ten digits.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Cik {
    type Error = InvalidCik;

    fn try_from(value: String) -> Result<Self, InvalidCik> {
        Self::parse(&value)
    }
}

impl Display for Cik {
    /// Writes the ten digits.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_cik() {
        implements_auto_traits::<Cik>();
    }

    #[test]
    fn should_fail_when_cik_holds_a_letter() {
        let value = "32019A";

        let expected_result = Err(InvalidCik::new("32019A"));

        let result = Cik::parse(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_cik_is_empty() {
        let value = " ";

        let expected_result = Err(InvalidCik::new(" "));

        let result = Cik::parse(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_cik_has_eleven_digits() {
        let value = "00000320193";

        let expected_result = Err(InvalidCik::new("00000320193"));

        let result = Cik::parse(value);

        assert_eq!(result, expected_result);
    }
}
