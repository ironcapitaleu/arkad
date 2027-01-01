//! # Find Company
//!
//! Provides [`find_company`], which searches the list of companies by name, ticker, or CIK, and
//! [`resolve_company`], which returns the one company that a text names exactly.

use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use super::{SearchedIdentifier, ToolError};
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
    /// What the client must know before it uses a match.
    pub notes: Vec<String>,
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
    /// The name holds the text, and the match respects the words of the name.
    NamePart,
}

/// Returns the companies that match `query`, [`MAX_MATCHES`] at most.
///
/// The search compares only letters and digits, and ignores case. So `coca-cola` finds
/// `COCA COLA CO`, and `McDonald's` finds `MCDONALDS CORP`.
/// A match inside a name respects its words. So `ikea` does not find `STRIKE AXE, INC`, but
/// `morgan chase` finds `JPMORGAN CHASE & CO`.
///
/// Among matches of one kind, a company with a ticker comes first, then the shorter name.
///
/// If `query` has the form of an identifier that no company has, a note says what this means.
///
/// # Errors
///
/// Returns [`ToolError::EmptySearch`] if `query` has no letter and no digit.
pub fn find_company(
    companies: &[ListedCompany],
    query: &str,
) -> Result<FindCompanyAnswer, ToolError> {
    let matches = search(companies, query)?;
    Ok(FindCompanyAnswer {
        notes: missing_identifier(&matches, query)
            .map(|identifier| note_on(&identifier, !matches.is_empty()))
            .into_iter()
            .collect(),
        more_matches: matches.len() > MAX_MATCHES,
        matches: matches
            .into_iter()
            .take(MAX_MATCHES)
            .map(|(_, company)| company.clone())
            .collect(),
    })
}

/// Returns every company that matches `query`, the best match first.
fn search<'a>(
    companies: &'a [ListedCompany],
    query: &str,
) -> Result<Vec<(MatchKind, &'a ListedCompany)>, ToolError> {
    let text = normalize(query);
    if text.is_empty() {
        return Err(ToolError::EmptySearch);
    }
    let cik = Cik::parse(query).ok();
    let mut matches: Vec<_> = companies
        .iter()
        .filter_map(|company| {
            match_kind(company, query, &text, cik.as_ref()).map(|kind| (kind, company))
        })
        .collect();
    matches.sort_by_key(|(kind, company)| (*kind, company.tickers.is_empty(), company.name.len()));
    Ok(matches)
}

/// Returns `query` as an identifier if it has the form of one, and no company of `matches` has it as
/// an identifier or as its full name.
fn missing_identifier(
    matches: &[(MatchKind, &ListedCompany)],
    query: &str,
) -> Option<SearchedIdentifier> {
    // A sign counts, so `NG.L` is not the ticker `NGL`. `BRKB` has no sign, so it finds `BRK-B`.
    let has_sign = query.contains(['.', '/', '-']);
    let has_equal_match = matches.iter().any(|(kind, company)| {
        *kind <= MatchKind::Name && (!has_sign || is_named_exactly(company, query))
    });
    SearchedIdentifier::read(query).filter(|_| !has_equal_match)
}

/// Returns what the answer of a search says about an identifier that no company has.
fn note_on(identifier: &SearchedIdentifier, has_matches: bool) -> String {
    let kind = identifier.kind();
    if !kind.is_listed() {
        return format!(
            "Our list holds no {kind}, so we can still have the company. Search for its ticker, \
            its name, or its CIK."
        );
    }
    let on_matches = if has_matches {
        " Unless the text is a name, every match is another company."
    } else {
        ""
    };
    format!(
        "We do not cover the {identifier}. The company can have another identifier in our list, so \
        search for its name.{on_matches}"
    )
}

/// Returns the CIK of the one company that `text` names exactly, by its ticker or its full name.
///
/// A ticker matches only in capital letters. `COKE` is the ticker of Coca-Cola Consolidated, a
/// bottler, so `Coke` does not match it. `BRK.B` and `BRK-B` are the same ticker, but `H&R` is not the ticker `HR`. A
/// full name matches without regard to case, signs, and spaces, as in [`find_company`].
///
/// # Errors
///
/// Returns:
/// - [`ToolError::EmptySearch`] if `text` has no letter and no digit.
/// - [`ToolError::UnlistedIdentifierKind`] if `text` has the form of an identifier of a kind that the
///   list does not hold, such as an LEI.
/// - [`ToolError::UncoveredIdentifier`] if `text` has the form of another identifier, and no company
///   has it. If the search finds similar companies, it is [`ToolError::UncoveredIdentifierInNames`].
/// - [`ToolError::UnknownCompany`] if [`find_company`] finds no company.
/// - [`ToolError::AmbiguousCompany`] with the matches of [`find_company`] if `text` names no
///   company exactly, or more than one.
pub fn resolve_company(companies: &[ListedCompany], text: &str) -> Result<Cik, ToolError> {
    let matches = search(companies, text)?;
    let mut exact = companies
        .iter()
        .filter(|company| is_named_exactly(company, text));
    if let (Some(company), None) = (exact.next(), exact.next()) {
        return Ok(company.cik.clone());
    }
    let best = matches.iter().take(MAX_MATCHES);
    let candidates: Vec<_> = best.map(|(_, company)| candidate(company)).collect();
    let candidates = candidates.join(", ");
    Err(match missing_identifier(&matches, text) {
        Some(identifier) if identifier.kind().is_listed() && !matches.is_empty() => {
            ToolError::UncoveredIdentifierInNames {
                identifier,
                candidates,
            }
        }
        Some(identifier) => identifier.into(),
        None if matches.is_empty() => ToolError::UnknownCompany,
        None => ToolError::AmbiguousCompany { candidates },
    })
}

