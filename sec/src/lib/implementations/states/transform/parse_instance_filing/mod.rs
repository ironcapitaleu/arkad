//! # Parse Instance Filing State
//!
//! Provides the [`ParseInstanceFiling`] state, which parses the main instance of one filing into a
//! [`ParsedFiling`].
//!
//! The state decodes the stored bytes as UTF-8, calls the instance parser of `xbrl`, and copies
//! the counts of the parser into [`SourceCounts`]. It sets the industry of the company from the
//! input, since the instance has no industry code. It reads the labels of the members and of the totals and lines of
//! the filed sums of the stored label file `lab.xml` with the label parser of `xbrl`. If a filing has no label file, the state reads
//! the labels in the calculation file `cal.xml`. This file can be the schema of a filer that puts its linkbases there. If the label file is not UTF-8 or not XML, the filing keeps its facts, gets no label,
//! and gets a [`Finding::InvalidLabelFile`]. It reads the arcs of the stored calculation file
//! `cal.xml` with the calculation parser of `xbrl`. A filing without a calculation file, or with a
//! broken one, keeps its facts and gets no arc. A broken file gives a
//! [`Finding::InvalidCalculationFile`]. The state fails if the bytes of the instance are not
//! UTF-8, if the instance is not XML, or if a cover fact is missing or breaks a rule.
//!
//! ## Modules
//!
//! - [`constants`]: State metadata such as [`STATE_NAME`].
//!
//! ## See Also
//!
//! - [`crate::shared::filing_input::InstanceFilingInput`]: The input of this state.
//! - [`crate::shared::parsed_filing::ParsedFiling`]: The output of this state.
//! - [`crate::shared::filing_context::FilingContext`]: The context of this state.

use std::fmt;

use async_trait::async_trait;
use serde::Serialize;
use serde::ser::{SerializeStruct, Serializer};
use state_maschine::prelude::State as SMState;
use xbrl::adapter::edgar::calculations;
use xbrl::adapter::edgar::company_facts::SEC_FILING_SOURCE;
use xbrl::adapter::edgar::instance::{self, InstanceFiling};
use xbrl::adapter::edgar::labels::{self, FilingLabels};
use xbrl::core::filing::FilingId;
use xbrl::core::finding::Finding;
use xbrl::core::taxonomy::reference::CalculationArc;
use xbrl::error::parsing::ParseErrorKind;

use crate::error::State as StateError;
use crate::error::state_machine::state::failed_instance_parse::FailedInstanceParse;
use crate::error::state_machine::state::invalid_instance_text::InvalidInstanceText;
use crate::shared::filing_context::FilingContext;
use crate::shared::filing_input::InstanceFilingInput;
use crate::shared::parsed_filing::ParsedFiling;
use crate::shared::source_counts::SourceCounts;
use crate::traits::state_machine::state::State;

pub mod constants;

pub use constants::STATE_NAME;

/// Parses the main instance of one filing into a [`ParsedFiling`].
///
/// A successful output holds the facts, the filing, and the findings of the parser, the labels
/// of the members and of the totals and lines from the label file or the schema, the arcs of the calculation file, the industry of the input, and the fact elements
/// of the instance with the elements the parser dropped.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParseInstanceFiling {
    input: InstanceFilingInput,
    context: FilingContext,
    output: Option<ParsedFiling>,
}

impl ParseInstanceFiling {
    /// Creates a new [`ParseInstanceFiling`] state from its input and context, with no output
    /// computed yet.
    #[must_use]
    pub const fn new(input: InstanceFilingInput, context: FilingContext) -> Self {
        Self {
            input,
            context,
            output: None,
        }
    }

    /// Consumes the state and returns its input, optional output, and context.
    #[must_use]
    pub fn into_parts(self) -> (InstanceFilingInput, Option<ParsedFiling>, FilingContext) {
        (self.input, self.output, self.context)
    }
}

