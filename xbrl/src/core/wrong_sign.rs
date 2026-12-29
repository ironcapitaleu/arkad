//! # Wrong Sign
//!
//! Provides [`reverse_wrong_signs`], which reverses the sign of a pretax income that the other lines of the filing contradict.
//!
//! Some filers report a loss before the income tax in a note as a positive amount, such as "Loss before taxes on income". The
//! income statement then shows the same amount as a loss.

use std::collections::BTreeMap;

use bigdecimal::{BigDecimal, Signed, Zero};

use super::alias::FilingCandidates;
use super::candidate::{Candidate, CandidateValue};
use super::check_tolerance::exceeds_basis_points;
use super::confidence::Confidence;
use super::elements::{CanonicalElementKind, IncomeStatementConcept};
use super::fact::Decimals;
use super::filed_sum::{PeriodKey, half_unit};
use super::rule::RuleId;

const OPERATING_INCOME: CanonicalElementKind = IncomeStatementConcept::OperatingIncome.element();
const PRETAX_INCOME: CanonicalElementKind = IncomeStatementConcept::PretaxIncome.element();
const INCOME_TAX: CanonicalElementKind = IncomeStatementConcept::IncomeTaxExpense.element();
const NET_INCOME: CanonicalElementKind = IncomeStatementConcept::NetIncome.element();
const NET_INCOME_OF_THE_PARENT: CanonicalElementKind =
    IncomeStatementConcept::NetIncomeAttributableToParent.element();

/// The largest gap between the net income and the reversed pretax income less the tax, in basis points of the pretax
/// income: 1%.
///
/// The rounding alone can allow more. For example, Dana gives its amounts for March 2025 in tens of millions, and its net
/// income holds a discontinued operation (0001437749-26-017296).
const LARGEST_GAP_BASIS_POINTS: u32 = 100;

/// The lines of one period. `None` marks a conflict.
type Lines = BTreeMap<CanonicalElementKind, Option<Amount>>;

/// Reverses the sign of each pretax income that the operating income and the net income of the filing contradict.
///
/// Only values without dimensions count. The sign changes if all of these hold in one period and unit:
///
/// 1. The operating income and the net income both have the other sign.
/// 2. The reversed pretax income less the income tax is the net income, within the rounding of the three values and within 1% of
///    the pretax income. A filing without an income tax has a tax of zero.
///
/// So two lines of the filing decide against one, and the amount itself stays as filed. If the filing gives no net income of all
/// owners, the net income of the parent counts. A conflict in one of the lines stops the rule. If the operating income has the
/// sign of the pretax income, the net income can be the wrong value, so the rule changes nothing.
///
/// For example, Arbe Robotics reports 46,421 thousand USD in a note for 2025, next to an operating loss of 48,205 thousand
/// and a net loss of 46,421 thousand (0001213900-26-035653).
///
/// The candidate gets the confidence [`Confidence::Derived`]. Its rule gets the kind [`RuleId::REVERSED_SIGN_KIND`].
#[must_use]
pub fn reverse_wrong_signs(resolved: FilingCandidates) -> FilingCandidates {
    let FilingCandidates {
        mut candidates,
        findings,
    } = resolved;
    let periods = lines_by_period(&candidates);
    for candidate in &mut candidates {
        let has_wrong_sign = candidate.concept == PRETAX_INCOME
            && candidate.dimensions.is_empty()
            && periods
                .get(&PeriodKey::of_candidate(candidate))
                .and_then(contradicts_the_pretax_income)
                .unwrap_or(false);
        if has_wrong_sign {
            reverse(candidate);
        }
    }
    FilingCandidates {
        candidates,
        findings,
    }
}

/// Returns the lines that [`contradicts_the_pretax_income`] reads.
fn lines_by_period(candidates: &[Candidate]) -> BTreeMap<PeriodKey, Lines> {
    let mut periods: BTreeMap<PeriodKey, Lines> = BTreeMap::new();
    let lines = [
        OPERATING_INCOME,
        PRETAX_INCOME,
        INCOME_TAX,
        NET_INCOME,
        NET_INCOME_OF_THE_PARENT,
    ];
    for candidate in candidates
        .iter()
        .filter(|candidate| lines.contains(&candidate.concept) && candidate.dimensions.is_empty())
    {
        periods
            .entry(PeriodKey::of_candidate(candidate))
            .or_default()
            .insert(candidate.concept, Amount::of(candidate));
    }
    periods
}

/// Returns `true` if `lines` show that the pretax income has the wrong sign, or `None` if a line is missing or has a conflict.
fn contradicts_the_pretax_income(lines: &Lines) -> Option<bool> {
    let pretax = lines.get(&PRETAX_INCOME)?.as_ref()?;
    let operating = lines.get(&OPERATING_INCOME)?.as_ref()?;
    let net = lines
        .get(&NET_INCOME)
        .or_else(|| lines.get(&NET_INCOME_OF_THE_PARENT))?
        .as_ref()?;
    let tax = lines
        .get(&INCOME_TAX)
        .map_or_else(|| Some(Amount::none()), Clone::clone)?;
    let gap = (-&pretax.value - &tax.value - &net.value).abs();
    let rounding = &pretax.rounding + &tax.rounding + &net.rounding;
    Some(
        pretax.has_other_sign_than(operating)
            && pretax.has_other_sign_than(net)
            && gap <= rounding
            && !exceeds_basis_points(&gap, &pretax.value.abs(), LARGEST_GAP_BASIS_POINTS),
    )
}

