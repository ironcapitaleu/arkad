//! # Per-Share Sum
//!
//! Provides [`add_per_share_sums`], which gives the earnings per share to a filing that reports only their two parts: the
//! amounts of the continuing and of the discontinued operations.
//!
//! The rules come from [`PerShareSumRule`], so this module names no concept of a taxonomy.

use std::collections::BTreeSet;

use bigdecimal::BigDecimal;

use super::alias::FilingCandidates;
use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::concept::ConceptName;
use super::confidence::Confidence;
use super::dedup::Copies;
use super::fact::{Decimals, Dimensions};
use super::filed_sum::{PeriodKey, Reported, Values, half_unit, values_by_period};
use super::per_share_class::{Amount, filed_amount};
use super::taxonomy::per_share_sum::{PerShareSumRule, PerShareSumRules};
use super::taxonomy::registry::Registry;
use super::unit::Unit;

/// Adds the sum of the amounts per share of the continuing and the discontinued operations, if the filing reports no amount
/// for the whole.
///
/// For example, agilon health reports -0.98 USD and 0.03 USD for 2025, and no total. The sum is -0.95 USD.
///
/// A period with a candidate without dimensions, blocked or not, stays as it is. Only values without dimensions count. The
/// two parts need one unit, and the filing must report the average number of shares. Two tests must hold:
///
/// 1. **The whole.** The sum times the number of shares gives the income of the whole. That is the first one of
///    [`PerShareSumRule::incomes`] that the filing reports in the period. The continuing part alone is not nearer to it
///    than the sum.
/// 2. **The discontinued part.** Its amount times the number of shares gives one of
///    [`PerShareSumRule::discontinued_incomes`].
///
/// A filer can report the whole with the element of the continuing operations. The sum then counts the
/// discontinued operations twice, and test 1 fails. Test 2 fails for a part with the wrong sign.
///
/// Both tests allow the rounding of the values. The rounding of an amount per share is at most one cent, also if the
/// filer states a larger one. If the filer states none, the last digit of the amount gives it.
///
/// The candidate has the confidence [`Confidence::Computed`] and the rule [`PerShareSumRule::rule`]. Its inputs are the two parts.
/// Its decimals are the ones of the less precise part, and at least two.
#[must_use]
pub fn add_per_share_sums(
    resolved: FilingCandidates,
    copies: &Copies<'_>,
    registry: &Registry<'_>,
) -> FilingCandidates {
    let FilingCandidates {
        mut candidates,
        findings,
    } = resolved;
    let taken: BTreeSet<SeriesKey> = candidates.iter().map(Candidate::series_key).collect();
    let periods = values_by_period(copies);
    for plugin in registry.attached_per_share_sum_rules() {
        for rule in plugin.per_share_sum_rules() {
            let sums = periods
                .iter()
                .filter_map(|(key, values)| Some((key, Parts::of(rule, values)?)))
                .filter(|(key, parts)| parts.are_proven(rule, key, copies))
                .map(|(key, parts)| candidate(plugin, rule, key, &parts))
                .filter(|candidate| !taken.contains(&candidate.series_key()));
            candidates.extend(sums);
        }
    }
    FilingCandidates {
        candidates,
        findings,
    }
}

/// The two amounts per share of one period.
struct Parts<'a> {
    continuing: Reported<'a>,
    discontinued: Reported<'a>,
}

impl<'a> Parts<'a> {
    /// Returns the two parts of `values`, or `None` if one is missing or a conflict blocks it.
    fn of(rule: &PerShareSumRule, values: &Values<'a>) -> Option<Self> {
        let first = |concepts: &[ConceptName]| {
            concepts
                .iter()
                .find_map(|concept| values.get(concept))
                .copied()
                .flatten()
        };
        Some(Self {
            continuing: first(&rule.continuing)?,
            discontinued: first(&rule.discontinued)?,
        })
    }