fn is_named_exactly(company: &ListedCompany, text: &str) -> bool {
    let ticker = ticker_key(text);
    let mut tickers = company.tickers.iter();
    tickers.any(|known| ticker_key(known) == ticker) || normalize(&company.name) == normalize(text)
}

/// Returns `ticker` with a hyphen before the share class, so `BRK.B` equals `BRK-B`.
fn ticker_key(ticker: &str) -> String {
    ticker.trim().replace(['.', '/', ' '], "-")
}

/// Returns `company` as an error names it, such as `Apple Inc. (CIK 0000320193, AAPL)`.
fn candidate(company: &ListedCompany) -> String {
    let mut keys = vec![format!("CIK {}", company.cik)];
    keys.extend(company.tickers.iter().cloned());
    format!("{} ({})", company.name, keys.join(", "))
}

fn match_kind(
    company: &ListedCompany,
    query: &str,
    text: &str,
    cik: Option<&Cik>,
) -> Option<MatchKind> {
    let name = normalize(&company.name);
    let mut tickers = company.tickers.iter();
    if cik == Some(&company.cik) || tickers.any(|ticker| normalize(ticker) == text) {
        Some(MatchKind::Key)
    } else if name == text {
        Some(MatchKind::Name)
    } else if name.starts_with(text) {
        Some(MatchKind::NameStart)
    } else if name.contains(text) && respects_words(&company.name, query, text) {
        Some(MatchKind::NamePart)
    } else {
        None
    }
}

/// Returns whether a match of `query` in `name` respects the words of `name`. `text` is the
/// normalized `query`.
///
/// One of these must hold:
///
/// - The match crosses no space of the name, as `donalds` in `McDonald's Corp`.
/// - The match starts after a space, as `cocacola` in `THE COCA COLA CO`.
/// - The query and the matched part of the name have a space or a sign at the same places, as
///   `morgan chase` in `JPMORGAN CHASE & CO`. An apostrophe does not count.
fn respects_words(name: &str, query: &str, text: &str) -> bool {
    let mut words = name.split_whitespace();
    let mut spaces = name.match_indices(char::is_whitespace);
    words.any(|word| normalize(word).contains(text))
        || spaces.any(|(index, _)| normalize(&name[index..]).starts_with(text))
        || normalize_words(name).contains(&normalize_words(query))
}

