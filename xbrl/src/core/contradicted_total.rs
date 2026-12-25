//! # Contradicted Total
//!
//! Provides [`without_contradicted_totals`], which drops a filed total of the costs that holds only
//! some lines of them.
//!
//! A filer can put the element of the total on one line of it. The parts of the total and the income then
//! show the error. The rule can read the values of other filings, because the filing with the wrong element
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
use super::dedup::newest_filing;
use super::elements::{CanonicalElementKind, Group, GroupKind, IncomeStatementConcept, Weight};
use super::fact::FilingSource;
use super::filing::{EntityId, FilingId};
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
/// `BenefitsLossesAndExpenses` of an insurer. It must have parts in the roll-up tree. The **proven costs**
/// are the revenue less the pretax income and less the other costs of the step. If the pretax income has
/// no value, the net income plus the income tax takes its place, but only if `OperatingExpenses` equals
/// the proven costs that follow. So a discontinued operation does not count as a cost.
///
/// A total is contradicted if all of these hold:
///
/// - Its parts add up to more than the total, beyond the tolerance of the roll-up check.
/// - The proven costs are at least as high as the sum of the parts.
/// - The total leaves out more than 10% of the proven costs.
///
/// The third test keeps a correct total with a gain inside it, because the gain also lowers the proven
/// costs. The second test keeps the total if the income does not cover the parts.
///
/// The rule tests the total of each filing against the values of that filing, so a restated year does not
/// contradict the total of the original year. If the filing lacks one of the values, the values that
/// [`newest_filing`] gives for the period count. Values with dimensions never count. If a conflict blocks
/// a value, the values that hold it prove nothing.
///
/// The newest total that is left then counts. If no filing has one, `OperatingExpenses` gives the total if
/// it equals the proven costs. Its rule is [`OPERATING_EXPENSES`]. Otherwise the rule gives no total.
///
/// # Panics
///
/// Panics if the hardcoded rule ID breaks the form of [`RuleId`]. A unit test rules it out.
#[must_use]
pub fn without_contradicted_totals<'a>(
    candidates: &'a [Candidate],
    templates: &PeriodTemplates<'_>,
) -> Cow<'a, [Candidate]> {
    let evidence = Evidences::new(candidates, templates);
    let is_contradicted = |candidate: &Candidate| {
        evidence
            .of(&candidate.source, &candidate.series_key())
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
            .filter_map(|other| evidence.of(&other.source, &key)?.replacement(&key, other))
            .collect();
        kept.extend(replacements);
    }
    Cow::Owned(kept)
}

/// The evidence of each filing, and the evidence of the newest values of all filings.
struct Evidences {
    of_filing: BTreeMap<(FilingId, SeriesKey), Evidence>,
    of_all_filings: BTreeMap<SeriesKey, Evidence>,
}

impl Evidences {
    fn new(candidates: &[Candidate], templates: &PeriodTemplates<'_>) -> Self {
        let mut filings: BTreeMap<&FilingId, Vec<(SeriesKey, Option<BigDecimal>)>> =
            BTreeMap::new();
        for candidate in candidates {
            let value = match &candidate.value {
                CandidateValue::Reported { value, .. } => Some(value.clone()),
                CandidateValue::Blocked => None,
            };
            filings
                .entry(&candidate.source.filing)
                .or_default()
                .push((candidate.series_key(), value));
        }
        let of_filing = filings
            .into_iter()
            .flat_map(|(filing, values)| {
                evidence_by_key(values, templates)
                    .into_iter()
                    .map(move |(key, evidence)| ((filing.clone(), key), evidence))
            })
            .collect();
        let series = newest_filing(candidates);
        let reported = series
            .facts
            .iter()
            .map(|fact| (fact.series_key(), Some(fact.value.clone())));
        let blocked = series.blocked.iter().map(|key| (key.clone(), None));
        Self {
            of_filing,
            of_all_filings: evidence_by_key(reported.chain(blocked), templates),
        }
    }

    /// Returns the evidence for the total `key` of the filing `source`.
    fn of(&self, source: &FilingSource, key: &SeriesKey) -> Option<&Evidence> {
        self.of_filing
            .get(&(source.filing.clone(), key.clone()))
            .or_else(|| self.of_all_filings.get(key))
    }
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

