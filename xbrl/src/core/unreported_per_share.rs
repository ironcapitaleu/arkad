//! # Unreported Earnings per Share
//!
//! Provides [`find_unreported_per_share`], which proves from the filing that the company reports no earnings per share.
//!
//! A company whose shares all belong to one parent, such as Qwest, reports its net income but no amount per share. The empty
//! earnings per share are then right, and no gap in the data.

use std::collections::BTreeSet;

use super::concept::ConceptName;
use super::elements::{IncomeStatementConcept, PerShareConcept};
use super::fact::AsIsFact;
use super::filing::FilingId;
use super::finding::Finding;
use super::taxonomy::reference::CalculationArc;
use super::taxonomy::registry::Registry;
use super::unreported_line::concepts_of;

/// The words that name an income in the name of an element, in lowercase.
const INCOME_WORDS: [&str; 4] = ["income", "loss", "earning", "profit"];

/// The words that name a share or a unit after `Per` in the name of an element.
const SHARE_WORDS: [&str; 2] = ["Share", "Unit"];

/// The words of each element for an average number of shares or units.
const AVERAGE_NUMBER: &str = "WeightedAverageNumber";

/// Returns a [`Finding::NotReported`] for the basic and for the diluted earnings per share if `filing` proves that it
/// reports none.
///
/// `sums` is the calculation linkbase of the filer. The proof has three parts:
///
/// 1. A sum has the net income as its total or as a line. So the filing holds the financial statements. An amendment can hold
///    the net income only in a table on the pay of its managers, and that shows nothing.
/// 2. `facts` holds no income per share or per unit, for any period and in any dimensions. This also covers an element of the
///    filer and the income from continuing operations.
/// 3. `facts` holds no average number of shares or units. A filer needs this number only for an amount per share.
#[must_use]
pub fn find_unreported_per_share(
    filing: &FilingId,
    facts: &[AsIsFact],
    sums: &[CalculationArc],
    registry: &Registry<'_>,
) -> Vec<Finding> {
    let is_proven = holds_net_income(sums, registry)
        && !facts.iter().any(|fact| {
            let name = fact.concept.local_name();
            is_income_per_share(name) || name.contains(AVERAGE_NUMBER)
        });
    [
        PerShareConcept::EarningsPerShareBasic,
        PerShareConcept::EarningsPerShareDiluted,
    ]
    .into_iter()
    .filter(|_| is_proven)
    .map(|concept| Finding::NotReported {
        filing: filing.clone(),
        concept: concept.element(),
    })
    .collect()
}

/// Returns `true` if one of `sums` has a net income as its total or as a line. The income available to common shareholders
/// counts too.
fn holds_net_income(sums: &[CalculationArc], registry: &Registry<'_>) -> bool {
    let concepts: BTreeSet<&ConceptName> = sums
        .iter()
        .flat_map(|arc| [&arc.parent, &arc.child])
        .collect();
    let families: BTreeSet<_> = concepts.iter().map(|concept| concept.family()).collect();
    families
        .into_iter()
        .filter_map(|family| registry.resolver(family))
        .flat_map(|plugin| {
            [
                IncomeStatementConcept::NetIncome,
                IncomeStatementConcept::NetIncomeAttributableToParent,
            ]
            .into_iter()
            .flat_map(move |concept| concepts_of(plugin, concept.element()))
        })
        .any(|net_income| concepts.contains(net_income))
}

/// Returns `true` if `name`, the local name of an element, holds an income and names a share or a unit after the word `Per`,
/// such as `IncomeLossFromContinuingOperationsPerBasicShare`.
///
/// `Percent` and `Period` are other words, because no uppercase letter follows their `Per`.
fn is_income_per_share(name: &str) -> bool {
    let is_per_share = name.match_indices("Per").any(|(start, per)| {
        let after = &name[start + per.len()..];
        after.starts_with(char::is_uppercase) && SHARE_WORDS.iter().any(|word| after.contains(word))
    });
    let lowercase = name.to_lowercase();
    is_per_share && INCOME_WORDS.iter().any(|word| lowercase.contains(word))
}

#[cfg(test)]
mod tests {
    use bigdecimal::BigDecimal;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::concept::NamespaceFamily;
    use crate::core::fact::Dimensions;
    use crate::core::taxonomy::registry::Plugin;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const CASH_FLOW: &str = "NetCashProvidedByUsedInOperatingActivities";
    const NET_INCOME: &str = "NetIncomeLoss";

    fn concept(name: &str) -> ConceptName {
        let family = NamespaceFamily::new("us-gaap")
            .expect("Given a hardcoded prefix, the creation should always succeed");
        ConceptName::new(family, name)
            .expect("Given a hardcoded local name, the creation should always succeed")
    }

    /// The 10-K of Qwest for 2025.
    fn filing() -> FilingId {
        FilingId::new("sec", "0000068622-26-000005")
            .expect("Given a hardcoded accession number, the creation should always succeed")
    }