#[async_trait]
impl State for ParseInstanceFiling {
    /// Parses the instance and stores the [`ParsedFiling`] as output.
    ///
    /// # Errors
    ///
    /// Returns [`StateError::InvalidInstanceText`] if the bytes of the instance are not UTF-8, and
    /// [`StateError::FailedInstanceParse`] if the instance parser rejects the text.
    async fn compute_output_data_async(&mut self) -> Result<(), StateError> {
        let reference = &self.input.filing;
        let accession_number = reference.accession_number().value();
        let document = std::str::from_utf8(&self.input.document).map_err(|error| {
            InvalidInstanceText::new(STATE_NAME, accession_number, error.to_string())
        })?;
        let id = FilingId::new(SEC_FILING_SOURCE, accession_number).expect(
            "Given an accession number of digits and dashes, the creation of a filing ID should always succeed",
        );
        let sums = filed_sums(self.input.calculations.as_deref(), &id);
        let lines = sums.as_deref().unwrap_or_default();
        let labels = match &self.input.labels {
            Some(bytes) => filing_labels(bytes, &id, lines),
            None => Ok(schema_labels(
                self.input.calculations.as_deref(),
                &id,
                lines,
            )),
        };
        let input = InstanceFiling {
            document,
            id,
            filed: reference.filed_date(),
        };
        let parsed = instance::parse(&input, self.context.registry.registry())
            .map_err(|error| FailedInstanceParse::new(STATE_NAME, error))?;
        let counts = SourceCounts::new(parsed.rows_in, parsed.duplicate_rows, &parsed.findings);
        let mut findings = parsed.findings;
        let labels = labels.unwrap_or_else(|reason| {
            findings.push(Finding::InvalidLabelFile {
                filing: input.id.clone(),
                reason,
            });
            FilingLabels::default()
        });
        let filed_sums = sums.unwrap_or_else(|reason| {
            findings.push(Finding::InvalidCalculationFile {
                filing: input.id.clone(),
                reason,
            });
            Vec::new()
        });
        let mut filing = parsed.filing;
        filing.company.industry = self
            .input
            .industry
            .as_ref()
            .map(|industry| industry.code.clone());
        self.output = Some(ParsedFiling {
            facts: parsed.facts,
            filing,
            findings,
            member_labels: labels.members,
            filed_sums,
            line_labels: labels.lines,
            source: self.input.source.clone(),
            industry_source: self.input.industry.clone(),
            counts,
        });
        Ok(())
    }
}

/// Returns the labels in `bytes`, the label file or the schema of the filing `filing`. `sums` are the filed sums whose
/// totals and lines need a label.
///
/// # Errors
///
/// Returns the error of the UTF-8 decoder or of the XML parser if `bytes` are not UTF-8 or not XML.
fn filing_labels(
    bytes: &[u8],
    filing: &FilingId,
    sums: &[CalculationArc],
) -> Result<FilingLabels, String> {
    let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    labels::parse(text, filing, sums).map_err(|error| match error {
        ParseErrorKind::InvalidLabelXml { reason, .. } => reason,
        other => other.to_string(),
    })
}

/// Returns the labels in the calculation file `bytes` of the filing `filing`, because this file can be the schema of a
/// filer that puts its linkbases there. `sums` are the filed sums whose lines need a label.
///
/// If `bytes` are not UTF-8 or not XML, it returns none and no error, because [`filed_sums`] gives the error of this file.
fn schema_labels(bytes: Option<&[u8]>, filing: &FilingId, sums: &[CalculationArc]) -> FilingLabels {
    bytes
        .and_then(|bytes| filing_labels(bytes, filing, sums).ok())
        .unwrap_or_default()
}

/// Returns the arcs of the calculation file `bytes` of the filing `filing`, or none if the filing has
/// no calculation file.
///
/// # Errors
///
/// Returns the error of the UTF-8 decoder or of the XML parser if `bytes` are not UTF-8 or not XML,
/// or the rule that a link, a locator, or an arc breaks.
fn filed_sums(bytes: Option<&[u8]>, filing: &FilingId) -> Result<Vec<CalculationArc>, String> {
    let Some(bytes) = bytes else {
        return Ok(Vec::new());
    };
    let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    calculations::parse(text, filing).map_err(|error| match error {
        ParseErrorKind::InvalidCalculationFile { reason, .. } => reason,
        other => other.to_string(),
    })
}

