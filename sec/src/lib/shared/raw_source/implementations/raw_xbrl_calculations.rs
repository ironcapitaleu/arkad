//! # Raw XBRL Calculations
//!
//! Provides [`RawXbrlCalculations`], the [`RawSource`] marker for the
//! calculation file of one filing.

use crate::shared::raw_source::traits::{RawFileSource, RawSource};

/// Marks the calculation file of one filing, as the SEC returns it: the `_cal.xml` file, or the `.xsd`
/// file if the folder holds no `_cal.xml`.
///
/// It says which concepts of the company add up to which.
/// A `.xsd` can hold no such sums.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RawXbrlCalculations;

impl RawSource for RawXbrlCalculations {
    const DOCUMENT_TYPE: &'static str = "raw_xbrl_calculations";
    const DOCUMENT_TYPE_VERSION: u32 = 1;
}

impl RawFileSource for RawXbrlCalculations {}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_raw_file_source<T: RawFileSource>() {}
    #[test]
    const fn should_implement_raw_file_source_for_raw_xbrl_calculations() {
        implements_raw_file_source::<RawXbrlCalculations>();
    }

    const fn implements_raw_source<T: RawSource>() {}
    #[test]
    const fn should_implement_raw_source_for_raw_xbrl_calculations() {
        implements_raw_source::<RawXbrlCalculations>();
    }

    #[test]
    fn should_name_the_raw_xbrl_calculations_document_type_for_raw_xbrl_calculations() {
        let expected_result = "raw_xbrl_calculations";

        let result = RawXbrlCalculations::DOCUMENT_TYPE;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_document_type_version_one_for_raw_xbrl_calculations() {
        let expected_result = 1;

        let result = RawXbrlCalculations::DOCUMENT_TYPE_VERSION;

        assert_eq!(result, expected_result);
    }
}
