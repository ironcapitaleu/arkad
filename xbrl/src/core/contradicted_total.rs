//! # Contradicted Total
//!
//! Provides [`without_contradicted_totals`], which drops a filed total of the costs that is no total.
//!
//! A filer can put the element of the total on one line of it. The parts of the total and the income then
//! show the error. The rule reads the values of all filings, because the filing with the wrong element
//! can lack the income. It names no concept of a taxonomy: the totals come from the roll-up tree.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use bigdecimal::{BigDecimal, Signed};
use jiff::civil::Date;

use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::check_tolerance::{ROLL_UP_TOLERANCE_BASIS_POINTS, exceeds_basis_points};
use super::closed_group::{members, signed};
use super::confidence::Confidence;
use super::dedup::{Series, newest_filing};
use super::elements::{CanonicalElementKind, Group, GroupKind, IncomeStatementConcept, Weight};
use super::filing::EntityId;
use super::period_template::PeriodTemplates;
use super::rule::RuleId;
use super::unit::Unit;

/// The rule ID of a total that the filing reports as its operating expenses.
pub const OPERATING_EXPENSES: &str = "core/contradicted-total/operating-expenses@1";

/// The smallest share of the proven costs that a contradicted total leaves out, in basis points: 10%.
///
/// A correct total can leave out a few costs that the filer reports below it, such as interest.
const MISSING_COSTS_BASIS_POINTS: u32 = 1_000;

const REVENUE: CanonicalElementKind = IncomeStatementConcept::Revenue.element();
const PRETAX_INCOME: CanonicalElementKind = IncomeStatementConcept::PretaxIncome.element();
const INCOME_TAX: CanonicalElementKind = IncomeStatementConcept::IncomeTaxExpense.element();
const NET_INCOME: CanonicalElementKind = IncomeStatementConcept::NetIncome.element();
const OTHER_TOTAL: CanonicalElementKind = IncomeStatementConcept::OperatingExpenses.element();

/// Returns `candidates` without the contradicted totals, and with the filed total that replaces one.
///
/// A total is a cost between the revenue and the pretax income of the template of its period, such as
/// `BenefitsLossesAndExpenses` of an insurer. It must have parts in the roll-up tree. The rule reads the
/// values that [`newest_filing`] gives for one period, without dimensions. The **proven costs** are the
/// revenue less the pretax income and less the other costs of the step. If the pretax income has no
/// value, the net income plus the income tax takes its place.
///
/// A total is contradicted if all of these hold:
///
/// - Its parts add up to more than the total.
/// - The proven costs are at least as high as the sum of the parts.
/// - The total leaves out more than 10% of the proven costs.
///
/// The second test keeps a correct total with a negative line, such as a gain on market risk benefits.
/// The rule tests the candidate of each filing, so the total of an older filing can take the place of a
/// wrong one. If no candidate is left, `OperatingExpenses` gives the total if it equals the proven costs.
/// Its rule is [`OPERATING_EXPENSES`]. Otherwise the period has no total.
///
/// If a conflict blocks one of the values that the rule reads, the rule changes nothing.
///
/// # Panics
///
/// Panics if the hardcoded rule ID breaks the form of [`RuleId`]. A unit test rules it out.
#[must_use]
pub fn without_contradicted_totals<'a>(
    candidates: &'a [Candidate],
    templates: &PeriodTemplates<'_>,
) -> Cow<'a, [Candidate]> {
    let evidence = all_evidence(&newest_filing(candidates), templates);
    let is_contradicted = |candidate: &Candidate| {
        evidence
            .get(&candidate.series_key())
            .is_some_and(|evidence| evidence.contradicts(candidate))
    };
    if !candidates.iter().any(is_contradicted) {
        return Cow::Borrowed(candidates);
    }
    let (dropped, mut kept): (Vec<Candidate>, Vec<Candidate>) =
        candidates.iter().cloned().partition(is_contradicted);
    let with_total: BTreeSet<SeriesKey> = kept.iter().map(Candidate::series_key).collect();
    let without_total: BTreeSet<SeriesKey> = dropped
        .iter()
        .map(Candidate::series_key)
        .filter(|key| !with_total.contains(key))
        .collect();
    for key in without_total {
        let replacements: Vec<Candidate> = kept
            .iter()
            .filter_map(|other| evidence[&key].replacement(&key, other))
            .collect();
        kept.extend(replacements);
    }
    Cow::Owned(kept)
}