impl SMState for ParseInstanceFiling {
    type InputData = InstanceFilingInput;
    type OutputData = ParsedFiling;
    type Context = FilingContext;

    fn state_name(&self) -> impl ToString {
        STATE_NAME
    }

    /// Blocking wrapper around [`compute_output_data_async`](crate::traits::state_machine::state::State::compute_output_data_async).
    ///
    /// # Panics
    ///
    /// - Panics if the async computation returns an error.
    /// - Panics if called inside a `current_thread` runtime, since `block_in_place` needs a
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

impl fmt::Display for ParseInstanceFiling {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "`{STATE_NAME}` State Summary\n\
             ---------------------------\n\
             Input Data:\n\tFiling: {}\n\
             Output Data:\n\t{}",
            self.input.filing.accession_number().value(),
            self.output.as_ref().map_or_else(
                || "None".to_owned(),
                |output| format!("Facts: {}", output.facts.len())
            )
        )
    }
}

/// Writes the accession number, the number of facts, and the number of findings of the output. It
/// writes no fact.
impl Serialize for ParseInstanceFiling {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("ParseInstanceFiling", 3)?;
        state.serialize_field(
            "accession_number",
            self.input.filing.accession_number().value(),
        )?;
        state.serialize_field(
            "facts_count",
            &self.output.as_ref().map(|output| output.facts.len()),
        )?;
        state.serialize_field(
            "findings_count",
            &self.output.as_ref().map(|output| output.findings.len()),
        )?;
        state.end()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use bigdecimal::BigDecimal;
    use jiff::Timestamp;
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use xbrl::core::concept::{ConceptName, NamespaceFamily};
    use xbrl::core::filing::IndustryCode;
    use xbrl::core::line_labels::LineLabels;
    use xbrl::core::member_label::{LabelRole, MemberLabel};
    use xbrl::tests::fixtures::data::instance::INSTANCE_DOCUMENT;

    use super::*;
    use crate::shared::accession_number::AccessionNumber;
    use crate::shared::cik::Cik;
    use crate::shared::filing_input::StoredIndustry;
    use crate::shared::filing_ref::FilingRef;
    use crate::shared::form::{Form, ParsedForm};
    use crate::shared::source_counts::DropReason;
    use crate::tests::fixtures::sample_filing_context::fixture_context;
    use crate::tests::fixtures::sample_source_document::{instance_source, submissions_input};

    fn stored_industry() -> StoredIndustry {
        StoredIndustry {
            code: IndustryCode::new(IndustryCode::SIC_SCHEME, "4513")
                .expect("Given a hardcoded scheme and code, the creation should always succeed"),
            source: submissions_input(),
            retrieved_at: Timestamp::UNIX_EPOCH,
        }
    }

    fn state_of(document: &[u8]) -> ParseInstanceFiling {
        let input = InstanceFilingInput {
            filing: FilingRef::new(
                Cik::new("1048911")
                    .expect("Given a hardcoded valid CIK, parsing should always succeed"),
                AccessionNumber::new("0001628280-26-068246").expect(
                    "Given a hardcoded accession number of the right shape, creation should always succeed",
                ),
                ParsedForm::new(Form::TenQ, false),
                date(2026, 10, 29),
            ),
            document: document.to_vec(),
            source: instance_source(),
            labels: None,
            calculations: None,
            industry: Some(stored_industry()),
        };
        ParseInstanceFiling::new(input, fixture_context())
    }

    async fn output_of(document: &[u8]) -> ParsedFiling {
        let mut state = state_of(document);
        state
            .compute_output_data_async()
            .await
            .expect("Given the instance of a real filing, the parse should always succeed");
        state
            .into_parts()
            .1
            .expect("Given a computed state, the output should always be present")
    }

