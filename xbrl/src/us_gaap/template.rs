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
    use crate::core::dedup::more_precise;
    use crate::core::fact::AsIsFact;
    use crate::core::filing::Filing;
    use crate::core::taxonomy::Taxonomy;
    use crate::core::taxonomy::removed::RemovedElements;
    use crate::core::taxonomy::template::TemplateRules;
    use crate::core::template::{TemplateAssignment, assign_template};
    use crate::tests::fixtures::sample_fact::filing;
    use crate::tests::fixtures::sample_template::{
        QUARTER_END, US_GAAP, instant, since, us_gaap_registry,
    };

    /// Returns the 10-Q for [`QUARTER_END`] of a company with the SIC code `sic`.
    fn quarterly_report(sic: &str) -> Filing {
        let mut report = filing("10-Q", QUARTER_END, "1231");
        report.company.industry = Some(
            IndustryCode::new(IndustryCode::SIC_SCHEME, sic)
                .expect("Given a hardcoded scheme and code, the creation should always succeed"),
        );
        report
    }

    /// Returns the template, the rule, and the reason of `assignment`.
    fn summary(assignment: TemplateAssignment) -> (Template, String, String) {
        (
            assignment.template,
            assignment.rule.to_string(),
            assignment.reason,
        )
    }

    /// Returns the facts of a filing with 100000 of `Assets` and `Liabilities`, and `value` of
    /// `name`.
    fn share_of_100000(name: &str, value: &str) -> [AsIsFact; 3] {
        [
            instant("Assets", "100000"),
            instant("Liabilities", "100000"),
            instant(name, value),
        ]
    }

    /// Returns the facts of a filing with 1000 of `Assets` and `Liabilities`, and the values
    /// `parts`.
    fn parts_of_1000(parts: &[(&str, &str)]) -> Vec<AsIsFact> {
        let mut facts = vec![instant("Assets", "1000"), instant("Liabilities", "1000")];
        facts.extend(parts.iter().map(|(name, value)| instant(name, value)));
        facts
    }

    #[test]
    fn should_assign_bank_for_jpmorgan() {
        let facts = [
            instant("Assets", "5091545000000"),
            instant("Liabilities", "4719177000000"),
            instant("Deposits", "2780793000000"),
        ];
        let copies = more_precise(&facts);
        let report = quarterly_report("6021");
        let registry = us_gaap_registry();

        let expected_result = Some((
            Template::Bank,
            "us-gaap/template/deposits@1".to_owned(),
            "Deposits 58.9% of Liabilities".to_owned(),
        ));

        let result = assign_template(&copies, &report, &registry).map(summary);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_assign_bank_for_goldman_sachs() {
        let facts = [
            instant("Assets", "2180426000000"),
            instant("Liabilities", "2055497000000"),
            instant("Deposits", "567875000000"),
        ];
        let copies = more_precise(&facts);
        let report = quarterly_report("6211");
        let registry = us_gaap_registry();

        let expected_result = Some((
            Template::Bank,
            "us-gaap/template/deposits@1".to_owned(),
            "Deposits 27.6% of Liabilities".to_owned(),
        ));

        let result = assign_template(&copies, &report, &registry).map(summary);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_assign_insurer_by_policy_liabilities_for_progressive() {
        let facts = [
            instant("Assets", "127744000000"),
            instant("Liabilities", "93259000000"),
            instant(
                "LiabilityForClaimsAndClaimsAdjustmentExpense",
                "46786000000",
            ),
            instant("UnearnedPremiums", "27873000000"),
            since(7, "PremiumsEarnedNet", "21869000000"),
            since(7, "Revenues", "23192000000"),
        ];
        let copies = more_precise(&facts);
        let report = quarterly_report("6331");
        let registry = us_gaap_registry();

        let expected_result = Some((
            Template::Insurer,
            "us-gaap/template/policy-liabilities@1".to_owned(),
            "PolicyLiabilities 80.1% of Liabilities".to_owned(),
        ));

        let result = assign_template(&copies, &report, &registry).map(summary);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_assign_insurer_by_its_sic_code_for_berkshire_hathaway() {
        let facts = [
            instant("Assets", "1303907000000"),
            instant("Liabilities", "540279000000"),
            instant("LiabilityForFuturePolicyBenefits", "16712000000"),
        ];
        let copies = more_precise(&facts);
        let report = quarterly_report("6331");
        let registry = us_gaap_registry();

        let expected_result = Some((
            Template::Insurer,
            "us-gaap/template/insurance-carrier@1".to_owned(),
            "sic:6331".to_owned(),
        ));

        let result = assign_template(&copies, &report, &registry).map(summary);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_assign_real_estate_for_ventas() {
        let facts = [
            instant("Assets", "30625382000"),
            instant("Liabilities", "14272962000"),
            instant("InvestmentBuildingAndBuildingImprovements", "34209438000"),
        ];
        let copies = more_precise(&facts);
        let report = quarterly_report("6798");
        let registry = us_gaap_registry();

        let expected_result = Some((
            Template::RealEstate,
            "us-gaap/template/real-estate@1".to_owned(),
            "RealEstate 111.7% of Assets".to_owned(),
        ));

        let result = assign_template(&copies, &report, &registry).map(summary);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_assign_industrial_by_current_assets_for_ford() {
        let facts = [
            instant("Assets", "292484000000"),
            instant("AssetsCurrent", "121277000000"),
            instant("Liabilities", "255524000000"),
            instant("LiabilitiesCurrent", "111967000000"),
        ];
        let copies = more_precise(&facts);
        let report = quarterly_report("3711");
        let registry = us_gaap_registry();

        let expected_result = Some((
            Template::Industrial,
            "us-gaap/template/classified@1".to_owned(),
            "AssetsCurrent reported".to_owned(),
        ));

        let result = assign_template(&copies, &report, &registry).map(summary);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_deposits_only_from_25_to_100_percent_for_us_gaap() {
        let filings =
            ["24999", "25000", "100000", "100001"].map(|value| share_of_100000("Deposits", value));
        let report = quarterly_report("6021");
        let registry = us_gaap_registry();

        let expected_result = [
            Some("No rule matched".to_owned()),
            Some("Deposits 25.0% of Liabilities".to_owned()),
            Some("Deposits 100.0% of Liabilities".to_owned()),
            Some("No rule matched".to_owned()),
        ];

        let result = filings.map(|facts| {
            assign_template(&more_precise(&facts), &report, &registry)
                .map(|assignment| assignment.reason)
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_policy_liabilities_only_from_25_to_120_percent_for_us_gaap() {
        let filings = ["24999", "25000", "120000", "120001"]
            .map(|value| share_of_100000("UnearnedPremiums", value));
        let report = quarterly_report("6411");
        let registry = us_gaap_registry();

        let expected_result = [
            Some("No rule matched".to_owned()),
            Some("PolicyLiabilities 25.0% of Liabilities".to_owned()),
            Some("PolicyLiabilities 120.0% of Liabilities".to_owned()),
            Some("No rule matched".to_owned()),
        ];

        let result = filings.map(|facts| {
            assign_template(&more_precise(&facts), &report, &registry)
                .map(|assignment| assignment.reason)
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_premiums_only_from_50_percent_of_revenues_for_us_gaap() {
        let filings = ["49999", "50000"].map(|premiums| {
            [
                instant("Assets", "100000"),
                since(7, "Revenues", "100000"),
                since(7, "PremiumsEarnedNet", premiums),
            ]
        });
        let report = quarterly_report("6411");
        let registry = us_gaap_registry();

        let expected_result = [
            Some("No rule matched".to_owned()),
            Some("PremiumsEarnedNet 50.0% of Revenues".to_owned()),
        ];

        let result = filings.map(|facts| {
            assign_template(&more_precise(&facts), &report, &registry)
                .map(|assignment| assignment.reason)
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_broker_assets_only_from_25_percent_for_us_gaap() {
        let filings = ["24999", "25000"].map(|value| share_of_100000("SecuritiesBorrowed", value));
        let report = quarterly_report("6211");
        let registry = us_gaap_registry();

        let expected_result = [
            Some("No rule matched".to_owned()),
            Some("BrokerAssets 25.0% of Assets, sic:6211".to_owned()),
        ];

        let result = filings.map(|facts| {
            assign_template(&more_precise(&facts), &report, &registry)
                .map(|assignment| assignment.reason)
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_real_estate_only_from_40_percent_for_us_gaap() {
        let filings =
            ["39999", "40000"].map(|value| share_of_100000("RealEstateInvestments", value));
        let report = quarterly_report("7011");
        let registry = us_gaap_registry();

        let expected_result = [
            Some("No rule matched".to_owned()),
            Some("RealEstate 40.0% of Assets".to_owned()),
        ];

        let result = filings.map(|facts| {
            assign_template(&more_precise(&facts), &report, &registry)
                .map(|assignment| assignment.reason)
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_real_estate_and_property_only_from_40_percent_for_us_gaap() {
        let filings =
            ["39999", "40000"].map(|value| share_of_100000("PropertyPlantAndEquipmentNet", value));
        let report = quarterly_report("6798");
        let registry = us_gaap_registry();

        let expected_result = [
            Some("No rule matched".to_owned()),
            Some("RealEstateAndProperty 40.0% of Assets, sic:6798".to_owned()),
        ];

        let result = filings.map(|facts| {
            assign_template(&more_precise(&facts), &report, &registry)
                .map(|assignment| assignment.reason)
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_broker_assets_only_for_the_broker_codes() {
        let codes = ["6199", "6200", "6221", "6299", "6300"];
        let facts = [
            instant("Assets", "100000"),
            instant("SecuritiesBorrowed", "100000"),
        ];
        let copies = more_precise(&facts);
        let registry = us_gaap_registry();

        let expected_result = vec!["6200", "6299"];

        let result: Vec<&str> = codes
            .into_iter()
            .filter(|code| {
                assign_template(&copies, &quarterly_report(code), &registry)
                    .is_some_and(|assignment| assignment.template == Template::BrokerDealer)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_property_only_for_the_real_estate_codes() {
        let codes = ["6499", "6500", "6599", "6600", "6797", "6798", "6799"];
        let facts = [
            instant("Assets", "100000"),
            instant("PropertyPlantAndEquipmentNet", "100000"),
        ];
        let copies = more_precise(&facts);
        let registry = us_gaap_registry();

        let expected_result = vec!["6500", "6599", "6798"];

        let result: Vec<&str> = codes
            .into_iter()
            .filter(|code| {
                assign_template(&copies, &quarterly_report(code), &registry)
                    .is_some_and(|assignment| assignment.template == Template::RealEstate)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_insurance_carrier_only_for_the_carrier_codes() {
        let codes = ["6299", "6300", "6399", "6400"];
        let facts = [instant("Assets", "100000"), instant("Goodwill", "100000")];
        let copies = more_precise(&facts);
        let registry = us_gaap_registry();

        let expected_result = vec!["6300", "6399"];

        let result: Vec<&str> = codes
            .into_iter()
            .filter(|code| {
                assign_template(&copies, &quarterly_report(code), &registry)
                    .is_some_and(|assignment| assignment.template == Template::Insurer)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_run_the_rules_in_the_fixed_order_when_every_rule_matches() {
        // Each step drops the first fact, which made the rule before match. The SIC code of a
        // broker cannot match `insurance-carrier`, so the next test covers that rule.
        let facts = [
            instant("AssetsCurrent", "50000"),
            instant("Deposits", "50000"),
            instant("UnearnedPremiums", "50000"),
            instant("SecuritiesBorrowed", "50000"),
            instant("RealEstateInvestmentPropertyNet", "50000"),
            instant("Liabilities", "100000"),
            instant("Assets", "100000"),
        ];
        let report = quarterly_report("6211");
        let registry = us_gaap_registry();

        let expected_result = vec![
            "us-gaap/template/classified@1",
            "us-gaap/template/deposits@1",
            "us-gaap/template/policy-liabilities@1",
            "us-gaap/template/broker-assets@1",
            "us-gaap/template/real-estate@1",
            "us-gaap/template/default@1",
        ];

        let result: Vec<String> = (0..6)
            .filter_map(|dropped| {
                assign_template(&more_precise(&facts[dropped..]), &report, &registry)
                    .map(|assignment| assignment.rule.to_string())
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_run_real_estate_before_insurance_carrier_when_both_match() {
        let facts = [
            instant("RealEstateInvestmentPropertyNet", "50000"),
            instant("Assets", "100000"),
        ];
        let copies = more_precise(&facts);
        let report = quarterly_report("6331");
        let registry = us_gaap_registry();

        let expected_result = Some((
            Template::RealEstate,
            "us-gaap/template/real-estate@1".to_owned(),
            "RealEstate 50.0% of Assets".to_owned(),
        ));

        let result = assign_template(&copies, &report, &registry).map(summary);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_total_of_the_deposits_when_the_filing_also_reports_its_parts() {
        let parts = [
            ("Deposits", "400"),
            ("DepositsDomestic", "300"),
            ("DepositsForeign", "20"),
        ];
        let facts = parts_of_1000(&parts);
        let copies = more_precise(&facts);
        let report = quarterly_report("6021");
        let registry = us_gaap_registry();

        let expected_result = Some("Deposits 40.0% of Liabilities".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_domestic_and_foreign_deposits_when_the_total_is_missing() {
        let parts = [
            ("DepositsDomestic", "300"),
            ("DepositsForeign", "20"),
            ("InterestBearingDepositLiabilities", "900"),
            ("NoninterestBearingDepositLiabilities", "1"),
        ];
        let facts = parts_of_1000(&parts);
        let copies = more_precise(&facts);
        let report = quarterly_report("6021");
        let registry = us_gaap_registry();

        let expected_result = Some("Deposits 32.0% of Liabilities".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_deposits_by_interest_when_the_foreign_deposits_are_missing() {
        let parts = [
            ("DepositsDomestic", "300"),
            ("InterestBearingDepositLiabilities", "400"),
            ("NoninterestBearingDepositLiabilities", "50"),
        ];
        let facts = parts_of_1000(&parts);
        let copies = more_precise(&facts);
        let report = quarterly_report("6021");
        let registry = us_gaap_registry();

        let expected_result = Some("Deposits 45.0% of Liabilities".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_optional_foreign_deposits_when_only_the_split_by_office_exists() {
        let parts = [
            ("InterestBearingDepositLiabilitiesDomestic", "300"),
            ("NoninterestBearingDepositLiabilitiesDomestic", "50"),
            ("InterestBearingDepositLiabilitiesForeign", "7"),
            ("NoninterestBearingDepositLiabilitiesForeign", "2"),
        ];
        let facts = parts_of_1000(&parts);
        let copies = more_precise(&facts);
        let report = quarterly_report("6021");
        let registry = us_gaap_registry();

        let expected_result = Some("Deposits 35.9% of Liabilities".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_benefits_and_claims_once_when_the_filing_reports_their_total() {
        let parts = [
            (
                "LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense",
                "300",
            ),
            ("LiabilityForFuturePolicyBenefits", "200"),
            ("LiabilityForClaimsAndClaimsAdjustmentExpense", "100"),
            ("UnearnedPremiums", "10"),
            ("PolicyholderContractDeposits", "5"),
            ("PolicyholderFunds", "900"),
        ];
        let facts = parts_of_1000(&parts);
        let copies = more_precise(&facts);
        let report = quarterly_report("6331");
        let registry = us_gaap_registry();

        let expected_result = Some("PolicyLiabilities 31.5% of Liabilities".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_separate_policy_liabilities_when_their_total_is_missing() {
        let parts = [
            ("LiabilityForFuturePolicyBenefits", "200"),
            ("LiabilityForClaimsAndClaimsAdjustmentExpense", "100"),
            ("UnearnedPremiums", "10"),
            ("PolicyholderFunds", "5"),
        ];
        let facts = parts_of_1000(&parts);
        let copies = more_precise(&facts);
        let report = quarterly_report("6331");
        let registry = us_gaap_registry();

        let expected_result = Some("PolicyLiabilities 31.5% of Liabilities".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_every_part_for_the_broker_assets() {
        let parts = [
            ("ReceivablesFromBrokersDealersAndClearingOrganizations", "1"),
            ("ReceivablesFromCustomers", "20"),
            ("SecuritiesBorrowed", "300"),
            ("SecuritiesPurchasedUnderAgreementsToResell", "4"),
            ("FinancialInstrumentsOwnedAtFairValue", "50"),
        ];
        let facts = parts_of_1000(&parts);
        let copies = more_precise(&facts);
        let report = quarterly_report("6211");
        let registry = us_gaap_registry();

        let expected_result = Some("BrokerAssets 37.5% of Assets, sic:6211".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_real_estate_and_property_when_the_real_estate_alone_is_too_small() {
        let parts = [
            ("RealEstateInvestmentPropertyNet", "300"),
            ("RealEstateInvestmentPropertyAtCost", "390"),
            ("PropertyPlantAndEquipmentNet", "200"),
        ];
        let facts = parts_of_1000(&parts);
        let copies = more_precise(&facts);
        let report = quarterly_report("6798");
        let registry = us_gaap_registry();

        let expected_result = Some("RealEstateAndProperty 50.0% of Assets, sic:6798".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_property_alone_when_the_filing_also_reports_it_with_finance_leases() {
        let parts = [
            ("PropertyPlantAndEquipmentNet", "500"),
            (
                "PropertyPlantAndEquipmentAndFinanceLeaseRightOfUseAssetAfterAccumulatedDepreciationAndAmortization",
                "600",
            ),
        ];
        let facts = parts_of_1000(&parts);
        let copies = more_precise(&facts);
        let report = quarterly_report("6798");
        let registry = us_gaap_registry();

        let expected_result = Some("RealEstateAndProperty 50.0% of Assets, sic:6798".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_property_with_finance_leases_when_the_property_alone_is_missing() {
        let parts = [
            ("RealEstateInvestmentPropertyNet", "300"),
            (
                "PropertyPlantAndEquipmentAndFinanceLeaseRightOfUseAssetAfterAccumulatedDepreciationAndAmortization",
                "200",
            ),
        ];
        let facts = parts_of_1000(&parts);
        let copies = more_precise(&facts);
        let report = quarterly_report("6798");
        let registry = us_gaap_registry();

        let expected_result = Some("RealEstateAndProperty 50.0% of Assets, sic:6798".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_first_real_estate_concept_when_the_filing_reports_several() {
        // Each step drops the first fact, which holds the value that the step before read.
        let facts = [
            instant("RealEstateInvestmentPropertyNet", "500"),
            instant("RealEstateInvestments", "600"),
            instant("RealEstateInvestmentPropertyAtCost", "700"),
            instant("InvestmentBuildingAndBuildingImprovements", "800"),
            instant("Assets", "1000"),
        ];
        let report = quarterly_report("6798");
        let registry = us_gaap_registry();

        let expected_result = [
            Some("RealEstate 50.0% of Assets".to_owned()),
            Some("RealEstate 60.0% of Assets".to_owned()),
            Some("RealEstate 70.0% of Assets".to_owned()),
            Some("RealEstate 80.0% of Assets".to_owned()),
        ];

        let result = [0, 1, 2, 3].map(|dropped| {
            assign_template(&more_precise(&facts[dropped..]), &report, &registry)
                .map(|assignment| assignment.reason)
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_seven_rules_in_the_fixed_order_for_us_gaap() {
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

        let result: Vec<(String, Template)> = US_GAAP
            .template_rules()
            .iter()
            .map(|rule| (rule.rule().to_string(), rule.template()))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_end_with_a_rule_that_always_matches_for_us_gaap() {
        let always = [TemplateCondition::new(TemplateTest::Always)];
        let expected_result = Some(always.as_slice());

        let result = US_GAAP.template_rules().last().map(TemplateRule::any_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_share_no_rule_id_for_the_rules_of_us_gaap() {
        let mut seen = BTreeSet::new();

        let expected_result: Vec<&RuleId> = Vec::new();

        let result: Vec<&RuleId> = US_GAAP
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
        let expected_result: Vec<&ConceptName> = Vec::new();

        let result: Vec<&ConceptName> = US_GAAP
            .template_rules()
            .iter()
            .flat_map(TemplateRule::any_of)
            .flat_map(|condition| concepts_of(condition.test()))
            .chain([US_GAAP.total_assets()])
            .chain(US_GAAP.classified_concepts())
            .filter(|concept| {
                US_GAAP.element(concept).is_none() && US_GAAP.removed_element(concept).is_none()
            })
            .collect();

        assert_eq!(result, expected_result);
    }
}
