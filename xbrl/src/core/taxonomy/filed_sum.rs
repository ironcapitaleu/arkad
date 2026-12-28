//! # Filed Sum Rules
//!
//! Provides the [`FiledSumRules`] trait, which a plug-in implements next to [`Taxonomy`] to find the lines of a
//! standard concept in the calculation linkbase of the filer.
//!
//! The rules are data. The core runs them, so it names no concept of a taxonomy.

use serde::Serialize;

use super::Taxonomy;
use crate::core::concept::ConceptName;
use crate::core::elements::CanonicalElementKind;
use crate::core::rule::RuleId;

/// The rules that find the lines of a standard concept in the calculation linkbase of the filer.
///
/// A plug-in without such rules does not implement this trait.
///
/// # Required Traits
///
/// - [`Taxonomy`]: a candidate carries the release of its plug-in, and the registry routes by the families of
///   the plug-in.
pub trait FiledSumRules: Taxonomy {
    /// Returns the rules, at most one per standard concept.
    fn filed_sum_rules(&self) -> &[FiledSumRule];
}

/// The rule that finds the lines of one standard concept in the calculation linkbase of the filer.
///
/// [`add_filed_sums`](crate::core::filed_sum::add_filed_sums) applies it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct FiledSumRule {
    /// The standard concept.
    pub element: CanonicalElementKind,
    /// The ID of the rule that adds the counted lines, of the kind [`RuleId::FILED_SUM_KIND`].
    pub sum_rule: RuleId,
    /// The ID of the rule for a statement with no counted line, of the kind
    /// [`RuleId::NONE_REPORTED_KIND`].
    pub none_rule: RuleId,
    /// The standard concept of the section that holds the lines, for example the investing cash flow.
    pub section: CanonicalElementKind,
    /// The totals of the section that holds the lines, for example the investing cash flow.
    pub section_totals: Vec<ConceptName>,
    /// The total of the section for the discontinued operations only. It is not in `section_totals`, because its lines do
    /// not prove the whole section. A value of it still shows that the statement has the section.
    pub discontinued_total: ConceptName,
    /// The concepts that mark the sum of the whole statement: a parent that has one of them as a child and is not
    /// one itself.
    pub statement_marks: Vec<ConceptName>,
    /// The words that sort the lines.
    pub words: LineWords,
}

/// The words that sort a line of a filed sum by the name of its element.
///
/// Every word is in lowercase and matches any part of the name in lowercase. So the words sort the elements
/// of the taxonomy and the elements of the filer alike. If a name counts only through a word of `general`, the labels
/// of the filer decide, with `other_purchases`, `counted_labels`, and the other words of `counted`. If a name is
/// unclear, [`sort_unclear`](Self::sort_unclear) can read more.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct LineWords {
    /// The words that the sort removes from a name or a label first, because they name the section or a purchase that
    /// the line leaves out.
    pub ignored: &'static [&'static str],
    /// The words that begin the part of a name that says what the amount leaves out, for example "net of".
    pub left_out_starts: &'static [&'static str],
    /// The first words of the name of a payment. If the statement has no line of the section, such a name can still show
    /// a purchase.
    pub payment_starts: &'static [&'static str],
    /// The words of a line of another section of the statement.
    pub other_sections: &'static [&'static str],
    /// The first words of a line that is not counted if it is cash in.
    pub cash_in_starts: &'static [&'static str],
    /// The first words of a net line. It begins with a word of `cash_in_starts`, but can hide a purchase.
    pub net_starts: &'static [&'static str],
    /// The words of a counted line.
    pub counted: &'static [&'static str],
    /// The words that make a line with a counted word unclear.
    pub not_counted: &'static [&'static str],
    /// The words that make any other line unclear.
    pub unclear: &'static [&'static str],
    /// The words of a line that is certainly not counted.
    pub known: &'static [&'static str],
    /// The words of `counted` that are too general to say what the filer bought. The labels of the filer decide.
    pub general: &'static [&'static str],
    /// The words of a label that names the purchase of a business or of another asset that does not count.
    pub other_purchases: &'static [&'static str],
    /// The words of a label that names a counted line, next to `counted`.
    pub counted_labels: &'static [&'static str],
    /// The words of a label that count a line with an unclear name, next to `counted_labels`.
    pub counted_unclear_labels: &'static [&'static str],
    /// The words of a label that show that a line with an unclear name does not count. A longer word stands before a word
    /// that it holds.
    pub other_labels: &'static [&'static str],
    /// The words that keep a label unclear, next to `unclear`. In one label, such a word also stops the zero of the line,
    /// except for a word of `vague_labels` that the name has too, if the label has no counted word. A word inside a word of
    /// `other_labels` does not count.
    pub unclear_labels: &'static [&'static str],
    /// The words of `unclear_labels` that name no asset, such as "other". A label file can repeat them from the name.
    pub vague_labels: &'static [&'static str],
    /// The words of a label that can name a purchase next to a word of `other_labels`. They stop the zero, but not a counted
    /// word.
    pub possible_purchases: &'static [&'static str],
    /// The whole labels, without spaces and signs, of a line that the filer itself calls the standard concept.
    pub own_total_labels: &'static [&'static str],
    /// The words that name an investment if the filer has a line with a label of `own_total_labels`. A longer word stands
    /// before a word that it holds.
    pub beside_own_total: &'static [&'static str],
}

