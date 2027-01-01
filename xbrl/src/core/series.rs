//! # Series
//!
//! Provides [`standardize_series`], which runs the rules that need every filing of one entity, and
//! its output [`SeriesOutcome`].
//!
//! The rules run in the order that [`standardize_series`] lists: [`with_restored_years`],
//! [`without_years_as_quarters`], [`without_contradicted_totals`], [`without_mislabeled_totals`],
//! [`newest_filing`], [`derive_q4`],
//! [`derive_from_closed_groups`], [`sum_segments`], the checks, the check of the required concepts, then
//! chronology. Values with dimensions pass [`newest_filing`] and
//! reach the output. Of the later rules, only [`sum_segments`] reads values with dimensions. No rule here
//! builds the segment reconciliation, so the output holds no line of it.

use super::candidate::Candidate;
use super::chronology::check_chronology;
use super::closed_group::derive_from_closed_groups;
use super::contradicted_total::without_contradicted_totals;
use super::dedup::{Series, newest_filing};
use super::elements::CanonicalElementKind;
use super::filing::Filing;
use super::finding::Finding;
use super::mislabeled_total::without_mislabeled_totals;
use super::period_identity::derive_q4;
use super::period_template::PeriodTemplates;
use super::required_check::check_required;
use super::restored_year::with_restored_years;
use super::roll_up_check::check_roll_ups;
use super::segment_sum::sum_segments;
use super::standardized::StandardizedFact;
use super::sum_check::check_all_sums;
use super::taxonomy::registry::Registry;
use super::template::TemplateAssignment;
use super::year_as_quarter::without_years_as_quarters;

/// The standardized facts and the findings of one entity after [`standardize_series`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesOutcome {
    /// The facts of `core/dedup/newest-filing@1`, the fourth quarters, the roll-up values, and the
    /// segment sums, sorted by series key, with the blocked series keys.
    pub series: Series,
    /// The findings of [`check_roll_ups`], then of [`check_all_sums`], then of
    /// [`check_required`], then of [`check_chronology`], which end with the conflicts.
    pub findings: Vec<Finding>,
}

/// Runs the rules, the checks, and chronology on the candidates of one entity.
///
/// First, [`with_restored_years`] gives each amount of a year the dates of the year, if the filing gives it
/// only the dates of the fourth quarter. Next, [`without_years_as_quarters`] drops each fourth quarter that
/// holds the amount of the year from `candidates`. Then [`without_contradicted_totals`] drops the wrong totals of the costs, and
/// [`without_mislabeled_totals`] drops each other comprehensive income that is a total or probably one. Steps 1, 2, 4, and 9
/// read the candidates that are left. Step 8 reads all of them, because a dropped value still has a tag in
/// its filing. The function then calls, in this order:
///
/// 1. [`newest_filing`] on `candidates`, which gives the series.
/// 2. [`derive_q4`] on the series, with `candidates`, which gives the fourth quarters.
/// 3. [`derive_from_closed_groups`] on the series and the fourth quarters, which gives the roll-up
///    values.
/// 4. [`sum_segments`] on `candidates`, with the series, the values of steps 2 and 3, and `registry`,
///    which gives the segment sums. No rule derives a value from them.
/// 5. `added` is the fourth quarters, then the roll-up values, then the segment sums.
/// 6. [`check_roll_ups`] with `added`.
/// 7. [`check_all_sums`] with the same `added`.
/// 8. [`check_required`] with the same `added`, `candidates`, `filings`, and `required`.
/// 9. [`check_chronology`] on the series with `added` merged in, with `candidates`, `filings`, and
///    `conflicts` as the findings of dedup.
///
/// `candidates` holds the candidates of every filing of the entity. `filings` holds the filings of
/// the entity, for the forms and the fiscal year end. `assignments` holds the industry templates of
/// `filings`. [`without_contradicted_totals`] and steps 3, 6, and 8 read them as [`PeriodTemplates`]. If
/// it is empty, no period has a template. `conflicts` holds the [`Finding::Conflict`] findings of the
/// filings of `candidates`. `required` holds the required standard concepts of the plug-in, such
/// as [`UsGaap::required_concepts`]. `registry` gives the kind of
/// each segment axis. Without a plug-in that has segment axes, step 4 gives no value.
///
/// [`UsGaap::required_concepts`]: crate::us_gaap::UsGaap::required_concepts
#[must_use]
pub fn standardize_series(
    candidates: &[Candidate],
    filings: &[Filing],
    assignments: &[TemplateAssignment],
    conflicts: Vec<Finding>,
    required: &[CanonicalElementKind],
    registry: &Registry<'_>,
) -> SeriesOutcome {
    let templates = PeriodTemplates::new(filings, assignments);
    let restored = with_restored_years(candidates);
    let without_years = without_years_as_quarters(&restored);
    let without_contradicted = without_contradicted_totals(&without_years, &templates);
    let kept = without_mislabeled_totals(&without_contradicted);
    let series = newest_filing(&kept);
    let mut added = derive_q4(&series, &kept);
    let roll_ups = derive_from_closed_groups(&series, &added, &templates);
    added.extend(roll_ups);
    let segment_sums = sum_segments(&kept, &series, &added, registry);
    added.extend(segment_sums);
    let mut findings = check_roll_ups(&series, &added, &templates);
    findings.extend(check_all_sums(&series, &added));
    findings.extend(check_required(
        &series, &added, candidates, filings, required, &templates,
    ));
    let chronology = check_chronology(merged(series, added), &kept, filings, conflicts);
    findings.extend(chronology.findings);
    SeriesOutcome {
        series: chronology.series,
        findings,
    }
}

