//! # Store Filing Documents Context
//!
//! Provides the [`StoreFilingDocumentsContext`] carried alongside the
//! [`StoreFilingDocuments`](crate::implementations::states::extract::store_filing_documents::StoreFilingDocuments)
//! state, together with its updater and builder.

use std::fmt;

use serde::Serialize;
use state_maschine::prelude::Context as SMContext;
use storage::implementations::repository::filesystem::{IngestionMode, InputDocument};
use uuid::Uuid;

use crate::shared::raw_repository::RawRepository;
use crate::shared::raw_source::{RawXbrlCalculations, RawXbrlInstance, RawXbrlLabels};
use crate::traits::state_machine::state::Context;

/// Context for the [`StoreFilingDocuments`](super::StoreFilingDocuments) state.
///
/// A repository writes the documents of one source, so the instance, the label file, and the
/// calculation file each get a repository.
#[derive(Debug, Clone, PartialEq, PartialOrd, Hash, Eq, Ord, Serialize)]
pub struct StoreFilingDocumentsContext<I, L, K> {
    /// The ID of the run.
    pub execution_id: Uuid,
    /// The ingestion mode of the run. The metadata of the stored documents records it.
    pub ingestion_mode: IngestionMode,
    /// The repository of the XBRL instances.
    pub instance_repository: I,
    /// The repository of the label files.
    pub labels_repository: L,
    /// The repository of the calculation files.
    pub calculations_repository: K,
    /// The documents that the filing came from, for the metadata of the stored files. Empty by
    /// default.
    pub inputs: Vec<InputDocument>,
    /// The maximum number of retries of the state.
    ///
    /// A retry after a failed write returns [`StateError::InvalidInput`], because the failed run
    /// consumed the responses. A retry needs a new input from
    /// `ExecuteSecRequest<FilingDocumentSet, …>`.
    ///
    /// [`StateError::InvalidInput`]: crate::error::State::InvalidInput
    pub max_retries: u32,
}

impl<I, L, K> StoreFilingDocumentsContext<I, L, K> {
    /// Creates a new [`StoreFilingDocumentsContext`] with a retry budget of 0.
    ///
    /// # Examples
    ///
    /// ```
    /// use sec::implementations::states::extract::store_filing_documents::StoreFilingDocumentsContext;
    /// use storage::implementations::repository::filesystem::IngestionMode;
    /// use uuid::Uuid;
    ///
    /// let context = StoreFilingDocumentsContext::new(Uuid::nil(), IngestionMode::Incremental, (), (), ());
    ///
    /// let expected_result = 0;
    ///
    /// let result = context.max_retries;
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub const fn new(
        execution_id: Uuid,
        ingestion_mode: IngestionMode,
        instance_repository: I,
        labels_repository: L,
        calculations_repository: K,
    ) -> Self {
        Self {
            execution_id,
            ingestion_mode,
            instance_repository,
            labels_repository,
            calculations_repository,
            inputs: Vec::new(),
            max_retries: 0,
        }
    }

    /// Returns this context with the documents that the filing came from.
    #[must_use]
    pub fn with_inputs(self, inputs: Vec<InputDocument>) -> Self {
        Self { inputs, ..self }
    }
}

impl<I, L, K> Context for StoreFilingDocumentsContext<I, L, K>
where
    I: RawRepository<RawXbrlInstance>,
    L: RawRepository<RawXbrlLabels>,
    K: RawRepository<RawXbrlCalculations>,
{
    fn max_retries(&self) -> u32 {
        self.max_retries
    }
}

impl<I, L, K> SMContext for StoreFilingDocumentsContext<I, L, K>
where
    I: RawRepository<RawXbrlInstance>,
    L: RawRepository<RawXbrlLabels>,
    K: RawRepository<RawXbrlCalculations>,
{
    type UpdateType = StoreFilingDocumentsContextUpdater<I, L, K>;

    fn context(&self) -> &Self {
        self
    }

    /// Replaces each field that the updater sets.
    fn update_context(&mut self, updates: Self::UpdateType) {
        if let Some(execution_id) = updates.execution_id {
            self.execution_id = execution_id;
        }
        if let Some(instance_repository) = updates.instance_repository {
            self.instance_repository = instance_repository;
        }
        if let Some(labels_repository) = updates.labels_repository {
            self.labels_repository = labels_repository;
        }
        if let Some(calculations_repository) = updates.calculations_repository {
            self.calculations_repository = calculations_repository;
        }
        if let Some(inputs) = updates.inputs {
            self.inputs = inputs;
        }
        if let Some(ingestion_mode) = updates.ingestion_mode {
            self.ingestion_mode = ingestion_mode;
        }
        if let Some(max_retries) = updates.max_retries {
            self.max_retries = max_retries;
        }
    }
}

