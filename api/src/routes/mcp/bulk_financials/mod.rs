//! # Bulk Financials
//!
//! Provides [`BulkFinancials`], the answer of `get_financials` for a list of companies, and
//! [`bulk_companies`], which checks the list.

use serde::Serialize;

use super::ToolError;
use super::answer_header::period_count;
use super::get_financials::{GetFinancialsAnswer, GetFinancialsInput, line_count};

/// The most companies that one call can ask for.
pub const MAX_COMPANIES: usize = 10;

/// The most figures that a call for a list of companies can ask for.
pub const MAX_FIGURES: usize = 600;

/// The answer of `get_financials` for a list of companies.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BulkFinancials {
    /// The figures of each company that has an answer, in the order of the call.
    pub companies: Vec<GetFinancialsAnswer>,
    /// The companies without an answer, in the order of the call.
    pub failed: Vec<FailedCompany>,
}

/// A company of the list that has no answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FailedCompany {
    /// The text of the call.
    pub company: String,
    /// The text of the [`ToolError`] that a call for this company alone gives.
    pub error: String,
}

impl BulkFinancials {
    /// Adds the answer for the company that the call names `company`.
    pub fn add(&mut self, company: String, answer: Result<GetFinancialsAnswer, ToolError>) {
        match answer {
            Ok(answer) => self.companies.push(answer),
            Err(error) => self.failed.push(FailedCompany {
                company,
                error: error.to_string(),
            }),
        }
    }
}

/// Returns `companies`, the list in `input`, if one call can answer it.
///
/// The quota counted `counted` companies for the call. A message that names the list twice can
/// hold more companies than that.
///
/// # Errors
///
/// Returns:
/// - [`ToolError::InvalidCompanies`] if the list is empty or has more than [`MAX_COMPANIES`], or if
///   the call also names a single company.
/// - [`ToolError::UncountedCompanies`] if the list has more than `counted` companies.
/// - [`ToolError::InvalidPeriods`] or [`ToolError::InvalidLineCount`] if no company can have an
///   answer, because the number of periods or lines is outside its limits.
/// - [`ToolError::TooManyFigures`] if the call asks for more than [`MAX_FIGURES`].
pub fn bulk_companies<'a>(
    companies: &'a [String],
    input: &GetFinancialsInput,
    counted: usize,
) -> Result<&'a [String], ToolError> {
    if input.company.is_some() || companies.is_empty() || companies.len() > MAX_COMPANIES {
        return Err(ToolError::InvalidCompanies);
    }
    if companies.len() > counted {
        return Err(ToolError::UncountedCompanies);
    }
    let figures = companies.len() * line_count(input)? * period_count(input.periods)?;
    if figures > MAX_FIGURES {
        return Err(ToolError::TooManyFigures { figures });
    }
    Ok(companies)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn sample_companies(count: usize) -> Vec<String> {
        vec!["SMPL".to_owned(); count]
    }

    #[test]
    fn should_accept_ten_companies_when_the_call_names_no_lines_and_no_periods() {
        let companies = sample_companies(10);
        let input = GetFinancialsInput::default();

        let expected_result = Ok(companies.as_slice());

        let result = bulk_companies(&companies, &input, companies.len());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_list_has_eleven_companies() {
        let companies = sample_companies(11);
        let input = GetFinancialsInput::default();

        let expected_result = Err(ToolError::InvalidCompanies);

        let result = bulk_companies(&companies, &input, companies.len());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_list_is_empty() {
        let companies = sample_companies(0);
        let input = GetFinancialsInput::default();

        let expected_result = Err(ToolError::InvalidCompanies);

        let result = bulk_companies(&companies, &input, companies.len());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_call_names_a_list_and_a_single_company() {
        let companies = sample_companies(1);
        let input = GetFinancialsInput {
            company: Some("AAPL".to_owned()),
            ..GetFinancialsInput::default()
        };

        let expected_result = Err(ToolError::InvalidCompanies);

        let result = bulk_companies(&companies, &input, companies.len());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_call_asks_for_more_than_600_figures() {
        let companies = sample_companies(10);
        let input = GetFinancialsInput {
            periods: Some(7),
            ..GetFinancialsInput::default()
        };

        let expected_result = Err(ToolError::TooManyFigures { figures: 700 });

        let result = bulk_companies(&companies, &input, companies.len());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_once_for_the_whole_list_when_the_number_of_periods_is_invalid() {
        let companies = sample_companies(2);
        let input = GetFinancialsInput {
            periods: Some(13),
            ..GetFinancialsInput::default()
        };

        let expected_result = Err(ToolError::InvalidPeriods);

        let result = bulk_companies(&companies, &input, companies.len());

        assert_eq!(result, expected_result);
    }
}