/// What the name of a line says about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum LineSort {
    /// The line counts for the standard concept.
    Counted,
    /// The line is certainly something else.
    NotCounted,
    /// The name does not say if the line counts, for example "other".
    Unclear,
}

impl LineWords {
    /// Returns `true` if `name`, the local name of an element, is a line of another section of the statement.
    #[must_use]
    pub fn is_other_section(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        has_a_word(&name, self.other_sections)
    }

    /// Returns what `name`, the local name of an element, says about its line. `is_cash_out` tells if the line
    /// lowers the cash. A name with no word of the lists is unclear.
    ///
    /// The first words of cash in decide only for a line that is cash in, because a filer can name a purchase
    /// `ProceedsUsedInPurchaseOf...`.
    #[must_use]
    pub fn sort(&self, name: &str, is_cash_out: bool) -> LineSort {
        let name = self.without_ignored(name);
        let holds = |words: &[&str]| has_a_word(&name, words);
        if !is_cash_out && self.starts_as_cash_in(&name) {
            LineSort::NotCounted
        } else if holds(self.counted) {
            if holds(self.not_counted) {
                LineSort::Unclear
            } else {
                LineSort::Counted
            }
        } else if !holds(self.unclear) && holds(self.known) {
            LineSort::NotCounted
        } else {
            LineSort::Unclear
        }
    }

