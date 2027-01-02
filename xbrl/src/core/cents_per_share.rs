//! # Cents per Share
//!
//! Provides [`convert_cents`], which turns an amount per share that the filer reports in cents into the unit of the filing.
//!
//! Some filers print their earnings per share in cents, and report the printed number with the unit dollars per share. The amount
//! is then 100 times too high.

use bigdecimal::{BigDecimal, One};

use super::alias::FilingCandidates;
use super::candidate::{Candidate, CandidateValue};
use super::concept::ConceptName;
use super::confidence::Confidence;
use super::dedup::Copies;
use super::fact::{Decimals, Dimensions};
use super::filed_sum::PeriodKey;
use super::per_share_class::{Amount, filed_amount};
use super::rule::RuleId;
use super::taxonomy::per_share_class::PerShareClassRule;
use super::taxonomy::registry::Registry;
use super::unit::Unit;

/// The cents of one dollar, yuan, or euro.
const CENTS: u32 = 100;

/// The decimal places that the division by [`CENTS`] adds.
const PLACES_OF_CENTS: i32 = 2;

/// Divides each amount per share by 100 if the filing proves that the filer reports it in cents.
///
/// Only filed amounts of the whole company count. So a value with a scope stays as it is. A sum of
/// [`add_per_share_sums`](super::per_share_sum::add_per_share_sums) also stays, because the income already proves it. The income is one of [`PerShareClassRule::incomes`], and the number of shares is the first of
/// [`PerShareClassRule::average_shares`] with a value, both for the same period. An amount is in cents if all of these hold:
///
/// 1. One hundredth of it, times the average number of shares, gives an income in the same currency. The gap can be as large as the
///    rounding of the income plus half a cent per share.
/// 2. The amount itself, times the shares, gives no income, also within this gap. For example, `PAVmed` reports a correct loss of 4.42
///    USD per share. It divides the loss available to common shareholders, and its net income fits one hundredth by chance
///    (0001437749-26-017121).
/// 3. The filed amount is at least 1, which is one cent. Half a cent per share proves nothing about a smaller amount.
/// 4. None of these incomes and numbers of shares has a conflict in the period. A blocked income can be the one that disproves the
///    cents.
///
/// So the income and the shares of the filing decide, and no label does. Without the shares or without any income, the amount stays as
/// filed.
///
/// One filed amount has one scale. If the basic and the diluted amount come from the same fact, the proof for one of them holds for
/// both. If the test of one of them fails or meets a conflict, both stay as filed.
///
/// For example, Wise reports 48.92 USD per share for the year to March 2026, with a net income of 498.7 million USD and 1,019.5
/// million shares (0001193125-26-282911). The amount is 0.4892 USD.
///
/// The candidate gets the confidence [`Confidence::Derived`]. Its rule gets the kind [`RuleId::CENTS_KIND`].
#[must_use]
pub fn convert_cents(
    resolved: FilingCandidates,
    copies: &Copies<'_>,
    registry: &Registry<'_>,
) -> FilingCandidates {
    let FilingCandidates {
        mut candidates,
        findings,
    } = resolved;
    for plugin in registry.attached_per_share_class_rules() {
        let rules = plugin.per_share_class_rules();
        let rule_of =
            |candidate: &Candidate| rules.iter().find(|rule| rule.element == candidate.concept);
        let verdicts: Vec<_> = candidates
            .iter()
            .filter_map(|candidate| {
                let verdict = is_in_cents(candidate, rule_of(candidate)?, copies)?;
                Some((candidate.inputs.clone(), verdict))
            })
            .collect();
        let is_proven = |candidate: &Candidate| {
            let mut of_fact = verdicts
                .iter()
                .filter(|(inputs, _)| *inputs == candidate.inputs)
                .peekable();
            of_fact.peek().is_some() && of_fact.all(|(_, verdict)| *verdict)
        };
        candidates
            .iter_mut()
            .filter(|candidate| rule_of(candidate).is_some() && is_proven(candidate))
            .for_each(divide);
    }
    FilingCandidates {
        candidates,
        findings,
    }
}

