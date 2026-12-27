//! # Find Company
//!
//! Provides [`find_company`], which searches the list of companies by name, ticker, or CIK.

use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use super::ToolError;
use crate::shared::cik::Cik;
use crate::shared::listed_company::ListedCompany;

/// The most companies that one answer holds.
pub const MAX_MATCHES: usize = 5;

/// The input of the tool `find_company`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
pub struct FindCompanyInput {
    /// A name, a part of a name, a ticker, or a CIK, such as `Apple`, `AAPL`, or `320193`.
    pub query: String,
}

/// The answer of the tool `find_company`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FindCompanyAnswer {
    /// The best matches, the best one first. Empty if no company matches.
    pub matches: Vec<ListedCompany>,
    /// Whether more companies match than the answer holds.
    pub more_matches: bool,
}

/// How well a company matches a search, the best kind first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MatchKind {
    /// The CIK or a ticker is equal.
    Key,
    /// The name is equal.
    Name,
    /// The name starts with the text.
    NameStart,
    /// The name holds the text from the start of a word, or inside one word.
    NamePart,
}

/// Returns the companies that match `query`, [`MAX_MATCHES`] at most.
///
/// The search compares only letters and digits, and ignores case. So `coca-cola` finds
/// `COCA COLA CO`, and `McDonald's` finds `MCDONALDS CORP`.
/// A match inside a name starts at the start of a word, or lies inside one word. So `ikea` does not
/// find `STRIKE AXE, INC`.
///
/// Among matches of one kind, a company with a ticker comes first, then the shorter name.
///
/// # Errors
///
/// Returns [`ToolError::EmptySearch`] if `query` has no letter and no digit.
pub fn find_company(
    companies: &[ListedCompany],
    query: &str,
) -> Result<FindCompanyAnswer, ToolError> {
    let text = normalize(query);
    if text.is_empty() {
        return Err(ToolError::EmptySearch);
    }
    let cik = Cik::parse(query).ok();
    let mut matches: Vec<_> = companies
        .iter()
        .filter_map(|company| match_kind(company, &text, cik.as_ref()).map(|kind| (kind, company)))
        .collect();
    matches.sort_by_key(|(kind, company)| (*kind, company.tickers.is_empty(), company.name.len()));
    Ok(FindCompanyAnswer {
        more_matches: matches.len() > MAX_MATCHES,
        matches: matches
            .into_iter()
            .take(MAX_MATCHES)
            .map(|(_, company)| company.clone())
            .collect(),
    })
}

fn match_kind(company: &ListedCompany, text: &str, cik: Option<&Cik>) -> Option<MatchKind> {
    let name = normalize(&company.name);
    let mut tickers = company.tickers.iter();
    if cik == Some(&company.cik) || tickers.any(|ticker| normalize(ticker) == text) {
        Some(MatchKind::Key)
    } else if name == text {
        Some(MatchKind::Name)
    } else if name.starts_with(text) {
        Some(MatchKind::NameStart)
    } else if name.contains(text) && respects_words(&company.name, text) {
        Some(MatchKind::NamePart)
    } else {
        None
    }
}

/// Returns whether `text` occurs in `name` inside one word, or from the start of a later word.
///
/// Only whitespace ends a word, so `donalds` lies inside the word `McDonald's`. A word also starts
/// after a sign, so `cola bottling` matches `COCA-COLA BOTTLING CO`.
fn respects_words(name: &str, text: &str) -> bool {
    let mut words = name.split_whitespace();
    let mut breaks = name.match_indices(|character: char| !character.is_alphanumeric());
    words.any(|word| normalize(word).contains(text))
        || breaks.any(|(index, _)| normalize(&name[index..]).starts_with(text))
}

