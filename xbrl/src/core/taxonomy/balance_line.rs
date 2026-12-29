//! # Balance Line Rules
//!
//! Provides the [`BalanceLineRules`] trait, which a plug-in implements next to [`Taxonomy`] to find a line of the
//! balance sheet that the filer reports with another element, or only per group of entities.
//!
//! The rules are data. The core runs them, so it names no concept of a taxonomy.

use serde::Serialize;

use super::Taxonomy;
use crate::core::concept::ConceptName;
use crate::core::elements::CanonicalElementKind;
use crate::core::rule::RuleId;
use crate::core::scope::Scope;

/// The rules that find a line of the balance sheet that the filer reports with another element, or only per group of
/// entities.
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

/// The rule that takes a line of the balance sheet with another element, or only per group of entities, as one standard
/// concept.
///
/// [`add_balance_lines`](crate::core::balance_line::add_balance_lines) applies it, and
/// [`add_split_lines`](crate::core::entity_split::add_split_lines) applies its `split`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct BalanceLineRule {
    /// The standard concept.
    pub element: CanonicalElementKind,
    /// The ID of the rule, of the kind [`RuleId::BALANCE_LINE_KIND`].
    pub rule: RuleId,
    /// The ID of the rule for a line less the filed extra amount, of the kind [`RuleId::NET_BALANCE_LINE_KIND`].
    pub net_rule: RuleId,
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
    /// The words in lowercase of an element that contains [`Self::extra_word`], but does not report the extra amount alone, for
    /// example `investment`.
    pub inexact_extra_words: &'static [&'static str],
    /// The word in lowercase that a label of a line contains if the line holds the extra amount, for example `restricted`.
    pub extra_label_word: &'static str,
    /// The starts of the names of elements that contain the word, but report no extra amount alone.
    pub ignored_starts: &'static [&'static str],
    /// The groups of entities that a filer can report the standard concept for, or `None` if the concept has no such split.
    pub split: Option<EntitySplit>,
}

/// The two parts of a line of the balance sheet: the filer without some consolidated entities, and these entities.
///
/// [`add_split_lines`](crate::core::entity_split::add_split_lines) applies it. For example, a manager of funds
/// reports its cash without the consolidated funds, and the cash of the funds.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct EntitySplit {
    /// The ID of the rule, of the kind [`RuleId::ENTITY_SPLIT_KIND`].
    pub rule: RuleId,
    /// The element that each member reports.
    pub concept: ConceptName,
    /// The axis of the members, without a prefix.
    pub axis: &'static str,
    /// The start of the name of the member that leaves the entities out.
    pub start: &'static str,
    /// The members that are no part of the sum, such as the parent company alone.
    pub ignored_members: &'static [&'static str],
    /// The elements of the extra amount in the wider element, in priority order, for example restricted cash. Only the
    /// first with a value counts.
    pub extras: Vec<ConceptName>,
}