/// Returns `true` if the filing proves that `candidate` is an amount per share in cents, and `false` if the test fails or a conflict
/// blocks it.
///
/// Returns `None` if the test cannot run, for example without the average number of shares.
fn is_in_cents(
    candidate: &Candidate,
    rule: &PerShareClassRule,
    copies: &Copies<'_>,
) -> Option<bool> {
    let CandidateValue::Reported {
        value: per_share, ..
    } = &candidate.value
    else {
        return None;
    };
    let is_proven_sum = candidate.rule.kind() == RuleId::PROVEN_SUM_KIND;
    if is_proven_sum || candidate.scope.is_some() || per_share.abs() < BigDecimal::one() {
        return None;
    }
    let key = PeriodKey::of_candidate(candidate);
    let whole = Dimensions::default();
    let has_conflict = |concept: &ConceptName| {
        copies.conflicts.iter().flatten().any(|fact| {
            fact.concept == *concept
                && fact.context.entity == key.entity
                && fact.context.period == key.period
                && fact.context.dimensions == whole
        })
    };
    if rule
        .incomes
        .iter()
        .chain(&rule.average_shares)
        .any(has_conflict)
    {
        return Some(false);
    }
    let is_currency_of_key = |unit: &Unit| unit.numerator() == key.unit.numerator();
    let shares = rule
        .average_shares
        .iter()
        .find_map(|concept| filed_amount(concept, &key, &whole, |_| true, copies))?;
    let incomes: Vec<Amount> = rule
        .incomes
        .iter()
        .filter_map(|concept| filed_amount(concept, &key, &whole, is_currency_of_key, copies))
        .collect();
    let half_a_cent = BigDecimal::one() / BigDecimal::from(2 * CENTS);
    let gives_an_income = |per_share: BigDecimal| {
        let product = Amount {
            value: per_share * &shares.value,
            half_unit: &half_a_cent * &shares.value,
        };
        incomes.iter().any(|income| income.is_equal_to(&product))
    };
    Some(
        gives_an_income(per_share / BigDecimal::from(CENTS)) && !gives_an_income(per_share.clone()),
    )
}