    /// Returns what [`sort`](Self::sort) returns, but reads `labels`, the labels of the filer for the line, if the name
    /// counts only through a word of `general`.
    ///
    /// Such a line is not counted if a label names another purchase and no label names a counted line. A label with a
    /// word of `general` repeats the name of the element, so it names no other purchase. The words also match across the spaces of a
    /// label.
    #[must_use]
    pub fn sort_labeled<'a>(
        &self,
        name: &str,
        labels: impl Iterator<Item = &'a str>,
        is_cash_out: bool,
    ) -> LineSort {
        let sort = self.sort(name, is_cash_out);
        if sort != LineSort::Counted || self.has_specific_counted_word(&self.without_ignored(name))
        {
            return sort;
        }
        let labels: Vec<String> = labels
            .map(|label| self.without_ignored(&letters_of(label)))
            .collect();
        let names_another_purchase = labels.iter().any(|label| {
            !has_a_word(label, self.general) && has_a_word(label, self.other_purchases)
        });
        if names_another_purchase && !labels.iter().any(|label| self.labels_a_counted_line(label)) {
            LineSort::NotCounted
        } else {
            sort
        }
    }

    /// Returns what a line with an unclear name is, if the rest of the filing says more. `labels` are the labels of the
    /// filer for the line.
    ///
    /// - **The kept part:** a word of `left_out_starts` begins the part of the name that says what the amount leaves out.
    ///   The line counts if the part before it has a counted word and no word of `not_counted`.
    /// - **The labels:** otherwise the words for labels sort the name and each label. If none of them is clear, or if two of
    ///   them disagree, the line stays unclear. If the name or a label has a word of `possible_purchases`, or a label has a
    ///   word of `unclear_labels`, the line can count, but the sort never leaves it out. A word of `vague_labels` that the
    ///   name also has does not have this effect, unless the label also has a counted word. A label with a counted word
    ///   that the name lacks also has this effect.
    #[must_use]
    pub fn sort_unclear<'a>(
        &self,
        name: &str,
        labels: impl Iterator<Item = &'a str>,
        is_cash_out: bool,
    ) -> LineSort {
        if self.sort(self.kept_part(&name.to_lowercase()), is_cash_out) == LineSort::Counted {
            return LineSort::Counted;
        }
        let name = letters_of(name);
        let labels: Vec<String> = labels.map(letters_of).collect();
        let can_hide_a_purchase = is_cash_out
            && (self.has_a_word_outside_others(&name, self.possible_purchases)
                || labels
                    .iter()
                    .any(|label| self.can_hide_a_purchase(label, &name)));
        let mut sorts = std::iter::once(&name)
            .chain(&labels)
            .map(|text| self.sort_label(text, is_cash_out))
            .filter(|sort| *sort != LineSort::Unclear);
        match sorts.next() {
            Some(LineSort::NotCounted) if can_hide_a_purchase => LineSort::Unclear,
            Some(first) if sorts.all(|sort| sort == first) => first,
            _ => LineSort::Unclear,
        }
    }

    /// Returns what `label`, the letters of a label, says about a line with an unclear name.
    ///
    /// A word of `unclear` or `unclear_labels` can hide a purchase, so it keeps the label unclear.
    /// A word of `possible_purchases` keeps it unclear only if the label has no counted word.
    /// A counted word inside a word of `other_labels` does not count, such as `realestate` in "real estate loan".
    fn sort_label(&self, label: &str, is_cash_out: bool) -> LineSort {
        let label = self.without_ignored(label);
        let rest = without_words(&label, self.other_labels);
        if !is_cash_out && self.starts_as_cash_in(&label) {
            LineSort::NotCounted
        } else if has_a_word(&rest, self.unclear_labels) || has_a_word(&label, self.unclear) {
            LineSort::Unclear
        } else if self.names_a_counted_line(&label) {
            if has_a_word(&label, self.not_counted) {
                LineSort::Unclear
            } else {
                LineSort::Counted
            }
        } else if rest == label || has_a_word(&rest, self.possible_purchases) {
            LineSort::Unclear
        } else {
            LineSort::NotCounted
        }
    }

    /// Returns `true` if `label`, without the ignored words, has a counted word before the part that it leaves out.
    fn names_a_counted_line(&self, label: &str) -> bool {
        let kept = self.kept_part(label);
        self.has_specific_counted_word(self.kept_part(&without_words(label, self.other_labels)))
            || has_a_word(kept, self.counted_labels)
            || has_a_word(kept, self.counted_unclear_labels)
    }

    /// Returns `true` if `label` can name a purchase that another label of the line `name` leaves out.
    fn can_hide_a_purchase(&self, label: &str, name: &str) -> bool {
        let own_words = self.without_ignored(name);
        let is_new = |word: &&str| !self.vague_labels.contains(word) || !own_words.contains(*word);
        let new_words: Vec<&str> = self.unclear_labels.iter().copied().filter(is_new).collect();
        let own_rest = without_words(&own_words, self.other_labels);
        let own_kept = self.kept_part(&own_rest);
        let own_counted_words: Vec<&str> = [
            self.counted,
            self.counted_labels,
            self.counted_unclear_labels,
        ]
        .concat()
        .into_iter()
        .filter(|word| own_kept.contains(*word))
        .collect();
        let words = self.without_ignored(label);
        self.has_a_word_outside_others(label, self.possible_purchases)
            || self.has_a_word_outside_others(label, &new_words)
            || self.names_a_counted_line(&without_words(&words, &own_counted_words))
            || (self.has_a_word_outside_others(label, self.unclear_labels)
                && self.names_a_counted_line(&words))
    }

    /// Returns `true` if `text`, a name or a label, has one of `words` outside the words of `other_labels`.
    fn has_a_word_outside_others(&self, text: &str, words: &[&str]) -> bool {
        has_a_word(
            &without_words(&self.without_ignored(text), self.other_labels),
            words,
        )
    }

    /// Returns the part of `name`, in lowercase, before the first word of `left_out_starts`.
    fn kept_part<'n>(&self, name: &'n str) -> &'n str {
        self.left_out_starts
            .iter()
            .filter_map(|start| name.find(start))
            .min()
            .map_or(name, |end| &name[..end])
    }

    /// Returns `true` if one of `labels`, the labels of the filer for a line, is a label of `own_total_labels`.
    #[must_use]
    pub fn is_own_total<'a>(&self, mut labels: impl Iterator<Item = &'a str>) -> bool {
        labels.any(|label| {
            self.own_total_labels
                .contains(&letters_of(label).to_lowercase().as_str())
        })
    }

    /// Returns `true` if `name`, the local name of an element, has a word of `beside_own_total` and no other counted
    /// word.
    #[must_use]
    pub fn is_beside_own_total(&self, name: &str) -> bool {
        let name = self.without_ignored(name);
        let rest = without_words(&name, self.beside_own_total);
        rest != name && !has_a_word(&rest, self.counted)
    }

    /// Returns `true` if `label` has a word of `counted_labels`, or a counted word outside the words of
    /// `other_purchases`. So the word `property` in "intellectual property" does not count.
    fn labels_a_counted_line(&self, label: &str) -> bool {
        let rest = without_words(label, self.other_purchases);
        has_a_word(label, self.counted_labels) || self.has_specific_counted_word(&rest)
    }

    /// Returns `true` if `text` has a counted word that is not general.
    fn has_specific_counted_word(&self, text: &str) -> bool {
        self.counted
            .iter()
            .any(|word| !self.general.contains(word) && text.contains(word))
    }

    /// Returns `true` if `name`, the local name of an element, begins with a word of `cash_in_starts` and with
    /// none of `net_starts`, for example `ProceedsFromSaleOf...`.
    #[must_use]
    pub fn names_cash_in(&self, name: &str) -> bool {
        self.starts_as_cash_in(&self.without_ignored(name))
    }

    /// Returns `true` if `name`, the local name of an element, is the name of a payment for a counted line.
    #[must_use]
    pub fn names_a_counted_payment(&self, name: &str) -> bool {
        let words = self.without_ignored(name);
        self.payment_starts
            .iter()
            .any(|word| words.starts_with(word))
            && has_a_word(&words, self.counted)
    }

    /// Returns `name` in lowercase, without the words of `ignored`.
    fn without_ignored(&self, name: &str) -> String {
        without_words(&name.to_lowercase(), self.ignored)
    }

    /// Returns what [`names_cash_in`](Self::names_cash_in) returns, for a `name` of `without_ignored`.
    fn starts_as_cash_in(&self, name: &str) -> bool {
        let starts = |words: &[&str]| words.iter().any(|word| name.starts_with(word));
        starts(self.cash_in_starts) && !starts(self.net_starts)
    }
}

