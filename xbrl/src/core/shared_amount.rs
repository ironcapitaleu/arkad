//! # Shared Amount
//!
//! Provides [`add_shared_amounts`], which gives both the basic and the diluted earnings per share if the filer reports one
//! amount for the two.

use std::collections::BTreeSet;

use super::alias::{FilingCandidates, plugins};
use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::concept::ConceptName;
use super::confidence::Confidence;
use super::dedup::Copies;
use super::elements::PerShareConcept;
use super::line_labels::LineLabels;
use super::proven_part::aliases_of;
use super::rule::RuleId;
use super::taxonomy::reference::ConceptAliases;
use super::taxonomy::registry::Registry;

/// Each standard concept with a filed amount, and the one that can share this amount.
const PAIRS: [(PerShareConcept, PerShareConcept); 2] = [
    (
        PerShareConcept::EarningsPerShareBasic,
        PerShareConcept::EarningsPerShareDiluted,
    ),
    (
        PerShareConcept::EarningsPerShareDiluted,
        PerShareConcept::EarningsPerShareBasic,
    ),
];

/// Adds the basic or the diluted earnings per share, if the filer reports one amount for both.
///
/// For example, Costamare reports one amount as `EarningsPerShareBasic`, with the label
/// `Earnings per common share, basic and diluted`. The amount is also the diluted one.
///
/// A filed amount without dimensions gives the other one if both tests hold:
///
/// 1. A label of its element in `labels` names both, for example `Basic and diluted`. Between the words `basic` and `diluted`
///    stands only `and`, `&`, `/`, or `and fully`.
/// 2. The filing reports the other one in no period and for no class of shares. A filer with two amounts can use such a
///    label by mistake. The filing also reports no part that belongs only to the other one, such as the diluted amount
///    of the continuing operations. A part that stands for both amounts does not count.
///
/// A period with a candidate of the other one stays as it is. A blocked amount gives nothing.
///
/// The new candidate has the value and the input of the filed amount, and the confidence [`Confidence::Synonym`]. Its rule is the alias rule of its
/// concept with the kind [`RuleId::SHARED_AMOUNT_KIND`].
#[must_use]
pub fn add_shared_amounts(
    resolved: FilingCandidates,
    copies: &Copies<'_>,
    labels: &LineLabels,
    registry: &Registry<'_>,
) -> FilingCandidates {
    let FilingCandidates {
        mut candidates,
        findings,
    } = resolved;
    let taken: BTreeSet<SeriesKey> = candidates.iter().map(Candidate::series_key).collect();
    let mut shared = Vec::new();
    for plugin in plugins(copies, registry) {
        for (filed, other) in PAIRS {
            let (Some(filed), Some(other)) = (
                aliases_of(plugin, filed.element()),
                aliases_of(plugin, other.element()),
            ) else {
                continue;
            };
            if !is_reported(other, filed, copies) {
                let amounts = candidates
                    .iter()
                    .filter(|candidate| is_for_both(candidate, filed, labels))
                    .map(|candidate| shared_amount(candidate, other))
                    .filter(|candidate| !taken.contains(&candidate.series_key()));
                shared.extend(amounts);
            }
        }
    }
    candidates.extend(shared);
    FilingCandidates {
        candidates,
        findings,
    }
}

/// Returns `true` if a fact or a conflict of the filing has a concept or a part of `other`, with or without dimensions. A part
/// that `filed` also has says nothing about a second amount, so it does not count.
fn is_reported(other: &ConceptAliases, filed: &ConceptAliases, copies: &Copies<'_>) -> bool {
    copies
        .facts
        .iter()
        .copied()
        .chain(copies.conflicts.iter().map(|ranks| ranks[0]))
        .any(|fact| {
            other.concepts.contains(&fact.concept)
                || (has_part(other, &fact.concept) && !has_part(filed, &fact.concept))
        })
}

/// Returns `true` if `concept` is a part of the amount of `aliases`, such as the amount of the continuing operations.
fn has_part(aliases: &ConceptAliases, concept: &ConceptName) -> bool {
    aliases.parts.as_ref().is_some_and(|parts| {
        [&parts.parts, &parts.other_parts]
            .into_iter()
            .any(|concepts| concepts.contains(concept))
    })
}

