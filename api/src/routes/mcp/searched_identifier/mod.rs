//! # Searched Identifier
//!
//! Provides [`SearchedIdentifier`], a text that has the form of an identifier, and its
//! [`IdentifierKind`].

use std::fmt::{self, Display, Formatter};

/// How many characters before a suffix, such as `7203` in `7203.T`, a ticker has at most.
const MAX_TICKER_ROOT: usize = 6;

/// The kind of an identifier, as the form of a text shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentifierKind {
    /// The number that the SEC gives a company.
    Cik,
    /// The symbol of a listing on an exchange.
    Ticker,
    /// The Legal Entity Identifier of ISO 17442, which names a company.
    Lei,
    /// The International Securities Identification Number of ISO 6166, which names a security.
    Isin,
    /// The Financial Instrument Global Identifier, which names a security or a listing.
    Figi,
    /// The number that CUSIP Global Services gives a security.
    Cusip,
}

impl IdentifierKind {
    /// Returns the kind that `text` has the form of, or `None` if it has the form of a name.
    ///
    /// The form proves no more than that, and `APPLE` has the form of a ticker. The check
    /// digits do not count.
    fn of(text: &str) -> Option<Self> {
        let is_code = text
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit());
        let ends_with_digits = |count: usize| {
            text.bytes()
                .rev()
                .take(count)
                .all(|byte| byte.is_ascii_digit())
        };
        let starts_with_letters = |count: usize| {
            text.bytes()
                .take(count)
                .all(|byte| byte.is_ascii_uppercase())
        };
        match text.len() {
            9 if is_code && !starts_with_letters(2) && ends_with_digits(1) => Some(Self::Cusip),
            1..=10 if text.bytes().all(|byte| byte.is_ascii_digit()) => Some(Self::Cik),
            20 if is_code && ends_with_digits(2) => Some(Self::Lei),
            12 if is_code && text.starts_with("BBG") && ends_with_digits(1) => Some(Self::Figi),
            12 if is_code && starts_with_letters(2) && ends_with_digits(1) => Some(Self::Isin),
            _ if is_ticker(text) => Some(Self::Ticker),
            _ => None,
        }
    }

    /// Returns whether the list of companies holds identifiers of this kind.
    #[must_use]
    pub const fn is_listed(self) -> bool {
        matches!(self, Self::Cik | Self::Ticker)
    }
}

impl Display for IdentifierKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Cik => "CIK",
            Self::Ticker => "ticker",
            Self::Lei => "LEI",
            Self::Isin => "ISIN",
            Self::Figi => "FIGI",
            Self::Cusip => "CUSIP",
        })
    }
}

/// Returns whether `text` is one to five capital letters, such as `SAP`, or has a suffix of one to
/// three capital letters for a share class or an exchange, such as `BRK.B` or `7203.T`.
fn is_ticker(text: &str) -> bool {
    let is_letters = |part: &str, most: usize| {
        (1..=most).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_uppercase())
    };
    text.split_once(['.', '/', '-']).map_or_else(
        || is_letters(text, 5),
        |(root, suffix)| {
            (1..=MAX_TICKER_ROOT).contains(&root.len())
                && root
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
                && is_letters(suffix, 3)
        },
    )
}

/// A text of a call that has the form of an identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchedIdentifier {
    kind: IdentifierKind,
    value: String,
}

impl SearchedIdentifier {
    /// Reads `text` as an identifier, or returns `None` if it has the form of a name. It ignores
    /// spaces at both ends.
    ///
    /// Nine digits are a CUSIP, so look for a company with this CIK before you read the text.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use api::routes::mcp::SearchedIdentifier;
    ///
    /// let text = " SAP ";
    ///
    /// let expected_result = Some("ticker 'SAP'".to_owned());
    ///
    /// let result = SearchedIdentifier::read(text).map(|identifier| identifier.to_string());
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let value = text.trim();
        IdentifierKind::of(value).map(|kind| Self {
            kind,
            value: value.to_owned(),
        })
    }

    /// Returns the kind.
    #[must_use]
    pub const fn kind(&self) -> IdentifierKind {
        self.kind
    }
}

impl Display for SearchedIdentifier {
    /// Writes the kind and the value, such as `ticker 'SAP'`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} '{}'", self.kind, self.value)
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_searched_identifier() {
        implements_auto_traits::<SearchedIdentifier>();
    }

    #[test]
    const fn should_implement_auto_traits_for_identifier_kind() {
        implements_auto_traits::<IdentifierKind>();
    }

    #[test]
    fn should_read_a_cusip_for_each_form_of_a_cusip() {
        let texts = ["037833100", "38259P508", "G1151C101"];

        let expected_result = [Some(IdentifierKind::Cusip); 3];

        let result = texts.map(IdentifierKind::of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_kind_for_each_form_of_an_identifier() {
        let texts = [
            "320193",
            "HWUPKR0MPOU8FGXBT394",
            "US0378331005",
            "BBG000B9XRY4",
        ];

        let expected_result = [
            Some(IdentifierKind::Cik),
            Some(IdentifierKind::Lei),
            Some(IdentifierKind::Isin),
            Some(IdentifierKind::Figi),
        ];

        let result = texts.map(IdentifierKind::of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_a_ticker_for_each_form_of_a_ticker() {
        let texts = ["F", "SAP", "GOOGL", "BRK.B", "BRK-B", "SAP.DE", "7203.T"];

        let expected_result = [Some(IdentifierKind::Ticker); 7];

        let result = texts.map(IdentifierKind::of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_no_identifier_for_a_name() {
        let texts = [
            "",
            "Apple",
            "sap",
            "H&R",
            "3M",
            "NVIDIA",
            "COCA COLA CO",
            "Coca-Cola",
            "T-MOBILE",
            "Société",
        ];

        let expected_result = [None; 10];

        let result = texts.map(IdentifierKind::of);

        assert_eq!(result, expected_result);
    }
}
