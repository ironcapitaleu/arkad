//! # Select Filings State
//!
//! Provides the [`SelectFilings`] state, which turns a stored JSON daily index
//! `index.YYYYMMDD.json` into the list of
//! filings to fetch: one [`FilingRef`](crate::shared::filing_ref::FilingRef) per accession number, in index order.
//!
//! The state keeps the rows that
//! [`FilingRef::try_from`](crate::shared::filing_ref::FilingRef::try_from) accepts: the forms in
//! [`SELECTED_FORMS`](crate::shared::form::SELECTED_FORMS) and their amendments. A
//! filing with several filers has one row per filer, and the state keeps the first one.
//!
//! ## Modules
//!
//! - [`constants`]: State metadata such as [`STATE_NAME`].
//! - [`context`]: The [`SelectFilingsContext`] carried alongside the state.
//! - [`data`]: The [`SelectFilingsInput`] and [`SelectFilingsOutput`] data types.
//!
//! ## Usage
//!
//! ```rust
//! use sec::implementations::states::extract::select_filings::*;
//! use sec::prelude::*;
//! use uuid::Uuid;
//!
//! # #[tokio::main]
//! # async fn main() {
//! let input = SelectFilingsInput::new(None);
//! let context = SelectFilingsContext::new(Uuid::new_v4());
//! let mut state = SelectFilings::new(input, context);
//! state
//!     .compute_output_data_async()
//!     .await
//!     .expect("Given a day without filings, the selection should always succeed");
//!
//! let expected_result = 0;
//!
//! let result = state
//!     .output_data()
//!     .expect("Given a successful computation, the output should always be present")
//!     .filings
//!     .len();
//!
//! assert_eq!(result, expected_result);
//! # }
//! ```

use std::fmt;

use async_trait::async_trait;
use serde::Serialize;
use state_maschine::prelude::State as SMState;

use crate::error::State as StateError;
use crate::error::state_machine::state::InvalidDailyIndex;
use crate::shared::filing_ref::parse_selected_filings;
use crate::traits::error::FromDomainError;
use crate::traits::state_machine::state::State;

pub mod constants;
pub mod context;
pub mod data;

pub use constants::STATE_NAME;
pub use context::SelectFilingsContext;
pub use data::SelectFilingsInput;
pub use data::SelectFilingsOutput;

/// Selects the filings to fetch from a stored daily index.
#[derive(Debug, Clone, PartialEq, PartialOrd, Hash, Eq, Ord, Serialize)]
pub struct SelectFilings {
    input: SelectFilingsInput,
    context: SelectFilingsContext,
    output: Option<SelectFilingsOutput>,
}

impl SelectFilings {
    /// Creates a new [`SelectFilings`] state with no output computed yet.
    ///
    /// # Examples
    ///
    /// ```
    /// use sec::implementations::states::extract::select_filings::*;
    /// use state_maschine::prelude::State as SMState;
    /// use uuid::Uuid;
    ///
    /// let input = SelectFilingsInput::new(None);
    /// let context = SelectFilingsContext::new(Uuid::nil());
    /// let state = SelectFilings::new(input, context);
    ///
    /// let expected_result = false;
    ///
    /// let result = state.has_output_data_been_computed();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub const fn new(input: SelectFilingsInput, context: SelectFilingsContext) -> Self {
        Self {
            input,
            context,
            output: None,
        }
    }

    /// Consumes the state and returns its input, optional output, and context.
    #[must_use]
    pub fn into_parts(
        self,
    ) -> (
        SelectFilingsInput,
        Option<SelectFilingsOutput>,
        SelectFilingsContext,
    ) {
        (self.input, self.output, self.context)
    }
}

#[async_trait]
impl State for SelectFilings {
    /// Selects the filings of the stored index and stores them as output. A day without filings
    /// gives an empty list.
    ///
    /// # Errors
    ///
    /// Returns [`StateError::InvalidDailyIndex`] if [`parse_selected_filings`] rejects the index.
    async fn compute_output_data_async(&mut self) -> Result<(), StateError> {
        let filings = match &self.input.index {
            Some(index) => parse_selected_filings(&index.text)
                .map_err(|e| InvalidDailyIndex::from_domain_error(STATE_NAME, e))?,
            None => Vec::new(),
        };
        self.output = Some(SelectFilingsOutput::new(filings));
        Ok(())
    }
}

