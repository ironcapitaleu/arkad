//! # Standardize Series State
//!
//! Provides the [`StandardizeSeries`] state, which runs `standardize_series` on each entity of one
//! series task.
//!
//! ## Modules
//!
//! - [`constants`]: State metadata such as [`STATE_NAME`].

use std::fmt;
use std::hash::Hash;
use std::num::NonZeroUsize;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use async_trait::async_trait;
use serde::Serialize;
use serde::ser::{SerializeStruct, Serializer};
use state_maschine::prelude::State as SMState;
use tokio::runtime::{Handle, RuntimeFlavor};
use xbrl::core::elements::CanonicalElementKind;
use xbrl::core::product_level::product_total_findings;
use xbrl::core::series::{SeriesOutcome, standardize_series};
use xbrl::core::taxonomy::registry::Registry;

use crate::error::State as StateError;
use crate::shared::series_inputs::{EntityInputs, SeriesInputs};
use crate::shared::series_task::SeriesTaskContext;
use crate::shared::standardized_series::{StandardizedEntity, StandardizedSeries};
use crate::traits::state_machine::state::State;

pub mod constants;

pub use constants::STATE_NAME;

/// Runs `standardize_series` on each entity of one series task, on the worker threads of the
/// context, one entity at a time.
///
/// It adds a `ProductTotal` finding for each product value that `product_total_findings` marks as
/// a total, with the registry of the context.
///
/// The `Conflict` rows of an entity pass through as rows. `standardize_series` gets no conflict,
/// because it appends its conflicts to its findings unchanged, and the series step writes the rows
/// again with `step = series`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StandardizeSeries<D> {
    input: SeriesInputs,
    context: SeriesTaskContext<D>,
    output: Option<StandardizedSeries>,
}

impl<D> StandardizeSeries<D> {
    /// Creates a new [`StandardizeSeries`] state, with no output computed yet.
    #[must_use]
    pub const fn new(input: SeriesInputs, context: SeriesTaskContext<D>) -> Self {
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
        SeriesInputs,
        Option<StandardizedSeries>,
        SeriesTaskContext<D>,
    ) {
        (self.input, self.output, self.context)
    }
}

/// Returns the outcome of each entity, in the order of `entities`. Runs on at most `workers`
/// threads, and each thread takes the next entity when it ends one. Each thread writes the
/// outcome of entity `i` into slot `i`, so the order does not depend on the threads.
///
/// # Panics
///
/// Panics if a worker thread panics.
fn standardize_entities(
    entities: &[EntityInputs],
    workers: NonZeroUsize,
    required: &[CanonicalElementKind],
    registry: &Registry<'_>,
) -> Vec<SeriesOutcome> {
    let next = AtomicUsize::new(0);
    let slots: Vec<OnceLock<SeriesOutcome>> = entities.iter().map(|_| OnceLock::new()).collect();
    thread::scope(|scope| {
        for _ in 0..workers.get().min(entities.len()) {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let (Some(inputs), Some(slot)) = (entities.get(index), slots.get(index)) else {
                        return;
                    };
                    let mut outcome = standardize_series(
                        &inputs.candidates,
                        &inputs.filings,
                        &inputs.templates,
                        Vec::new(),
                        required,
                        registry,
                    );
                    outcome
                        .findings
                        .extend(product_total_findings(&inputs.candidates, registry));
                    // Each index comes from the counter once, so the slot is empty.
                    let _ = slot.set(outcome);
                }
            });
        }
    });
    slots
        .into_iter()
        .map(|slot| {
            slot.into_inner().expect(
                "Given scoped threads that ended without a panic, each slot should hold an outcome",
            )
        })
        .collect()
}