/// Reverses the sign of the value of `candidate`, and names the rule for it.
fn reverse(candidate: &mut Candidate) {
    if let CandidateValue::Reported {
        value, confidence, ..
    } = &mut candidate.value
    {
        *value = -&*value;
        *confidence = Confidence::Derived;
        candidate.rule = candidate.rule.with_kind(RuleId::REVERSED_SIGN_KIND);
    }
}

/// A value with the largest error of its rounding.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Amount {
    value: BigDecimal,
    rounding: BigDecimal,
}

impl Amount {
    /// Returns the amount of `candidate`, or `None` if a conflict blocks it.
    fn of(candidate: &Candidate) -> Option<Self> {
        match &candidate.value {
            CandidateValue::Reported {
                value, decimals, ..
            } => Some(Self::new(value.clone(), *decimals)),
            CandidateValue::Blocked => None,
        }
    }

    fn new(value: BigDecimal, decimals: Option<Decimals>) -> Self {
        Self {
            value,
            rounding: half_unit(decimals),
        }
    }

    /// Returns the exact amount zero.
    fn none() -> Self {
        Self::new(BigDecimal::zero(), None)
    }

    /// Returns `true` if one amount is above zero and the other one below.
    fn has_other_sign_than(&self, other: &Self) -> bool {
        (&self.value * &other.value).is_negative()
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::fact::Dimensions;
    use crate::tests::fixtures::sample_fact::{candidate, date, source};

    const REVERSED: &str = "us-gaap/reversed-sign/pretax-income@1";
    const AS_FILED: &str = "us-gaap/alias/pretax-income@1";

    /// Returns the candidate `concept` = `amount`, rounded to `decimals`.
    fn line(concept: CanonicalElementKind, amount: &str, decimals: i32) -> Candidate {
        let filing = source("0001213900-26-035653", date(2026, 3, 27));
        Candidate {
            concept,
            rule: RuleId::from_str(AS_FILED).expect(
                "Given a hardcoded rule ID in the documented form, the parse should always succeed",
            ),
            value: CandidateValue::Reported {
                value: BigDecimal::from_str(amount)
                    .expect("Given a hardcoded number, the parse should always succeed"),
                decimals: Some(Decimals::Finite(decimals)),
                confidence: Confidence::Exact,
            },
            ..candidate(&filing, amount)
        }
    }

    /// Returns the operating loss, the pretax income, and the net loss of Arbe Robotics for 2025, 0001213900-26-035653. The
    /// pretax income has the wrong sign.
    fn arbe_robotics() -> Vec<Candidate> {
        vec![
            line(OPERATING_INCOME, "-48205000", -3),
            line(PRETAX_INCOME, "46421000", -3),
            line(NET_INCOME_OF_THE_PARENT, "-46421000", -3),
        ]
    }

    /// Returns the output of [`reverse_wrong_signs`] for `candidates` without findings.
    fn reversed(candidates: Vec<Candidate>) -> FilingCandidates {
        reverse_wrong_signs(FilingCandidates {
            candidates,
            findings: Vec::new(),
        })
    }

    /// Returns the value and the rule of the first pretax income in `resolved`. A blocked one has the value `blocked`.
    fn pretax_income_in(resolved: &FilingCandidates) -> (String, String) {
        resolved
            .candidates
            .iter()
            .find(|candidate| candidate.concept == PRETAX_INCOME)
            .map(|candidate| {
                let value = match &candidate.value {
                    CandidateValue::Reported { value, .. } => value.to_plain_string(),
                    CandidateValue::Blocked => "blocked".to_owned(),
                };
                (value, candidate.rule.to_string())
            })
            .expect("Given a pretax income in the input, the output should always hold one")
    }

    fn pretax_income(value: &str, rule: &str) -> (String, String) {
        (value.to_owned(), rule.to_owned())
    }

    #[test]
    fn should_reverse_the_pretax_income_when_the_operating_and_the_net_income_contradict_it() {
        let candidates = arbe_robotics();

        let expected_result = pretax_income("-46421000", REVERSED);

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_version_of_the_rule_when_a_part_gets_the_other_sign() {
        let mut candidates = arbe_robotics();
        candidates[1].rule = RuleId::from_str("us-gaap/part/pretax-income@2").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        );

        let expected_result = pretax_income("-46421000", "us-gaap/reversed-sign/pretax-income@2");

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_pretax_income_when_the_operating_income_has_a_conflict() {
        let mut candidates = arbe_robotics();
        candidates[0].value = CandidateValue::Blocked;

        let expected_result = pretax_income("46421000", AS_FILED);

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_confidence_derived_for_a_reversed_pretax_income() {
        let candidates = arbe_robotics();

        let expected_result = CandidateValue::Reported {
            value: BigDecimal::from(-46_421_000),
            decimals: Some(Decimals::Finite(-3)),
            confidence: Confidence::Derived,
        };

        let result = reversed(candidates).candidates[1].value.clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reverse_the_pretax_income_when_the_income_tax_closes_the_gap_to_the_net_income() {
        // EHang for 2024, 0001193125-26-226608.
        let candidates = vec![
            line(OPERATING_INCOME, "-254075000", -3),
            line(PRETAX_INCOME, "229646000", -3),
            line(INCOME_TAX, "386000", -3),
            line(NET_INCOME, "-230032000", -3),
        ];

        let expected_result = pretax_income("-229646000", REVERSED);

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reverse_the_pretax_income_when_the_company_reports_an_income() {
        // Regentis Biomaterials for 2024, 0001213900-26-019917.
        let candidates = vec![
            line(OPERATING_INCOME, "932000", -3),
            line(PRETAX_INCOME, "-4801000", -3),
            line(NET_INCOME, "4801000", -3),
        ];

        let expected_result = pretax_income("4801000", REVERSED);

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reverse_the_pretax_income_when_the_gap_lies_within_the_rounding() {
        // Pulse Biosciences for 2025, 0001437749-26-004724.
        let candidates = vec![
            line(OPERATING_INCOME, "-76939000", -3),
            line(PRETAX_INCOME, "72800000", -5),
            line(NET_INCOME, "-72781000", -3),
        ];

        let expected_result = pretax_income("-72800000", REVERSED);

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_pretax_income_when_the_gap_is_larger_than_the_rounding() {
        let candidates = vec![
            line(OPERATING_INCOME, "-48205000", -3),
            line(PRETAX_INCOME, "46421000", -3),
            line(NET_INCOME, "-46431000", -3),
        ];

        let expected_result = pretax_income("46421000", AS_FILED);

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_pretax_income_when_the_gap_is_larger_than_1_percent() {
        // Dana for March 2025, 0001437749-26-017296.
        let candidates = vec![
            line(OPERATING_INCOME, "8000000", -7),
            line(PRETAX_INCOME, "-29000000", -7),
            line(INCOME_TAX, "-10000000", -7),
            line(NET_INCOME, "30000000", -7),
        ];

        let expected_result = pretax_income("-29000000", AS_FILED);

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_pretax_income_when_only_the_net_income_contradicts_it() {
        // Guochun International for the year to December 2025, 0001765048-26-000009. The net loss has the wrong sign.
        let candidates = vec![
            line(OPERATING_INCOME, "-37396", 0),
            line(PRETAX_INCOME, "-37396", 0),
            line(NET_INCOME, "37396", 0),
        ];

        let expected_result = pretax_income("-37396", AS_FILED);

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_pretax_income_when_only_the_operating_income_contradicts_it() {
        let candidates = vec![
            line(OPERATING_INCOME, "-48205000", -3),
            line(PRETAX_INCOME, "2000", -3),
            line(INCOME_TAX, "-4000", -3),
            line(NET_INCOME, "2000", -3),
        ];

        let expected_result = pretax_income("2000", AS_FILED);

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_pretax_income_when_the_filing_reports_no_operating_income() {
        let mut candidates = arbe_robotics();
        candidates.retain(|candidate| candidate.concept != OPERATING_INCOME);

        let expected_result = pretax_income("46421000", AS_FILED);

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_pretax_income_when_the_income_tax_has_a_conflict() {
        let mut candidates = arbe_robotics();
        candidates.push(Candidate {
            value: CandidateValue::Blocked,
            ..line(INCOME_TAX, "0", -3)
        });

        let expected_result = pretax_income("46421000", AS_FILED);

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_pretax_income_when_the_net_income_of_all_owners_has_a_conflict() {
        let mut candidates = arbe_robotics();
        candidates.push(Candidate {
            value: CandidateValue::Blocked,
            ..line(NET_INCOME, "0", -3)
        });

        let expected_result = pretax_income("46421000", AS_FILED);

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_pretax_income_of_a_segment_when_the_one_of_the_company_has_the_wrong_sign() {
        let mut candidates = arbe_robotics();
        let segment = Candidate {
            dimensions: Dimensions::new([("BusinessSegments", "Radar")])
                .expect("Given one pair, the creation should always succeed"),
            ..line(PRETAX_INCOME, "1000000", -3)
        };
        candidates.insert(0, segment);

        let expected_result = pretax_income("1000000", AS_FILED);

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_pretax_income_when_a_conflict_blocks_it() {
        let mut candidates = arbe_robotics();
        candidates[1].value = CandidateValue::Blocked;

        let expected_result = pretax_income("blocked", AS_FILED);

        let result = pretax_income_in(&reversed(candidates));

        assert_eq!(result, expected_result);
    }
}
