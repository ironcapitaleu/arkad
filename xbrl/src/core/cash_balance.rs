//! # Cash Balance
//!
//! Provides [`closes_without`], which tells if the change in cash needs no flow of a section that the filing leaves out.

use bigdecimal::{BigDecimal, Zero};

use super::candidate::CandidateValue;
use super::elements::{CanonicalElementKind, CashFlowConcept};
use super::filed_sum::half_unit;

/// Returns `true` if the flow of `section` is zero, because the other flows give the net change in cash.
///
/// The other flows are those of the other sections and the effect of exchange rates. The difference can be as large as the
/// rounding of the values.
///
/// `value_of` returns the candidate of a concept. The period must have an operating cash flow, and a financing cash flow or
/// a net change in cash. Another concept without a candidate counts as zero, because a filer leaves out a line that is
/// zero. A blocked value, or a value of `section` other than zero, proves nothing.
pub(super) fn closes_without<'a>(
    section: CanonicalElementKind,
    value_of: impl Fn(CanonicalElementKind) -> Option<&'a CandidateValue>,
) -> bool {
    let flows = [
        CashFlowConcept::OperatingCashFlow.element(),
        CashFlowConcept::InvestingCashFlow.element(),
        CashFlowConcept::FinancingCashFlow.element(),
        CashFlowConcept::ExchangeRateEffect.element(),
    ];
    let change = CashFlowConcept::NetChangeInCash.element();
    let has_flows = value_of(CashFlowConcept::OperatingCashFlow.element()).is_some()
        && (value_of(CashFlowConcept::FinancingCashFlow.element()).is_some()
            || value_of(change).is_some());
    if !has_flows {
        return false;
    }
    let mut rest = BigDecimal::zero();
    let mut rounding = BigDecimal::zero();
    for concept in flows.into_iter().chain([change]) {
        match value_of(concept) {
            None => {}
            Some(CandidateValue::Blocked) => return false,
            Some(CandidateValue::Reported {
                value, decimals, ..
            }) => {
                if concept == section && !value.is_zero() {
                    return false;
                }
                if concept == change {
                    rest -= value;
                } else {
                    rest += value;
                }
                rounding += half_unit(*decimals);
            }
        }
    }
    rest.abs() <= rounding
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::confidence::Confidence;
    use crate::core::fact::Decimals;

    const INVESTING: CashFlowConcept = CashFlowConcept::InvestingCashFlow;
    const OPERATING: CashFlowConcept = CashFlowConcept::OperatingCashFlow;
    const FINANCING: CashFlowConcept = CashFlowConcept::FinancingCashFlow;
    const EXCHANGE: CashFlowConcept = CashFlowConcept::ExchangeRateEffect;
    const CHANGE: CashFlowConcept = CashFlowConcept::NetChangeInCash;

    /// Returns the values of a period by concept. `None` as a value is a conflict. Each value is rounded to thousands.
    fn flows(
        rows: &[(CashFlowConcept, Option<i64>)],
    ) -> BTreeMap<CanonicalElementKind, CandidateValue> {
        rows.iter()
            .map(|(concept, value)| {
                let value =
                    value.map_or(CandidateValue::Blocked, |value| CandidateValue::Reported {
                        value: BigDecimal::from(value),
                        decimals: Some(Decimals::Finite(-3)),
                        confidence: Confidence::Exact,
                    });
                (concept.element(), value)
            })
            .collect()
    }

    #[test]
    fn should_close_when_the_other_flows_give_the_change_in_cash() {
        let flows = flows(&[
            (OPERATING, Some(-80000)),
            (FINANCING, Some(90000)),
            (EXCHANGE, Some(-3000)),
            (CHANGE, Some(7000)),
        ]);

        let expected_result = true;

        let result = closes_without(INVESTING.element(), |concept| flows.get(&concept));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_close_when_the_flows_cancel_and_the_filing_has_no_change_in_cash() {
        let flows = flows(&[(OPERATING, Some(-80000)), (FINANCING, Some(80000))]);

        let expected_result = true;

        let result = closes_without(INVESTING.element(), |concept| flows.get(&concept));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_close_when_the_difference_is_as_large_as_the_rounding() {
        let flows = flows(&[
            (OPERATING, Some(-80_000)),
            (FINANCING, Some(90_000)),
            (CHANGE, Some(11_000)),
        ]);

        let expected_result = true;

        let result = closes_without(INVESTING.element(), |concept| flows.get(&concept));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_close_when_the_change_in_cash_needs_another_flow() {
        let flows = flows(&[
            (OPERATING, Some(-80000)),
            (FINANCING, Some(90000)),
            (CHANGE, Some(5000)),
        ]);

        let expected_result = false;

        let result = closes_without(INVESTING.element(), |concept| flows.get(&concept));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_close_when_the_section_has_a_flow() {
        let flows = flows(&[
            (OPERATING, Some(-80000)),
            (INVESTING, Some(-10000)),
            (FINANCING, Some(90000)),
        ]);

        let expected_result = false;

        let result = closes_without(INVESTING.element(), |concept| flows.get(&concept));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_close_when_a_conflict_blocks_the_change_in_cash() {
        let flows = flows(&[
            (OPERATING, Some(-80000)),
            (FINANCING, Some(80000)),
            (CHANGE, None),
        ]);

        let expected_result = false;

        let result = closes_without(INVESTING.element(), |concept| flows.get(&concept));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_close_when_the_filing_has_only_an_operating_cash_flow_of_zero() {
        let flows = flows(&[(OPERATING, Some(0))]);

        let expected_result = false;

        let result = closes_without(INVESTING.element(), |concept| flows.get(&concept));

        assert_eq!(result, expected_result);
    }
}