/// Returns `series` with `added` in its facts, sorted by series key.
fn merged(series: Series, added: Vec<StandardizedFact>) -> Series {
    let mut facts = series.facts;
    facts.extend(added);
    facts.sort_by_cached_key(StandardizedFact::series_key);
    Series {
        facts,
        blocked: series.blocked,
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use bigdecimal::BigDecimal;
    use jiff::civil::Date;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::candidate::CandidateValue;
    use crate::core::elements::{
        BalanceSheetConcept, CanonicalElementKind, Concept, DebtMaturityConcept,
        IncomeStatementConcept,
    };
    use crate::core::fact::{Dimensions, FilingSource};
    use crate::core::finding::MissingReason;
    use crate::core::period::{Duration, Period};
    use crate::core::rule::RuleId;
    use crate::core::segment::ReconciliationLine;
    use crate::core::taxonomy::registry::Plugin;
    use crate::core::template::Template;
    use crate::tests::fixtures::sample_fact::{candidate, date, filing, source};
    use crate::tests::fixtures::sample_template::assignment;
    use crate::us_gaap::UsGaap;

    /// The concept, the period, and the rule of a standardized fact.
    type Summary = (CanonicalElementKind, String, String);

    /// Runs [`standardize_series`] with [`UsGaap`] and its segment axes. The registry borrows the
    /// plug-in, so without this helper each test builds both.
    fn outcome_of(
        candidates: &[Candidate],
        filings: &[Filing],
        assignments: &[TemplateAssignment],
        conflicts: Vec<Finding>,
        required: &[CanonicalElementKind],
    ) -> SeriesOutcome {
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start");
        standardize_series(
            candidates,
            filings,
            assignments,
            conflicts,
            required,
            &registry,
        )
    }

    /// Returns the filing `0000320193-24-000123`, filed on 2024-11-01.
    fn annual_report() -> FilingSource {
        source("0000320193-24-000123", date(2024, 11, 1))
    }

    /// Returns the fiscal year from 2023-10-01 to 2024-09-28.
    fn fiscal_year() -> Period {
        Period::Duration(
            Duration::from_dates(date(2023, 10, 1), date(2024, 9, 28))
                .expect("Given an end after the start, the creation should always succeed"),
        )
    }

    /// Returns the nine months from 2023-10-01 to 2024-06-29.
    fn nine_months() -> Period {
        Period::Duration(
            Duration::from_dates(date(2023, 10, 1), date(2024, 6, 29))
                .expect("Given an end after the start, the creation should always succeed"),
        )
    }

    /// Returns the fiscal year end 2024-09-28.
    const fn year_end() -> Period {
        Period::Instant {
            end: date(2024, 9, 28),
        }
    }

    /// Returns the candidate `concept` = `amount` at `period` from `filing`.
    fn value(
        filing: &FilingSource,
        concept: impl Into<CanonicalElementKind>,
        period: Period,
        amount: &str,
    ) -> Candidate {
        Candidate {
            concept: concept.into(),
            period,
            ..candidate(filing, amount)
        }
    }

    /// Returns the candidate `concept` = `amount` at [`year_end`] from [`annual_report`].
    fn at_year_end(concept: impl Into<CanonicalElementKind>, amount: &str) -> Candidate {
        value(&annual_report(), concept, year_end(), amount)
    }

    /// Returns the revenue = `amount` of the fiscal year from [`annual_report`], with `pairs` as its
    /// dimensions.
    fn revenue_in(pairs: &[(&str, &str)], amount: &str) -> Candidate {
        Candidate {
            dimensions: Dimensions::new(pairs.iter().copied()).expect(
                "Given hardcoded axis and member pairs, the creation should always succeed",
            ),
            ..value(
                &annual_report(),
                IncomeStatementConcept::Revenue.element(),
                fiscal_year(),
                amount,
            )
        }
    }

    /// Returns a balance sheet at [`year_end`] whose `Liabilities` is unknown and adds up to 7,468.
    fn balance_sheet_without_liabilities() -> Vec<Candidate> {
        vec![
            at_year_end(BalanceSheetConcept::LiabilitiesAndEquity.element(), "7216"),
            at_year_end(BalanceSheetConcept::Equity.element(), "-252"),
            at_year_end(
                BalanceSheetConcept::EquityAttributableToParent.element(),
                "-252",
            ),
        ]
    }

    /// Returns a ladder at [`year_end`] with the total 1,000 and six buckets of 100, so the ladder
    /// adds up to 600 and fails the check.
    fn ladder_that_does_not_add_up() -> Vec<Candidate> {
        DebtMaturityConcept::ALL
            .iter()
            .map(|concept| match concept {
                DebtMaturityConcept::LongTermDebtIncludingCurrentMaturities => {
                    at_year_end(concept.element(), "1000")
                }
                _ => at_year_end(concept.element(), "100"),
            })
            .collect()
    }

    /// Returns the fourth quarter from 2024-06-30 to 2024-09-28.
    fn fourth_quarter() -> Period {
        Period::Duration(
            Duration::from_dates(date(2024, 6, 30), date(2024, 9, 28))
                .expect("Given an end after the start, the creation should always succeed"),
        )
    }

    const FILED_TOTAL: &str = "us-gaap/alias/net-income-attributable-to-parent@1";
    const REPLACED_TOTAL: &str = "us-gaap/replaced-total/net-income-attributable-to-parent@1";

    const PARENT: CanonicalElementKind =
        IncomeStatementConcept::NetIncomeAttributableToParent.element();
    const ALL_OWNERS: CanonicalElementKind = IncomeStatementConcept::NetIncome.element();

    /// Returns `candidate` with the rule `rule`.
    fn with_rule(candidate: Candidate, rule: &str) -> Candidate {
        Candidate {
            rule: RuleId::from_str(rule).expect(
                "Given a hardcoded rule ID in the documented form, the parse should always succeed",
            ),
            ..candidate
        }
    }

    /// Returns the net income of the parent and of all owners for the year and the nine months. `nine_months_rule` and
    /// `year_rule` give the net income of the parent.
    fn net_incomes(nine_months_rule: &str, year_rule: &str) -> Vec<Candidate> {
        vec![
            with_rule(
                value(&annual_report(), PARENT, nine_months(), "67000000"),
                nine_months_rule,
            ),
            with_rule(
                value(&annual_report(), PARENT, fiscal_year(), "100000000"),
                year_rule,
            ),
            value(&annual_report(), ALL_OWNERS, nine_months(), "70000000"),
            value(&annual_report(), ALL_OWNERS, fiscal_year(), "100000000"),
        ]
    }

    /// Returns each value of the net income of the parent for [`fourth_quarter`] in the series of `candidates`.
    fn fourth_quarters_of_the_parent(candidates: &[Candidate]) -> Vec<BigDecimal> {
        outcome_of(candidates, &[], &[], Vec::new(), &[])
            .series
            .facts
            .into_iter()
            .filter(|fact| fact.concept == PARENT && fact.period == fourth_quarter())
            .map(|fact| fact.value)
            .collect()
    }

    #[test]
    fn should_give_no_fourth_quarter_of_the_parent_when_only_the_nine_months_replace_the_filed_total()
     {
        let candidates = net_incomes(REPLACED_TOTAL, FILED_TOTAL);

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = fourth_quarters_of_the_parent(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_fourth_quarter_of_the_parent_when_the_noncontrolling_interest_has_values() {
        let interest =
            IncomeStatementConcept::NetIncomeAttributableToNoncontrollingInterest.element();
        let mut candidates = net_incomes(REPLACED_TOTAL, FILED_TOTAL);
        candidates.push(value(&annual_report(), interest, nine_months(), "3000000"));
        candidates.push(value(&annual_report(), interest, fiscal_year(), "4000000"));

        let expected_result = vec![BigDecimal::from(29_000_000)];

        let result = fourth_quarters_of_the_parent(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_fourth_quarter_of_the_parent_when_no_value_replaces_a_filed_total() {
        let candidates = net_incomes(FILED_TOTAL, FILED_TOTAL);

        let expected_result = vec![BigDecimal::from(33_000_000)];

        let result = fourth_quarters_of_the_parent(&candidates);

        assert_eq!(result, expected_result);
    }

    /// Returns each value of `wanted` for [`fiscal_year`], in a series with one other value for the year: `given`, which is 100 million.
    /// A value that replaces a filed total ends on `end`, a year after `start`.
    fn values_near_other_owners(
        wanted: CanonicalElementKind,
        given: CanonicalElementKind,
        start: Date,
        end: Date,
    ) -> Vec<BigDecimal> {
        let other_year = Period::Duration(
            Duration::from_dates(start, end)
                .expect("Given an end after the start, the creation should always succeed"),
        );
        let candidates = vec![
            with_rule(
                value(&annual_report(), PARENT, other_year, "67000000"),
                REPLACED_TOTAL,
            ),
            with_rule(
                value(&annual_report(), given, fiscal_year(), "100000000"),
                FILED_TOTAL,
            ),
        ];
        outcome_of(&candidates, &[], &[], Vec::new(), &[])
            .series
            .facts
            .into_iter()
            .filter(|fact| fact.concept == wanted && fact.period == fiscal_year())
            .map(|fact| fact.value)
            .collect()
    }

    #[test]
    fn should_give_the_net_income_of_all_owners_to_the_parent_when_the_other_owners_are_two_years_older()
     {
        let start = date(2021, 9, 26);
        let end = date(2022, 9, 24);

        let expected_result = vec![BigDecimal::from(100_000_000)];

        let result = values_near_other_owners(PARENT, ALL_OWNERS, start, end);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_net_income_of_the_parent_when_the_year_before_has_other_owners() {
        let start = date(2022, 9, 25);
        let end = date(2023, 9, 30);

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = values_near_other_owners(PARENT, ALL_OWNERS, start, end);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_net_income_of_all_owners_when_the_filing_reports_only_the_one_of_the_parent()
    {
        let start = date(2022, 9, 25);
        let end = date(2023, 9, 30);

        let expected_result = vec![BigDecimal::from(100_000_000)];

        let result = values_near_other_owners(ALL_OWNERS, PARENT, start, end);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_net_income_of_all_owners_when_the_year_has_only_a_replacing_value() {
        let candidates = vec![with_rule(
            value(&annual_report(), PARENT, fiscal_year(), "67000000"),
            REPLACED_TOTAL,
        )];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result: Vec<BigDecimal> = outcome_of(&candidates, &[], &[], Vec::new(), &[])
            .series
            .facts
            .into_iter()
            .filter(|fact| fact.concept == ALL_OWNERS && fact.period == fiscal_year())
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_fourth_quarter_of_all_owners_when_the_filing_reports_only_the_income_of_the_parent()
     {
        let year_before = Period::Duration(
            Duration::from_dates(date(2022, 9, 25), date(2023, 9, 30))
                .expect("Given an end after the start, the creation should always succeed"),
        );
        let mut candidates = net_incomes(FILED_TOTAL, FILED_TOTAL);
        candidates.retain(|candidate| candidate.concept == PARENT);
        candidates.push(with_rule(
            value(&annual_report(), PARENT, year_before, "50000000"),
            REPLACED_TOTAL,
        ));

        let expected_result = vec![BigDecimal::from(33_000_000)];

        let result: Vec<BigDecimal> = outcome_of(&candidates, &[], &[], Vec::new(), &[])
            .series
            .facts
            .into_iter()
            .filter(|fact| fact.concept == ALL_OWNERS && fact.period == fourth_quarter())
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    /// Returns the revenue of the fiscal year, 400, and of the nine months, 300, so the fourth
    /// quarter is 100.
    fn revenue_of_the_year_and_nine_months() -> Vec<Candidate> {
        vec![
            value(
                &annual_report(),
                IncomeStatementConcept::Revenue.element(),
                fiscal_year(),
                "400",
            ),
            value(
                &annual_report(),
                IncomeStatementConcept::Revenue.element(),
                nine_months(),
                "300",
            ),
        ]
    }

    /// Returns the [`Summary`] of each fact of `outcome` whose rule starts with `core/`.
    fn derived_summaries(outcome: &SeriesOutcome) -> Vec<Summary> {
        outcome
            .series
            .facts
            .iter()
            .filter(|fact| fact.rule.as_str().starts_with("core/"))
            .map(|fact| (fact.concept, fact.period.to_string(), fact.rule.to_string()))
            .collect()
    }

    /// Returns the name of the variant of each finding in `findings`.
    fn kinds(findings: &[Finding]) -> Vec<&'static str> {
        findings
            .iter()
            .map(|finding| match finding {
                Finding::UndeclaredFamily { .. } => "UndeclaredFamily",
                Finding::UnmappedRow { .. } => "UnmappedRow",
                Finding::InvalidLabelFile { .. } => "InvalidLabelFile",
                Finding::InvalidCalculationFile { .. } => "InvalidCalculationFile",
                Finding::NotReported { .. } => "NotReported",
                Finding::Conflict { .. } => "Conflict",
                Finding::Gap { .. } => "Gap",
                Finding::MissingRequired { .. } => "MissingRequired",
                Finding::MissingReport { .. } => "MissingReport",
                Finding::Overlap { .. } => "Overlap",
                Finding::Restatement { .. } => "Restatement",
                Finding::ProductTotal { .. } => "ProductTotal",
                Finding::SuspiciousPeriod { .. } => "SuspiciousPeriod",
                Finding::RollUpMismatch { .. } => "RollUpMismatch",
                Finding::NegativeOther { .. } => "NegativeOther",
                Finding::MixedStarts { .. } => "MixedStarts",
                Finding::MixedScopes { .. } => "MixedScopes",
                Finding::RollForwardMismatch { .. } => "RollForwardMismatch",
                Finding::SumMismatch { .. } => "SumMismatch",
            })
            .collect()
    }

    /// Returns a conflict of the revenue of [`annual_report`] between the ranks 0 and 1.
    fn revenue_conflict() -> Finding {
        let revenue = candidate(&annual_report(), "100");
        Finding::Conflict {
            entity: revenue.entity,
            key: revenue
                .inputs
                .first()
                .cloned()
                .expect("Given the revenue builder, the candidate should always have one input"),
            ranks: vec![1],
            standard_concept: Some(IncomeStatementConcept::Revenue.element()),
        }
    }

    #[test]
    fn should_give_the_fourth_quarter_and_the_roll_up_value_when_the_series_holds_their_inputs() {
        let mut candidates = vec![
            value(
                &annual_report(),
                IncomeStatementConcept::Revenue.element(),
                fiscal_year(),
                "400",
            ),
            value(
                &annual_report(),
                IncomeStatementConcept::Revenue.element(),
                nine_months(),
                "300",
            ),
        ];
        candidates.extend(balance_sheet_without_liabilities());
        let filings: Vec<Filing> = Vec::new();
        let conflicts = Vec::new();

        let expected_result = vec![
            (
                BalanceSheetConcept::Liabilities.element(),
                "2024-09-28".to_string(),
                "core/roll-up/liabilities-and-equity@1".to_string(),
            ),
            (
                IncomeStatementConcept::Revenue.element(),
                "2024-06-30 to 2024-09-28".to_string(),
                "core/period/q4-from-fy@2".to_string(),
            ),
        ];

        let result = derived_summaries(&outcome_of(&candidates, &filings, &[], conflicts, &[]));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_fourth_quarter_when_a_filing_gives_the_year_the_dates_of_the_quarter() {
        let candidates = [
            (nine_months(), "300000000"),
            (fiscal_year(), "400000000"),
            (fourth_quarter(), "400000000"),
        ]
        .map(|(period, amount)| {
            let revenue = IncomeStatementConcept::Revenue.element();
            value(&annual_report(), revenue, period, amount)
        });
        let quarter = fourth_quarter();

        let expected_result = vec!["100000000".to_owned()];

        let outcome = outcome_of(&candidates, &[], &[], Vec::new(), &[]);
        let result: Vec<String> = outcome
            .series
            .facts
            .iter()
            .filter(|fact| fact.period == quarter)
            .map(|fact| fact.value.to_string())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_other_comprehensive_income_when_the_filing_puts_its_element_on_the_total()
    {
        let other_income = IncomeStatementConcept::OtherComprehensiveIncome.element();
        let candidates = [
            (IncomeStatementConcept::NetIncome.element(), "344094000"),
            (other_income, "345370000"),
            (
                IncomeStatementConcept::ComprehensiveIncome.element(),
                "345370000",
            ),
        ]
        .map(|(concept, amount)| value(&annual_report(), concept, fiscal_year(), amount));

        let expected_result = vec!["1276000".to_owned()];

        let outcome = outcome_of(&candidates, &[], &[], Vec::new(), &[]);
        let result: Vec<String> = outcome
            .series
            .facts
            .iter()
            .filter(|fact| fact.concept == other_income)
            .map(|fact| fact.value.to_string())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_no_fourth_quarter_when_the_year_is_corrected_and_the_nine_months_are_doubtful()
    {
        // M&T Bank for 2012, on the dates of the fixture. 0001193125-12-454853 gives the nine months,
        // 0001193125-13-071824 the mislabeled year, and 0001193125-15-056342 its comprehensive income.
        let net_income = IncomeStatementConcept::NetIncome.element();
        let other_income = IncomeStatementConcept::OtherComprehensiveIncome.element();
        let total = IncomeStatementConcept::ComprehensiveIncome.element();
        let candidates = [
            (net_income, nine_months(), "733305000"),
            (other_income, nine_months(), "859671000"),
            (net_income, fiscal_year(), "1029498000"),
            (other_income, fiscal_year(), "1145675000"),
            (total, fiscal_year(), "1145675000"),
        ]
        .map(|(concept, period, amount)| value(&annual_report(), concept, period, amount));

        let expected_result = vec!["116177000".to_owned()];

        let outcome = outcome_of(&candidates, &[], &[], Vec::new(), &[]);
        let result: Vec<String> = outcome
            .series
            .facts
            .iter()
            .filter(|fact| fact.concept == other_income)
            .map(|fact| fact.value.to_string())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_year_and_the_fourth_quarter_when_a_filing_gives_the_year_only_the_dates_of_the_quarter()
     {
        let revenue = IncomeStatementConcept::Revenue.element();
        let pretax_income = IncomeStatementConcept::PretaxIncome.element();
        let candidates = [
            (revenue, nine_months(), "300000000"),
            (revenue, fourth_quarter(), "400000000"),
            (pretax_income, nine_months(), "60000000"),
            (pretax_income, fourth_quarter(), "80000000"),
            (pretax_income, fiscal_year(), "80000000"),
        ]
        .map(|(concept, period, amount)| value(&annual_report(), concept, period, amount));

        let expected_result = vec![
            (1, "100000000".to_owned()),
            (3, "300000000".to_owned()),
            (4, "400000000".to_owned()),
        ];

        let outcome = outcome_of(&candidates, &[], &[], Vec::new(), &[]);
        let mut result: Vec<(u16, String)> = outcome
            .series
            .facts
            .iter()
            .filter(|fact| fact.concept == revenue)
            .map(|fact| (fact.period.quarters(), fact.value.to_string()))
            .collect();
        result.sort();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_quarter_of_an_older_filing_when_the_newest_gives_it_the_amount_of_the_year()
    {
        let later = source("0000320193-25-000079", date(2025, 11, 1));
        let revenue = IncomeStatementConcept::Revenue.element();
        let candidates = vec![
            value(&annual_report(), revenue, nine_months(), "300000000"),
            value(&annual_report(), revenue, fiscal_year(), "400000000"),
            value(&annual_report(), revenue, fourth_quarter(), "98000000"),
            value(&later, revenue, fiscal_year(), "400000000"),
            value(&later, revenue, fourth_quarter(), "400000000"),
        ];
        let quarter = fourth_quarter();

        let expected_result = vec!["98000000".to_owned()];

        let outcome = outcome_of(&candidates, &[], &[], Vec::new(), &[]);
        let result: Vec<String> = outcome
            .series
            .facts
            .iter()
            .filter(|fact| fact.period == quarter)
            .map(|fact| fact.value.to_string())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_roll_up_mismatch_and_a_sum_mismatch_when_a_group_and_a_ladder_do_not_add_up()
    {
        let mut candidates = vec![at_year_end(
            BalanceSheetConcept::Liabilities.element(),
            "7000",
        )];
        candidates.extend(balance_sheet_without_liabilities());
        candidates.extend(ladder_that_does_not_add_up());
        let filings: Vec<Filing> = Vec::new();
        let conflicts = Vec::new();

        let expected_result = vec!["RollUpMismatch", "SumMismatch"];

        let result = kinds(&outcome_of(&candidates, &filings, &[], conflicts, &[]).findings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_fact_with_a_role_rule_when_a_filing_reports_segment_values() {
        let candidates = vec![
            revenue_in(&[], "190"),
            revenue_in(&[("BusinessSegments", "Cloud")], "100"),
            revenue_in(&[("BusinessSegments", "Devices")], "100"),
            revenue_in(&[("ConsolidationItems", "IntersegmentElimination")], "-10"),
            revenue_in(&[("ConsolidationItems", "CorporateNonSegment")], "5"),
        ];
        let any = candidate(&annual_report(), "0");
        let role_rules: Vec<RuleId> = [
            ReconciliationLine::Elimination(any.clone()),
            ReconciliationLine::Corporate(any),
            ReconciliationLine::Unreconciled(BigDecimal::from(0)),
        ]
        .iter()
        .filter_map(ReconciliationLine::role_rule)
        .collect();
        let filings: Vec<Filing> = Vec::new();
        let conflicts = Vec::new();

        let expected_result: Vec<String> = Vec::new();

        let result: Vec<String> = outcome_of(&candidates, &filings, &[], conflicts, &[])
            .series
            .facts
            .iter()
            .filter(|fact| role_rules.contains(&fact.rule))
            .map(|fact| fact.rule.to_string())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_conflicts_after_the_findings_of_chronology_when_dedup_reports_a_conflict() {
        let candidates = vec![
            candidate(
                &source("0000320193-23-000106", date(2023, 11, 3)),
                "390000000",
            ),
            candidate(&annual_report(), "391000000"),
        ];
        let filings: Vec<Filing> = Vec::new();
        let conflicts = vec![revenue_conflict()];

        let expected_result = vec!["Restatement", "Conflict"];

        let result = kinds(&outcome_of(&candidates, &filings, &[], conflicts, &[]).findings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dimensions_of_a_segment_value_when_the_series_holds_it() {
        let segment = revenue_in(&[("BusinessSegments", "Cloud")], "100");
        let candidates = vec![segment.clone()];
        let filings: Vec<Filing> = Vec::new();
        let conflicts = Vec::new();

        let expected_result = vec![segment.dimensions];

        let result: Vec<Dimensions> = outcome_of(&candidates, &filings, &[], conflicts, &[])
            .series
            .facts
            .into_iter()
            .map(|fact| fact.dimensions)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_a_roll_up_value_from_a_fourth_quarter_when_the_group_needs_it() {
        let mut candidates = revenue_of_the_year_and_nine_months();
        candidates.push(value(
            &annual_report(),
            IncomeStatementConcept::GrossProfit.element(),
            fourth_quarter(),
            "40",
        ));
        let filings: Vec<Filing> = Vec::new();
        let conflicts = Vec::new();

        let expected_result = vec![
            (
                IncomeStatementConcept::Revenue.element(),
                "2024-06-30 to 2024-09-28".to_string(),
                "core/period/q4-from-fy@2".to_string(),
            ),
            (
                IncomeStatementConcept::CostOfRevenue.element(),
                "2024-06-30 to 2024-09-28".to_string(),
                "core/roll-up/gross-profit@1".to_string(),
            ),
        ];

        let result = derived_summaries(&outcome_of(&candidates, &filings, &[], conflicts, &[]));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_roll_up_mismatch_when_a_fourth_quarter_breaks_a_group() {
        let mut candidates = revenue_of_the_year_and_nine_months();
        candidates.extend([
            value(
                &annual_report(),
                IncomeStatementConcept::GrossProfit.element(),
                fourth_quarter(),
                "40",
            ),
            value(
                &annual_report(),
                IncomeStatementConcept::CostOfRevenue.element(),
                fourth_quarter(),
                "20",
            ),
        ]);
        let filings: Vec<Filing> = Vec::new();
        let conflicts = Vec::new();

        let expected_result = vec!["RollUpMismatch"];

        let result = kinds(&outcome_of(&candidates, &filings, &[], conflicts, &[]).findings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_missing_required_before_chronology_when_a_required_concept_has_no_value() {
        let candidates: Vec<Candidate> = Vec::new();
        let filings = vec![filing("10-K", date(2024, 9, 28), "0928")];
        let conflicts = vec![revenue_conflict()];
        let required = [BalanceSheetConcept::Assets.element()];

        let expected_result = vec!["MissingRequired", "Conflict"];

        let result = kinds(&outcome_of(&candidates, &filings, &[], conflicts, &required).findings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_a_blocked_series_key_when_the_newest_candidate_is_blocked() {
        let blocked = Candidate {
            value: CandidateValue::Blocked,
            ..candidate(&annual_report(), "391")
        };
        let candidates = vec![blocked.clone()];
        let filings: Vec<Filing> = Vec::new();
        let conflicts = Vec::new();

        let expected_result = vec![blocked.series_key()];

        let result = outcome_of(&candidates, &filings, &[], conflicts, &[])
            .series
            .blocked;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_use_the_template_in_the_derivation_the_check_and_the_required_concepts_when_it_is_assigned()
     {
        let income = |concept: IncomeStatementConcept, amount| {
            value(&annual_report(), concept.element(), fiscal_year(), amount)
        };
        let candidates = vec![
            income(IncomeStatementConcept::NetInterestIncome, "60"),
            income(IncomeStatementConcept::NoninterestIncome, "40"),
            income(IncomeStatementConcept::ProvisionForCreditLosses, "10"),
            income(IncomeStatementConcept::NoninterestExpense, "50"),
            income(IncomeStatementConcept::PretaxIncome, "30"),
        ];
        let filings = vec![filing("10-K", date(2024, 9, 28), "0928")];
        let assignments = vec![assignment(&filings[0], Template::Bank, false)];

        let expected_result = (
            vec!["core/roll-up/bank-revenue@1".to_owned()],
            vec!["RollUpMismatch", "MissingRequired"],
        );

        let outcome = outcome_of(&candidates, &filings, &assignments, Vec::new(), &[]);
        let result = (
            derived_summaries(&outcome)
                .into_iter()
                .map(|(_, _, rule)| rule)
                .collect::<Vec<_>>(),
            kinds(&outcome.findings),
        );

        assert_eq!(result, expected_result);
    }

    /// A later filing restates the year from 100 to 112 million and does not restate the nine months.
    #[test]
    fn should_derive_the_fourth_quarter_from_the_original_total_when_a_later_filing_restates_the_year()
     {
        let later = source("0000320193-25-000079", date(2025, 11, 1));
        let next_year = Period::Duration(
            Duration::from_dates(date(2024, 9, 29), date(2025, 9, 27))
                .expect("Given an end after the start, the creation should always succeed"),
        );
        let total = IncomeStatementConcept::BenefitsLossesAndExpenses.element();
        let claims = IncomeStatementConcept::PolicyholderBenefitsAndClaims.element();
        let revenue = IncomeStatementConcept::Revenue.element();
        let pretax_income = IncomeStatementConcept::PretaxIncome.element();
        let candidates = vec![
            value(&annual_report(), revenue, fiscal_year(), "115000000"),
            value(&annual_report(), claims, fiscal_year(), "95000000"),
            value(&annual_report(), total, fiscal_year(), "100000000"),
            value(&annual_report(), pretax_income, fiscal_year(), "15000000"),
            value(&annual_report(), total, nine_months(), "74000000"),
            value(&later, revenue, fiscal_year(), "130000000"),
            value(&later, claims, fiscal_year(), "108000000"),
            value(&later, total, fiscal_year(), "112000000"),
            value(&later, pretax_income, fiscal_year(), "18000000"),
            value(&later, total, next_year, "120000000"),
        ];
        let filings = vec![filing("10-K", date(2024, 9, 28), "0928")];
        let assignments = vec![assignment(&filings[0], Template::Insurer, false)];

        let expected_result = vec!["26000000".to_owned()];

        let outcome = outcome_of(&candidates, &filings, &assignments, Vec::new(), &[]);
        let result: Vec<String> = outcome
            .series
            .facts
            .iter()
            .filter(|fact| fact.concept == total && fact.period == fourth_quarter())
            .map(|fact| fact.value.to_string())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_call_a_total_untagged_when_the_rule_drops_the_only_one() {
        let total = IncomeStatementConcept::BenefitsLossesAndExpenses.element();
        let income = |concept: IncomeStatementConcept, amount| {
            value(&annual_report(), concept.element(), fiscal_year(), amount)
        };
        let candidates = vec![
            income(IncomeStatementConcept::Revenue, "505"),
            income(IncomeStatementConcept::PolicyholderBenefitsAndClaims, "377"),
            income(IncomeStatementConcept::BenefitsLossesAndExpenses, "279"),
            income(IncomeStatementConcept::PretaxIncome, "60"),
        ];
        let filings = vec![Filing {
            id: annual_report().filing,
            ..filing("10-K", date(2024, 9, 28), "0928")
        }];
        let assignments = vec![assignment(&filings[0], Template::Insurer, false)];

        let expected_result = vec![None];

        let outcome = outcome_of(&candidates, &filings, &assignments, Vec::new(), &[]);
        let result: Vec<Option<MissingReason>> = outcome
            .findings
            .iter()
            .filter_map(|finding| match finding {
                Finding::MissingRequired {
                    concept, reason, ..
                } if *concept == total => Some(*reason),
                _ => None,
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    /// The year reports 48 as its total, and a later copy of the year reports 8 from the line "Other". The
    /// nine months report 36.
    #[test]
    fn should_derive_the_fourth_quarter_from_the_filed_total_when_a_later_filing_tags_another_line()
    {
        let later = source("0000320193-25-000079", date(2025, 11, 1));
        let expense = IncomeStatementConcept::NoninterestExpense.element();
        let income = |concept: IncomeStatementConcept, amount| {
            value(&annual_report(), concept.element(), fiscal_year(), amount)
        };
        let candidates = vec![
            income(IncomeStatementConcept::Revenue, "67"),
            income(IncomeStatementConcept::CompensationExpense, "23"),
            income(IncomeStatementConcept::PretaxIncome, "19"),
            value(&annual_report(), expense, fiscal_year(), "48"),
            value(&later, expense, fiscal_year(), "8"),
            value(&annual_report(), expense, nine_months(), "36"),
        ];
        let filings = vec![filing("10-K", date(2024, 9, 28), "0928")];
        let assignments = vec![assignment(&filings[0], Template::Bank, false)];

        let expected_result = vec![
            (nine_months().to_string(), "36".to_owned()),
            (fourth_quarter().to_string(), "12".to_owned()),
            (fiscal_year().to_string(), "48".to_owned()),
        ];

        let outcome = outcome_of(&candidates, &filings, &assignments, Vec::new(), &[]);
        let result: Vec<(String, String)> = outcome
            .series
            .facts
            .iter()
            .filter(|fact| fact.concept == expense)
            .map(|fact| (fact.period.to_string(), fact.value.to_string()))
            .collect();

        assert_eq!(result, expected_result);
    }

    /// Returns the `Assets` of the company at [`year_end`], and the `Assets` and `concept` of the two
    /// business segments that cover it. The segments report 70 and 50 of `concept`.
    fn covering_segments(concept: BalanceSheetConcept) -> Vec<Candidate> {
        let of_segment = |segment, concept: BalanceSheetConcept, amount| Candidate {
            dimensions: Dimensions::new([("BusinessSegments", segment)]).expect(
                "Given hardcoded axis and member pairs, the creation should always succeed",
            ),
            ..at_year_end(concept.element(), amount)
        };
        vec![
            at_year_end(BalanceSheetConcept::Assets.element(), "300"),
            of_segment("Truck", BalanceSheetConcept::Assets, "200"),
            of_segment("FinancialServices", BalanceSheetConcept::Assets, "100"),
            of_segment("Truck", concept, "70"),
            of_segment("FinancialServices", concept, "50"),
        ]
    }

    /// Returns the concept, the value, and the rule of each fact of the company, but not its `Assets`.
    fn company_values(candidates: &[Candidate]) -> Vec<(CanonicalElementKind, String, String)> {
        outcome_of(candidates, &[], &[], Vec::new(), &[])
            .series
            .facts
            .into_iter()
            .filter(|fact| {
                fact.dimensions.is_empty() && fact.concept != BalanceSheetConcept::Assets.element()
            })
            .map(|fact| (fact.concept, fact.value.to_string(), fact.rule.to_string()))
            .collect()
    }

    #[test]
    fn should_derive_no_value_from_a_segment_sum_when_it_leaves_one_unknown_member_of_a_group() {
        let candidates = covering_segments(BalanceSheetConcept::CurrentAssets);

        let expected_result = vec![(
            BalanceSheetConcept::CurrentAssets.element(),
            "120".to_owned(),
            "core/segment-sum/business-segment@1".to_owned(),
        )];

        let result = company_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_missing_concept_when_a_segment_sum_fills_it() {
        let cash = BalanceSheetConcept::CashAndEquivalents;
        let candidates = covering_segments(cash);
        let filings = vec![filing("10-K", date(2024, 9, 28), "0928")];
        let required = [cash.element()];

        let expected_result: Vec<&str> = Vec::new();

        let result = kinds(&outcome_of(&candidates, &filings, &[], Vec::new(), &required).findings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_negative_other_when_a_segment_sum_exceeds_its_filed_parent() {
        let mut candidates = covering_segments(BalanceSheetConcept::CashAndEquivalents);
        candidates.push(at_year_end(
            BalanceSheetConcept::CurrentAssets.element(),
            "100",
        ));

        let expected_result = vec!["NegativeOther"];

        let result = kinds(&outcome_of(&candidates, &[], &[], Vec::new(), &[]).findings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_value_when_the_segments_cover_the_company() {
        let cash = BalanceSheetConcept::CashAndEquivalents;
        let filed = at_year_end(cash.element(), "125");
        let mut candidates = covering_segments(cash);
        candidates.push(filed);

        let expected_result = vec![(
            cash.element(),
            "125".to_owned(),
            "us-gaap/alias/revenue@1".to_owned(),
        )];

        let result = company_values(&candidates);

        assert_eq!(result, expected_result);
    }
}