    fn equals_proven_costs(&self, value: &BigDecimal) -> bool {
        !exceeds_basis_points(
            &(&self.proven_costs - value),
            &self.proven_costs.abs(),
            ROLL_UP_TOLERANCE_BASIS_POINTS,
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
        (same_period && self.equals_proven_costs(value)).then(|| Candidate {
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

/// Returns the evidence for each total of `values` that has a part and a full set of income values.
///
/// A value of `None` marks a conflict.
fn evidence_by_key(
    values: impl IntoIterator<Item = (SeriesKey, Option<BigDecimal>)>,
    templates: &PeriodTemplates<'_>,
) -> BTreeMap<SeriesKey, Evidence> {
    let mut slots: BTreeMap<Slot, (Values, Vec<SeriesKey>)> = BTreeMap::new();
    for (key, value) in values {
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
    let evidence = Evidence {
        parts: parts.iter().sum(),
        proven_costs,
    };
    let is_proven = values.contains_key(&PRETAX_INCOME)
        || matches!(values.get(&OTHER_TOTAL), Some(Some(costs)) if evidence.equals_proven_costs(costs));
    (!parts.is_empty() && is_proven).then_some(evidence)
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
    use crate::core::template::{Template, TemplateAssignment};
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

    /// An insurer that restates a year. The old total of 100 is below the new parts of 108.
    const RESTATED: [Row; 8] = [
        (1, Revenue, Some("115")),
        (1, PolicyholderBenefitsAndClaims, Some("95")),
        (1, BenefitsLossesAndExpenses, Some("100")),
        (1, PretaxIncome, Some("15")),
        (2, Revenue, Some("130")),
        (2, PolicyholderBenefitsAndClaims, Some("108")),
        (2, BenefitsLossesAndExpenses, Some("112")),
        (2, PretaxIncome, Some("18")),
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

    /// Returns one filing whose period has `template`, and its assignment.
    fn assigned(template: Template) -> ([Filing; 1], [TemplateAssignment; 1]) {
        let filing = filing("10-K", date(2024, 9, 28), "0928");
        let assignment = assignment(&filing, template, false);
        ([filing], [assignment])
    }

    /// Returns the amount and the rule of each candidate of `total`.
    fn totals(candidates: &[Candidate], total: IncomeStatementConcept) -> Vec<(String, String)> {
        candidates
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
        let candidates = candidates_of(&STATE_AUTO);
        let (filings, assignments) = assigned(Template::Insurer);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![(
            "11459".to_owned(),
            "core/contradicted-total/operating-expenses@1".to_owned(),
        )];

        let result = without_contradicted_totals(&candidates, &templates);

        assert_eq!(totals(&result, BenefitsLossesAndExpenses), expected_result);
    }

    #[test]
    fn should_give_no_total_when_the_operating_expenses_differ_from_the_proven_costs() {
        let candidates = candidates_of(&[
            (1, Revenue, Some("505")),
            (1, PolicyholderBenefitsAndClaims, Some("377")),
            (1, BenefitsLossesAndExpenses, Some("279")),
            (1, OperatingExpenses, Some("400")),
            (1, PretaxIncome, Some("60")),
        ]);
        let (filings, assignments) = assigned(Template::Insurer);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result: Vec<(String, String)> = vec![];

        let result = without_contradicted_totals(&candidates, &templates);

        assert_eq!(totals(&result, BenefitsLossesAndExpenses), expected_result);
    }

    #[test]
    fn should_keep_the_total_of_the_older_filing_when_a_newer_one_tags_another_line() {
        let candidates = candidates_of(&PEOPLES);
        let (filings, assignments) = assigned(Template::Bank);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![("48931".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = without_contradicted_totals(&candidates, &templates);

        assert_eq!(totals(&result, NoninterestExpense), expected_result);
    }

    #[test]
    fn should_keep_the_total_of_the_original_year_when_a_later_filing_restates_the_year() {
        let candidates = candidates_of(&RESTATED);
        let (filings, assignments) = assigned(Template::Insurer);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![
            ("100".to_owned(), "us-gaap/alias/revenue@1".to_owned()),
            ("112".to_owned(), "us-gaap/alias/revenue@1".to_owned()),
        ];

        let result = without_contradicted_totals(&candidates, &templates);

        assert_eq!(totals(&result, BenefitsLossesAndExpenses), expected_result);
    }

    #[test]
    fn should_keep_the_total_when_a_gain_lowers_it_below_its_parts() {
        let candidates = candidates_of(&BRIGHTHOUSE);
        let (filings, assignments) = assigned(Template::Insurer);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![("2141".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = without_contradicted_totals(&candidates, &templates);

        assert_eq!(totals(&result, BenefitsLossesAndExpenses), expected_result);
    }

    /// The proven costs are 2,873, the parts are 3,083, and the total leaves out 25% of the proven costs.
    #[test]
    fn should_keep_the_total_when_the_proven_costs_are_below_its_parts() {
        let candidates = candidates_of(&with(BRIGHTHOUSE, PretaxIncome, Some("4000")));
        let (filings, assignments) = assigned(Template::Insurer);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![("2141".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = without_contradicted_totals(&candidates, &templates);

        assert_eq!(totals(&result, BenefitsLossesAndExpenses), expected_result);
    }

    /// The parts are 4,726, and the total leaves out 21% of the proven costs.
    #[test]
    fn should_keep_the_total_when_it_is_above_its_parts() {
        let candidates = candidates_of(&with(STATE_AUTO, BenefitsLossesAndExpenses, Some("9000")));
        let (filings, assignments) = assigned(Template::Insurer);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![("9000".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = without_contradicted_totals(&candidates, &templates);

        assert_eq!(totals(&result, BenefitsLossesAndExpenses), expected_result);
    }

    /// The parts are 3,083 and the proven costs are 3,200, but the total leaves out only 6%.
    #[test]
    fn should_keep_the_total_when_it_leaves_out_a_small_share_of_the_costs() {
        let candidates = candidates_of(&with(
            with(BRIGHTHOUSE, BenefitsLossesAndExpenses, Some("3000")),
            PretaxIncome,
            Some("3673"),
        ));
        let (filings, assignments) = assigned(Template::Insurer);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![("3000".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = without_contradicted_totals(&candidates, &templates);

        assert_eq!(totals(&result, BenefitsLossesAndExpenses), expected_result);
    }

    #[test]
    fn should_keep_the_total_when_no_pretax_income_and_no_operating_expenses_prove_the_costs() {
        let candidates = candidates_of(&with(STATE_AUTO, OperatingExpenses, Some("9000")));
        let (filings, assignments) = assigned(Template::Insurer);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![("73".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = without_contradicted_totals(&candidates, &templates);

        assert_eq!(totals(&result, BenefitsLossesAndExpenses), expected_result);
    }

    #[test]
    fn should_keep_the_total_when_a_conflict_blocks_one_of_its_parts() {
        let candidates = candidates_of(&with(STATE_AUTO, PolicyAcquisitionCostAmortization, None));
        let (filings, assignments) = assigned(Template::Insurer);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![("73".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = without_contradicted_totals(&candidates, &templates);

        assert_eq!(totals(&result, BenefitsLossesAndExpenses), expected_result);
    }

    #[test]
    fn should_keep_the_total_when_no_part_has_a_value() {
        let candidates = candidates_of(&[
            STATE_AUTO[0],
            STATE_AUTO[3],
            STATE_AUTO[4],
            STATE_AUTO[5],
            STATE_AUTO[6],
        ]);
        let (filings, assignments) = assigned(Template::Insurer);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![("73".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = without_contradicted_totals(&candidates, &templates);

        assert_eq!(totals(&result, BenefitsLossesAndExpenses), expected_result);
    }

    #[test]
    fn should_keep_the_total_when_the_company_has_another_template() {
        let candidates = candidates_of(&STATE_AUTO);
        let (filings, assignments) = assigned(Template::Industrial);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![("73".to_owned(), "us-gaap/alias/revenue@1".to_owned())];

        let result = without_contradicted_totals(&candidates, &templates);

        assert_eq!(totals(&result, BenefitsLossesAndExpenses), expected_result);
    }
}