    /// Returns `true` if both tests of [`add_per_share_sums`] hold.
    fn are_proven(&self, rule: &PerShareSumRule, key: &PeriodKey, copies: &Copies<'_>) -> bool {
        let Some(shares) = rule.average_shares.iter().find_map(|concept| {
            filed_amount(concept, key, &Dimensions::default(), |_| true, copies)
        }) else {
            return false;
        };
        let continuing = amount_per_share(self.continuing);
        let discontinued = amount_per_share(self.discontinued);
        let whole: Amount = [&continuing, &discontinued].into_iter().sum();
        let is_whole = rule
            .incomes
            .iter()
            .find(|concept| is_reported(concept, key, copies))
            .and_then(|concept| filed_income(concept, key, copies))
            .is_some_and(|filed| {
                let distance =
                    |per_share: &Amount| (&per_share.value * &shares.value - &filed.value).abs();
                filed.is_equal_to(&income(&whole, &shares))
                    && distance(&whole) <= distance(&continuing)
            });
        let product = income(&discontinued, &shares);
        is_whole
            && rule
                .discontinued_incomes
                .iter()
                .filter_map(|concept| filed_income(concept, key, copies))
                .any(|filed| filed.is_equal_to(&product))
    }
}

/// Returns `true` if the filing reports `concept` for the whole company in the entity and the period of `key`. A conflict counts.
fn is_reported(concept: &ConceptName, key: &PeriodKey, copies: &Copies<'_>) -> bool {
    copies
        .facts
        .iter()
        .copied()
        .chain(copies.conflicts.iter().map(|ranks| ranks[0]))
        .any(|fact| {
            fact.concept == *concept
                && fact.context.entity == key.entity
                && fact.context.period == key.period
                && fact.context.dimensions.is_empty()
        })
}

/// Returns the income `concept` of the whole company in the period and the currency of `key`.
fn filed_income(concept: &ConceptName, key: &PeriodKey, copies: &Copies<'_>) -> Option<Amount> {
    let is_currency_of_key = |unit: &Unit| unit.numerator() == key.unit.numerator();
    filed_amount(
        concept,
        key,
        &Dimensions::default(),
        is_currency_of_key,
        copies,
    )
}

/// Returns the income that `per_share` gives for `shares`.
fn income(per_share: &Amount, shares: &Amount) -> Amount {
    Amount {
        value: &per_share.value * &shares.value,
        half_unit: &per_share.half_unit * &shares.value + &shares.half_unit * per_share.value.abs(),
    }
}

/// Returns the value of `reported` with half of its rounding, as [`add_per_share_sums`] limits it.
fn amount_per_share(reported: Reported<'_>) -> Amount {
    let half_cent = BigDecimal::new(5.into(), 3);
    let decimals = match reported.fact.decimals {
        Some(decimals @ Decimals::Finite(_)) => Some(decimals),
        Some(Decimals::Infinite) | None => last_digit(reported.value),
    };
    Amount {
        value: reported.value.clone(),
        half_unit: half_unit(decimals).min(half_cent),
    }
}

/// Returns the decimals of the last digit of `value` other than zero.
fn last_digit(value: &BigDecimal) -> Option<Decimals> {
    i32::try_from(value.normalized().fractional_digit_count())
        .ok()
        .map(Decimals::Finite)
}