    #[test]
    fn should_return_state_name_when_created() {
        let state = state_of(INSTANCE_DOCUMENT.as_bytes());

        let expected_result = "Parse Instance Filing";

        let result = state.state_name().to_string();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_rows_in_and_dropped_rows_when_parsing_the_fixture_instance() {
        let document = INSTANCE_DOCUMENT.as_bytes();

        let expected_result = (678, BTreeMap::from([(DropReason::DuplicateRow, 65)]));

        let counts = output_of(document).await.counts;
        let result = (counts.rows_in(), counts.dropped().clone());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_facts_of_the_parser_when_parsing_the_fixture_instance() {
        let document = INSTANCE_DOCUMENT.as_bytes();

        let expected_result = 613;

        let result = output_of(document).await.facts.len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_set_the_industry_of_the_stored_submissions_when_parsing_the_fixture_instance() {
        let document = INSTANCE_DOCUMENT.as_bytes();

        let expected_result = (
            Some(stored_industry().code),
            Some(stored_industry()),
            instance_source(),
        );

        let output = output_of(document).await;
        let result = (
            output.filing.company.industry,
            output.industry_source,
            output.source,
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_instance_text_when_the_bytes_are_not_utf8() {
        let mut state = state_of(b"<xbrl>\xff</xbrl>");

        let expected_result = Err(StateError::InvalidInstanceText(InvalidInstanceText::new(
            "Parse Instance Filing",
            "0001628280-26-068246",
            "invalid utf-8 sequence of 1 bytes from index 6",
        )));

        let result = state.compute_output_data_async().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_instance_parse_when_the_text_is_not_xml() {
        let mut state = state_of(b"<xbrl>");

        let expected_result = Err(StateError::FailedInstanceParse(FailedInstanceParse::new(
            "Parse Instance Filing",
            ParseErrorKind::InvalidXml {
                filing: FilingId::new("sec", "0001628280-26-068246").expect(
                    "Given a hardcoded source and accession number, the creation should always succeed",
                ),
                reason: "the root node was opened but never closed".to_owned(),
            },
        )));

        let result = state.compute_output_data_async().await;

        assert_eq!(result, expected_result);
    }

    /// A label file that gives the member `TruckloadSegmentMember` a label and a terse label.
    const LABEL_FILE: &str = r#"<link:linkbase xmlns:link="http://www.xbrl.org/2003/linkbase" xmlns:xlink="http://www.w3.org/1999/xlink">
<link:labelLink xlink:type="extended">
<link:loc xlink:type="locator" xlink:href="wern-20260930.xsd#wern_TruckloadSegmentMember" xlink:label="loc_truckload"/>
<link:labelArc xlink:type="arc" xlink:from="loc_truckload" xlink:to="lab_truckload"/>
<link:label xlink:type="resource" xlink:label="lab_truckload" xlink:role="http://www.xbrl.org/2003/role/label" xml:lang="en-US">Truckload Transportation Services [Member]</link:label>
<link:label xlink:type="resource" xlink:label="lab_truckload" xlink:role="http://www.xbrl.org/2003/role/terseLabel" xml:lang="en-US">Truckload Transportation Services</link:label>
</link:labelLink>
</link:linkbase>"#;

    #[tokio::test]
    async fn should_give_no_member_label_when_the_input_holds_no_linkbase() {
        let document = INSTANCE_DOCUMENT.as_bytes();

        let expected_result: Vec<MemberLabel> = Vec::new();

        let result = output_of(document).await.member_labels;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_the_member_labels_of_the_label_file_when_the_input_holds_one() {
        let mut state = state_of(INSTANCE_DOCUMENT.as_bytes());
        state.input.labels = Some(LABEL_FILE.as_bytes().to_vec());

        let expected_result = vec![
            MemberLabel {
                member: "TruckloadSegment".to_owned(),
                role: LabelRole::Label,
                text: "Truckload Transportation Services [Member]".to_owned(),
            },
            MemberLabel {
                member: "TruckloadSegment".to_owned(),
                role: LabelRole::TerseLabel,
                text: "Truckload Transportation Services".to_owned(),
            },
        ];

        state
            .compute_output_data_async()
            .await
            .expect("Given a real instance and a valid label file, the parse should succeed");
        let result = state
            .into_parts()
            .1
            .map(|parsed| parsed.member_labels)
            .unwrap_or_default();

        assert_eq!(result, expected_result);
    }

    /// Returns the facts count, the member labels, and the label file findings of the output of
    /// `state`.
    fn label_outcome(state: ParseInstanceFiling) -> (usize, Vec<MemberLabel>, Vec<Finding>) {
        let output = state
            .into_parts()
            .1
            .expect("Given a computed state, the output should always be present");
        let findings = output
            .findings
            .into_iter()
            .filter(|finding| matches!(finding, Finding::InvalidLabelFile { .. }))
            .collect();
        (output.facts.len(), output.member_labels, findings)
    }

    fn fixture_filing_id() -> FilingId {
        FilingId::new("sec", "0001628280-26-068246").expect(
            "Given a hardcoded source and accession number, the creation should always succeed",
        )
    }

    #[tokio::test]
    async fn should_keep_the_facts_and_give_a_finding_when_the_label_file_is_not_utf_8() {
        let mut state = state_of(INSTANCE_DOCUMENT.as_bytes());
        state.input.labels = Some(b"<link\xff>".to_vec());

        let expected_result = (
            613,
            Vec::new(),
            vec![Finding::InvalidLabelFile {
                filing: fixture_filing_id(),
                reason: "invalid utf-8 sequence of 1 bytes from index 5".to_owned(),
            }],
        );

        state
            .compute_output_data_async()
            .await
            .expect("Given a real instance, the label file should never fail the parse");
        let result = label_outcome(state);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_facts_and_give_a_finding_when_the_label_file_is_not_xml() {
        let mut state = state_of(INSTANCE_DOCUMENT.as_bytes());
        state.input.labels = Some(b"<link:linkbase>".to_vec());

        let expected_result = (
            613,
            Vec::new(),
            vec![Finding::InvalidLabelFile {
                filing: fixture_filing_id(),
                reason: "an unknown namespace prefix 'link' at 1:2".to_owned(),
            }],
        );

        state
            .compute_output_data_async()
            .await
            .expect("Given a real instance, the label file should never fail the parse");
        let result = label_outcome(state);

        assert_eq!(result, expected_result);
    }

    /// A schema that holds a calculation link and a label link, as the SEC serves it for a filer without linkbase files.
    const SCHEMA_WITH_LINKBASES: &str = r#"<xsd:schema xmlns:xsd="http://www.w3.org/2001/XMLSchema" xmlns:link="http://www.xbrl.org/2003/linkbase" xmlns:xlink="http://www.w3.org/1999/xlink">
<xsd:annotation><xsd:appinfo><link:linkbase>
<link:calculationLink xlink:type="extended" xlink:role="http://www.cousins.com/role/CashFlows">
<link:loc xlink:type="locator" xlink:href="https://xbrl.fasb.org/us-gaap/2026/elts/us-gaap-2026.xsd#us-gaap_NetCashProvidedByUsedInInvestingActivities" xlink:label="total"/>
<link:loc xlink:type="locator" xlink:href="https://xbrl.fasb.org/us-gaap/2026/elts/us-gaap-2026.xsd#us-gaap_PaymentsToAcquireProductiveAssets" xlink:label="line"/>
<link:calculationArc xlink:type="arc" xlink:from="total" xlink:to="line" order="1" weight="-1.0"/>
</link:calculationLink>
<link:labelLink xlink:type="extended">
<link:loc xlink:type="locator" xlink:href="https://xbrl.fasb.org/us-gaap/2026/elts/us-gaap-2026.xsd#us-gaap_PaymentsToAcquireProductiveAssets" xlink:label="line"/>
<link:labelArc xlink:type="arc" xlink:from="line" xlink:to="text"/>
<link:label xlink:type="resource" xlink:label="text" xlink:role="http://www.xbrl.org/2009/role/negatedTerseLabel" xml:lang="en-US">Capital expenditures</link:label>
<link:loc xlink:type="locator" xlink:href="cuz-20260930.xsd#cuz_AtlantaMember" xlink:label="member"/>
<link:labelArc xlink:type="arc" xlink:from="member" xlink:to="member_text"/>
<link:label xlink:type="resource" xlink:label="member_text" xlink:role="http://www.xbrl.org/2003/role/terseLabel" xml:lang="en-US">Atlanta</link:label>
</link:labelLink>
</link:linkbase></xsd:appinfo></xsd:annotation>
</xsd:schema>"#;

    /// Returns the line labels and the member labels of the output of `state`.
    fn labels_of(state: ParseInstanceFiling) -> (LineLabels, Vec<MemberLabel>) {
        state
            .into_parts()
            .1
            .map(|parsed| (parsed.line_labels, parsed.member_labels))
            .unwrap_or_default()
    }

    #[tokio::test]
    async fn should_give_the_labels_of_the_schema_when_the_filing_has_no_label_file() {
        let mut state = state_of(INSTANCE_DOCUMENT.as_bytes());
        state.input.calculations = Some(SCHEMA_WITH_LINKBASES.as_bytes().to_vec());

        let line = NamespaceFamily::new("us-gaap")
            .and_then(|family| ConceptName::new(family, "PaymentsToAcquireProductiveAssets"))
            .expect("Given a hardcoded family and name, the creation should always succeed");

        let expected_result = (
            LineLabels::from_iter([(line, "Capital expenditures".to_owned())]),
            vec![MemberLabel {
                member: "Atlanta".to_owned(),
                role: LabelRole::TerseLabel,
                text: "Atlanta".to_owned(),
            }],
        );

        state
            .compute_output_data_async()
            .await
            .expect("Given a real instance, the linkbases should never fail the parse");
        let result = labels_of(state);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_only_the_labels_of_the_label_file_when_the_schema_also_holds_labels() {
        let mut state = state_of(INSTANCE_DOCUMENT.as_bytes());
        state.input.labels = Some(LABEL_FILE.as_bytes().to_vec());
        state.input.calculations = Some(SCHEMA_WITH_LINKBASES.as_bytes().to_vec());

        let expected_result = (
            LineLabels::default(),
            vec![
                MemberLabel {
                    member: "TruckloadSegment".to_owned(),
                    role: LabelRole::Label,
                    text: "Truckload Transportation Services [Member]".to_owned(),
                },
                MemberLabel {
                    member: "TruckloadSegment".to_owned(),
                    role: LabelRole::TerseLabel,
                    text: "Truckload Transportation Services".to_owned(),
                },
            ],
        );

        state
            .compute_output_data_async()
            .await
            .expect("Given a real instance, the linkbases should never fail the parse");
        let result = labels_of(state);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_member_labels_when_a_sum_of_the_schema_breaks_a_rule() {
        let schema = SCHEMA_WITH_LINKBASES.replace(r#" weight="-1.0""#, "");
        let mut state = state_of(INSTANCE_DOCUMENT.as_bytes());
        state.input.calculations = Some(schema.into_bytes());

        let expected_result = (
            LineLabels::default(),
            vec![MemberLabel {
                member: "Atlanta".to_owned(),
                role: LabelRole::TerseLabel,
                text: "Atlanta".to_owned(),
            }],
        );

        state
            .compute_output_data_async()
            .await
            .expect("Given a real instance, the linkbases should never fail the parse");
        let result = labels_of(state);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_no_label_file_finding_when_the_only_linkbase_is_not_xml() {
        let mut state = state_of(INSTANCE_DOCUMENT.as_bytes());
        state.input.calculations = Some(b"<link:linkbase>".to_vec());

        let expected_result = (613, Vec::new(), Vec::new());

        state
            .compute_output_data_async()
            .await
            .expect("Given a real instance, the linkbases should never fail the parse");
        let result = label_outcome(state);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_the_label_of_a_line_when_the_store_holds_both_linkbases() {
        let calculations = br#"<link:linkbase xmlns:link="http://www.xbrl.org/2003/linkbase" xmlns:xlink="http://www.w3.org/1999/xlink">
<link:calculationLink xlink:type="extended" xlink:role="http://www.fedex.com/role/CashFlows">
<link:loc xlink:type="locator" xlink:href="https://xbrl.fasb.org/us-gaap/2026/elts/us-gaap-2026.xsd#us-gaap_NetCashProvidedByUsedInInvestingActivities" xlink:label="total"/>
<link:loc xlink:type="locator" xlink:href="https://xbrl.fasb.org/us-gaap/2026/elts/us-gaap-2026.xsd#us-gaap_PaymentsToAcquireProductiveAssets" xlink:label="line"/>
<link:calculationArc xlink:type="arc" xlink:from="total" xlink:to="line" order="1" weight="-1.0"/>
</link:calculationLink>
</link:linkbase>"#;
        let labels = br#"<link:linkbase xmlns:link="http://www.xbrl.org/2003/linkbase" xmlns:xlink="http://www.w3.org/1999/xlink">
<link:labelLink xlink:type="extended">
<link:loc xlink:type="locator" xlink:href="https://xbrl.fasb.org/us-gaap/2026/elts/us-gaap-2026.xsd#us-gaap_PaymentsToAcquireProductiveAssets" xlink:label="line"/>
<link:labelArc xlink:type="arc" xlink:from="line" xlink:to="text"/>
<link:label xlink:type="resource" xlink:label="text" xlink:role="http://www.xbrl.org/2003/role/label" xml:lang="en-US">Asset acquisitions</link:label>
</link:labelLink>
</link:linkbase>"#;
        let mut state = state_of(INSTANCE_DOCUMENT.as_bytes());
        state.input.calculations = Some(calculations.to_vec());
        state.input.labels = Some(labels.to_vec());
        let line = NamespaceFamily::new("us-gaap")
            .and_then(|family| ConceptName::new(family, "PaymentsToAcquireProductiveAssets"))
            .expect("Given a hardcoded family and name, the creation should always succeed");

        let expected_result = LineLabels::from_iter([(line, "Asset acquisitions".to_owned())]);

        state
            .compute_output_data_async()
            .await
            .expect("Given a real instance and valid linkbases, the parse should succeed");
        let result = state
            .into_parts()
            .1
            .map(|parsed| parsed.line_labels)
            .unwrap_or_default();

        assert_eq!(result, expected_result);
    }

    /// Returns the facts count, the arcs, and the calculation file findings of the output of
    /// `state`.
    fn calculation_outcome(
        state: ParseInstanceFiling,
    ) -> (usize, Vec<CalculationArc>, Vec<Finding>) {
        let output = state
            .into_parts()
            .1
            .expect("Given a computed state, the output should always be present");
        let findings = output
            .findings
            .into_iter()
            .filter(|finding| matches!(finding, Finding::InvalidCalculationFile { .. }))
            .collect();
        (output.facts.len(), output.filed_sums, findings)
    }

    #[tokio::test]
    async fn should_give_the_arcs_when_the_store_holds_the_calculation_file() {
        let calculations = br#"<link:linkbase xmlns:link="http://www.xbrl.org/2003/linkbase" xmlns:xlink="http://www.w3.org/1999/xlink">
<link:calculationLink xlink:type="extended" xlink:role="http://www.fedex.com/role/CashFlows">
<link:loc xlink:type="locator" xlink:href="https://xbrl.fasb.org/us-gaap/2026/elts/us-gaap-2026.xsd#us-gaap_NetCashProvidedByUsedInInvestingActivities" xlink:label="total"/>
<link:loc xlink:type="locator" xlink:href="https://xbrl.fasb.org/us-gaap/2026/elts/us-gaap-2026.xsd#us-gaap_PaymentsToAcquirePropertyPlantAndEquipment" xlink:label="line"/>
<link:calculationArc xlink:type="arc" xlink:from="total" xlink:to="line" order="1" weight="-1.0"/>
</link:calculationLink>
</link:linkbase>"#;
        let mut state = state_of(INSTANCE_DOCUMENT.as_bytes());
        state.input.calculations = Some(calculations.to_vec());
        let us_gaap = |name| {
            NamespaceFamily::new("us-gaap")
                .and_then(|family| ConceptName::new(family, name))
                .expect("Given a hardcoded family and name, the creation should always succeed")
        };

        let expected_result = (
            613,
            vec![CalculationArc {
                role: "http://www.fedex.com/role/CashFlows".to_owned(),
                parent: us_gaap("NetCashProvidedByUsedInInvestingActivities"),
                child: us_gaap("PaymentsToAcquirePropertyPlantAndEquipment"),
                weight: BigDecimal::from(-1),
            }],
            Vec::new(),
        );

        state
            .compute_output_data_async()
            .await
            .expect("Given a real instance, the calculation file should never fail the parse");
        let result = calculation_outcome(state);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_facts_and_give_a_finding_when_the_calculation_file_is_not_utf_8() {
        let mut state = state_of(INSTANCE_DOCUMENT.as_bytes());
        state.input.calculations = Some(b"<link\xff>".to_vec());

        let expected_result = (
            613,
            Vec::new(),
            vec![Finding::InvalidCalculationFile {
                filing: fixture_filing_id(),
                reason: "invalid utf-8 sequence of 1 bytes from index 5".to_owned(),
            }],
        );

        state
            .compute_output_data_async()
            .await
            .expect("Given a real instance, the calculation file should never fail the parse");
        let result = calculation_outcome(state);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_facts_and_give_a_finding_when_the_calculation_file_is_not_xml() {
        let mut state = state_of(INSTANCE_DOCUMENT.as_bytes());
        state.input.calculations = Some(b"<link:linkbase>".to_vec());

        let expected_result = (
            613,
            Vec::new(),
            vec![Finding::InvalidCalculationFile {
                filing: fixture_filing_id(),
                reason: "an unknown namespace prefix 'link' at 1:2".to_owned(),
            }],
        );

        state
            .compute_output_data_async()
            .await
            .expect("Given a real instance, the calculation file should never fail the parse");
        let result = calculation_outcome(state);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_facts_and_give_a_finding_when_an_arc_has_no_weight() {
        let calculations = br#"<link:calculationLink xmlns:link="http://www.xbrl.org/2003/linkbase" xmlns:xlink="http://www.w3.org/1999/xlink" xlink:role="http://www.fedex.com/role/CashFlows"><link:calculationArc xlink:from="total" xlink:to="line"/></link:calculationLink>"#;
        let mut state = state_of(INSTANCE_DOCUMENT.as_bytes());
        state.input.calculations = Some(calculations.to_vec());

        let expected_result = (
            613,
            Vec::new(),
            vec![Finding::InvalidCalculationFile {
                filing: fixture_filing_id(),
                reason: "an arc has no weight".to_owned(),
            }],
        );

        state
            .compute_output_data_async()
            .await
            .expect("Given a real instance, the calculation file should never fail the parse");
        let result = calculation_outcome(state);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_leave_the_industry_empty_when_the_store_holds_no_submissions_file() {
        let mut state = state_of(INSTANCE_DOCUMENT.as_bytes());
        state.input.industry = None;
        state
            .compute_output_data_async()
            .await
            .expect("Given the instance of a real filing, the parse should always succeed");

        let expected_result = (None, None);

        let output = state
            .into_parts()
            .1
            .expect("Given a computed state, the output should always be present");
        let result = (output.filing.company.industry, output.industry_source);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_serialize_counts_instead_of_facts_when_computed() {
        let mut state = state_of(INSTANCE_DOCUMENT.as_bytes());
        state
            .compute_output_data_async()
            .await
            .expect("Given the instance of a real filing, the parse should always succeed");

        let expected_result = serde_json::json!({
            "accession_number": "0001628280-26-068246",
            "facts_count": 613,
            "findings_count": 0,
        });

        let result = serde_json::to_value(&state).expect(
            "Given a state of strings and numbers, the serialization should always succeed",
        );

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_parse_instance_filing() {
        implements_auto_traits::<ParseInstanceFiling>();
    }

    const fn implements_state<T: State + Serialize>() {}
    #[test]
    const fn should_implement_state_and_serialize_for_parse_instance_filing() {
        implements_state::<ParseInstanceFiling>();
    }
}
