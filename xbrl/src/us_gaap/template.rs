//! # Template Rules of US GAAP
//!
//! Provides the rules that tell the industry of a US GAAP filing: seven rules in a fixed order.
//! Most rules read the filed facts. Some also need the SIC code, and one reads only that code.

use std::ops::RangeInclusive;
use std::str::FromStr;

use super::{US_GAAP_FAMILY, concept};
use crate::core::concept::ConceptName;
use crate::core::filing::IndustryCode;
use crate::core::rule::RuleId;
use crate::core::taxonomy::template::{
    IndustryCodes, Measure, Sum, TemplateCondition, TemplateRule, TemplateTest,
};
use crate::core::template::Template;

/// The concept of total assets.
const ASSETS: &str = "Assets";

/// The concept of total current assets.
const ASSETS_CURRENT: &str = "AssetsCurrent";

/// The concept of total liabilities.
const LIABILITIES: &str = "Liabilities";

/// The concepts of the real estate of a company. The first one with a value counts. The last two
/// are gross amounts. Ventas reports only the last one in its quarterly report.
const REAL_ESTATE: &[&str] = &[
    "RealEstateInvestmentPropertyNet",
    "RealEstateInvestments",
    "RealEstateInvestmentPropertyAtCost",
    "InvestmentBuildingAndBuildingImprovements",
];

/// The concepts of the property that a company uses. The first one with a value counts.
const PROPERTY: &[&str] = &[
    "PropertyPlantAndEquipmentNet",
    "PropertyPlantAndEquipmentAndFinanceLeaseRightOfUseAssetAfterAccumulatedDepreciationAndAmortization",
];

/// Security and commodity brokers, without the brokers of commodity contracts.
const BROKER_CODES: IndustryCodes = IndustryCodes::new(
    IndustryCode::SIC_SCHEME,
    &[RangeInclusive::new(6200, 6299)],
    &[6221],
);

/// Real estate companies and real estate investment trusts.
const REAL_ESTATE_CODES: IndustryCodes = IndustryCodes::new(
    IndustryCode::SIC_SCHEME,
    &[
        RangeInclusive::new(6500, 6599),
        RangeInclusive::new(6798, 6798),
    ],
    &[],
);

/// Insurance carriers.
const CARRIER_CODES: IndustryCodes = IndustryCodes::new(
    IndustryCode::SIC_SCHEME,
    &[RangeInclusive::new(6300, 6399)],
    &[],
);

/// Returns the concept of total assets.
pub(super) fn total_assets() -> ConceptName {
    us_gaap(ASSETS)
}

/// Returns the concepts that only a classified balance sheet reports.
pub(super) fn classified_concepts() -> Vec<ConceptName> {
    us_gaap_all(&[ASSETS_CURRENT, "LiabilitiesCurrent"])
}

/// Returns the seven rules in the order in which they run.
///
/// `deposits` runs before `policy-liabilities`, because a bank that also sells insurance is a bank.
/// `insurance-carrier` catches a carrier whose policy liabilities lie below the limit or only in a
/// segment.
pub(super) fn template_rules() -> Vec<TemplateRule> {
    let always = TemplateTest::Always;
    let classified = TemplateTest::Reported(us_gaap(ASSETS_CURRENT));
    vec![
        rule(
            "us-gaap/template/classified@1",
            Template::Industrial,
            vec![TemplateCondition::new(classified)],
        ),
        rule(
            "us-gaap/template/deposits@1",
            Template::Bank,
            // The upper limit leaves out a filer that tags something else, such as an asset, as
            // deposits.
            vec![TemplateCondition::new(share(
                deposits(),
                LIABILITIES,
                25,
                Some(100),
            ))],
        ),
        rule(
            "us-gaap/template/policy-liabilities@1",
            Template::Insurer,
            // The upper limit has the same purpose as the one of `deposits`.
            vec![
                TemplateCondition::new(share(policy_liabilities(), LIABILITIES, 25, Some(120))),
                TemplateCondition::new(share(premiums(), "Revenues", 50, None)),
            ],
        ),
        rule(
            "us-gaap/template/broker-assets@1",
            Template::BrokerDealer,
            vec![TemplateCondition::with_industry(
                share(broker_assets(), ASSETS, 25, None),
                BROKER_CODES,
            )],
        ),
        rule(
            "us-gaap/template/real-estate@1",
            Template::RealEstate,
            vec![
                TemplateCondition::new(share(real_estate(), ASSETS, 40, None)),
                TemplateCondition::with_industry(
                    share(real_estate_and_property(), ASSETS, 40, None),
                    REAL_ESTATE_CODES,
                ),
            ],
        ),
        rule(
            "us-gaap/template/insurance-carrier@1",
            Template::Insurer,
            vec![TemplateCondition::with_industry(
                always.clone(),
                CARRIER_CODES,
            )],
        ),
        rule(
            "us-gaap/template/default@1",
            Template::Industrial,
            vec![TemplateCondition::new(always)],
        ),
    ]
}