#[async_trait]
impl<D> State for StandardizeSeries<D>
where
    D: fmt::Debug + Clone + Ord + Hash + Send + Sync + Unpin + 'static,
{
    /// Runs `standardize_series` on each entity, and stores the [`StandardizedSeries`] as output.
    ///
    /// The worker threads borrow the candidates, filings, and templates of the input, so the state copies
    /// only the `Conflict` rows, the current rows, and the `inputs` into the output.
    ///
    /// # Errors
    ///
    /// Never returns an error, since `standardize_series` returns none.
    ///
    /// # Panics
    ///
    /// Panics if a worker thread panics.
    async fn compute_output_data_async(&mut self) -> Result<(), StateError> {
        let standardize = || {
            standardize_entities(
                &self.input.entities,
                self.context.workers,
                &self.context.required,
                self.context.registry.registry(),
            )
        };
        // `block_in_place` frees the worker of a multi-thread runtime for other tasks. A
        // current-thread runtime has no other worker, so the state runs inline there.
        let outcomes = match Handle::try_current().map(|handle| handle.runtime_flavor()) {
            Ok(RuntimeFlavor::MultiThread) => tokio::task::block_in_place(standardize),
            _ => standardize(),
        };
        let entities = self
            .input
            .entities
            .iter()
            .zip(outcomes)
            .map(|(inputs, outcome)| StandardizedEntity {
                entity: inputs.entity.clone(),
                outcome,
                conflicts: inputs.conflicts.clone(),
                current_facts: inputs.current_facts.clone(),
                current_findings: inputs.current_findings.clone(),
            })
            .collect();
        self.output = Some(StandardizedSeries {
            task: self.input.task.clone(),
            entities,
            inputs: self.input.inputs.clone(),
        });
        Ok(())
    }
}

impl<D> SMState for StandardizeSeries<D>
where
    D: fmt::Debug + Clone + Ord + Hash + Send + Sync + Unpin + 'static,
{
    type InputData = SeriesInputs;
    type OutputData = StandardizedSeries;
    type Context = SeriesTaskContext<D>;

    fn state_name(&self) -> impl ToString {
        STATE_NAME
    }

    /// Blocking wrapper around [`compute_output_data_async`](crate::traits::state_machine::state::State::compute_output_data_async).
    ///
    /// # Panics
    ///
    /// - Panics if the async computation returns an error.
    /// - Panics if a worker thread panics.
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

impl<D> fmt::Display for StandardizeSeries<D> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "`{STATE_NAME}` State Summary\n\
             ---------------------------\n\
             Input Data:\n\tEntities: {}\n\
             Output Data:\n\t{}",
            self.input.entities.len(),
            self.output.as_ref().map_or_else(
                || "None".to_owned(),
                |output| format!(
                    "Facts: {}",
                    output
                        .entities
                        .iter()
                        .map(|entity| entity.outcome.series.facts.len())
                        .sum::<usize>()
                )
            )
        )
    }
}