impl<I, L, K> fmt::Display for StoreFilingDocumentsContext<I, L, K> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "\tExecution ID: {}", self.execution_id)
    }
}

/// Updater for [`StoreFilingDocumentsContext`].
///
/// Fields set to `None` stay unchanged when the updater is applied.
#[derive(Debug, Clone, PartialEq, PartialOrd, Hash, Eq, Ord)]
pub struct StoreFilingDocumentsContextUpdater<I, L, K> {
    /// The new `execution_id`.
    pub execution_id: Option<Uuid>,
    /// The new repository of the XBRL instances.
    pub instance_repository: Option<I>,
    /// The new repository of the label files.
    pub labels_repository: Option<L>,
    /// The new repository of the calculation files.
    pub calculations_repository: Option<K>,
    /// The new documents that the filing came from.
    pub inputs: Option<Vec<InputDocument>>,
    /// The new ingestion mode.
    pub ingestion_mode: Option<IngestionMode>,
    /// The new retry budget.
    pub max_retries: Option<u32>,
}

impl<I, L, K> StoreFilingDocumentsContextUpdater<I, L, K> {
    /// Returns a [`StoreFilingDocumentsContextUpdaterBuilder`] with no field set.
    #[must_use]
    pub const fn builder() -> StoreFilingDocumentsContextUpdaterBuilder<I, L, K> {
        StoreFilingDocumentsContextUpdaterBuilder::new()
    }
}

/// Fluent builder for a [`StoreFilingDocumentsContextUpdater`].
#[derive(Debug)]
pub struct StoreFilingDocumentsContextUpdaterBuilder<I, L, K> {
    execution_id: Option<Uuid>,
    instance_repository: Option<I>,
    labels_repository: Option<L>,
    calculations_repository: Option<K>,
    inputs: Option<Vec<InputDocument>>,
    ingestion_mode: Option<IngestionMode>,
    max_retries: Option<u32>,
}

impl<I, L, K> StoreFilingDocumentsContextUpdaterBuilder<I, L, K> {
    /// Creates a [`StoreFilingDocumentsContextUpdaterBuilder`] with no field set.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            execution_id: None,
            instance_repository: None,
            labels_repository: None,
            calculations_repository: None,
            inputs: None,
            ingestion_mode: None,
            max_retries: None,
        }
    }

    /// Sets the `execution_id`.
    #[must_use]
    pub const fn execution_id(mut self, execution_id: Uuid) -> Self {
        self.execution_id = Some(execution_id);
        self
    }

    /// Sets the repository of the XBRL instances.
    #[must_use]
    #[allow(clippy::missing_const_for_fn)]
    pub fn instance_repository(mut self, instance_repository: I) -> Self {
        self.instance_repository = Some(instance_repository);
        self
    }

    /// Sets the repository of the label files.
    #[must_use]
    #[allow(clippy::missing_const_for_fn)]
    pub fn labels_repository(mut self, labels_repository: L) -> Self {
        self.labels_repository = Some(labels_repository);
        self
    }

    /// Sets the repository of the calculation files.
    #[must_use]
    #[allow(clippy::missing_const_for_fn)]
    pub fn calculations_repository(mut self, calculations_repository: K) -> Self {
        self.calculations_repository = Some(calculations_repository);
        self
    }

    /// Sets the documents that the filing came from.
    #[must_use]
    pub fn inputs(mut self, inputs: Vec<InputDocument>) -> Self {
        self.inputs = Some(inputs);
        self
    }

    /// Sets the ingestion mode.
    #[must_use]
    pub const fn ingestion_mode(mut self, ingestion_mode: IngestionMode) -> Self {
        self.ingestion_mode = Some(ingestion_mode);
        self
    }

    /// Sets the retry budget.
    #[must_use]
    pub const fn max_retries(mut self, max_retries: u32) -> Self {
        self.max_retries = Some(max_retries);
        self
    }

    /// Builds the [`StoreFilingDocumentsContextUpdater`].
    #[must_use]
    pub fn build(self) -> StoreFilingDocumentsContextUpdater<I, L, K> {
        StoreFilingDocumentsContextUpdater {
            execution_id: self.execution_id,
            instance_repository: self.instance_repository,
            labels_repository: self.labels_repository,
            calculations_repository: self.calculations_repository,
            inputs: self.inputs,
            ingestion_mode: self.ingestion_mode,
            max_retries: self.max_retries,
        }
    }
}

