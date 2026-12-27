//! # Balance Line Rules
//!
//! Provides the [`BalanceLineRules`] trait, which a plug-in implements next to [`Taxonomy`] to find a line of the
//! balance sheet that the filer reports with a wider element.
//!
//! The rules are data. The core runs them, so it names no concept of a taxonomy.

use serde::Serialize;

use super::Taxonomy;
use crate::core::concept::ConceptName;
use crate::core::elements::CanonicalElementKind;
use crate::core::rule::RuleId;
use crate::core::scope::Scope;

/// The rules that find a line of the balance sheet that the filer reports with a wider element.
///
/// A plug-in without such rules does not implement this trait.
///
/// # Required Traits
///
/// - [`Taxonomy`]: a candidate carries the release of its plug-in, and the registry routes by the families of
///   the plug-in.
pub trait BalanceLineRules: Taxonomy {
    /// Returns the rules, at most one per standard concept.
    fn balance_line_rules(&self) -> &[BalanceLineRule];
}

/// The rule that takes a wider element as one standard concept, if the balance sheet has it as a line.
///
/// [`add_balance_lines`](crate::core::balance_line::add_balance_lines) applies it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct BalanceLineRule {
    /// The standard concept.
    pub element: CanonicalElementKind,
    /// The ID of the rule, of the kind [`RuleId::BALANCE_LINE_KIND`].
    pub rule: RuleId,
    /// The wider elements in priority order. Each holds the standard concept and an extra amount, for example
    /// cash with restricted cash.
    pub lines: Vec<ConceptName>,
    /// The scope of the value: it can hold the extra amount. So the value gives way to a filed total without a
    /// scope of an older filing.
    pub scope: Scope,
    /// The totals of the balance sheet that can hold the line.
    pub totals: Vec<ConceptName>,
    /// The elements that hold a share of the standard concept. As another line of the same total, such an element
    /// shows that the line is not the whole.
    pub shares: Vec<ConceptName>,
    /// The word of the standard concept in lowercase, for example `cash`. An element whose name contains the word can also be
    /// the line, if its value equals the one of a wider element.
    pub word: &'static str,
    /// The word of the extra amount in lowercase, without spaces. An element whose name contains the word reports
    /// the extra amount, also an element of the filer.
    pub extra_word: &'static str,
    /// The starts of the names of elements that contain the word, but report no extra amount alone.
    pub ignored_starts: &'static [&'static str],
}
