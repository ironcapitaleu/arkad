//! # File Kind
//!
//! Provides the [`FileKind`] that names one of the four kinds of file.

use std::fmt::{self, Display, Formatter};

/// The kind of a file, which picks its schema and its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileKind {
    /// The list of companies at `companies.json`.
    Companies,
    /// The screener at `screener.json`.
    Screener,
    /// The file of one company at `companies/<cik>.json`.
    Company,
    /// The statement rows of each industry template at `layouts.json`.
    Layouts,
}

impl FileKind {
    /// Returns the kind that the text names, such as `company`, or `None` for an unknown text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "companies" => Some(Self::Companies),
            "screener" => Some(Self::Screener),
            "company" => Some(Self::Company),
            "layouts" => Some(Self::Layouts),
            _ => None,
        }
    }

    /// Returns the name of the kind, as the files table writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Companies => "companies",
            Self::Screener => "screener",
            Self::Company => "company",
            Self::Layouts => "layouts",
        }
    }
}

impl Display for FileKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_return_the_company_kind_when_the_text_is_company() {
        let text = "company";

        let expected_result = Some(FileKind::Company);

        let result = FileKind::parse(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_text_is_an_unknown_kind() {
        let text = "segments";

        let expected_result = None;

        let result = FileKind::parse(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_name_of_the_table_when_displaying_a_kind() {
        let kind = FileKind::Screener;

        let expected_result = "screener";

        let result = kind.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_file_kind() {
        implements_auto_traits::<FileKind>();
    }
}