impl<I, L, K> Default for StoreFilingDocumentsContextUpdaterBuilder<I, L, K> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::{fmt::Debug, hash::Hash};

    use pretty_assertions::assert_eq;
    use storage::WriteError;

    use super::*;
    use crate::tests::fixtures::sample_input_document::daily_index_inputs;
    use crate::tests::fixtures::sample_write_repository::{
        FakeXbrlCalculationsRepository, FakeXbrlInstanceRepository, FakeXbrlLabelsRepository,
    };

    type TestContext = StoreFilingDocumentsContext<
        FakeXbrlInstanceRepository,
        FakeXbrlLabelsRepository,
        FakeXbrlCalculationsRepository,
    >;

    fn test_context() -> TestContext {
        StoreFilingDocumentsContext::new(
            Uuid::nil(),
            IngestionMode::Incremental,
            FakeXbrlInstanceRepository::new(),
            FakeXbrlLabelsRepository::new(),
            FakeXbrlCalculationsRepository::new(),
        )
    }

    #[test]
    fn should_update_execution_id_when_update_contains_execution_id() {
        let mut context = test_context();
        let update = StoreFilingDocumentsContextUpdater::builder()
            .execution_id(Uuid::from_u128(7))
            .build();

        let expected_result = Uuid::from_u128(7);

        context.update_context(update);
        let result = context.execution_id;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_update_inputs_when_update_contains_inputs() {
        let mut context = test_context();
        let inputs = daily_index_inputs();
        let update = StoreFilingDocumentsContextUpdater::builder()
            .inputs(inputs.clone())
            .build();

        let expected_result = inputs;

        context.update_context(update);
        let result = context.inputs;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_update_instance_repository_when_update_contains_instance_repository() {
        let mut context = test_context();
        let rejecting =
            FakeXbrlInstanceRepository::rejecting(WriteError::conflicting_write("Sample"));
        let update = StoreFilingDocumentsContextUpdater::builder()
            .instance_repository(rejecting.clone())
            .build();

        let expected_result = rejecting;

        context.update_context(update);
        let result = context.instance_repository;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_update_labels_repository_when_update_contains_labels_repository() {
        let mut context = test_context();
        let rejecting =
            FakeXbrlLabelsRepository::rejecting(WriteError::conflicting_write("Sample"));
        let update = StoreFilingDocumentsContextUpdater::builder()
            .labels_repository(rejecting.clone())
            .build();

        let expected_result = rejecting;

        context.update_context(update);
        let result = context.labels_repository;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_update_calculations_repository_when_update_contains_calculations_repository() {
        let mut context = test_context();
        let rejecting =
            FakeXbrlCalculationsRepository::rejecting(WriteError::conflicting_write("Sample"));
        let update = StoreFilingDocumentsContextUpdater::builder()
            .calculations_repository(rejecting.clone())
            .build();

        let expected_result = rejecting;

        context.update_context(update);
        let result = context.calculations_repository;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_update_ingestion_mode_when_update_contains_ingestion_mode() {
        let mut context = test_context();
        let update = StoreFilingDocumentsContextUpdater::builder()
            .ingestion_mode(IngestionMode::Backfill)
            .build();

        let expected_result = IngestionMode::Backfill;

        context.update_context(update);
        let result = context.ingestion_mode;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_update_max_retries_when_update_contains_max_retries() {
        let mut context = test_context();
        let update = StoreFilingDocumentsContextUpdater::builder()
            .max_retries(5)
            .build();

        let expected_result = 5;

        context.update_context(update);
        let result = context.max_retries();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_context_unchanged_when_update_is_empty() {
        let mut context = test_context();
        let update = StoreFilingDocumentsContextUpdater::builder().build();

        let expected_result = &test_context();

        context.update_context(update);
        let result = context.context();

        assert_eq!(result, expected_result);
    }

    const fn implements_value_traits<
        T: Sized + Send + Sync + Unpin + Clone + Debug + Hash + Eq + Ord,
    >() {
    }
    #[test]
    const fn should_implement_value_traits_for_store_filing_documents_context() {
        implements_value_traits::<TestContext>();
    }
}