fn candidate(
    plugin: &dyn PerShareSumRules,
    rule: &PerShareSumRule,
    key: &PeriodKey,
    parts: &Parts<'_>,
) -> Candidate {
    let Parts {
        continuing,
        discontinued,
    } = parts;
    Candidate {
        source: continuing.fact.source.clone(),
        entity: key.entity.clone(),
        concept: rule.element,
        period: key.period,
        unit: key.unit.clone(),
        dimensions: Dimensions::default(),
        value: CandidateValue::Reported {
            value: continuing.value + discontinued.value,
            decimals: continuing
                .fact
                .decimals
                .zip(discontinued.fact.decimals)
                // The same limit as in `amount_per_share`.
                .map(|(one, other)| one.min(other).max(Decimals::Finite(2))),
            confidence: Confidence::Computed,
        },
        rule: rule.rule.clone(),
        release: plugin.release().clone(),
        inputs: vec![continuing.fact.key(), discontinued.fact.key()],
        scope: None,
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::concept::NamespaceFamily;
    use crate::core::dedup::more_precise;
    use crate::core::elements::PerShareConcept;
    use crate::core::fact::AsIsFact;
    use crate::core::period::{Duration, Period};
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const WHOLE: &str = "EarningsPerShareBasic";
    const CONTINUING: &str = "IncomeLossFromContinuingOperationsPerBasicShare";
    const DISCONTINUED: &str =
        "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTaxPerBasicShare";
    const SHARES: &str = "WeightedAverageNumberOfSharesOutstandingBasic";
    const NET_INCOME: &str = "NetIncomeLoss";
    const COMMON_STOCK_INCOME: &str = "NetIncomeLossAvailableToCommonStockholdersBasic";
    const DILUTED_INCOME: &str = "NetIncomeLossAvailableToCommonStockholdersDiluted";
    const DISCONTINUED_INCOME: &str =
        "IncomeLossFromDiscontinuedOperationsNetOfTaxAttributableToReportingEntity";

    /// An element, its value, and its decimals.
    type Row = (&'static str, &'static str, Option<Decimals>);

    const CENTS: Option<Decimals> = Some(Decimals::Finite(2));
    const THOUSANDS: Option<Decimals> = Some(Decimals::Finite(-3));
    const EXACT: Option<Decimals> = Some(Decimals::Infinite);

    /// The basic amounts of agilon health for 2025, 0001628280-26-011655.
    const AGILON: [Row; 5] = [
        (CONTINUING, "-0.98", CENTS),
        (DISCONTINUED, "0.03", CENTS),
        (SHARES, "413969000", THOUSANDS),
        (NET_INCOME, "-391347000", THOUSANDS),
        (DISCONTINUED_INCOME, "14000000", THOUSANDS),
    ];

    /// Returns [`AGILON`] with each row of `changes` in place of the row of its element. A new element comes last.
    fn agilon_with(changes: &[Row]) -> Vec<Row> {
        let is_changed = |row: &Row| changes.iter().any(|change| change.0 == row.0);
        AGILON
            .into_iter()
            .filter(|row| !is_changed(row))
            .chain(changes.iter().copied())
            .collect()
    }

    /// Returns [`AGILON`] without the element `name`.
    fn agilon_without(name: &str) -> Vec<Row> {
        AGILON.into_iter().filter(|row| row.0 != name).collect()
    }

    fn fact_of((name, value, decimals): Row) -> AsIsFact {
        let family = NamespaceFamily::new("us-gaap")
            .expect("Given a hardcoded prefix, the creation should always succeed");
        let filing = source("0001628280-26-011655", date(2026, 2, 26));
        let mut row = fact(&filing, "Revenues", value);
        row.concept = ConceptName::new(family, name)
            .expect("Given a hardcoded local name, the creation should always succeed");
        row.decimals = decimals;
        let unit = match name {
            SHARES => "shares",
            WHOLE | CONTINUING | DISCONTINUED => "USD/shares",
            _ => "USD",
        };
        row.unit = Some(
            Unit::from_str(unit).expect("Given a hardcoded unit, the parse should always succeed"),
        );
        row
    }

    fn candidates_of(facts: &[AsIsFact]) -> Vec<Candidate> {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_per_share_sum_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");
        let copies = more_precise(facts);
        let resolved = resolve_aliases(&copies, &registry);
        add_per_share_sums(resolved, &copies, &registry)
            .candidates
            .into_iter()
            .filter(|candidate| {
                candidate.concept == PerShareConcept::EarningsPerShareBasic.element()
            })
            .collect()
    }

    /// Returns the value and the rule of each basic earnings per share that `rows` give.
    fn basic(rows: &[Row]) -> Vec<(String, String)> {
        let facts: Vec<_> = rows.iter().copied().map(fact_of).collect();
        values(candidates_of(&facts))
    }

    /// Returns the value and the rule of each of `candidates`. A blocked candidate has the value `blocked`.
    fn values(candidates: Vec<Candidate>) -> Vec<(String, String)> {
        candidates
            .into_iter()
            .map(|candidate| {
                let value = match candidate.value {
                    CandidateValue::Reported { value, .. } => value.to_string(),
                    CandidateValue::Blocked => "blocked".to_owned(),
                };
                (value, candidate.rule.to_string())
            })
            .collect()
    }

    /// Returns the decimals and the confidence of each basic earnings per share that `rows` give.
    fn precisions(rows: &[Row]) -> Vec<(Option<Decimals>, Confidence)> {
        let facts: Vec<_> = rows.iter().copied().map(fact_of).collect();
        candidates_of(&facts)
            .into_iter()
            .filter_map(|candidate| match candidate.value {
                CandidateValue::Reported {
                    decimals,
                    confidence,
                    ..
                } => Some((decimals, confidence)),
                CandidateValue::Blocked => None,
            })
            .collect()
    }

    fn sum(value: &str) -> Vec<(String, String)> {
        vec![(
            value.to_owned(),
            "us-gaap/proven-sum/earnings-per-share-basic@1".to_owned(),
        )]
    }

    fn no_value() -> Vec<(String, String)> {
        Vec::new()
    }

    #[test]
    fn should_add_the_two_parts_when_the_net_income_and_the_discontinued_income_prove_them() {
        let expected_result = sum("-0.95");

        let result = basic(&AGILON);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_both_parts_as_inputs_when_the_sum_is_proven() {
        let facts = AGILON.map(fact_of);

        let expected_result = vec![vec![facts[0].key(), facts[1].key()]];

        let result: Vec<_> = candidates_of(&facts)
            .into_iter()
            .map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_two_parts_when_one_element_stands_for_the_basic_and_the_diluted_amount() {
        let mut facts = AGILON.map(fact_of);
        let both = |name: &str| {
            let family = NamespaceFamily::new("us-gaap")
                .expect("Given a hardcoded prefix, the creation should always succeed");
            ConceptName::new(family, name)
                .expect("Given a hardcoded local name, the creation should always succeed")
        };
        facts[0].concept = both("IncomeLossFromContinuingOperationsPerBasicAndDilutedShare");
        facts[1].concept =
            both("IncomeLossFromDiscontinuedOperationsNetOfTaxPerBasicAndDilutedShare");

        let expected_result = sum("-0.95");

        let result = values(candidates_of(&facts));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_amount_when_the_filing_reports_one() {
        let rows = agilon_with(&[(WHOLE, "-0.94", CENTS)]);

        let expected_result = vec![(
            "-0.94".to_owned(),
            "us-gaap/alias/earnings-per-share-basic@1".to_owned(),
        )];

        let result = basic(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_the_filed_amount_has_a_conflict() {
        let mut facts: Vec<_> = AGILON.into_iter().map(fact_of).collect();
        facts.push(fact_of((WHOLE, "-0.94", CENTS)));
        facts.push(fact_of((WHOLE, "-0.50", CENTS)));

        let expected_result = vec![(
            "blocked".to_owned(),
            "us-gaap/alias/earnings-per-share-basic@1".to_owned(),
        )];

        let result = values(candidates_of(&facts));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_a_part_has_a_conflict() {
        let mut facts: Vec<_> = AGILON.into_iter().map(fact_of).collect();
        facts.push(fact_of((CONTINUING, "-0.50", CENTS)));

        let expected_result = no_value();

        let result = values(candidates_of(&facts));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_the_continuing_amount_already_holds_the_discontinued_one() {
        let rows = agilon_with(&[(CONTINUING, "-0.95", CENTS), (DISCONTINUED, "0.04", CENTS)]);

        let expected_result = no_value();

        let result = basic(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_the_continuing_amount_already_holds_a_gain_of_one_cent() {
        let rows = agilon_with(&[
            (CONTINUING, "-0.95", CENTS),
            (DISCONTINUED, "0.01", CENTS),
            (DISCONTINUED_INCOME, "4000000", THOUSANDS),
        ]);

        let expected_result = no_value();

        let result = basic(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_the_continuing_amount_already_holds_a_loss_of_one_cent() {
        let rows = agilon_with(&[
            (CONTINUING, "-0.02", CENTS),
            (DISCONTINUED, "-0.01", CENTS),
            (NET_INCOME, "-9000000", THOUSANDS),
            (DISCONTINUED_INCOME, "-4000000", THOUSANDS),
        ]);

        let expected_result = no_value();

        let result = basic(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_two_parts_when_the_discontinued_amount_is_zero() {
        let rows = agilon_with(&[
            (CONTINUING, "-0.95", CENTS),
            (DISCONTINUED, "0.00", CENTS),
            (DISCONTINUED_INCOME, "1000000", THOUSANDS),
        ]);

        let expected_result = sum("-0.95");

        let result = basic(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_net_income_when_the_filing_reports_only_the_diluted_income_of_the_common_stock()
     {
        let rows = agilon_with(&[(DILUTED_INCOME, "-450000000", THOUSANDS)]);

        let expected_result = sum("-0.95");

        let result = basic(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_candidate_the_lower_precision_when_the_two_parts_differ() {
        let rows = agilon_with(&[
            (CONTINUING, "-0.980", Some(Decimals::Finite(3))),
            (DISCONTINUED, "0.03", CENTS),
        ]);

        let expected_result = vec![(CENTS, Confidence::Computed)];

        let result = precisions(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_candidate_two_decimals_when_the_filer_states_a_larger_rounding() {
        let rows = agilon_with(&[
            (CONTINUING, "-0.98", THOUSANDS),
            (DISCONTINUED, "0.03", THOUSANDS),
        ]);

        let expected_result = vec![(CENTS, Confidence::Computed)];

        let result = precisions(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_the_discontinued_amount_does_not_give_the_discontinued_income() {
        let rows = agilon_with(&[(DISCONTINUED_INCOME, "20000000", THOUSANDS)]);

        let expected_result = no_value();

        let result = basic(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_the_filing_reports_no_discontinued_income() {
        let rows = agilon_without(DISCONTINUED_INCOME);

        let expected_result = no_value();

        let result = basic(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_the_filing_reports_no_number_of_shares() {
        let rows = agilon_without(SHARES);

        let expected_result = no_value();

        let result = basic(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_only_the_net_income_matches() {
        let rows = agilon_with(&[(COMMON_STOCK_INCOME, "-450000000", THOUSANDS)]);

        let expected_result = no_value();

        let result = basic(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_the_income_of_the_common_stock_has_a_conflict() {
        let mut facts: Vec<_> = AGILON.into_iter().map(fact_of).collect();
        facts.push(fact_of((COMMON_STOCK_INCOME, "-450000000", THOUSANDS)));
        facts.push(fact_of((COMMON_STOCK_INCOME, "-470000000", THOUSANDS)));

        let expected_result = no_value();

        let result = values(candidates_of(&facts));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_net_income_when_only_another_year_has_an_income_of_the_common_stock() {
        let mut facts: Vec<_> = AGILON.into_iter().map(fact_of).collect();
        let mut other_year = fact_of((COMMON_STOCK_INCOME, "-450000000", THOUSANDS));
        other_year.context.period = Period::Duration(
            Duration::from_dates(date(2023, 1, 1), date(2023, 12, 31))
                .expect("Given a start before the end, the creation should always succeed"),
        );
        facts.push(other_year);

        let expected_result = sum("-0.95");

        let result = values(candidates_of(&facts));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_net_income_when_only_one_class_has_an_income_of_the_common_stock() {
        let mut facts: Vec<_> = AGILON.into_iter().map(fact_of).collect();
        let mut one_class = fact_of((COMMON_STOCK_INCOME, "-450000000", THOUSANDS));
        one_class.context.dimensions = Dimensions::new([("ClassOfStock", "CommonClassA")])
            .expect("Given one pair, the creation should always succeed");
        facts.push(one_class);

        let expected_result = sum("-0.95");

        let result = values(candidates_of(&facts));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_two_parts_when_the_income_of_the_common_stock_matches() {
        let rows = agilon_with(&[
            (NET_INCOME, "-330000000", THOUSANDS),
            (COMMON_STOCK_INCOME, "-391347000", THOUSANDS),
        ]);

        let expected_result = sum("-0.95");

        let result = basic(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_the_net_income_has_another_currency() {
        let mut facts = AGILON.map(fact_of);
        facts[3].unit = Some(
            Unit::from_str("EUR").expect("Given a hardcoded unit, the parse should always succeed"),
        );

        let expected_result = no_value();

        let result = values(candidates_of(&facts));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_rounding_from_the_last_digit_when_the_filer_calls_its_amounts_exact() {
        let rows = agilon_with(&[
            (CONTINUING, "-0.9800", EXACT),
            (DISCONTINUED, "0.0300", EXACT),
        ]);

        let expected_result = sum("-0.9500");

        let result = basic(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_only_a_rounding_above_one_cent_explains_the_difference() {
        let rows = agilon_with(&[
            (CONTINUING, "-1.98", THOUSANDS),
            (DISCONTINUED, "0.03", CENTS),
        ]);

        let expected_result = no_value();

        let result = basic(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_a_part_has_a_dimension() {
        let mut facts = AGILON.map(fact_of);
        facts[0].context.dimensions = Dimensions::new([("ClassOfStock", "CommonClassA")])
            .expect("Given one pair, the creation should always succeed");

        let expected_result = no_value();

        let result = values(candidates_of(&facts));

        assert_eq!(result, expected_result);
    }
}