/// Returns the letters, digits, and `&` signs of `label`.
fn letters_of(label: &str) -> String {
    label
        .chars()
        .filter(|letter| letter.is_alphanumeric() || *letter == '&')
        .collect()
}

/// Returns `text` without the words of `words`, removed in their order.
fn without_words(text: &str, words: &[&str]) -> String {
    words
        .iter()
        .fold(text.to_owned(), |rest, word| rest.replace(word, ""))
}

/// Returns `true` if `text` has a word of `words`.
fn has_a_word(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| text.contains(word))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const WORDS: LineWords = LineWords {
        ignored: &["section"],
        left_out_starts: &["netof"],
        payment_starts: &["purchase"],
        other_sections: &["elsewhere"],
        cash_in_starts: &["proceeds"],
        net_starts: &["proceedspayments"],
        counted: &["gear", "tool"],
        not_counted: &["loan"],
        unclear: &["other"],
        known: &["loan", "share"],
        general: &["gear"],
        other_purchases: &["acquisition", "toolloan"],
        counted_labels: &["t&g"],
        counted_unclear_labels: &["workshop"],
        other_labels: &["toolshare", "trust"],
        unclear_labels: &["ladder", "various"],
        vague_labels: &["various"],
        possible_purchases: &["device"],
        own_total_labels: &["totaltools"],
        beside_own_total: &["gear"],
    };

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_filed_sum_rule() {
        implements_auto_traits::<FiledSumRule>();
    }

    #[test]
    const fn should_implement_auto_traits_for_line_words() {
        implements_auto_traits::<LineWords>();
    }

    #[test]
    const fn should_implement_auto_traits_for_line_sort() {
        implements_auto_traits::<LineSort>();
    }

    #[test]
    fn should_name_cash_in_when_the_name_begins_with_proceeds() {
        let name = "ProceedsFromTools";

        let expected_result = true;

        let result = WORDS.names_cash_in(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_name_cash_in_when_the_name_begins_as_a_net_line() {
        let name = "ProceedsPaymentsForTools";

        let expected_result = false;

        let result = WORDS.names_cash_in(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_a_counted_payment_when_a_purchase_has_a_counted_word() {
        let name = "PurchaseOfTools";

        let expected_result = true;

        let result = WORDS.names_a_counted_payment(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_name_a_counted_payment_when_the_name_does_not_begin_as_a_payment() {
        let name = "AccumulatedDepreciationOfTools";

        let expected_result = false;

        let result = WORDS.names_a_counted_payment(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_the_line_when_a_name_of_cash_in_is_cash_in() {
        let name = "ProceedsFromTools";

        let expected_result = LineSort::NotCounted;

        let result = WORDS.sort(name, false);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_line_when_a_name_of_cash_in_is_cash_out() {
        let name = "ProceedsUsedInPurchaseOfTools";

        let expected_result = LineSort::Counted;

        let result = WORDS.sort(name, true);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_line_when_a_net_line_is_cash_in() {
        let name = "ProceedsPaymentsForTools";

        let expected_result = LineSort::Counted;

        let result = WORDS.sort(name, false);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_a_counted_word_stands_next_to_another_word() {
        let name = "LoanForTools";

        let expected_result = LineSort::Unclear;

        let result = WORDS.sort(name, true);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_only_an_ignored_word_matches() {
        let name = "SectionPayments";

        let expected_result = LineSort::Unclear;

        let result = WORDS.sort(name, true);

        assert_eq!(result, expected_result);
    }

    /// Returns the sort of a line of cash out with `name` and `labels`.
    fn labeled_sort(name: &str, labels: &[&str]) -> LineSort {
        WORDS.sort_labeled(name, labels.iter().copied(), true)
    }

    #[test]
    fn should_not_count_the_line_when_the_label_of_a_general_name_is_another_purchase() {
        let labels = ["Acquisition of Acme"];

        let expected_result = LineSort::NotCounted;

        let result = labeled_sort("PurchaseOfGear", &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_line_when_one_label_of_a_general_name_has_a_counted_word() {
        let labels = ["Acquisition of Acme", "Acquisition of tools"];

        let expected_result = LineSort::Counted;

        let result = labeled_sort("PurchaseOfGear", &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_line_when_a_label_repeats_the_general_word() {
        let labels = ["Purchase of gear"];

        let expected_result = LineSort::Counted;

        let result = labeled_sort("PurchaseOfGear", &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_the_line_when_only_a_label_of_another_purchase_has_the_counted_word() {
        let labels = ["Tool loan"];

        let expected_result = LineSort::NotCounted;

        let result = labeled_sort("PurchaseOfGear", &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_the_line_when_one_label_only_repeats_the_general_word() {
        let labels = ["Acquisition of Acme", "Purchase of gear"];

        let expected_result = LineSort::NotCounted;

        let result = labeled_sort("PurchaseOfGear", &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_line_when_a_label_has_the_general_word_and_a_counted_word() {
        let labels = ["Purchase of tools and gear", "Acquisition of Acme"];

        let expected_result = LineSort::Counted;

        let result = labeled_sort("PurchaseOfGear", &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_line_when_a_label_has_a_counted_word_of_labels() {
        let labels = ["Acquisition of T&G"];

        let expected_result = LineSort::Counted;

        let result = labeled_sort("PurchaseOfGear", &labels);

        assert_eq!(result, expected_result);
    }

    /// Returns the sort of a line of cash out with the unclear `name` and `labels`.
    fn unclear_sort(name: &str, labels: &[&str]) -> LineSort {
        WORDS.sort_unclear(name, labels.iter().copied(), true)
    }

    #[test]
    fn should_count_the_line_when_only_the_part_that_it_leaves_out_has_another_word() {
        let name = "PurchaseOfToolsNetOfLoan";

        let expected_result = LineSort::Counted;

        let result = unclear_sort(name, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_only_the_part_that_it_leaves_out_has_the_counted_word() {
        let name = "LoanNetOfTools";

        let expected_result = LineSort::Unclear;

        let result = unclear_sort(name, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_line_when_the_label_of_an_unclear_name_has_a_counted_word() {
        let name = "LoanForTools";
        let labels = ["Purchase of tools"];

        let expected_result = LineSort::Counted;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_the_line_when_the_label_of_an_unclear_name_is_another_asset() {
        let name = "OtherPayments";
        let labels = ["Cash placed in trust"];

        let expected_result = LineSort::NotCounted;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_the_line_when_the_counted_word_of_a_label_stands_inside_another_asset() {
        let name = "OtherPayments";
        let labels = ["Purchase of tool shares"];

        let expected_result = LineSort::NotCounted;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_the_line_when_the_label_of_an_unclear_name_is_cash_in() {
        let name = "OtherPayments";
        let labels = ["Proceeds from tools"];

        let expected_result = LineSort::NotCounted;

        let result = WORDS.sort_unclear(name, labels.into_iter(), false);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_the_label_of_an_unclear_name_says_too_little() {
        let name = "OtherPayments";
        let labels = ["Tools and various payments"];

        let expected_result = LineSort::Unclear;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_line_when_the_label_of_an_unclear_name_has_a_word_that_counts_only_there() {
        let name = "OtherPayments";
        let labels = ["Workshop costs"];

        let expected_result = LineSort::Counted;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_line_when_a_possible_purchase_stands_next_to_a_counted_word() {
        let name = "OtherPayments";
        let labels = ["Purchase of device tools"];

        let expected_result = LineSort::Counted;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_a_possible_purchase_stands_next_to_another_purchase() {
        let name = "OtherPayments";
        let labels = ["Devices and cash placed in trust"];

        let expected_result = LineSort::Unclear;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_only_one_of_two_labels_names_a_possible_purchase() {
        let name = "OtherPayments";
        let labels = ["Devices and cash placed in trust", "Cash placed in trust"];

        let expected_result = LineSort::Unclear;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_only_one_of_two_labels_has_an_unclear_word() {
        let name = "OtherPayments";
        let labels = [
            "Various items and cash placed in trust",
            "Cash placed in trust",
        ];

        let expected_result = LineSort::Unclear;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_the_line_when_only_its_name_has_an_unclear_word() {
        let name = "VariousOtherPayments";
        let labels = ["Cash placed in trust"];

        let expected_result = LineSort::NotCounted;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_the_line_when_one_label_only_repeats_the_unclear_name() {
        let name = "VariousPayments";
        let labels = ["Various payments", "Cash placed in trust"];

        let expected_result = LineSort::NotCounted;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_one_label_has_a_counted_word_next_to_a_word_that_does_not_count()
     {
        let name = "OtherPayments";
        let labels = ["Loans and tools", "Cash placed in trust"];

        let expected_result = LineSort::Unclear;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_the_line_when_one_label_only_repeats_the_counted_word_of_the_name() {
        let name = "LoanForTools";
        let labels = ["Loan for tools", "Cash placed in trust"];

        let expected_result = LineSort::NotCounted;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_a_label_adds_a_counted_word_to_the_one_of_the_name() {
        let name = "LoanForTools";
        let labels = ["Loan for tools and a workshop", "Cash placed in trust"];

        let expected_result = LineSort::Unclear;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_the_name_has_the_counted_word_only_inside_another_asset()
    {
        let name = "LoanForToolShares";
        let labels = ["Loans, tools, and tool shares"];

        let expected_result = LineSort::Unclear;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_the_name_has_the_counted_word_only_in_the_part_that_it_leaves_out()
     {
        let name = "PaymentsToTrustNetOfTools";
        let labels = ["Payments to trust and loans for tools"];

        let expected_result = LineSort::Unclear;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_a_label_repeats_a_counted_word_and_a_vague_word_of_the_name()
     {
        let name = "VariousLoansForTools";
        let labels = ["Various tools and trust", "Cash placed in trust"];

        let expected_result = LineSort::Unclear;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_a_label_with_a_vague_word_of_the_name_has_a_counted_word()
    {
        let name = "VariousPayments";
        let labels = ["Trust and various tools", "Cash placed in trust"];

        let expected_result = LineSort::Unclear;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_the_name_and_a_label_have_an_unclear_word_for_an_asset() {
        let name = "OtherPaymentsForLadders";
        let labels = ["Ladders and cash placed in trust", "Cash placed in trust"];

        let expected_result = LineSort::Unclear;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_two_labels_of_an_unclear_name_disagree() {
        let name = "OtherPayments";
        let labels = ["Purchase of tools", "Cash placed in trust"];

        let expected_result = LineSort::Unclear;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_sort_by_the_clear_label_when_another_label_of_an_unclear_name_says_too_little() {
        let name = "OtherPayments";
        let labels = ["Purchase of tools", "Various payments"];

        let expected_result = LineSort::Counted;

        let result = unclear_sort(name, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_an_unclear_name_has_no_label() {
        let name = "OtherPayments";

        let expected_result = LineSort::Unclear;

        let result = unclear_sort(name, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_be_the_own_total_when_the_whole_label_matches() {
        let labels = ["Total Tools:"];

        let expected_result = true;

        let result = WORDS.is_own_total(labels.into_iter());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_be_the_own_total_when_the_label_says_more() {
        let labels = ["Total tools for the north"];

        let expected_result = false;

        let result = WORDS.is_own_total(labels.into_iter());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_be_beside_the_own_total_when_the_name_has_no_other_counted_word() {
        let name = "PurchaseOfGear";

        let expected_result = true;

        let result = WORDS.is_beside_own_total(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_be_beside_the_own_total_when_the_name_has_another_counted_word() {
        let name = "PurchaseOfToolsAndGear";

        let expected_result = false;

        let result = WORDS.is_beside_own_total(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_line_when_a_general_name_has_no_label() {
        let expected_result = LineSort::Counted;

        let result = labeled_sort("PurchaseOfGear", &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_the_label_when_the_name_has_a_counted_word_that_is_not_general() {
        let labels = ["Acquisition of Acme"];

        let expected_result = LineSort::Counted;

        let result = labeled_sort("PurchaseOfToolsAndGear", &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_the_other_section_when_the_name_has_its_word_in_another_case() {
        let name = "CashElsewhere";

        let expected_result = true;

        let result = WORDS.is_other_section(name);

        assert_eq!(result, expected_result);
    }
}
