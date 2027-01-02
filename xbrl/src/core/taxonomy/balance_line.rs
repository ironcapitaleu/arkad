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
/// [`add_balance_lines`](crate::core::balance_line::add_balance_lines) applies it.
/// [`add_split_lines`](crate::core::entity_split::add_split_lines) applies its `split`, and
/// [`add_closing_balances`](crate::core::closing_balance::add_closing_balances) and
/// [`move_outside_lines`](crate::core::closing_balance::move_outside_lines) apply its `closing`.
/// [`find_unreported_cash`](crate::core::unreported_cash::find_unreported_cash) proves with it that the filer has only the extra
/// amount.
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
    /// The word of the extra amount in lowercase, without spaces. In
    /// [`add_balance_lines`](crate::core::balance_line::add_balance_lines), an element whose name contains the word stops the rule
    /// without a further proof, also an element of the filer. In
    /// [`find_unreported_cash`](crate::core::unreported_cash::find_unreported_cash), a name that starts with the word can be the
    /// extra amount.
    pub extra_word: &'static str,
    /// The elements that report nothing but an extra amount that the line can hold. Only such an amount is subtracted.
    pub extras_of_line: Vec<ConceptName>,
    /// The word in lowercase that a label of a line contains if the line holds the extra amount, for example `restricted`.
    /// [`find_unreported_cash`](crate::core::unreported_cash::find_unreported_cash) also looks for it in the name of an element, and
    /// its place before or after `word` decides.
    pub extra_label_word: &'static str,
    /// The starts of the names of elements that contain the word, but report no extra amount alone.
    pub ignored_starts: &'static [&'static str],
    /// The groups of entities that a filer can report the standard concept for, or `None` if the concept has no such split.
    pub split: Option<EntitySplit>,
    /// The lines whose sum can be the closing balance of the cash flow statement, or `None` if the concept has no such balance.
    pub closing: Option<ClosingBalance>,
}

/// The parts of a line of the balance sheet, and the closing balance of the cash flow statement that says which parts count.
///
/// [`add_closing_balances`](crate::core::closing_balance::add_closing_balances) and
/// [`move_outside_lines`](crate::core::closing_balance::move_outside_lines) apply it. For example, one bank counts
/// its deposits in other banks as cash, and another bank does not.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct ClosingBalance {
    /// The ID of the rule, of the kind [`RuleId::CLOSING_BALANCE_KIND`].
    pub rule: RuleId,
    /// The part that always counts.
    pub line: ConceptName,
    /// The parts that count only if the closing balance holds them.
    pub others: Vec<ConceptName>,
    /// The elements of the closing balance, in priority order.
    pub closings: Vec<ConceptName>,
    /// The part that gets another standard concept if the balance leaves it out.
    pub outside: OutsideLine,
}

/// A line that belongs to a balance at some filers, and stands next to it at others.
///
/// [`move_outside_lines`](crate::core::closing_balance::move_outside_lines) applies it. For example, the deposits in
/// banks are a part of the cash, or a line of their own.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct OutsideLine {
    /// The ID of the rule, of the kind [`RuleId::OUTSIDE_LINE_KIND`].
    pub rule: RuleId,
    /// The element of the line. It is one of [`ClosingBalance::others`].
    pub line: ConceptName,
    /// The standard concept of the line as a part of the balance.
    pub inside: CanonicalElementKind,
    /// The standard concept of the line next to the balance.
    pub outside: CanonicalElementKind,
}

/// The groups of entities that a filer can report a line of the balance sheet for, instead of one line for all.
///
/// [`add_split_lines`](crate::core::entity_split::add_split_lines) applies it. For example, a manager of funds
/// reports its cash without the consolidated funds, and the cash of the funds.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct EntitySplit {
    /// The ID of the rule, of the kind [`RuleId::ENTITY_SPLIT_KIND`].
    pub rule: RuleId,
    /// The ID of the rule for the sum of the members, of the kind [`RuleId::ENTITY_SUM_KIND`].
    pub sum_rule: RuleId,
    /// The element that each member reports.
    pub concept: ConceptName,
    /// The axis of the members, without a prefix.
    pub axis: &'static str,
    /// The start of the name of the member that leaves the entities out.
    pub start: &'static str,
    /// The word in the name of an element that leaves the entities out, although one of [`Self::apart_words`] is in the name.
    pub without_word: &'static str,
    /// The members that stand for one entity of the filer alone, such as the parent company. They are no part of the sum.
    pub alone_members: &'static [&'static str],
    /// The members whose amounts can add up to the line, such as a manufacturing group and a finance group.
    pub sum_members: &'static [&'static str],
    /// The words in the name of a member or an element for entities apart from the line, such as consolidated funds. An extra
    /// amount of such a member is no part of the line.
    pub apart_words: &'static [&'static str],
    /// The elements of the extra amount in the wider element, in priority order, for example restricted cash. Only the
    /// first with a value other than zero counts.
    pub extras: Vec<ConceptName>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_outside_line() {
        implements_auto_traits::<OutsideLine>();
    }

    #[test]
    const fn should_implement_auto_traits_for_closing_balance() {
        implements_auto_traits::<ClosingBalance>();
    }
}