/// The two amounts that a total of one period must fit.
struct Evidence {
    /// The sum of the parts of the total.
    parts: BigDecimal,
    /// The revenue less the pretax income and less the other costs of the step.
    proven_costs: BigDecimal,
}

impl Evidence {
    fn contradicts(&self, total: &Candidate) -> bool {
        let CandidateValue::Reported { value, .. } = &total.value else {
            return false;
        };
        let excess = &self.parts - value;
        let missing = &self.proven_costs - value;
        self.proven_costs >= self.parts
            && excess.is_positive()
            && exceeds_basis_points(&excess, &self.parts.abs(), ROLL_UP_TOLERANCE_BASIS_POINTS)
            && exceeds_basis_points(
                &missing,
                &self.proven_costs.abs(),
                MISSING_COSTS_BASIS_POINTS,
            )
    }

    /// Returns `other` as the total of `key`, if it is the operating expenses of the same period and
    /// equals the proven costs.
    fn replacement(&self, key: &SeriesKey, other: &Candidate) -> Option<Candidate> {
        let CandidateValue::Reported {
            value,
            decimals,
            confidence,
        } = &other.value
        else {
            return None;
        };
        let same_period = SeriesKey {
            concept: OTHER_TOTAL,
            ..key.clone()
        } == other.series_key();
        let equal = !exceeds_basis_points(
            &(&self.proven_costs - value),
            &self.proven_costs.abs(),
            ROLL_UP_TOLERANCE_BASIS_POINTS,
        );
        (same_period && equal).then(|| Candidate {
            concept: key.concept,
            value: CandidateValue::Reported {
                value: value.clone(),
                decimals: *decimals,
                confidence: Confidence::Synonym.max(*confidence),
            },
            rule: RuleId::from_str(OPERATING_EXPENSES)
                .expect("Given a hardcoded rule ID, the parse should always succeed"),
            scope: None,
            ..other.clone()
        })
    }
}

/// The entity, the period, and the unit of the values that one test compares.
type Slot = (EntityId, Date, u16, Unit);

/// The value of each concept of one slot. `None` marks a conflict.
type Values = BTreeMap<CanonicalElementKind, Option<BigDecimal>>;

/// Returns the evidence for each total of `series` that has a part and a full set of income values.
fn all_evidence(series: &Series, templates: &PeriodTemplates<'_>) -> BTreeMap<SeriesKey, Evidence> {
    let reported = series
        .facts
        .iter()
        .map(|fact| (fact.series_key(), Some(fact.value.clone())));
    let blocked = series.blocked.iter().map(|key| (key.clone(), None));
    let mut slots: BTreeMap<Slot, (Values, Vec<SeriesKey>)> = BTreeMap::new();
    for (key, value) in reported.chain(blocked) {
        // A duration of 0 quarters can have several exact starts, so its values do not compare.
        if key.dimensions.is_empty() && key.quarters > 0 {
            let slot = (
                key.entity.clone(),
                key.period_end,
                key.quarters,
                key.unit.clone(),
            );
            let (values, keys) = slots.entry(slot).or_default();
            values.insert(key.concept, value);
            keys.push(key);
        }
    }
    let mut evidence = BTreeMap::new();
    for ((entity, end, ..), (values, keys)) in slots {
        let groups = templates.groups_at(&entity, end);
        for key in keys {
            if let Some(found) = evidence_for(key.concept, &groups, &values) {
                evidence.insert(key, found);
            }
        }
    }
    evidence
}