/// Returns the normalized words of `text`, with one space between two words. A space or a sign ends
/// a word, but an apostrophe does not.
fn normalize_words(text: &str) -> String {
    let words = text
        .split(|character: char| !character.is_alphanumeric() && !matches!(character, '\'' | '’'));
    let words: Vec<_> = words
        .map(normalize)
        .filter(|word| !word.is_empty())
        .collect();
    words.join(" ")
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
        let companies = [company("1", "ARCHER-DANIELS-MIDLAND CO", &[])];
        let query = "daniels midland co";

        let expected_result = Ok(vec!["ARCHER-DANIELS-MIDLAND CO".to_owned()]);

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
    fn should_find_the_company_when_the_search_has_its_space_where_the_name_has_it() {
        let companies = [company("1", "JPMORGAN CHASE & CO", &[])];
        let query = "Morgan Chase";

        let expected_result = Ok(vec!["JPMORGAN CHASE & CO".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_the_company_when_the_search_splits_the_end_of_a_word() {
        let companies = [company("1", "EVERGREENHOUSE INC", &[])];
        let query = "green house";

        let expected_result = Ok(vec!["EVERGREENHOUSE INC".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_company_when_the_text_crosses_words_from_the_letter_after_an_apostrophe() {
        let companies = [company("1", "McDonald's Corp", &[])];
        let query = "scor";

        let expected_result = Ok(vec![]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_company_when_the_text_crosses_words_from_the_letter_after_a_sign() {
        let companies = [company("1", "AT&T INC.", &[])];
        let query = "tin";

        let expected_result = Ok(vec![]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_the_company_when_the_search_has_a_sign_where_the_name_has_a_space() {
        let companies = [company("1", "JPMORGAN CHASE & CO", &[])];
        let query = "morgan-chase";

        let expected_result = Ok(vec!["JPMORGAN CHASE & CO".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_the_company_when_the_search_lacks_the_apostrophe_of_the_name() {
        let companies = [company("1", "McDonald's Corp", &[])];
        let query = "donalds corp";

        let expected_result = Ok(vec!["McDonald's Corp".to_owned()]);

        let result = find_company(&companies, query).map(names_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_the_company_when_the_name_has_a_curly_apostrophe() {
        let companies = [company("1", "THE MCDONALD’S SHOP", &[])];
        let query = "donalds shop";

        let expected_result = Ok(vec!["THE MCDONALD’S SHOP".to_owned()]);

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

    #[test]
    fn should_resolve_the_company_for_its_ticker() {
        let companies = companies();
        let text = "AAPL";

        let expected_result = Ok("0000320193".to_owned());

        let result = resolve_company(&companies, text).map(|cik| cik.to_string());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_resolve_the_company_for_each_sign_before_the_share_class() {
        let companies = [company("1067983", "BERKSHIRE HATHAWAY INC", &["BRK-B"])];
        let texts = ["BRK-B", "BRK.B", "BRK/B", "BRK B"];

        let berkshire = Ok("0001067983".to_owned());
        let expected_result = [
            berkshire.clone(),
            berkshire.clone(),
            berkshire.clone(),
            berkshire,
        ];

        let result = texts.map(|text| resolve_company(&companies, text).map(|cik| cik.to_string()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_resolve_the_company_for_its_full_name() {
        let companies = companies();
        let text = "apple inc";

        let expected_result = Ok("0000320193".to_owned());

        let result = resolve_company(&companies, text).map(|cik| cik.to_string());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_candidates_when_the_text_is_a_part_of_the_names() {
        let companies = [
            company("1", "APPLE REIT SIX INC", &[]),
            company("320193", "Apple Inc.", &["AAPL"]),
        ];
        let text = "Apple";

        let expected_result = Err(ToolError::AmbiguousCompany {
            candidates: "Apple Inc. (CIK 0000320193, AAPL), APPLE REIT SIX INC (CIK 0000000001)"
                .to_owned(),
        });

        let result = resolve_company(&companies, text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_candidates_when_a_name_is_the_ticker_of_another_company() {
        let companies = [
            company("317540", "Coca-Cola Consolidated, Inc.", &["COKE"]),
            company("1514705", "SunCoke Energy, Inc.", &["SXC"]),
        ];
        let text = "Coke";

        let expected_result = Err(ToolError::AmbiguousCompany {
            candidates: "Coca-Cola Consolidated, Inc. (CIK 0000317540, COKE), \
                SunCoke Energy, Inc. (CIK 0001514705, SXC)"
                .to_owned(),
        });

        let result = resolve_company(&companies, text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_resolve_a_company_when_a_name_equals_its_ticker_only_without_a_sign() {
        let companies = [
            company("1", "HEALTHCARE REALTY TRUST INC", &["HR"]),
            company("2", "H&R BLOCK INC", &["HRB"]),
        ];
        let text = "H&R";

        let expected_result = Err(ToolError::AmbiguousCompany {
            candidates: "HEALTHCARE REALTY TRUST INC (CIK 0000000001, HR), \
                H&R BLOCK INC (CIK 0000000002, HRB)"
                .to_owned(),
        });

        let result = resolve_company(&companies, text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_candidates_when_a_ticker_is_the_name_of_another_company() {
        let companies = [
            company("1", "Mastercard Inc", &["MA"]),
            company("2", "MA", &["XYZ"]),
        ];
        let text = "MA";

        let expected_result = Err(ToolError::AmbiguousCompany {
            candidates: "Mastercard Inc (CIK 0000000001, MA), MA (CIK 0000000002, XYZ)".to_owned(),
        });

        let result = resolve_company(&companies, text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_candidates_when_two_companies_have_the_name() {
        let companies = [
            company("1", "Sample Corp", &["SMPL"]),
            company("2", "SAMPLE CORP", &[]),
        ];
        let text = "Sample Corp";

        let expected_result = Err(ToolError::AmbiguousCompany {
            candidates: "Sample Corp (CIK 0000000001, SMPL), SAMPLE CORP (CIK 0000000002)"
                .to_owned(),
        });

        let result = resolve_company(&companies, text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_unknown_company_when_no_company_matches_the_text() {
        let companies = companies();
        let text = "Ikea";

        let expected_result = Err(ToolError::UnknownCompany);

        let result = resolve_company(&companies, text);

        assert_eq!(result, expected_result);
    }

    /// Returns companies whose names hold `sap` or `tsm`, and one with the ticker `BRK-B`.
    fn similar_companies() -> Vec<ListedCompany> {
        vec![
            company("1008817", "SAPIENT CORP", &[]),
            company("1307954", "Huntsman CORP", &["HUN"]),
            company("1067983", "BERKSHIRE HATHAWAY INC", &["BRK-B"]),
        ]
    }

    #[test]
    fn should_say_that_we_do_not_cover_a_ticker_when_only_names_hold_it() {
        let companies = similar_companies();
        let texts = ["SAP", "TSM"];

        let expected_result = [
            "[UncoveredIdentifierInNames] We do not cover the ticker 'SAP', if the text is a \
             name, call again with the CIK of the right company: SAPIENT CORP (CIK \
             0001008817), otherwise these are other \
             companies, so call find_company with the name of the company, and if it finds none, \
             tell the user so"
                .to_owned(),
            "[UncoveredIdentifierInNames] We do not cover the ticker 'TSM', if the text is a \
             name, call again with the CIK of the right company: Huntsman CORP (CIK \
             0001307954, HUN), otherwise these are other \
             companies, so call find_company with the name of the company, and if it finds none, \
             tell the user so"
                .to_owned(),
        ];

        let result = texts.map(|text| {
            resolve_company(&companies, text)
                .expect_err("No company has the ticker, so the text should name no company")
                .to_string()
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_apple_as_a_candidate_when_its_name_has_the_form_of_a_ticker() {
        let companies = [company("320193", "Apple Inc.", &["AAPL"])];
        let text = "APPLE";

        let expected_result = Err(ToolError::UncoveredIdentifierInNames {
            identifier: SearchedIdentifier::read("APPLE")
                .expect("Given five capital letters, the text should have the form of a ticker"),
            candidates: "Apple Inc. (CIK 0000320193, AAPL)".to_owned(),
        });

        let result = resolve_company(&companies, text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_say_what_an_identifier_means_when_no_company_matches_it() {
        let companies = companies();
        let texts = ["IKEA", "HWUPKR0MPOU8FGXBT394"];

        let expected_result = [
            "[UncoveredIdentifier] We do not cover the ticker 'IKEA', call find_company with the \
             name of the company, because it can have another identifier in our list, and if it \
             finds none, tell the user so"
                .to_owned(),
            "[UnlistedIdentifierKind] Our list holds no LEI, so we can still have the company, \
             call again with its ticker, its full name, or its CIK"
                .to_owned(),
        ];

        let result = texts.map(|text| {
            resolve_company(&companies, text)
                .expect_err("No company has the identifier, so the text should name no company")
                .to_string()
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_candidates_when_a_ticker_lacks_the_sign_before_the_share_class() {
        let companies = [company("1067983", "BERKSHIRE HATHAWAY INC", &["BRK-B"])];
        let text = "BRKB";

        let expected_result = Err(ToolError::AmbiguousCompany {
            candidates: "BERKSHIRE HATHAWAY INC (CIK 0001067983, BRK-B)".to_owned(),
        });

        let result = resolve_company(&companies, text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_note_a_missing_identifier_when_a_search_has_the_form_of_one() {
        let companies = similar_companies();
        let queries = ["SAP", "HU.N", "999999", "US0378331005"];

        let expected_result = [
            vec![
                "We do not cover the ticker 'SAP'. The company can have another identifier in our \
                 list, so search for its name. Unless the text is a name, every match is another \
                 company."
                    .to_owned(),
            ],
            vec![
                "We do not cover the ticker 'HU.N'. The company can have another identifier in our \
                 list, so search for its name. Unless the text is a name, every match is another \
                 company."
                    .to_owned(),
            ],
            vec![
                "We do not cover the CIK '999999'. The company can have another identifier in our \
                 list, so search for its name."
                    .to_owned(),
            ],
            vec![
                "Our list holds no ISIN, so we can still have the company. Search for its ticker, \
                 its name, or its CIK."
                    .to_owned(),
            ],
        ];

        let result = queries.map(|query| {
            find_company(&companies, query)
                .expect("Given a text with letters or digits, the search should succeed")
                .notes
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_note_when_a_search_finds_the_identifier_or_has_the_form_of_a_name() {
        let companies = similar_companies();
        let queries = ["HUN", "BRK.B", "1067983", "001067983", "Sapient", "sap"];

        let expected_result: [Vec<String>; 6] = [vec![], vec![], vec![], vec![], vec![], vec![]];

        let result = queries.map(|query| {
            find_company(&companies, query)
                .expect("Given a text with letters or digits, the search should succeed")
                .notes
        });

        assert_eq!(result, expected_result);
    }
}