fn deposits() -> Measure {
    Measure::new(
        "Deposits",
        vec![
            all_of(&["Deposits"]),
            all_of(&["DepositsDomestic", "DepositsForeign"]),
            all_of(&[
                "InterestBearingDepositLiabilities",
                "NoninterestBearingDepositLiabilities",
            ]),
            Sum::new(
                us_gaap_all(&[
                    "InterestBearingDepositLiabilitiesDomestic",
                    "NoninterestBearingDepositLiabilitiesDomestic",
                ]),
                vec![
                    us_gaap_all(&["InterestBearingDepositLiabilitiesForeign"]),
                    us_gaap_all(&["NoninterestBearingDepositLiabilitiesForeign"]),
                ],
            ),
        ],
    )
}

/// Returns the policy liabilities. The first sum reads one concept for future benefits and unpaid
/// claims. The second sum reads one concept for each.
fn policy_liabilities() -> Measure {
    let unearned_premiums = us_gaap_all(&["UnearnedPremiums"]);
    let policyholder_funds = us_gaap_all(&["PolicyholderContractDeposits", "PolicyholderFunds"]);
    Measure::new(
        "PolicyLiabilities",
        vec![
            Sum::new(
                us_gaap_all(&[
                    "LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense",
                ]),
                vec![unearned_premiums.clone(), policyholder_funds.clone()],
            ),
            Sum::new(
                Vec::new(),
                vec![
                    us_gaap_all(&["LiabilityForFuturePolicyBenefits"]),
                    us_gaap_all(&["LiabilityForClaimsAndClaimsAdjustmentExpense"]),
                    unearned_premiums,
                    policyholder_funds,
                ],
            ),
        ],
    )
}

fn premiums() -> Measure {
    Measure::new("PremiumsEarnedNet", vec![all_of(&["PremiumsEarnedNet"])])
}

fn broker_assets() -> Measure {
    Measure::new(
        "BrokerAssets",
        vec![Sum::new(
            Vec::new(),
            vec![
                us_gaap_all(&["ReceivablesFromBrokersDealersAndClearingOrganizations"]),
                us_gaap_all(&["ReceivablesFromCustomers"]),
                us_gaap_all(&["SecuritiesBorrowed"]),
                us_gaap_all(&["SecuritiesPurchasedUnderAgreementsToResell"]),
                us_gaap_all(&["FinancialInstrumentsOwnedAtFairValue"]),
            ],
        )],
    )
}

fn real_estate() -> Measure {
    Measure::new(
        "RealEstate",
        vec![Sum::new(Vec::new(), vec![us_gaap_all(REAL_ESTATE)])],
    )
}

fn real_estate_and_property() -> Measure {
    Measure::new(
        "RealEstateAndProperty",
        vec![Sum::new(
            Vec::new(),
            vec![us_gaap_all(REAL_ESTATE), us_gaap_all(PROPERTY)],
        )],
    )
}