/// Returns the evidence for `total`, or `None` if it is no total of costs in `groups` or if a value is
/// missing or blocked.
fn evidence_for(
    total: CanonicalElementKind,
    groups: &[&Group],
    values: &Values,
) -> Option<Evidence> {
    let step = groups.iter().find(|group| {
        group.parent == PRETAX_INCOME && group.kind == GroupKind::Step { start: REVENUE }
    })?;
    let breakdown = groups
        .iter()
        .find(|group| group.parent == total && group.kind == GroupKind::Breakdown)?;
    // `members` gives each member with the sign it has in `parent - start - children = 0`.
    let step = members(**step);
    if !step
        .iter()
        .any(|member| member.concept == total && member.sign == Weight::Plus)
    {
        return None;
    }
    let mut proven_costs = BigDecimal::default();
    for member in step.iter().filter(|member| member.concept != total) {
        let value = match values.get(&member.concept) {
            Some(value) => value.clone()?,
            None if member.concept == PRETAX_INCOME => income_before_tax(values)?,
            None if member.concept == REVENUE => return None,
            None => continue,
        };
        proven_costs -= signed(member.sign, &value);
    }
    let parts: Vec<BigDecimal> = members(**breakdown)
        .iter()
        .filter(|member| member.concept != total)
        .filter_map(|member| Some((member, values.get(&member.concept)?)))
        .map(|(member, value)| Some(-signed(member.sign, value.as_ref()?)))
        .collect::<Option<_>>()?;
    (!parts.is_empty()).then(|| Evidence {
        parts: parts.iter().sum(),
        proven_costs,
    })
}

