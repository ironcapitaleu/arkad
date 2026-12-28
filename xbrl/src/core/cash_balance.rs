//! # Cash Balance
//!
//! Provides [`closes_without`], which tells if the change in cash needs no flow of a section that the filing leaves out.

use bigdecimal::{BigDecimal, Zero};

use super::candidate::CandidateValue;
use super::elements::{CanonicalElementKind, CashFlowConcept};
use super::filed_sum::half_unit;

/// Returns `true` if the flows of the other sections and the effect of exchange rates give the net change in cash,
/// within the rounding of the values, so the flow of `section` is zero.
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
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::confidence::Confidence;

    const INVESTING: CashFlowConcept = CashFlowConcept::InvestingCashFlow;
    const OPERATING: CashFlowConcept = CashFlowConcept::OperatingCashFlow;
    const FINANCING: CashFlowConcept = CashFlowConcept::FinancingCashFlow;
    const EXCHANGE: CashFlowConcept = CashFlowConcept::ExchangeRateEffect;
    const CHANGE: CashFlowConcept = CashFlowConcept::NetChangeInCash;

    /// Returns what [`closes_without`] returns for the investing cash flow. `None` as a value is a conflict.
    fn closes(rows: &[(CashFlowConcept, Option<i64>)]) -> bool {
        let rows: Vec<(CanonicalElementKind, CandidateValue)> = rows
            .iter()
            .map(|(concept, value)| {
                let value =
                    value.map_or(CandidateValue::Blocked, |value| CandidateValue::Reported {
                        value: BigDecimal::from(value),
                        decimals: None,
                        confidence: Confidence::Exact,
                    });
                (concept.element(), value)
            })
            .collect();
        closes_without(INVESTING.element(), |concept| {
            rows.iter()
                .find(|(row, _)| *row == concept)
                .map(|(_, value)| value)
        })
    }

    #[test]
    fn should_close_when_the_other_flows_give_the_change_in_cash() {
        let rows = [
            (OPERATING, Some(-80)),
            (FINANCING, Some(90)),
            (EXCHANGE, Some(-3)),
            (CHANGE, Some(7)),
        ];

        let expected_result = true;

        let result = closes(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_close_when_the_flows_cancel_and_the_filing_has_no_change_in_cash() {
        let rows = [(OPERATING, Some(-80)), (FINANCING, Some(80))];

        let expected_result = true;

        let result = closes(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_close_when_the_change_in_cash_needs_another_flow() {
        let rows = [
            (OPERATING, Some(-80)),
            (FINANCING, Some(90)),
            (CHANGE, Some(5)),
        ];

        let expected_result = false;

        let result = closes(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_close_when_the_section_has_a_flow() {
        let rows = [
            (OPERATING, Some(-80)),
            (INVESTING, Some(-10)),
            (FINANCING, Some(90)),
        ];

        let expected_result = false;

        let result = closes(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_close_when_a_conflict_blocks_the_change_in_cash() {
        let rows = [
            (OPERATING, Some(-80)),
            (FINANCING, Some(80)),
            (CHANGE, None),
        ];

        let expected_result = false;

        let result = closes(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_close_when_the_filing_has_only_an_operating_cash_flow_of_zero() {
        let rows = [(OPERATING, Some(0))];

        let expected_result = false;

        let result = closes(&rows);

        assert_eq!(result, expected_result);
    }
}