impl SMState for SelectFilings {
    type InputData = SelectFilingsInput;
    type OutputData = SelectFilingsOutput;
    type Context = SelectFilingsContext;

    fn state_name(&self) -> impl ToString {
        STATE_NAME
    }

    /// Blocking wrapper around [`compute_output_data_async`](crate::traits::state_machine::state::State::compute_output_data_async).
    ///
    /// # Panics
    ///
    /// - Panics if the async computation returns an error.
    /// - Panics if called inside a `current_thread` runtime, because `block_in_place` requires a
    ///   multi-thread runtime.
    fn compute_output_data(&mut self) {
        let result = if let Ok(handle) = tokio::runtime::Handle::try_current() {
            tokio::task::block_in_place(|| handle.block_on(self.compute_output_data_async()))
        } else {
            tokio::runtime::Runtime::new()
                .expect("Failed to create tokio runtime for blocking compute")
                .block_on(self.compute_output_data_async())
        };

        if let Err(e) = result {
            panic!("compute_output_data failed: {e}")
        }
    }

    fn context_data(&self) -> &Self::Context {
        &self.context
    }

    fn input_data(&self) -> &Self::InputData {
        &self.input
    }

    fn output_data(&self) -> Option<&Self::OutputData> {
        self.output.as_ref()
    }
}

impl fmt::Display for SelectFilings {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "`{}` State Summary\n\
             ---------------------------\n\
             Context:\n{}\n\
             Input Data:\n{}\n\
             Output Data:\n{}",
            self.state_name().to_string(),
            self.context,
            self.input,
            self.output.as_ref().map_or_else(
                || "\tNone".to_string(),
                |output_data| format!("{output_data}")
            )
        )
    }
}

#[cfg(test)]
mod tests {
    use std::{fmt::Debug, hash::Hash};

    use bytes::Bytes;
    use jiff::civil::{Date, date};
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::DocumentKey;
    use uuid::Uuid;

    use super::*;
    use crate::shared::accession_number::AccessionNumber;
    use crate::shared::cik::Cik;
    use crate::shared::filing_ref::FilingRef;
    use crate::shared::form::{Form, ParsedForm};
    use crate::shared::form_index_row::{
        FormIndexError, InvalidFormIndexLineReason, parse_daily_index_json,
    };
    use crate::shared::stored_form_index::StoredFormIndex;
    use crate::tests::fixtures::data::daily_index::SAMPLE_DAILY_INDEX_JSON;

    fn test_state(index_bytes: Option<Vec<u8>>) -> SelectFilings {
        let index = index_bytes.map(|text| StoredFormIndex {
            key: DocumentKey::new("sec/daily-index/index.20261027.json")
                .expect("Given a hardcoded valid relative path, the key should always build"),
            sha256: storage::Sha256Digest::of(&text),
            text: Bytes::from(text),
        });
        SelectFilings::new(
            SelectFilingsInput::new(index),
            SelectFilingsContext::new(Uuid::nil()),
        )
    }

    /// Returns one entry of a JSON daily index, filed on 2026-10-30.
    fn index_entry(form_text: &str, cik: &str, accession_number: &str) -> serde_json::Value {
        serde_json::json!({
            "cik": cik,
            "companyName": "EXAMPLE CORP",
            "formType": form_text,
            "dateFiled": "20261030",
            "fileName": format!("edgar/data/{cik}/{accession_number}.txt"),
        })
    }

    /// Returns the bytes of a JSON daily index with `entries`.
    fn index_of(entries: Vec<serde_json::Value>) -> Vec<u8> {
        serde_json::Value::from(entries).to_string().into_bytes()
    }

    fn filing_ref(
        cik: &str,
        accession_number: &str,
        parsed_form: ParsedForm,
        filed_date: Date,
    ) -> FilingRef {
        FilingRef::new(
            Cik::new(cik).expect("Given a hardcoded valid CIK, parsing should always succeed"),
            AccessionNumber::new(accession_number).expect("Given a hardcoded accession number of the right shape, creation should always succeed"),
            parsed_form,
            filed_date,
        )
    }