/// Returns the net income plus the income tax, or `None` if one of them has no value.
fn income_before_tax(values: &Values) -> Option<BigDecimal> {
    let net_income = values.get(&NET_INCOME)?.as_ref()?;
    let income_tax = values.get(&INCOME_TAX)?.as_ref()?;
    Some(net_income + income_tax)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::filing::Filing;
    use crate::core::template::Template;
    use crate::tests::fixtures::sample_fact::{candidate, date, filing, source};
    use crate::tests::fixtures::sample_template::assignment;

    use IncomeStatementConcept::{
        BenefitsLossesAndExpenses, CompensationExpense, IncomeTaxExpense, NetIncome,
        NoninterestExpense, OperatingExpenses, PolicyAcquisitionCostAmortization,
        PolicyholderBenefitsAndClaims, PretaxIncome, ProvisionForCreditLosses, Revenue,
    };

    /// The number of the filing, from the oldest to the newest, the concept, and the amount. An amount
    /// of `None` is a conflict.
    type Row = (i8, IncomeStatementConcept, Option<&'static str>);

    /// State Auto Financial for 2014 in units of 100,000 USD. `BenefitsLossesAndExpenses` holds the line
    /// "Other expenses".
    const STATE_AUTO: [Row; 7] = [
        (1, Revenue, Some("11727")),
        (1, PolicyholderBenefitsAndClaims, Some("2508")),
        (1, PolicyAcquisitionCostAmortization, Some("2218")),
        (1, BenefitsLossesAndExpenses, Some("73")),
        (1, OperatingExpenses, Some("11459")),
        (1, NetIncome, Some("1074")),
        (1, IncomeTaxExpense, Some("-806")),
    ];

    /// Peoples Bancorp of North Carolina for 2020 in thousand USD. The second filing puts
    /// `NoninterestExpense` on the line "Other" and reports no revenue.
    const PEOPLES: [Row; 8] = [
        (1, Revenue, Some("67036")),
        (1, ProvisionForCreditLosses, Some("4259")),
        (1, CompensationExpense, Some("23538")),
        (1, NoninterestExpense, Some("48931")),
        (1, PretaxIncome, Some("13846")),
        (2, CompensationExpense, Some("23538")),
        (2, NoninterestExpense, Some("8544")),
        (2, PretaxIncome, Some("13846")),
    ];

    /// Brighthouse Financial for 2022 in million USD. A gain on market risk benefits lowers the total
    /// below its parts.
    const BRIGHTHOUSE: [Row; 5] = [
        (1, Revenue, Some("6873")),
        (1, PolicyholderBenefitsAndClaims, Some("2193")),
        (1, PolicyAcquisitionCostAmortization, Some("890")),
        (1, BenefitsLossesAndExpenses, Some("2141")),
        (1, PretaxIncome, Some("4732")),
    ];

    fn candidates_of(rows: &[Row]) -> Vec<Candidate> {
        rows.iter()
            .map(|(number, concept, amount)| {
                let filing = source(
                    &format!("0000000000-24-00000{number}"),
                    date(2024, 11, *number),
                );
                let row = candidate(&filing, amount.unwrap_or("0"));
                let value = if amount.is_some() {
                    row.value
                } else {
                    CandidateValue::Blocked
                };
                Candidate {
                    concept: concept.element(),
                    value,
                    ..row
                }
            })
            .collect()
    }

    /// Returns the amount and the rule of each `total` that the rule leaves in `rows`.
    fn totals(
        template: Template,
        total: IncomeStatementConcept,
        rows: &[Row],
    ) -> Vec<(String, String)> {
        let filings: Vec<Filing> = vec![filing("10-K", date(2024, 9, 28), "0928")];
        let assignments = vec![assignment(&filings[0], template, false)];
        let templates = PeriodTemplates::new(&filings, &assignments);
        without_contradicted_totals(&candidates_of(rows), &templates)
            .iter()
            .filter(|candidate| candidate.concept == total.element())
            .map(|candidate| {
                let value = match &candidate.value {
                    CandidateValue::Reported { value, .. } => value.to_string(),
                    CandidateValue::Blocked => "blocked".to_owned(),
                };
                (value, candidate.rule.to_string())
            })
            .collect()
    }

    /// Returns `rows` with the amount of `concept` set to `amount`.
    fn with<const N: usize>(
        mut rows: [Row; N],
        concept: IncomeStatementConcept,
        amount: Option<&'static str>,
    ) -> [Row; N] {
        for row in rows.iter_mut().filter(|row| row.1 == concept) {
            row.2 = amount;
        }
        rows
    }

    #[test]
    fn should_take_the_operating_expenses_when_the_element_of_the_total_holds_one_line() {
        let rows = STATE_AUTO;

        let expected_result = vec![(
            "11459".to_owned(),
            "core/contradicted-total/operating-expenses@1".to_owned(),
        )];

        let result = totals(Template::Insurer, BenefitsLossesAndExpenses, &rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_total_when_the_operating_expenses_differ_from_the_proven_costs() {
        let rows = with(STATE_AUTO, OperatingExpenses, Some("9000"));

        let expected_result: Vec<(String, String)> = vec![];

        let result = totals(Template::Insurer, BenefitsLossesAndExpenses, &rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_total_of_the_older_filing_when_a_newer_one_tags_another_line() {
        let rows = PEOPLES;

        let expected_result = vec![("48931".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = totals(Template::Bank, NoninterestExpense, &rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_total_when_a_negative_line_lowers_it_below_its_parts() {
        let rows = BRIGHTHOUSE;

        let expected_result = vec![("2141".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = totals(Template::Insurer, BenefitsLossesAndExpenses, &rows);

        assert_eq!(result, expected_result);
    }

    /// The parts, 3,083, fit the proven costs, 3,200, but the total of 3,000 leaves out only 6%.
    #[test]
    fn should_keep_the_total_when_it_leaves_out_a_small_share_of_the_costs() {
        let rows = with(BRIGHTHOUSE, BenefitsLossesAndExpenses, Some("3000"));
        let rows = with(rows, PretaxIncome, Some("3673"));

        let expected_result = vec![("3000".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = totals(Template::Insurer, BenefitsLossesAndExpenses, &rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_total_when_a_conflict_blocks_the_revenue() {
        let rows = with(STATE_AUTO, Revenue, None);

        let expected_result = vec![("73".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = totals(Template::Insurer, BenefitsLossesAndExpenses, &rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_total_when_no_part_has_a_value() {
        let rows = [STATE_AUTO[0], STATE_AUTO[3], STATE_AUTO[5], STATE_AUTO[6]];

        let expected_result = vec![("73".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = totals(Template::Insurer, BenefitsLossesAndExpenses, &rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_total_when_the_company_has_another_template() {
        let rows = STATE_AUTO;

        let expected_result = vec![("73".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = totals(Template::Industrial, BenefitsLossesAndExpenses, &rows);

        assert_eq!(result, expected_result);
    }
}