/// Returns the letters and the digits of `text` in lowercase.
fn normalize(text: &str) -> String {
    let characters = text.chars().filter(|character| character.is_alphanumeric());
    characters.flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn company(cik: &str, name: &str, tickers: &[&str]) -> ListedCompany {
        ListedCompany {
            cik: Cik::parse(cik).expect("Given a hardcoded CIK, parsing it should succeed"),
            name: name.to_owned(),
            tickers: tickers.iter().map(|&ticker| ticker.to_owned()).collect(),
        }
    }

    fn companies() -> Vec<ListedCompany> {
        vec![
            company("1", "MAUI LAND & PINEAPPLE CO INC", &["MLP"]),
            company("2", "APPLE REIT SIX INC", &[]),
            company("3", "Apple Hospitality REIT, Inc.", &["APLE"]),
            company("320193", "Apple Inc.", &["AAPL"]),
            company("21344", "COCA COLA CO", &["KO"]),
            company("63908", "MCDONALDS CORP", &["MCD"]),
        ]
    }

    /// Returns the names of the companies in `answer`.
    fn names_of(answer: FindCompanyAnswer) -> Vec<String> {
        answer.matches.into_iter().map(|found| found.name).collect()
    }

    #[test]
    fn should_rank_the_start_of_a_name_before_a_part_for_a_name() {
        let companies = companies();
        let query = "apple";

        let expected_result = Ok(vec![
            "Apple Inc.".to_owned(),
            "Apple Hospitality REIT, Inc.".to_owned(),
            "APPLE REIT SIX INC".to_owned(),
            "MAUI LAND & PINEAPPLE CO INC".to_owned(),
        ]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_rank_an_equal_ticker_before_an_equal_name_for_a_short_search() {
        let companies = [
            company("1", "MA", &["XYZ"]),
            company("2", "Mastercard Inc", &["MA"]),
        ];
        let query = "ma";

        let expected_result = Ok(vec!["Mastercard Inc".to_owned(), "MA".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_rank_an_equal_name_before_the_start_of_a_name_with_a_ticker() {
        let companies = [
            company("1", "Target Hospitality", &["TH"]),
            company("2", "Target", &[]),
        ];
        let query = "target";

        let expected_result = Ok(vec!["Target".to_owned(), "Target Hospitality".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_the_company_for_a_ticker_in_lowercase() {
        let companies = companies();
        let query = "aapl";

        let expected_result = Ok(vec!["Apple Inc.".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_the_company_for_a_cik_without_leading_zeros() {
        let companies = companies();
        let query = "320193";

        let expected_result = Ok(vec!["Apple Inc.".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_the_company_when_a_sign_replaces_a_space() {
        let companies = companies();
        let query = "Coca-Cola";

        let expected_result = Ok(vec!["COCA COLA CO".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_the_company_when_the_name_of_the_list_lacks_the_apostrophe() {
        let companies = companies();
        let query = "McDonald's";

        let expected_result = Ok(vec!["MCDONALDS CORP".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_company_when_the_text_crosses_words_from_inside_a_word() {
        let companies = [
            company("1", "STRIKE AXE, INC", &[]),
            company("2", "SILVER SPIKE ACQUISITION CORP II", &[]),
        ];
        let query = "IKEA";

        let expected_result = Ok(vec![]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_only_the_whole_word_when_another_name_holds_the_text_across_words() {
        let companies = [
            company("1", "STRIKE AXE, INC", &[]),
            company("2", "STRIKE AXE IKEA HOLDINGS", &[]),
        ];
        let query = "ikea";

        let expected_result = Ok(vec!["STRIKE AXE IKEA HOLDINGS".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_the_company_when_the_text_crosses_words_from_the_start_of_a_word() {
        let companies = [company("1", "THE COCA COLA CO", &[])];
        let query = "cocacola";

        let expected_result = Ok(vec!["THE COCA COLA CO".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_the_company_when_the_text_crosses_words_from_a_word_after_a_sign() {
        let companies = [company("1", "COCA-COLA BOTTLING CO", &[])];
        let query = "cola bottling";

        let expected_result = Ok(vec!["COCA-COLA BOTTLING CO".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_the_company_when_a_sign_lies_inside_the_matched_part_of_a_word() {
        let companies = [company("1", "McDonald's Corp", &[])];
        let query = "donalds";

        let expected_result = Ok(vec!["McDonald's Corp".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_the_company_when_the_name_holds_a_sign_inside_a_later_word() {
        let companies = [company("1", "NEW AT&T INC.", &[])];
        let query = "at&t";

        let expected_result = Ok(vec!["NEW AT&T INC.".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_company_when_nothing_matches() {
        let companies = companies();
        let query = "Atlantis Mining";

        let expected_result = Ok(vec![]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_search_holds_only_signs() {
        let companies = companies();
        let query = " - ";

        let expected_result = Err(ToolError::EmptySearch);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_five_companies_when_more_match() {
        let companies: Vec<_> = (1..=9)
            .map(|number| company(&number.to_string(), "Sample Corp", &[]))
            .collect();
        let query = "sample";

        let expected_result = Ok((5, true));

        let result = find_company(&companies, query)
            .map(|answer| (answer.matches.len(), answer.more_matches));

        assert_eq!(result, expected_result);
    }
}