/// Divides the value of `candidate` by [`CENTS`], and names the rule for it.
fn divide(candidate: &mut Candidate) {
    if let CandidateValue::Reported {
        value,
        decimals,
        confidence,
    } = &mut candidate.value
    {
        *value = &*value / BigDecimal::from(CENTS);
        if let Some(Decimals::Finite(places)) = decimals {
            *places = places.saturating_add(PLACES_OF_CENTS);
        }
        *confidence = Confidence::Derived;
        candidate.rule = candidate.rule.with_kind(RuleId::CENTS_KIND);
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
    use crate::core::fact::{AsIsFact, FactValue};
    use crate::core::per_share_class::add_class_values;
    use crate::core::per_share_sum::add_per_share_sums;
    use crate::core::period::{Duration, Period};
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const BASIC: &str = "EarningsPerShareBasic";
    const DILUTED: &str = "EarningsPerShareDiluted";
    const BASIC_SHARES: &str = "WeightedAverageNumberOfSharesOutstandingBasic";
    const DILUTED_SHARES: &str = "WeightedAverageNumberOfDilutedSharesOutstanding";
    const NET_INCOME: &str = "NetIncomeLoss";
    const AVAILABLE_INCOME: &str = "NetIncomeLossAvailableToCommonStockholdersBasic";
    const PER_SHARE: &str = "USD/shares";
    const AS_FILED: &str = "us-gaap/alias/earnings-per-share-basic@1";
    const IN_CENTS: &str = "us-gaap/cents/earnings-per-share-basic@1";

    /// Returns the fact `name` = `value` in `unit`, rounded to `decimals`.
    fn row(name: &str, value: &str, unit: &str, decimals: i32) -> AsIsFact {
        let filing = source("0001193125-26-282911", date(2026, 6, 26));
        let mut row = fact(&filing, "Revenues", value);
        let family = NamespaceFamily::new("us-gaap")
            .expect("Given a hardcoded prefix, the creation should always succeed");
        row.concept = ConceptName::new(family, name)
            .expect("Given a hardcoded local name, the creation should always succeed");
        row.unit = Some(
            Unit::from_str(unit).expect("Given a hardcoded unit, the parse should always succeed"),
        );
        row.decimals = Some(Decimals::Finite(decimals));
        row
    }

    /// Returns the period from the date of `year`, `month`, and `day` to 2026-03-31.
    fn since(year: i16, month: i8, day: i8) -> Period {
        Period::Duration(
            Duration::from_dates(date(year, month, day), date(2026, 3, 31))
                .expect("Given a start before the end, the creation should always succeed"),
        )
    }

    /// Returns the basic earnings per share `per_share`, the net income, and the shares of Wise for the year to March 2026,
    /// 0001193125-26-282911.
    fn wise(per_share: &str) -> Vec<AsIsFact> {
        vec![
            row(BASIC, per_share, PER_SHARE, 2),
            row(NET_INCOME, "498700000", "USD", -5),
            row(BASIC_SHARES, "1019500000", "shares", -5),
        ]
    }

    /// Returns the amount per share of the whole filing after the rule ran on `facts`. Each test files only one.
    fn per_share_of(facts: &[AsIsFact]) -> Candidate {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_per_share_class_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them")
            .with_per_share_sum_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");
        let copies = more_precise(facts);
        let summed = add_per_share_sums(resolve_aliases(&copies, &registry), &copies, &registry);
        let classed = add_class_values(summed, &copies, &registry);
        convert_cents(classed, &copies, &registry)
            .candidates
            .into_iter()
            .find(|candidate| candidate.unit.to_string() == PER_SHARE)
            .expect("Given a filed amount per share, the output should always hold one")
    }

    /// Returns the value and the rule of [`per_share_of`].
    fn amount_of(facts: &[AsIsFact]) -> (String, String) {
        let candidate = per_share_of(facts);
        let value = match &candidate.value {
            CandidateValue::Reported { value, .. } => value.normalized().to_plain_string(),
            CandidateValue::Blocked => "blocked".to_owned(),
        };
        (value, candidate.rule.to_string())
    }

    fn amount(value: &str, rule: &str) -> (String, String) {
        (value.to_owned(), rule.to_owned())
    }

    #[test]
    fn should_divide_the_amount_by_100_when_its_hundredth_times_the_shares_gives_the_income() {
        let facts = wise("48.92");

        let expected_result = amount("0.4892", IN_CENTS);

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_amount_when_its_hundredth_differs_from_the_income_by_more_than_half_a_cent()
    {
        let facts = wise("49.5");

        let expected_result = amount("49.5", AS_FILED);

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_amount_when_it_gives_the_income_available_to_common_shareholders() {
        // PAVmed for March 2026, 0001437749-26-017121.
        let facts = vec![
            row(BASIC, "-4.42", PER_SHARE, 2),
            row(NET_INCOME, "-60000", "USD", -4),
            row(AVAILABLE_INCOME, "-6988000", "USD", -3),
            row(BASIC_SHARES, "1580788", "shares", 0),
        ];

        let expected_result = amount("-4.42", AS_FILED);

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_amount_when_the_income_that_disproves_cents_has_a_conflict() {
        // PAVmed for March 2026, 0001437749-26-017121, with a second loss available to common shareholders.
        let mut facts = vec![
            row(BASIC, "-4.42", PER_SHARE, 2),
            row(NET_INCOME, "-60000", "USD", -4),
            row(AVAILABLE_INCOME, "-6988000", "USD", -3),
            row(BASIC_SHARES, "1580788", "shares", 0),
        ];
        let mut copy = row(AVAILABLE_INCOME, "-5000000", "USD", -3);
        copy.copy_rank = 1;
        facts.push(copy);

        let expected_result = amount("-4.42", AS_FILED);

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_divide_the_amount_by_100_when_it_is_one_cent() {
        let facts = vec![
            row(BASIC, "1", PER_SHARE, 0),
            row(NET_INCOME, "1000000", "USD", 0),
            row(BASIC_SHARES, "100000000", "shares", 0),
        ];

        let expected_result = amount("0.01", IN_CENTS);

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_divide_the_amount_by_100_when_only_the_available_income_proves_it() {
        // National Research for 2025, 0001437749-26-007002.
        let facts = vec![
            row(BASIC, "50", PER_SHARE, 0),
            row(NET_INCOME, "11600000", "USD", -3),
            row(AVAILABLE_INCOME, "11292000", "USD", -3),
            row(BASIC_SHARES, "22383000", "shares", -3),
        ];

        let expected_result = amount("0.5", IN_CENTS);

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_amount_when_it_is_less_than_one_cent() {
        // The income per share is 0.001 USD. So 0.0002 USD fits it within half a cent, and 0.02 USD does not.
        let facts = vec![
            row(BASIC, "0.02", PER_SHARE, 2),
            row(NET_INCOME, "100000", "USD", 0),
            row(BASIC_SHARES, "100000000", "shares", 0),
        ];

        let expected_result = amount("0.02", AS_FILED);

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_divide_the_amount_by_100_when_the_filer_rounds_it_to_whole_cents() {
        // Ultralife for March 2026, 0001437749-26-015750.
        let facts = vec![
            row(BASIC, "-3", PER_SHARE, 0),
            row(NET_INCOME, "-451000", "USD", -3),
            row(BASIC_SHARES, "16657000", "shares", -3),
        ];

        let expected_result = amount("-0.03", IN_CENTS);

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_divide_the_diluted_amount_by_100_when_the_diluted_shares_prove_it() {
        let facts = vec![
            row(DILUTED, "48.43", PER_SHARE, 2),
            row(NET_INCOME, "498700000", "USD", -5),
            row(DILUTED_SHARES, "1029700000", "shares", -5),
        ];

        let expected_result = amount("0.4843", "us-gaap/cents/earnings-per-share-diluted@1");

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_diluted_amount_when_the_filing_reports_only_basic_shares() {
        let facts = vec![
            row(DILUTED, "48.43", PER_SHARE, 2),
            row(NET_INCOME, "498700000", "USD", -5),
            row(BASIC_SHARES, "1019500000", "shares", -5),
        ];

        let expected_result = amount("48.43", "us-gaap/alias/earnings-per-share-diluted@1");

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_amount_when_the_income_has_another_currency() {
        let mut facts = wise("48.92");
        facts[1] = row(NET_INCOME, "498700000", "GBP", -5);

        let expected_result = amount("48.92", AS_FILED);

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_amount_when_the_number_of_shares_has_a_conflict() {
        let mut facts = wise("48.92");
        let mut copy = facts[2].clone();
        copy.copy_rank = 1;
        copy.value = FactValue::Numeric(BigDecimal::from(900_000_000));
        facts.push(copy);

        let expected_result = amount("48.92", AS_FILED);

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_amount_when_only_a_later_number_of_shares_has_no_conflict() {
        let mut facts = wise("48.92");
        let mut copy = facts[2].clone();
        copy.copy_rank = 1;
        copy.value = FactValue::Numeric(BigDecimal::from(900_000_000));
        facts.push(copy);
        facts.push(row(
            "WeightedAverageNumberOfShareOutstandingBasicAndDiluted",
            "1019500000",
            "shares",
            -5,
        ));

        let expected_result = amount("48.92", AS_FILED);

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_amount_when_the_conflict_starts_with_another_period() {
        // PAVmed for March 2026, 0001437749-26-017121, with the available loss also for a stub of four months.
        let mut facts = vec![
            row(BASIC, "-4.42", PER_SHARE, 2),
            row(NET_INCOME, "-60000", "USD", -4),
            row(AVAILABLE_INCOME, "-7500000", "USD", -3),
            row(AVAILABLE_INCOME, "-6988000", "USD", -3),
            row(BASIC_SHARES, "1580788", "shares", 0),
        ];
        for fact in &mut facts {
            fact.context.period = since(2026, 1, 1);
        }
        facts[2].context.period = since(2025, 12, 1);
        facts[3].copy_rank = 1;

        let expected_result = amount("-4.42", AS_FILED);

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_shared_amount_when_the_basic_shares_disprove_the_cents() {
        // PAVmed for March 2026, 0001437749-26-017121, with one amount for both and fewer diluted shares.
        let facts = vec![
            row("EarningsPerShareBasicAndDiluted", "-4.42", PER_SHARE, 2),
            row(NET_INCOME, "-60000", "USD", -4),
            row(AVAILABLE_INCOME, "-6988000", "USD", -3),
            row(BASIC_SHARES, "1580788", "shares", 0),
            row(DILUTED_SHARES, "1300000", "shares", 0),
        ];

        let expected_result = amount("-4.42", AS_FILED);

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_sum_of_two_parts_when_its_hundredth_fits_the_net_income() {
        // The net income and the shares of PAVmed for March 2026, 0001437749-26-017121, with the loss in two parts. The gap of the sum is
        // larger than half a cent per share.
        let facts = vec![
            row(
                "IncomeLossFromContinuingOperationsPerBasicShare",
                "-4.92",
                PER_SHARE,
                2,
            ),
            row(
                "IncomeLossFromDiscontinuedOperationsNetOfTaxPerBasicShare",
                "0.50",
                PER_SHARE,
                2,
            ),
            row(NET_INCOME, "-60000", "USD", -4),
            row(AVAILABLE_INCOME, "-7000000", "USD", -3),
            row(
                "IncomeLossFromDiscontinuedOperationsNetOfTax",
                "790000",
                "USD",
                -3,
            ),
            row(BASIC_SHARES, "1580788", "shares", 0),
        ];

        let expected_result = amount("-4.42", "us-gaap/proven-sum/earnings-per-share-basic@1");

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_amount_of_a_class_of_shares_when_it_has_a_scope() {
        let mut facts = wise("48.92");
        facts[0].context.dimensions = Dimensions::new([("ClassOfStock", "CommonClassA")])
            .expect("Given one pair, the creation should always succeed");

        let expected_result = amount("48.92", "us-gaap/share-class/earnings-per-share-basic@2");

        let result = amount_of(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_two_decimal_places_when_the_amount_is_in_cents() {
        let facts = wise("48.92");

        let expected_result = CandidateValue::Reported {
            value: BigDecimal::from_str("0.4892")
                .expect("Given a hardcoded number, the parse should always succeed"),
            decimals: Some(Decimals::Finite(4)),
            confidence: Confidence::Derived,
        };

        let result = per_share_of(&facts).value;

        assert_eq!(result, expected_result);
    }
}