    /// Returns one fact without dimensions for each of `names`.
    fn facts_of(names: &[&str]) -> Vec<AsIsFact> {
        let filing = source("0000068622-26-000005", date(2026, 2, 20));
        names.iter().map(|name| fact(&filing, name, "1")).collect()
    }

    /// Returns the findings of a filing in which the operating cash flow is the sum of `line`.
    fn findings(facts: &[AsIsFact], line: &str) -> Vec<Finding> {
        let sums = [CalculationArc {
            role: "cash flows".to_owned(),
            parent: concept(CASH_FLOW),
            child: concept(line),
            weight: BigDecimal::from(1),
        }];
        findings_with_sums(facts, &sums)
    }

    fn findings_with_sums(facts: &[AsIsFact], sums: &[CalculationArc]) -> Vec<Finding> {
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::Taxonomy(&us_gaap)])
            .expect("Given one plug-in, the creation should always succeed");
        find_unreported_per_share(&filing(), facts, sums, &registry)
    }

    #[test]
    fn should_prove_both_amounts_when_the_filing_has_a_net_income_and_no_amount_per_share() {
        let facts = facts_of(&[NET_INCOME, "CommonStockParOrStatedValuePerShare"]);

        let expected_result = vec![
            Finding::NotReported {
                filing: filing(),
                concept: PerShareConcept::EarningsPerShareBasic.element(),
            },
            Finding::NotReported {
                filing: filing(),
                concept: PerShareConcept::EarningsPerShareDiluted.element(),
            },
        ];

        let result = findings(&facts, NET_INCOME);

        assert_eq!(result, expected_result);
    }

    /// Lesaka Technologies, 10-K/A for 2025, 0001562762-26-000013. The net income stands only next to the pay of the managers.
    #[test]
    fn should_prove_nothing_when_the_filing_has_no_sums() {
        let expected_result: Vec<Finding> = vec![];

        let result = findings_with_sums(&facts_of(&[NET_INCOME]), &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_no_sum_holds_the_net_income() {
        let expected_result: Vec<Finding> = vec![];

        let result = findings(&facts_of(&[NET_INCOME]), "Depreciation");

        assert_eq!(result, expected_result);
    }

    /// agilon health, 10-K for 2025, 0001628280-26-011655.
    #[test]
    fn should_prove_nothing_when_the_filing_reports_only_the_income_per_share_of_continuing_operations()
     {
        let facts = facts_of(&[
            NET_INCOME,
            "IncomeLossFromContinuingOperationsPerBasicShare",
        ]);

        let expected_result: Vec<Finding> = vec![];

        let result = findings(&facts, NET_INCOME);

        assert_eq!(result, expected_result);
    }

    /// Wisconsin Electric Power, 10-K for 2025, 0000107815-26-000003.
    #[test]
    fn should_prove_the_diluted_amount_when_the_sums_hold_only_the_income_for_common_shareholders()
    {
        let line = "NetIncomeLossAvailableToCommonStockholdersBasic";

        let expected_result = Some(Finding::NotReported {
            filing: filing(),
            concept: PerShareConcept::EarningsPerShareDiluted.element(),
        });

        let result = findings(&facts_of(&[line]), line).pop();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_only_one_class_has_an_amount_per_share() {
        let mut facts = facts_of(&[NET_INCOME, "EarningsPerShareBasic"]);
        facts[1].context.dimensions = Dimensions::new([("ClassOfStock", "CommonClassA")])
            .expect("Given one pair, the creation should always succeed");

        let expected_result: Vec<Finding> = vec![];

        let result = findings(&facts, NET_INCOME);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_filing_reports_an_average_number_of_shares() {
        let facts = facts_of(&[NET_INCOME, "WeightedAverageNumberOfSharesOutstandingBasic"]);

        let expected_result: Vec<Finding> = vec![];

        let result = findings(&facts, NET_INCOME);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_no_income_per_share_when_the_name_only_holds_a_percent() {
        let expected_result = false;

        let result =
            is_income_per_share("EffectiveIncomeTaxRateReconciliationOtherAdjustmentsPercent");

        assert_eq!(result, expected_result);
    }

    /// Northern States Power, 10-K for 2025, 0000072909-26-000003.
    #[test]
    fn should_find_no_income_per_share_when_no_share_follows_the_word_per() {
        let expected_result = false;

        let result = is_income_per_share(
            "UnrestrictedRetainedEarningsPerStateRegulatoryCommissionsDividendRestrictions",
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_an_income_per_share_when_the_name_holds_words_before_the_unit() {
        let expected_result = true;

        let result =
            is_income_per_share("NetIncomeLossPerOutstandingLimitedPartnershipUnitBasicNetOfTax");

        assert_eq!(result, expected_result);
    }
}
