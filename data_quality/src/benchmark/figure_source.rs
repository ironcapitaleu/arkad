//! # Figure Source
//!
//! Provides the [`FigureSource`], which says from which filed facts and rules a figure of a company file comes.

use std::fmt::{self, Display, Formatter};

use serde_json::Value;

use super::answer_key::PeriodKind;
use crate::values::items;

/// The filed facts and the rules behind a figure of a company file.
#[derive(Debug, Clone, PartialEq)]
pub struct FigureSource {
    /// The rules in the order of the file.
    pub rules: Vec<AppliedRule>,
    /// The filed facts that add up to the figure.
    pub added: Vec<FiledFact>,
    /// The filed facts that the figure subtracts.
    pub subtracted: Vec<FiledFact>,
    /// The filed facts that the rules left out, each with the reason.
    pub left_out: Vec<(FiledFact, String)>,
}

/// A rule that gave a figure, with its text for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedRule {
    /// The ID of the rule, for example `us-gaap/alias/assets@1`.
    pub id: String,
    /// What the rule computes, for example `Total assets as filed`.
    pub formula: String,
    /// Why the rule applies.
    pub reason: String,
}

/// A value that a company filed under one element.
#[derive(Debug, Clone, PartialEq)]
pub struct FiledFact {
    /// The element of the fact, for example `Revenues`.
    pub element: String,
    /// The value as filed.
    pub value: f64,
    /// The accession number of the filing.
    pub accession: String,
}

impl FigureSource {
    /// Returns the source of the `figure` of the period of this kind that ends on `period_end`. Returns `None` if
    /// the company file names no source for it or lacks one of the facts or rules.
    pub(super) fn of(
        body: &Value,
        kind: PeriodKind,
        figure: &str,
        period_end: &str,
    ) -> Option<Self> {
        let provenance = &body["provenance"];
        let source = items(&provenance["values"]).find(|value| {
            value["block"] == kind.name()
                && value["concept"] == figure
                && value["period_end"] == period_end
        })?;
        let facts = &provenance["facts"];
        let facts_of = |list: &Value| {
            items(list)
                .map(|index| FiledFact::at(facts, index))
                .collect::<Option<Vec<_>>>()
        };
        Some(Self {
            rules: items(&source["rules"])
                .map(|id| AppliedRule::of(&provenance["rules"], id))
                .collect::<Option<Vec<_>>>()?,
            added: facts_of(&source["add"])?,
            subtracted: facts_of(&source["subtract"])?,
            left_out: items(&source["left_out"])
                .map(|entry| {
                    let fact = FiledFact::at(facts, &entry["fact"])?;
                    Some((fact, entry["reason"].as_str()?.to_owned()))
                })
                .collect::<Option<Vec<_>>>()?,
        })
    }
}

impl AppliedRule {
    /// Returns the rule with the ID `id` of the list `rules`, or `None` if the list has no such rule.
    fn of(rules: &Value, id: &Value) -> Option<Self> {
        let rule = items(rules).find(|rule| rule["rule"] == *id)?;
        Some(Self {
            id: id.as_str()?.to_owned(),
            formula: rule["formula"].as_str()?.to_owned(),
            reason: rule["reason"].as_str()?.to_owned(),
        })
    }
}

impl Display for AppliedRule {
    /// Writes the ID of the rule.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.id)
    }
}

impl FiledFact {
    /// Returns the fact at `index` of the columns `facts`, or `None` if a column has no such entry.
    fn at(facts: &Value, index: &Value) -> Option<Self> {
        let index = usize::try_from(index.as_u64()?).ok()?;
        Some(Self {
            element: facts["element"][index].as_str()?.to_owned(),
            value: facts["value"][index].as_f64()?,
            accession: facts["accession_number"][index].as_str()?.to_owned(),
        })
    }
}

impl Display for FiledFact {
    /// Writes the fact with its filing, such as `Revenues 1000 (0000000001-26-000001)`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} ({})", self.element, self.value, self.accession)
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    /// Returns a made-up company file with the source of one yearly figure and one quarterly figure.
    fn company() -> Value {
        let source = |block: &str, add: &[u32]| {
            json!({
                "block": block,
                "concept": "CapitalExpenditures",
                "period_end": "2025-12-31",
                "rules": ["us-gaap/alias/capital-expenditures@1"],
                "add": add,
                "subtract": [1],
                "left_out": [{"fact": 2, "reason": "not_capital_expenditure"}],
            })
        };
        json!({"provenance": {
            "rules": [{
                "rule": "us-gaap/alias/capital-expenditures@1",
                "formula": "Capital expenditures as filed",
                "reason": "The filing reports the total.",
            }],
            "facts": {
                "element": ["Purchases", "Refunds", "Acquisitions"],
                "value": [100, 5, 40],
                "accession_number": ["A", "A", "B"],
            },
            "values": [source("quarterly", &[2]), source("annual", &[0])],
        }})
    }

    fn fact(element: &str, value: f64, accession: &str) -> FiledFact {
        FiledFact {
            element: element.to_owned(),
            value,
            accession: accession.to_owned(),
        }
    }

    #[test]
    fn should_return_the_facts_and_the_rules_for_the_yearly_figure() {
        let body = company();

        let expected_result = Some(FigureSource {
            rules: vec![AppliedRule {
                id: "us-gaap/alias/capital-expenditures@1".to_owned(),
                formula: "Capital expenditures as filed".to_owned(),
                reason: "The filing reports the total.".to_owned(),
            }],
            added: vec![fact("Purchases", 100.0, "A")],
            subtracted: vec![fact("Refunds", 5.0, "A")],
            left_out: vec![(
                fact("Acquisitions", 40.0, "B"),
                "not_capital_expenditure".to_owned(),
            )],
        });

        let result = FigureSource::of(
            &body,
            PeriodKind::Annual,
            "CapitalExpenditures",
            "2025-12-31",
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_source_when_the_file_names_none_for_the_year() {
        let body = company();

        let expected_result = None;

        let result = FigureSource::of(
            &body,
            PeriodKind::Annual,
            "CapitalExpenditures",
            "2024-12-31",
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_source_when_the_file_does_not_hold_one_of_its_facts() {
        let mut body = company();
        body["provenance"]["values"][1]["add"] = json!([0, 3]);

        let expected_result = None;

        let result = FigureSource::of(
            &body,
            PeriodKind::Annual,
            "CapitalExpenditures",
            "2025-12-31",
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_source_when_the_file_does_not_hold_one_of_its_rules() {
        let mut body = company();
        body["provenance"]["rules"] = json!([]);

        let expected_result = None;

        let result = FigureSource::of(
            &body,
            PeriodKind::Annual,
            "CapitalExpenditures",
            "2025-12-31",
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_element_the_value_and_the_filing_when_displaying_a_fact() {
        let fact = fact("Revenues", 1_000.0, "0000000001-26-000001");

        let expected_result = "Revenues 1000 (0000000001-26-000001)";

        let result = fact.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_figure_source() {
        implements_auto_traits::<FigureSource>();
    }

    #[test]
    const fn should_implement_auto_traits_for_applied_rule() {
        implements_auto_traits::<AppliedRule>();
    }

    #[test]
    const fn should_implement_auto_traits_for_filed_fact() {
        implements_auto_traits::<FiledFact>();
    }
}
