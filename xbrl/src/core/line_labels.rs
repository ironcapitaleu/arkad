//! # Line Labels
//!
//! Provides [`LineLabels`], the labels that a filing gives the totals and lines of its filed sums, and its earnings per
//! share.

use std::collections::{BTreeMap, BTreeSet};

use super::concept::ConceptName;

/// The labels that a filing gives the totals and lines of its filed sums, and its earnings per share. An example is
/// `Purchases of restaurant businesses`.
///
/// The name of an element is often more general than the line. The label says what the filer reports in it.
///
/// # Examples
///
/// ```
/// use xbrl::core::concept::{ConceptName, NamespaceFamily};
/// use xbrl::core::line_labels::LineLabels;
///
/// let line = ConceptName::new(NamespaceFamily::new("us-gaap")?, "PaymentsToAcquireProductiveAssets")?;
///
/// let expected_result = vec!["Asset acquisitions"];
///
/// let labels = LineLabels::from_iter([(line.clone(), "Asset acquisitions".to_owned())]);
/// let result: Vec<&str> = labels.of(&line).collect();
///
/// assert_eq!(result, expected_result);
/// # Ok::<(), xbrl::core::invalid_value::InvalidValue>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineLabels(BTreeMap<ConceptName, BTreeSet<String>>);

impl LineLabels {
    /// Returns the labels of `line` in alphabetical order, or nothing if the filing gives it none.
    pub fn of(&self, line: &ConceptName) -> impl Iterator<Item = &str> {
        self.0.get(line).into_iter().flatten().map(String::as_str)
    }
}

impl FromIterator<(ConceptName, String)> for LineLabels {
    fn from_iter<T: IntoIterator<Item = (ConceptName, String)>>(labels: T) -> Self {
        let mut lines: BTreeMap<ConceptName, BTreeSet<String>> = BTreeMap::new();
        for (line, label) in labels {
            lines.entry(line).or_default().insert(label);
        }
        Self(lines)
    }
}