/// Writes the number of entities and the number of standardized facts. It writes no fact.
impl<D> Serialize for StandardizeSeries<D> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("StandardizeSeries", 2)?;
        state.serialize_field("entities_count", &self.input.entities.len())?;
        state.serialize_field(
            "facts_count",
            &self.output.as_ref().map(|output| {
                output
                    .entities
                    .iter()
                    .map(|entity| entity.outcome.series.facts.len())
                    .sum::<usize>()
            }),
        )?;
        state.end()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::Timestamp;
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use storage::shared::Sha256Digest;
    use xbrl::core::candidate::Candidate;
    use xbrl::core::elements::statement::income_statement::IncomeStatementConcept;
    use xbrl::core::fact::Dimensions;
    use xbrl::core::filing::{EntityId, Filing};
    use xbrl::core::finding::Finding;
    use xbrl::core::scope::Scope;
    use xbrl::core::template::Template;
    use xbrl::tests::fixtures::data::notes::notes_fixture_rows;
    use xbrl::tests::fixtures::sample_fact::builders::{apple, candidate, filing, source};
    use xbrl::tests::fixtures::sample_template::assignment;
    use xbrl::us_gaap::UsGaap;

    use super::*;
    use crate::datasets::implementations::UnitInput;
    use crate::datasets::implementations::run_columns::sample_run_columns;
    use crate::datasets::series_plan::SeriesMode;
    use crate::datasets::{FactChange, FindingKind, FindingRow, FindingStep, StandardizedFactRow};
    use crate::implementations::states::transform::parse_notes_filing::ParseNotesFiling;
    use crate::implementations::states::transform::standardize_filing::StandardizeFiling;
    use crate::jobs::series::{PlannedEntity, SeriesPlan};
    use crate::shared::filing_context::RegistryHandle;
    use crate::shared::filing_input::NotesFilingInput;
    use crate::shared::plan_id::PlanId;
    use crate::shared::row_digest::{ByteForm, DigestRow};
    use crate::shared::series_task::SeriesTask;
    use crate::tests::fixtures::sample_filing_context::us_gaap_context;
    use crate::tests::fixtures::sample_source_document::notes_source;

    fn microsoft() -> EntityId {
        EntityId::new("cik", "0000789019")
            .expect("Given a hardcoded scheme and ID, the creation should always succeed")
    }

    /// Returns the inputs of `entity` with one candidate of revenue and its filing.
    fn inputs_of(entity: EntityId) -> EntityInputs {
        let source = source("0000320193-24-000123", date(2024, 11, 1));
        EntityInputs {
            candidates: vec![Candidate {
                entity: entity.clone(),
                ..candidate(&source, "1")
            }],
            filings: vec![Filing {
                id: source.filing,
                entity: entity.clone(),
                ..filing("10-K", date(2024, 9, 28), "0928")
            }],
            templates: Vec::new(),
            entity,
            conflicts: Vec::new(),
            current_facts: Vec::new(),
            current_findings: Vec::new(),
        }
    }

    fn task(entities: &[&EntityId]) -> SeriesTask {
        let computed_at: Timestamp = "2026-11-29T11:02:08.713Z"
            .parse()
            .expect("Given a valid hardcoded time, the parse should always succeed");
        let plan = SeriesPlan {
            plan_id: PlanId::at(computed_at),
            computed_at,
            mode: SeriesMode::Base,
            run_tasks: 1,
            unit_keys: vec!["base-t0".to_owned()],
            transform_version: 1,
            inputs: Vec::new(),
            entities: entities
                .iter()
                .map(|entity| PlannedEntity::from(*entity))
                .collect(),
        };
        SeriesTask::new(plan, 0)
            .expect("Given task 0 of a plan of one task, the task should always build")
    }

    async fn standardized(entities: Vec<EntityInputs>, workers: usize) -> Vec<StandardizedEntity> {
        standardized_with(entities, workers, Vec::new()).await
    }

    async fn standardized_with(
        entities: Vec<EntityInputs>,
        workers: usize,
        required: Vec<CanonicalElementKind>,
    ) -> Vec<StandardizedEntity> {
        standardized_series(entities, workers, required, Vec::new())
            .await
            .entities
    }

    async fn standardized_series(
        entities: Vec<EntityInputs>,
        workers: usize,
        required: Vec<CanonicalElementKind>,
        inputs: Vec<UnitInput>,
    ) -> StandardizedSeries {
        let task = task(
            &entities
                .iter()
                .map(|inputs| &inputs.entity)
                .collect::<Vec<_>>(),
        );
        let context = SeriesTaskContext {
            data: (),
            run: sample_run_columns(),
            attempt: 0,
            workers: NonZeroUsize::new(workers).expect("Given a worker count above 0, it is valid"),
            required,
            registry: RegistryHandle::us_gaap(),
        };
        let input = SeriesInputs {
            task,
            entities,
            inputs,
        };
        let mut state = StandardizeSeries::new(input, context);
        state
            .compute_output_data_async()
            .await
            .expect("Given the inputs of entities, the state should always succeed");
        state
            .into_parts()
            .1
            .expect("Given a computed state, the output should always be present")
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn should_keep_the_order_of_the_entities_when_two_workers_run() {
        let entities = vec![inputs_of(apple()), inputs_of(microsoft())];

        let expected_result = vec![(apple(), vec![apple()]), (microsoft(), vec![microsoft()])];

        let result: Vec<(EntityId, Vec<EntityId>)> = standardized(entities, 2)
            .await
            .into_iter()
            .map(|entity| {
                let fact_entities = entity
                    .outcome
                    .series
                    .facts
                    .into_iter()
                    .map(|fact| fact.entity)
                    .collect();
                (entity.entity, fact_entities)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_standardize_the_entities_when_the_runtime_has_one_thread() {
        let entities = vec![inputs_of(apple())];

        let expected_result = vec![1];

        let result: Vec<usize> = standardized(entities, 1)
            .await
            .into_iter()
            .map(|entity| entity.outcome.series.facts.len())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn should_pass_the_inputs_of_the_task_through_unchanged() {
        let input = UnitInput {
            key: "candidates/source=notes/unit_key=2024q1/part-0.parquet".to_owned(),
            sha256: Sha256Digest::of("part"),
            requested_url: None,
            produced_at: None,
        };

        let expected_result = vec![UnitInput {
            key: "candidates/source=notes/unit_key=2024q1/part-0.parquet".to_owned(),
            sha256: Sha256Digest::of("part"),
            requested_url: None,
            produced_at: None,
        }];

        let result = standardized_series(vec![inputs_of(apple())], 1, Vec::new(), vec![input])
            .await
            .inputs;

        assert_eq!(result, expected_result);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn should_pass_the_conflict_rows_through_unchanged() {
        let conflict = FindingRow {
            kind: FindingKind::Conflict,
            entity: apple(),
            concepts: vec!["Revenues".to_owned()],
            periods: Vec::new(),
            unit: None,
            dimensions: Dimensions::default(),
            subject: None,
            reason: None,
            filing: None,
            confirmed_by: None,
            confidence: None,
            step: FindingStep::Filing,
            run: sample_run_columns(),
        };
        let entities = vec![EntityInputs {
            conflicts: vec![conflict.clone()],
            ..inputs_of(apple())
        }];

        let expected_result = vec![vec![conflict]];

        let result: Vec<Vec<FindingRow>> = standardized(entities, 1)
            .await
            .into_iter()
            .map(|entity| entity.conflicts)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn should_give_no_entity_outcome_when_the_task_has_no_entity() {
        let entities = Vec::new();

        let expected_result: Vec<StandardizedEntity> = Vec::new();

        let result = standardized(entities, 4).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn should_give_one_fact_when_two_candidates_differ_only_by_scope() {
        let base = inputs_of(apple());
        let scoped = Candidate {
            scope: Some(Scope::ExcludesRestrictedCash),
            ..base.candidates[0].clone()
        };
        let entities = vec![EntityInputs {
            candidates: vec![base.candidates[0].clone(), scoped],
            ..base
        }];

        let expected_result = vec![1];

        let result: Vec<usize> = standardized(entities, 1)
            .await
            .into_iter()
            .map(|entity| entity.outcome.series.facts.len())
            .collect();

        assert_eq!(result, expected_result);
    }

    /// Returns the inputs of Apple with the net interest income 60 and the noninterest income 40,
    /// and no revenue.
    fn inputs_of_a_bank() -> EntityInputs {
        let base = inputs_of(apple());
        let source = source("0000320193-24-000123", date(2024, 11, 1));
        EntityInputs {
            candidates: vec![
                Candidate {
                    concept: IncomeStatementConcept::NetInterestIncome.element(),
                    ..candidate(&source, "60")
                },
                Candidate {
                    concept: IncomeStatementConcept::NoninterestIncome.element(),
                    ..candidate(&source, "40")
                },
            ],
            ..base
        }
    }

    /// Returns the rule and the value of each revenue fact of the entities.
    fn revenue(entities: Vec<StandardizedEntity>) -> Vec<(String, String)> {
        entities
            .into_iter()
            .flat_map(|entity| entity.outcome.series.facts)
            .filter(|fact| fact.concept == IncomeStatementConcept::Revenue.element())
            .map(|fact| (fact.rule.to_string(), fact.value.to_string()))
            .collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn should_derive_the_revenue_of_a_bank_when_the_filing_has_the_bank_template() {
        let base = inputs_of_a_bank();
        let entities = vec![EntityInputs {
            templates: vec![assignment(&base.filings[0], Template::Bank, false)],
            ..base
        }];

        let expected_result = vec![("core/roll-up/bank-revenue@1".to_owned(), "100".to_owned())];

        let result = revenue(standardized(entities, 1).await);

        assert_eq!(result, expected_result);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn should_derive_no_revenue_of_a_bank_when_the_filing_has_no_template() {
        let entities = vec![inputs_of_a_bank()];

        let expected_result: Vec<(String, String)> = Vec::new();

        let result = revenue(standardized(entities, 1).await);

        assert_eq!(result, expected_result);
    }

    /// Returns the revenue candidate `value` of `inputs` on the product member `member`.
    fn product(inputs: &EntityInputs, value: &str, member: &str) -> Candidate {
        let source = source("0000320193-24-000123", date(2024, 11, 1));
        Candidate {
            dimensions: Dimensions::new([("ProductOrService", member)])
                .expect("Given a hardcoded axis and member, the creation should always succeed"),
            ..Candidate {
                entity: inputs.entity.clone(),
                ..candidate(&source, value)
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn should_add_a_product_total_finding_when_a_product_value_sums_other_product_values() {
        let base = inputs_of(apple());
        let total = product(&base, "304", "Product");
        let entities = vec![EntityInputs {
            candidates: vec![
                base.candidates[0].clone(),
                total.clone(),
                product(&base, "210", "IPhone"),
                product(&base, "94", "Mac"),
            ],
            ..base
        }];

        let expected_result = vec![Finding::ProductTotal {
            key: total.series_key(),
            filing: total.source.filing,
        }];

        let result: Vec<Finding> = standardized(entities, 1)
            .await
            .into_iter()
            .flat_map(|entity| entity.outcome.findings)
            .filter(|finding| matches!(finding, Finding::ProductTotal { .. }))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn should_add_no_product_total_finding_when_no_product_value_sums_others() {
        let base = inputs_of(apple());
        let entities = vec![EntityInputs {
            candidates: vec![
                base.candidates[0].clone(),
                product(&base, "210", "IPhone"),
                product(&base, "94", "Mac"),
                product(&base, "27", "IPad"),
            ],
            ..base
        }];

        let expected_result: Vec<Finding> = Vec::new();

        let result: Vec<Finding> = standardized(entities, 1)
            .await
            .into_iter()
            .flat_map(|entity| entity.outcome.findings)
            .filter(|finding| matches!(finding, Finding::ProductTotal { .. }))
            .collect();

        assert_eq!(result, expected_result);
    }

    /// Returns the candidates and the filing of the Notes fixture filing.
    async fn fixture_filing_inputs() -> EntityInputs {
        let input = NotesFilingInput {
            rows: notes_fixture_rows(),
            source: notes_source(),
        };
        let mut parse = ParseNotesFiling::new(input, us_gaap_context());
        parse
            .compute_output_data_async()
            .await
            .expect("Given the valid sub row of a real filing, the parse should always succeed");
        let parsed = parse
            .into_parts()
            .1
            .expect("Given a computed state, the output should always be present");
        let mut standardize = StandardizeFiling::new(parsed, us_gaap_context());
        standardize
            .compute_output_data_async()
            .await
            .expect("Given a parsed filing, the standardize filing step should always succeed");
        let filing = standardize
            .into_parts()
            .1
            .expect("Given a computed state, the output should always be present");
        EntityInputs {
            entity: filing.parsed.filing.entity.clone(),
            filings: vec![filing.parsed.filing],
            candidates: filing.candidates,
            templates: filing.template.into_iter().collect(),
            conflicts: Vec::new(),
            current_facts: Vec::new(),
            current_findings: Vec::new(),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn should_give_no_two_facts_with_one_row_key_for_the_fixture_filing() {
        let inputs = fixture_filing_inputs().await;
        let required = UsGaap::new().required_concepts();

        let expected_result: Vec<Vec<u8>> = Vec::new();

        let mut keys = BTreeSet::new();
        let result: Vec<Vec<u8>> = standardized_with(vec![inputs], 1, required)
            .await
            .into_iter()
            .flat_map(|entity| entity.outcome.series.facts)
            .map(|fact| {
                let row = StandardizedFactRow {
                    fact,
                    change: FactChange::New,
                    computed_at: Timestamp::UNIX_EPOCH,
                    run: sample_run_columns(),
                };
                let mut byte_form = ByteForm::new();
                row.write_row_key(&mut byte_form);
                byte_form.into_bytes()
            })
            .filter(|key| !keys.insert(key.clone()))
            .collect();

        assert_eq!(result, expected_result);
    }
}