    async fn computed_filings(state: &mut SelectFilings) -> Vec<FilingRef> {
        state
            .compute_output_data_async()
            .await
            .expect("Given a well-formed index or no index, the selection should always succeed");
        state
            .output_data()
            .expect("Given a successful computation, the output should always be present")
            .filings
            .clone()
    }

    #[test]
    fn should_return_state_name_for_select_filings() {
        let state = test_state(None);

        let expected_result = "Select Filings";

        let result = state.state_name().to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_false_when_state_has_not_computed_the_output() {
        let state = test_state(None);

        let expected_result = false;

        let result = state.has_output_data_been_computed();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_one_filing_per_accession_number_in_index_order_for_sample_daily_index() {
        let index_text = SAMPLE_DAILY_INDEX_JSON.to_string();
        let mut state = test_state(Some(index_text.into_bytes()));

        let expected_result = vec![
            filing_ref(
                "1702744",
                "0001702744-26-000031",
                ParsedForm::new(Form::TenK, false),
                date(2026, 10, 27),
            ),
            filing_ref(
                "1053507",
                "0001053507-26-000157",
                ParsedForm::new(Form::TenQ, false),
                date(2026, 10, 27),
            ),
            filing_ref(
                "1047127",
                "0001047127-26-000052",
                ParsedForm::new(Form::TenQ, false),
                date(2026, 10, 27),
            ),
            filing_ref(
                "109563",
                "0000109563-26-000054",
                ParsedForm::new(Form::TenQ, false),
                date(2026, 10, 27),
            ),
            filing_ref(
                "811156",
                "0000811156-26-000032",
                ParsedForm::new(Form::TenQ, false),
                date(2026, 10, 27),
            ),
            filing_ref(
                "2113605",
                "0001213900-26-112626",
                ParsedForm::new(Form::TwentyF, false),
                date(2026, 10, 27),
            ),
        ];

        let result = computed_filings(&mut state).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_first_row_when_a_filing_has_two_filers() {
        let index_text = SAMPLE_DAILY_INDEX_JSON.to_string();
        let mut state = test_state(Some(index_text.into_bytes()));
        let shared_accession_number = AccessionNumber::new("0000811156-26-000032").expect(
            "Given a hardcoded accession number of the right shape, creation should always succeed",
        );

        let expected_result = vec![filing_ref(
            "811156",
            "0000811156-26-000032",
            ParsedForm::new(Form::TenQ, false),
            date(2026, 10, 27),
        )];

        let result: Vec<FilingRef> = computed_filings(&mut state)
            .await
            .into_iter()
            .filter(|filing| filing.accession_number() == &shared_accession_number)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_drop_the_eight_k_row_for_sample_daily_index() {
        let index_text = SAMPLE_DAILY_INDEX_JSON.to_string();
        let eight_k_accession_number = AccessionNumber::new("0001213900-26-112698").expect(
            "Given a hardcoded accession number of the right shape, creation should always succeed",
        );
        let index_holds_eight_k = parse_daily_index_json(index_text.as_bytes())
            .expect("Given the real daily index fixture, parsing should always succeed")
            .iter()
            .any(|row| {
                row.accession_number() == &eight_k_accession_number && row.form_text() == "8-K"
            });
        let mut state = test_state(Some(index_text.into_bytes()));

        let expected_result = (true, false, false);

        let filings = computed_filings(&mut state).await;
        let output_holds_eight_k = filings
            .iter()
            .any(|filing| filing.accession_number() == &eight_k_accession_number);
        let result = (
            index_holds_eight_k,
            filings.is_empty(),
            output_holds_eight_k,
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_filing_when_company_name_holds_characters_outside_ascii() {
        let mut entry = index_entry("10-K", "320193", "0000320193-26-000106");
        entry["companyName"] = serde_json::Value::from("SOCIÉTÉ GÉNÉRALE");
        let mut state = test_state(Some(index_of(vec![entry])));

        let expected_result = vec![filing_ref(
            "320193",
            "0000320193-26-000106",
            ParsedForm::new(Form::TenK, false),
            date(2026, 10, 30),
        )];

        let result = computed_filings(&mut state).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_ten_k_amendment_with_is_amendment_set_when_index_holds_ten_k_a() {
        let index = index_of(vec![index_entry(
            "10-K/A",
            "320193",
            "0000320193-26-000106",
        )]);
        let mut state = test_state(Some(index));

        let expected_result = vec![filing_ref(
            "320193",
            "0000320193-26-000106",
            ParsedForm::new(Form::TenK, true),
            date(2026, 10, 30),
        )];

        let result = computed_filings(&mut state).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_forty_f_and_the_transition_reports_and_drop_eight_k_when_index_holds_them()
    {
        let index = index_of(vec![
            index_entry("10-KT", "320193", "0000320193-26-000107"),
            index_entry("8-K", "320193", "0000320193-26-000108"),
            index_entry("10-QT", "789019", "0000789019-26-000009"),
            index_entry("40-F", "1000275", "0001000275-26-000012"),
        ]);
        let mut state = test_state(Some(index));

        let expected_result = vec![
            filing_ref(
                "320193",
                "0000320193-26-000107",
                ParsedForm::new(Form::TenKt, false),
                date(2026, 10, 30),
            ),
            filing_ref(
                "789019",
                "0000789019-26-000009",
                ParsedForm::new(Form::TenQt, false),
                date(2026, 10, 30),
            ),
            filing_ref(
                "1000275",
                "0001000275-26-000012",
                ParsedForm::new(Form::FortyF, false),
                date(2026, 10, 30),
            ),
        ];

        let result = computed_filings(&mut state).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_output_no_filings_when_index_has_no_entries() {
        let index = index_of(Vec::new());
        let mut state = test_state(Some(index));

        let expected_result: Vec<FilingRef> = Vec::new();

        let result = computed_filings(&mut state).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_output_no_filings_when_day_has_no_filings() {
        let mut state = test_state(None);

        let expected_result: Vec<FilingRef> = Vec::new();

        let result = computed_filings(&mut state).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_daily_index_when_index_is_fixed_width_text() {
        let index = b"Form Type   Company Name\n---\n".to_vec();
        let mut state = test_state(Some(index));

        let expected_result = StateError::InvalidDailyIndex(InvalidDailyIndex::new(
            STATE_NAME,
            FormIndexError::InvalidJsonIndex {
                reason: "expected value at line 1 column 1".to_string(),
            },
        ));

        let result = state
            .compute_output_data_async()
            .await
            .expect_err("Given an index that is not JSON, the selection should always fail");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_daily_index_when_a_row_has_an_invalid_filed_date() {
        let mut entry = index_entry("10-K", "320193", "0000320193-26-000106");
        entry["dateFiled"] = serde_json::Value::from("2026103");
        let mut state = test_state(Some(index_of(vec![entry])));

        let expected_result = StateError::InvalidDailyIndex(InvalidDailyIndex::new(
            STATE_NAME,
            FormIndexError::InvalidJsonIndexEntry {
                entry_number: 1,
                reason: InvalidFormIndexLineReason::InvalidFiledDate {
                    filed_date: "2026103".to_string(),
                },
            },
        ));

        let result = state
            .compute_output_data_async()
            .await
            .expect_err("Given a row with a 7-digit date filed, the selection should always fail");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_leave_output_empty_when_index_is_not_json() {
        let mut state = test_state(Some(b"not json".to_vec()));

        let expected_result = None;

        let _ = state.compute_output_data_async().await;
        let result = state.output_data();

        assert_eq!(result, expected_result);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn should_produce_output_when_calling_sync_compute_inside_tokio_runtime() {
        let mut state = test_state(None);

        let expected_result = true;

        state.compute_output_data();
        let result = state.has_output_data_been_computed();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_produce_output_when_calling_sync_compute_outside_tokio_runtime() {
        let mut state = test_state(None);

        let expected_result = true;

        state.compute_output_data();
        let result = state.has_output_data_been_computed();

        assert_eq!(result, expected_result);
    }

    #[test]
    #[should_panic(expected = "compute_output_data failed")]
    fn should_panic_when_calling_sync_compute_with_index_that_is_not_json() {
        let mut state = test_state(Some(b"not json".to_vec()));

        state.compute_output_data();
    }

    const fn implements_value_traits<
        T: Sized + Send + Sync + Unpin + Clone + Debug + Hash + Eq + Ord,
    >() {
    }
    #[test]
    const fn should_implement_value_traits_for_select_filings() {
        implements_value_traits::<SelectFilings>();
    }
}