/// Returns `true` if `candidate` is a value of the alias list `filed`, and a label of its element names both amounts. The
/// resolution of aliases gives an amount per share only for the whole company.
fn is_for_both(candidate: &Candidate, filed: &ConceptAliases, labels: &LineLabels) -> bool {
    candidate.rule == filed.rule
        && matches!(candidate.value, CandidateValue::Reported { .. })
        && candidate
            .inputs
            .iter()
            .any(|input| labels.of(&input.concept).any(names_both))
}

/// Returns `true` if `label` names the basic and the diluted amount as one.
fn names_both(label: &str) -> bool {
    let label = label.to_lowercase().replace(['&', '/'], " and ");
    let words: Vec<&str> = label
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let holds = |phrase: &[&str]| words.windows(phrase.len()).any(|window| window == phrase);
    holds(&["basic", "and", "diluted"])
        || holds(&["basic", "and", "fully", "diluted"])
        || holds(&["diluted", "and", "basic"])
}

/// Returns the amount of `candidate` as the standard concept of `other`.
fn shared_amount(candidate: &Candidate, other: &ConceptAliases) -> Candidate {
    let mut value = candidate.value.clone();
    if let CandidateValue::Reported { confidence, .. } = &mut value {
        *confidence = Confidence::Synonym;
    }
    Candidate {
        concept: other.element,
        rule: other.rule.with_kind(RuleId::SHARED_AMOUNT_KIND),
        value,
        ..candidate.clone()
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::concept::NamespaceFamily;
    use crate::core::dedup::more_precise;
    use crate::core::fact::{AsIsFact, Decimals, Dimensions};
    use crate::core::period::{Duration, Period};
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const BASIC: &str = "EarningsPerShareBasic";
    const DILUTED: &str = "EarningsPerShareDiluted";
    const BASIC_UNIT: &str = "NetIncomeLossPerOutstandingLimitedPartnershipUnitBasicNetOfTax";
    const ONE_FOR_BOTH: &str = "EarningsPerShareBasicAndDiluted";
    const CONTINUING_BASIC: &str = "IncomeLossFromContinuingOperationsPerBasicShare";
    const CONTINUING_DILUTED: &str = "IncomeLossFromContinuingOperationsPerDilutedShare";
    const CONTINUING_FOR_BOTH: &str = "IncomeLossFromContinuingOperationsPerBasicAndDilutedShare";
    const DISCONTINUED_FOR_BOTH: &str =
        "IncomeLossFromDiscontinuedOperationsNetOfTaxPerBasicAndDilutedShare";
    const DISCONTINUED_DILUTED: &str =
        "IncomeLossFromDiscontinuedOperationsNetOfTaxPerDilutedShare";

    /// The label of Costamare, 0001140361-26-007868.
    const LABEL: &str = "Earnings per common share, basic and diluted - Total (Note 16)";

    fn concept(name: &str) -> ConceptName {
        let family = NamespaceFamily::new("us-gaap")
            .expect("Given a hardcoded prefix, the creation should always succeed");
        ConceptName::new(family, name)
            .expect("Given a hardcoded local name, the creation should always succeed")
    }

    /// Returns a fact of the element `name`, for the class of shares `class` or for the whole company.
    fn amount(name: &str, class: Option<&str>, value: &str) -> AsIsFact {
        let filing = source("0001140361-26-007868", date(2026, 2, 19));
        let mut row = fact(&filing, "Revenues", value);
        row.concept = concept(name);
        row.decimals = Some(Decimals::Finite(2));
        row.context.dimensions = Dimensions::new(class.map(|class| ("ClassOfStock", class)))
            .expect("Given at most one pair, the creation should always succeed");
        row
    }

    /// Returns the value and the rule of each candidate of `element`, for a filing that gives the element `labeled` the
    /// label `label`. A blocked candidate has the value `blocked`.
    fn values_of(
        element: PerShareConcept,
        facts: &[AsIsFact],
        labeled: &str,
        label: &str,
    ) -> Vec<(String, String)> {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");
        let copies = more_precise(facts);
        let labels = LineLabels::from_iter([(concept(labeled), label.to_owned())]);
        let resolved = resolve_aliases(&copies, &registry);
        add_shared_amounts(resolved, &copies, &labels, &registry)
            .candidates
            .into_iter()
            .filter(|candidate| candidate.concept == element.element())
            .map(|candidate| {
                let value = match candidate.value {
                    CandidateValue::Reported { value, .. } => value.to_string(),
                    CandidateValue::Blocked => "blocked".to_owned(),
                };
                (value, candidate.rule.to_string())
            })
            .collect()
    }

    fn one(value: &str, rule: &str) -> Vec<(String, String)> {
        vec![(value.to_owned(), rule.to_owned())]
    }

    #[test]
    fn should_give_the_diluted_amount_when_the_label_of_the_basic_one_names_both() {
        let facts = [amount(BASIC, None, "2.86")];

        let expected_result = one("2.86", "us-gaap/shared-amount/earnings-per-share-diluted@1");

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_diluted_amount_when_the_label_of_the_basic_income_per_unit_names_both() {
        let facts = [amount(BASIC_UNIT, None, "0.41")];

        let expected_result = one("0.41", "us-gaap/shared-amount/earnings-per-share-diluted@1");

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC_UNIT,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_basic_amount_when_the_label_of_the_diluted_one_names_both() {
        let facts = [amount(DILUTED, None, "-0.02")];

        let expected_result = one("-0.02", "us-gaap/shared-amount/earnings-per-share-basic@1");

        let result = values_of(
            PerShareConcept::EarningsPerShareBasic,
            &facts,
            DILUTED,
            "Net loss per share, basic and diluted",
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_amount_when_it_stands_for_both() {
        let facts = [amount(BASIC, None, "2.86")];

        let expected_result = one("2.86", "us-gaap/alias/earnings-per-share-basic@1");

        let result = values_of(PerShareConcept::EarningsPerShareBasic, &facts, BASIC, LABEL);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_diluted_amount_when_the_label_names_only_the_basic_one() {
        let facts = [amount(BASIC, None, "2.86")];

        let expected_result: Vec<(String, String)> = vec![];

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC,
            "Earnings per share, basic",
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_diluted_amount_when_the_label_belongs_to_another_element() {
        let facts = [amount(BASIC, None, "2.86")];

        let expected_result: Vec<(String, String)> = vec![];

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            CONTINUING_BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_diluted_amount_when_the_filing_reports_it() {
        // Iridium, 2025, 0001418819-26-000009. The label of the basic amount names both.
        let facts = [amount(BASIC, None, "1.07"), amount(DILUTED, None, "1.06")];

        let expected_result = one("1.06", "us-gaap/alias/earnings-per-share-diluted@1");

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_diluted_amount_when_the_filing_reports_one_for_a_class_of_shares() {
        let facts = [
            amount(BASIC, None, "1.07"),
            amount(DILUTED, Some("CommonClassA"), "1.06"),
        ];

        let expected_result: Vec<(String, String)> = vec![];

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_diluted_amount_blocked_when_two_of_its_values_conflict() {
        let facts = [
            amount(BASIC, None, "1.07"),
            amount(DILUTED, None, "1.06"),
            amount(DILUTED, None, "9.01"),
        ];

        let expected_result = one("blocked", "us-gaap/alias/earnings-per-share-diluted@1");

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_diluted_amount_when_two_values_of_one_class_of_shares_conflict() {
        let facts = [
            amount(BASIC, None, "1.07"),
            amount(DILUTED, Some("CommonClassA"), "1.06"),
            amount(DILUTED, Some("CommonClassA"), "9.01"),
        ];

        let expected_result: Vec<(String, String)> = vec![];

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_diluted_amount_when_a_part_for_both_amounts_gives_it() {
        let facts = [
            amount(BASIC, None, "1.07"),
            amount(CONTINUING_FOR_BOTH, None, "1.05"),
        ];

        let expected_result = one("1.05", "us-gaap/part/earnings-per-share-diluted@1");

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_diluted_amount_when_the_filing_reports_only_its_parts() {
        let facts = [
            amount(BASIC, None, "1.07"),
            amount(CONTINUING_DILUTED, None, "1.05"),
            amount(DISCONTINUED_DILUTED, None, "0.01"),
        ];

        let expected_result: Vec<(String, String)> = vec![];

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_diluted_amount_when_the_filing_reports_a_part_for_both_amounts() {
        let facts = [
            amount(BASIC, None, "1.07"),
            amount(DISCONTINUED_FOR_BOTH, None, "0.01"),
        ];

        let expected_result = one("1.07", "us-gaap/shared-amount/earnings-per-share-diluted@1");

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_diluted_amount_when_the_filing_reports_only_its_continuing_part() {
        // The discontinued income in USD stops the part rule, so the diluted amount has no candidate.
        let facts = [
            amount(BASIC, None, "1.07"),
            amount(CONTINUING_DILUTED, None, "1.05"),
            amount(
                "IncomeLossFromDiscontinuedOperationsNetOfTax",
                None,
                "5000000",
            ),
        ];

        let expected_result: Vec<(String, String)> = vec![];

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_diluted_amount_when_the_filing_reports_only_its_discontinued_part() {
        let facts = [
            amount(BASIC, None, "1.07"),
            amount(DISCONTINUED_DILUTED, None, "0.01"),
        ];

        let expected_result: Vec<(String, String)> = vec![];

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_diluted_amount_when_the_filing_reports_one_for_another_period() {
        let mut earlier = amount(DILUTED, None, "1.06");
        earlier.context.period = Period::Duration(
            Duration::from_dates(date(2022, 9, 25), date(2023, 9, 30))
                .expect("Given an end after the start, the creation should always succeed"),
        );
        let facts = [amount(BASIC, None, "1.07"), earlier];

        let expected_result = one("1.06", "us-gaap/alias/earnings-per-share-diluted@1");

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_confidence_of_a_synonym_when_the_amount_is_shared() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");
        let facts = [amount(BASIC, None, "2.86")];
        let copies = more_precise(&facts);
        let labels = LineLabels::from_iter([(concept(BASIC), LABEL.to_owned())]);
        let resolved = resolve_aliases(&copies, &registry);

        let expected_result = Some(Confidence::Synonym);

        let result = add_shared_amounts(resolved, &copies, &labels, &registry)
            .candidates
            .into_iter()
            .find(|candidate| {
                candidate.concept == PerShareConcept::EarningsPerShareDiluted.element()
            })
            .and_then(|candidate| match candidate.value {
                CandidateValue::Reported { confidence, .. } => Some(confidence),
                CandidateValue::Blocked => None,
            });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_diluted_amount_when_two_values_of_the_basic_one_conflict() {
        let facts = [amount(BASIC, None, "1.07"), amount(BASIC, None, "9.01")];

        let expected_result: Vec<(String, String)> = vec![];

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_diluted_amount_when_only_a_class_of_shares_has_the_basic_one() {
        let facts = [amount(BASIC, Some("CommonClassA"), "1.07")];

        let expected_result: Vec<(String, String)> = vec![];

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_diluted_amount_when_the_basic_one_covers_only_continuing_operations() {
        let facts = [amount(CONTINUING_BASIC, None, "1.07")];

        let expected_result: Vec<(String, String)> = vec![];

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            CONTINUING_BASIC,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_alias_rule_when_one_element_holds_both_amounts() {
        let facts = [amount(ONE_FOR_BOTH, None, "1.07")];

        let expected_result = one("1.07", "us-gaap/alias/earnings-per-share-diluted@1");

        let result = values_of(
            PerShareConcept::EarningsPerShareDiluted,
            &facts,
            ONE_FOR_BOTH,
            LABEL,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_both_when_the_label_says_fully_diluted() {
        let label = "Net loss per share - Basic and fully diluted";

        let expected_result = true;

        let result = names_both(label);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_both_when_a_slash_stands_between_the_words() {
        let label = "Loss per share (basic/diluted)";

        let expected_result = true;

        let result = names_both(label);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_both_when_an_ampersand_stands_between_the_words() {
        let label = "Basic & Diluted";

        let expected_result = true;

        let result = names_both(label);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_both_when_the_diluted_amount_comes_first() {
        let label = "Diluted and basic";

        let expected_result = true;

        let result = names_both(label);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_name_both_when_no_word_joins_them() {
        // Avantor, 2024, 0001628280-26-007118. The filer also reports a basic amount.
        let label = "Diluted Basic (in dollars per share)";

        let expected_result = false;

        let result = names_both(label);

        assert_eq!(result, expected_result);
    }
}