fn rule(id: &str, template: Template, any_of: Vec<TemplateCondition>) -> TemplateRule {
    let id = RuleId::from_str(id)
        .expect("Given a rule ID of the template rules, the parse should always succeed");
    TemplateRule::new(id, template, any_of)
}

fn share(part: Measure, whole: &str, min_percent: u16, max_percent: Option<u16>) -> TemplateTest {
    TemplateTest::Share {
        part,
        whole: us_gaap(whole),
        min_percent,
        max_percent,
    }
}

/// Returns the sum that needs a value of each concept of `names`.
fn all_of(names: &[&str]) -> Sum {
    Sum::new(us_gaap_all(names), Vec::new())
}

fn us_gaap(name: &str) -> ConceptName {
    concept(US_GAAP_FAMILY, name)
}

fn us_gaap_all(names: &[&str]) -> Vec<ConceptName> {
    names.iter().map(|name| us_gaap(name)).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::taxonomy::Taxonomy;
    use crate::core::taxonomy::removed::RemovedElements;
    use crate::core::taxonomy::template::TemplateRules;
    use crate::us_gaap::UsGaap;

    #[test]
    fn should_hold_the_seven_rules_in_the_fixed_order_for_us_gaap() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            (
                "us-gaap/template/classified@1".to_owned(),
                Template::Industrial,
            ),
            ("us-gaap/template/deposits@1".to_owned(), Template::Bank),
            (
                "us-gaap/template/policy-liabilities@1".to_owned(),
                Template::Insurer,
            ),
            (
                "us-gaap/template/broker-assets@1".to_owned(),
                Template::BrokerDealer,
            ),
            (
                "us-gaap/template/real-estate@1".to_owned(),
                Template::RealEstate,
            ),
            (
                "us-gaap/template/insurance-carrier@1".to_owned(),
                Template::Insurer,
            ),
            (
                "us-gaap/template/default@1".to_owned(),
                Template::Industrial,
            ),
        ];

        let result: Vec<(String, Template)> = us_gaap
            .template_rules()
            .iter()
            .map(|rule| (rule.rule().to_string(), rule.template()))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_end_with_a_rule_that_always_matches_for_us_gaap() {
        let us_gaap = UsGaap::new();

        let always = [TemplateCondition::new(TemplateTest::Always)];
        let expected_result = Some(always.as_slice());

        let result = us_gaap.template_rules().last().map(TemplateRule::any_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_share_no_rule_id_for_the_rules_of_us_gaap() {
        let us_gaap = UsGaap::new();
        let mut seen = BTreeSet::new();

        let expected_result: Vec<&RuleId> = Vec::new();

        let result: Vec<&RuleId> = us_gaap
            .template_rules()
            .iter()
            .map(TemplateRule::rule)
            .filter(|rule| !seen.insert(*rule))
            .collect();

        assert_eq!(result, expected_result);
    }

    /// Returns each concept that `test` reads.
    fn concepts_of(test: &TemplateTest) -> Vec<&ConceptName> {
        match test {
            TemplateTest::Always => Vec::new(),
            TemplateTest::Reported(concept) => vec![concept],
            TemplateTest::Share { part, whole, .. } => part
                .sums()
                .iter()
                .flat_map(|sum| sum.required().iter().chain(sum.optional().iter().flatten()))
                .chain([whole])
                .collect(),
        }
    }

    #[test]
    fn should_find_reference_data_for_every_concept_of_the_template_rules() {
        let us_gaap = UsGaap::new();

        let expected_result: Vec<&ConceptName> = Vec::new();

        let result: Vec<&ConceptName> = us_gaap
            .template_rules()
            .iter()
            .flat_map(TemplateRule::any_of)
            .flat_map(|condition| concepts_of(condition.test()))
            .chain([us_gaap.total_assets()])
            .chain(us_gaap.classified_concepts())
            .filter(|concept| {
                us_gaap.element(concept).is_none() && us_gaap.removed_element(concept).is_none()
            })
            .collect();

        assert_eq!(result, expected_result);
    }
}
