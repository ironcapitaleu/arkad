//! # Run Stores
//!
//! Provides [`RunStores`], the datasets, the control store, and the lease store of a run, and
//! [`RawStore`], the raw store of a run. Each store variable names a [`StoreLocation`], and its
//! scheme picks the backend.

use std::cmp::Ordering;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use futures_core::stream::BoxStream;
use jiff::Timestamp;
use sec::shared::raw_document::RawDocument;
use sec::shared::raw_source::RawSource;
use storage::implementations::repository::document_store::DocumentStore;
use storage::implementations::repository::filesystem::{
    Document, DocumentKey, FilesystemRepository, KeyPrefix, Read, Write,
};
use storage::implementations::repository::gcs::{GcsClient, Url};
use storage::implementations::repository::gcs_document::GcsDocumentRepository;
use storage::implementations::repository::lease::{FilesystemLeaseRepository, GcsLeaseRepository};
use storage::implementations::repository::write_once::{
    Blob, ListedBlob, WriteOnceFilesystemRepository, WriteOnceGcsRepository,
};
use storage::{
    BackendError, JobKind, Lease, LeaseDeletion, LeaseError, LeaseGeneration, LeaseRepository,
    ListRepository, ReadError, ReadRepository, WriteError, WriteRepository,
};
use thiserror::Error;

use crate::gcs_access::{GCS_STORAGE_URL_ENV_VAR, RunToken, storage_url};
use crate::setting::{SettingError, invalid};
use crate::storage_root::{DEFAULT_STORAGE_ROOT, STORAGE_ROOT_ENV_VAR};
use crate::store_location::{StoreLocation, StoreLocationError};

/// The environment variable that Cloud Run sets on each task of a job.
pub const CLOUD_RUN_JOB_ENV_VAR: &str = "CLOUD_RUN_JOB";

/// The environment variable that names the location of the datasets.
pub const DATASET_ROOT_ENV_VAR: &str = "ARKAD_DATASET_ROOT";

/// The environment variable that names the location of the plans, the done objects, and the
/// leases.
pub const CONTROL_ROOT_ENV_VAR: &str = "ARKAD_CONTROL_ROOT";

/// The root of the datasets when `ARKAD_DATASET_ROOT` is unset or empty.
pub const DEFAULT_DATASET_ROOT: &str = "datasets";

/// The root of the control store when `ARKAD_CONTROL_ROOT` is unset or empty.
pub const DEFAULT_CONTROL_ROOT: &str = "control";

/// The error of a store that a run cannot build.
#[derive(Debug, Error)]
pub enum RunStoresError {
    /// A store variable names no valid location.
    #[error(
        "[InvalidStoreLocation] Variable '{variable}' names no store location, Caused by: {source}"
    )]
    InvalidStoreLocation {
        /// The name of the variable.
        variable: &'static str,
        /// The error of the parse.
        #[source]
        source: StoreLocationError,
    },
    /// Cloud Run runs the task, and a write-once store names a path. A path on Cloud Run is a
    /// bucket mount, which has no hard links.
    #[error(
        "[MissingGcsLocation] Cloud Run runs the task, but '{variable}' names the path '{path}' and no 'gs://' location"
    )]
    MissingGcsLocation {
        /// The name of the variable.
        variable: &'static str,
        /// The path that the variable names, or the default path if it is unset or empty.
        path: String,
    },
    /// A `gs://` location names a prefix, and the GCS stores write at the root of the bucket.
    #[error(
        "[UnsupportedPrefix] Variable '{variable}' names '{location}', but a GCS store takes only a bucket, as 'gs://bucket'"
    )]
    UnsupportedPrefix {
        /// The name of the variable.
        variable: &'static str,
        /// The value of the variable.
        location: String,
    },
    /// The root directory of a filesystem store cannot be created.
    #[error(
        "[FailedRootCreation] Failed to create the root directory, Reason: '{reason}', Path: '{root}'"
    )]
    FailedRootCreation {
        /// The root directory.
        root: String,
        /// The text of the I/O error.
        reason: String,
    },
    /// `ARKAD_GCS_STORAGE_URL` or a store variable holds no valid value. Prints the inner error
    /// and returns its source, because this layer adds no fact.
    #[error(transparent)]
    InvalidSetting(#[from] SettingError),
    /// A GCS client cannot be created. Prints the inner error and returns its source, because this
    /// layer adds no fact.
    #[error(transparent)]
    FailedClientCreation(#[from] BackendError),
}

/// The values of the variables that name the stores of a run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoreVariables {
    /// The value of `ARKAD_DATASET_ROOT`.
    pub datasets: Option<OsString>,
    /// The value of `ARKAD_CONTROL_ROOT`.
    pub control: Option<OsString>,
    /// The value of `ARKAD_GCS_STORAGE_URL`.
    pub gcs_storage_url: Option<String>,
    /// Whether `CLOUD_RUN_JOB` is set.
    pub on_cloud_run: bool,
}

impl StoreVariables {
    /// Reads the variables from the environment of the process.
    pub fn from_env() -> Self {
        Self {
            datasets: env::var_os(DATASET_ROOT_ENV_VAR),
            control: env::var_os(CONTROL_ROOT_ENV_VAR),
            gcs_storage_url: env::var(GCS_STORAGE_URL_ENV_VAR).ok(),
            on_cloud_run: env::var_os(CLOUD_RUN_JOB_ENV_VAR).is_some(),
        }
    }
}

/// The write-once stores and the lease store of a run of `transform` or `series`.
#[derive(Debug)]
pub struct RunStores {
    /// The store of the datasets.
    pub datasets: BlobStore,
    /// The store of the plans and the done objects.
    pub control: BlobStore,
    /// The store of the leases, at the location of the control store.
    pub leases: LeaseStore,
}

impl RunStores {
    /// Builds the stores that `variables` name.
    ///
    /// An unset or empty variable names [`DEFAULT_DATASET_ROOT`] or [`DEFAULT_CONTROL_ROOT`].
    /// `new` checks both locations and builds every GCS client before it creates a root, so a
    /// failed check or client creates no root. A path builds a filesystem store and creates its
    /// root. `gs://bucket` builds a GCS store, whose client takes its token as
    /// [`RunToken::new`] says. Only a GCS store reads `ARKAD_GCS_STORAGE_URL`. Building sends no
    /// request.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`RunStoresError::InvalidStoreLocation`] if a variable names no valid location.
    /// - [`RunStoresError::InvalidSetting`] if a variable is no Unicode text, or a location names
    ///   `gs://` and `ARKAD_GCS_STORAGE_URL` holds no valid URL.
    /// - [`RunStoresError::MissingGcsLocation`] if the run is on Cloud Run and a variable names a
    ///   path.
    /// - [`RunStoresError::UnsupportedPrefix`] if a `gs://` location names a prefix.
    /// - [`RunStoresError::FailedRootCreation`] if the root of a filesystem store cannot be
    ///   created.
    /// - [`RunStoresError::FailedClientCreation`] with the error of [`RunToken::new`] or
    ///   [`GcsClient::new`].
    pub fn new(variables: &StoreVariables) -> Result<Self, RunStoresError> {
        let datasets = location_of(
            DATASET_ROOT_ENV_VAR,
            variables.datasets.clone(),
            DEFAULT_DATASET_ROOT,
        )?;
        let control = location_of(
            CONTROL_ROOT_ENV_VAR,
            variables.control.clone(),
            DEFAULT_CONTROL_ROOT,
        )?;
        check(DATASET_ROOT_ENV_VAR, &datasets, variables.on_cloud_run)?;
        check(CONTROL_ROOT_ENV_VAR, &control, variables.on_cloud_run)?;
        let mut clients = GcsClients::new(variables);
        let datasets = BlobStore::new(datasets, &mut clients)?;
        let control = BlobStore::new(control, &mut clients)?;
        let leases = match &control.location {
            StoreLocation::Filesystem(root) => {
                LeaseStore::Filesystem(FilesystemLeaseRepository::new(root))
            }
            StoreLocation::Gcs { bucket, .. } => {
                LeaseStore::Gcs(GcsLeaseRepository::new(clients.client(bucket)?))
            }
        };
        datasets.create_root()?;
        control.create_root()?;
        Ok(Self {
            datasets,
            control,
            leases,
        })
    }
}

/// The raw store of a run: a root directory, or a bucket and a prefix.
///
/// Each writer and each reader of a raw source shares the location, and a GCS store shares one
/// client. The client has its own token source, apart from that of [`RunStores`].
#[derive(Debug, Clone)]
pub enum RawStore {
    /// The documents are files under a root directory.
    Filesystem(PathBuf),
    /// The documents are objects of the bucket of the client, under the prefix.
    Gcs {
        /// The client of the bucket.
        client: GcsClient,
        /// The prefix of each object name, without the bucket.
        prefix: String,
    },
}

impl RawStore {
    /// Builds the raw store that `value` of `ARKAD_STORAGE_ROOT` names, or
    /// [`DEFAULT_STORAGE_ROOT`] if it is unset or empty.
    ///
    /// A path builds a filesystem store. `gs://bucket/prefix` builds a GCS store, whose client
    /// takes the token and the storage URL of `variables`. The prefix is optional. Building
    /// touches no disk and sends no request.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`RunStoresError::InvalidStoreLocation`] if the value names no valid location.
    /// - [`RunStoresError::InvalidSetting`] if the value is no Unicode text, or the value names
    ///   `gs://` and `ARKAD_GCS_STORAGE_URL` holds no valid URL.
    /// - [`RunStoresError::FailedClientCreation`] with the error of [`RunToken::new`] or
    ///   [`GcsClient::new`].
    pub fn new(
        value: Option<OsString>,
        variables: &StoreVariables,
    ) -> Result<Self, RunStoresError> {
        match location_of(STORAGE_ROOT_ENV_VAR, value, DEFAULT_STORAGE_ROOT)? {
            StoreLocation::Filesystem(root) => Ok(Self::Filesystem(root)),
            StoreLocation::Gcs { bucket, prefix } => Ok(Self::Gcs {
                client: GcsClients::new(variables).client(&bucket)?,
                prefix,
            }),
        }
    }

    /// Creates the root directory of a filesystem store, with every missing parent. A GCS store
    /// needs none.
    ///
    /// # Errors
    ///
    /// Returns [`RunStoresError::FailedRootCreation`] if the directory cannot be created.
    // Only `backfill` and `daily_filings` write the raw store. `transform` includes this file too,
    // so `dead_code` would fire there.
    #[allow(dead_code)]
    pub fn create_root(&self) -> Result<(), RunStoresError> {
        match self {
            Self::Filesystem(root) => create_root_directory(root),
            Self::Gcs { .. } => Ok(()),
        }
    }

    /// Returns a writer of the raw source `S` at the location of the store.
    pub fn writer<S: RawSource>(&self) -> DocumentStore<Write, RawDocument<S>> {
        self.document_writer::<RawDocument<S>>()
    }

    /// Returns a writer of the document type `D` at the location of the store.
    pub fn document_writer<D: Document>(&self) -> DocumentStore<Write, D> {
        match self {
            Self::Filesystem(root) => FilesystemRepository::builder()
                .writer()
                .document_type::<D>()
                .root(root)
                .build()
                .into(),
            Self::Gcs { client, prefix } => {
                GcsDocumentRepository::new(client.clone(), prefix, Write).into()
            }
        }
    }

    /// Returns a reader of the raw source `S` at the location of the store.
    pub fn reader<S: RawSource>(&self) -> DocumentStore<Read, RawDocument<S>> {
        self.writer::<S>().reader()
    }
}

/// Creates `root`, with every missing parent.
///
/// # Errors
///
/// Returns [`RunStoresError::FailedRootCreation`] if the directory cannot be created.
fn create_root_directory(root: &Path) -> Result<(), RunStoresError> {
    fs::create_dir_all(root).map_err(|error| RunStoresError::FailedRootCreation {
        root: root.display().to_string(),
        reason: error.to_string(),
    })
}

/// Returns the location that `value` of `variable` names, or the path `default` if it is unset or
/// empty.
fn location_of(
    variable: &'static str,
    value: Option<OsString>,
    default: &str,
) -> Result<StoreLocation, RunStoresError> {
    let Some(value) = value.filter(|value| !value.is_empty()) else {
        return Ok(StoreLocation::Filesystem(PathBuf::from(default)));
    };
    let value = value
        .into_string()
        .map_err(|value| invalid(variable, &value.to_string_lossy()))?;
    value
        .parse()
        .map_err(|source| RunStoresError::InvalidStoreLocation { variable, source })
}

/// Checks that `location`, the value of `variable`, can hold a write-once store.
///
/// # Errors
///
/// Returns:
/// - [`RunStoresError::MissingGcsLocation`] if `on_cloud_run` is set and the location is a path.
/// - [`RunStoresError::UnsupportedPrefix`] if the location names a prefix.
fn check(
    variable: &'static str,
    location: &StoreLocation,
    on_cloud_run: bool,
) -> Result<(), RunStoresError> {
    match location {
        StoreLocation::Filesystem(path) if on_cloud_run => {
            Err(RunStoresError::MissingGcsLocation {
                variable,
                path: path.display().to_string(),
            })
        }
        StoreLocation::Gcs { bucket, prefix } if !prefix.is_empty() => {
            Err(RunStoresError::UnsupportedPrefix {
                variable,
                location: gcs_text(bucket, prefix),
            })
        }
        StoreLocation::Filesystem(_) | StoreLocation::Gcs { .. } => Ok(()),
    }
}

/// Returns the text of the location of `bucket` and `prefix`, as `gs://bucket/prefix`.
fn gcs_text(bucket: &str, prefix: &str) -> String {
    if prefix.is_empty() {
        format!("gs://{bucket}")
    } else {
        format!("gs://{bucket}/{prefix}")
    }
}

/// Builds the GCS clients of a run. All clients share one storage URL and one token source, which
/// the first client creates.
struct GcsClients {
    storage_url_value: Option<String>,
    on_cloud_run: bool,
    shared: Option<(Url, Arc<RunToken>)>,
}

impl GcsClients {
    /// Keeps the variables. Reads no URL and creates no token source.
    fn new(variables: &StoreVariables) -> Self {
        Self {
            storage_url_value: variables.gcs_storage_url.clone(),
            on_cloud_run: variables.on_cloud_run,
            shared: None,
        }
    }

    /// Returns a client of `bucket`.
    ///
    /// # Errors
    ///
    /// Returns [`RunStoresError::InvalidSetting`] with the error of [`storage_url`], and
    /// [`RunStoresError::FailedClientCreation`] with the error of [`RunToken::new`] or
    /// [`GcsClient::new`].
    fn client(&mut self, bucket: &str) -> Result<GcsClient, RunStoresError> {
        let (url, token) = if let Some(shared) = &self.shared {
            shared.clone()
        } else {
            let url = storage_url(self.storage_url_value.as_ref())?;
            let token = Arc::new(RunToken::new(
                self.on_cloud_run,
                self.storage_url_value.as_ref(),
            )?);
            self.shared.insert((url, token)).clone()
        };
        Ok(GcsClient::new(bucket, url, token)?)
    }
}

/// A write-once store of blobs at one location: a directory or a GCS bucket.
///
/// Two stores are equal if they have the same location.
#[derive(Debug, Clone)]
pub struct BlobStore {
    location: StoreLocation,
    backend: BlobBackend,
}

/// The backend of a [`BlobStore`].
#[derive(Debug, Clone)]
enum BlobBackend {
    /// Blobs are files under a root directory.
    Filesystem(WriteOnceFilesystemRepository),
    /// Blobs are objects of a bucket.
    Gcs(Arc<WriteOnceGcsRepository>),
}

impl BlobStore {
    /// Builds the store of `location`, which [`check`] accepted. Creates no root.
    ///
    /// # Errors
    ///
    /// Returns the error of [`GcsClients::client`] if the location names a bucket.
    fn new(location: StoreLocation, clients: &mut GcsClients) -> Result<Self, RunStoresError> {
        let backend = match &location {
            StoreLocation::Filesystem(root) => {
                BlobBackend::Filesystem(WriteOnceFilesystemRepository::new(root))
            }
            StoreLocation::Gcs { bucket, .. } => BlobBackend::Gcs(Arc::new(
                WriteOnceGcsRepository::new(clients.client(bucket)?),
            )),
        };
        Ok(Self { location, backend })
    }

    /// Creates the root directory of a filesystem store. Does nothing for a GCS store.
    ///
    /// # Errors
    ///
    /// Returns [`RunStoresError::FailedRootCreation`] if the directory cannot be created.
    fn create_root(&self) -> Result<(), RunStoresError> {
        match &self.location {
            StoreLocation::Filesystem(root) => create_root_directory(root),
            StoreLocation::Gcs { .. } => Ok(()),
        }
    }
}

impl PartialEq for BlobStore {
    fn eq(&self, other: &Self) -> bool {
        self.location == other.location
    }
}

impl Eq for BlobStore {}

impl PartialOrd for BlobStore {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for BlobStore {
    fn cmp(&self, other: &Self) -> Ordering {
        self.location.cmp(&other.location)
    }
}

impl Hash for BlobStore {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.location.hash(state);
    }
}

#[async_trait]
impl WriteRepository for BlobStore {
    type Record = Blob;

    /// Writes the blob through the backend of the store.
    ///
    /// # Errors
    ///
    /// Returns the error of [`WriteRepository::persist`] of the backend.
    async fn persist(&self, record: Blob) -> Result<(), WriteError> {
        match &self.backend {
            BlobBackend::Filesystem(store) => store.persist(record).await,
            BlobBackend::Gcs(store) => store.persist(record).await,
        }
    }
}

#[async_trait]
impl ReadRepository for BlobStore {
    type Record = Blob;
    type Key = DocumentKey;

    /// Reads the blob through the backend of the store.
    ///
    /// # Errors
    ///
    /// Returns the error of [`ReadRepository::get`] of the backend.
    async fn get(&self, key: DocumentKey) -> Result<Option<Blob>, ReadError> {
        match &self.backend {
            BlobBackend::Filesystem(store) => store.get(key).await,
            BlobBackend::Gcs(store) => store.get(key).await,
        }
    }
}

impl ListRepository for BlobStore {
    type Key = DocumentKey;
    type Entry = ListedBlob;
    type Filter = KeyPrefix;

    /// Lists the keys through the backend of the store.
    ///
    /// # Errors
    ///
    /// Yields the errors of [`ListRepository::list_keys`] of the backend.
    fn list_keys(&self, filter: KeyPrefix) -> BoxStream<'_, Result<DocumentKey, ReadError>> {
        match &self.backend {
            BlobBackend::Filesystem(store) => store.list_keys(filter),
            BlobBackend::Gcs(store) => store.list_keys(filter),
        }
    }

    /// Lists the blobs with their size through the backend of the store.
    ///
    /// # Errors
    ///
    /// Yields the errors of [`ListRepository::list`] of the backend.
    fn list(&self, filter: KeyPrefix) -> BoxStream<'_, Result<ListedBlob, ReadError>> {
        match &self.backend {
            BlobBackend::Filesystem(store) => store.list(filter),
            BlobBackend::Gcs(store) => store.list(filter),
        }
    }
}

/// The lease repository of a run.
///
/// The leases live at the location of the control store. On GCS, the lease of a job kind is the
/// object `leases/<kind>` of the control bucket, which the workflow `leased-job` reads.
#[derive(Debug)]
pub enum LeaseStore {
    /// The leases are files under the control root.
    Filesystem(FilesystemLeaseRepository),
    /// The leases are objects of the control bucket.
    Gcs(GcsLeaseRepository),
}

#[async_trait]
impl LeaseRepository for LeaseStore {
    /// Takes the lease through the backend of the store.
    ///
    /// # Errors
    ///
    /// Returns the error of [`LeaseRepository::acquire`] of the backend.
    async fn acquire(
        &self,
        kind: &JobKind,
        plan_id: &str,
        expires_at: Timestamp,
    ) -> Result<LeaseGeneration, LeaseError> {
        match self {
            Self::Filesystem(leases) => leases.acquire(kind, plan_id, expires_at).await,
            Self::Gcs(leases) => leases.acquire(kind, plan_id, expires_at).await,
        }
    }

    /// Reads the lease through the backend of the store.
    ///
    /// # Errors
    ///
    /// Returns the error of [`LeaseRepository::current`] of the backend.
    async fn current(
        &self,
        kind: &JobKind,
    ) -> Result<Option<(Lease, LeaseGeneration)>, LeaseError> {
        match self {
            Self::Filesystem(leases) => leases.current(kind).await,
            Self::Gcs(leases) => leases.current(kind).await,
        }
    }
}

#[async_trait]
impl LeaseDeletion for LeaseStore {
    /// Deletes the lease through the backend of the store.
    ///
    /// # Errors
    ///
    /// Returns the error of [`LeaseDeletion::delete`] of the backend.
    async fn delete(&self, kind: &JobKind, generation: LeaseGeneration) -> Result<(), LeaseError> {
        match self {
            Self::Filesystem(leases) => leases.delete(kind, generation).await,
            Self::Gcs(leases) => leases.delete(kind, generation).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use sec::shared::raw_source::RawNotesArchive;
    use tempfile::TempDir;

    use super::*;

    /// The backends of the stores of a run, as names.
    fn backends(stores: &RunStores) -> [&'static str; 3] {
        let blob = |store: &BlobStore| match store.backend {
            BlobBackend::Filesystem(_) => "filesystem",
            BlobBackend::Gcs(_) => "gcs",
        };
        let lease = match stores.leases {
            LeaseStore::Filesystem(_) => "filesystem",
            LeaseStore::Gcs(_) => "gcs",
        };
        [blob(&stores.datasets), blob(&stores.control), lease]
    }

    fn temporary_directory() -> TempDir {
        TempDir::new().expect("Given a writable temporary directory, creating one should succeed")
    }

    fn gcs_variables(on_cloud_run: bool) -> StoreVariables {
        StoreVariables {
            datasets: Some("gs://arkad-dev-datasets".into()),
            control: Some("gs://arkad-dev-control".into()),
            gcs_storage_url: None,
            on_cloud_run,
        }
    }

    #[test]
    fn should_build_filesystem_stores_when_the_variables_name_paths() {
        let temporary = temporary_directory();
        let variables = StoreVariables {
            datasets: Some(temporary.path().join("datasets").into()),
            control: Some(temporary.path().join("control").into()),
            ..StoreVariables::default()
        };

        let expected_result = ["filesystem", "filesystem", "filesystem"];

        let stores = RunStores::new(&variables)
            .expect("Given two paths under a temporary directory, the stores should build");
        let result = backends(&stores);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_create_the_roots_when_the_variables_name_paths() {
        let temporary = temporary_directory();
        let variables = StoreVariables {
            datasets: Some(temporary.path().join("a/datasets").into()),
            control: Some(temporary.path().join("a/control").into()),
            ..StoreVariables::default()
        };

        let expected_result = [true, true];

        RunStores::new(&variables)
            .expect("Given two paths under a temporary directory, the stores should build");
        let result = [
            temporary.path().join("a/datasets").is_dir(),
            temporary.path().join("a/control").is_dir(),
        ];

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_build_gcs_stores_when_the_variables_name_buckets_outside_cloud_run() {
        let variables = gcs_variables(false);

        let expected_result = ["gcs", "gcs", "gcs"];

        let stores = RunStores::new(&variables)
            .expect("Given two valid buckets, the stores should build without a request");
        let result = backends(&stores);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_build_gcs_stores_when_the_variables_name_buckets_on_cloud_run() {
        let variables = gcs_variables(true);

        let expected_result = ["gcs", "gcs", "gcs"];

        let stores = RunStores::new(&variables)
            .expect("Given two valid buckets, the stores should build without a request");
        let result = backends(&stores);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_build_a_gcs_dataset_store_and_a_filesystem_control_store_when_only_datasets_name_a_bucket()
     {
        let temporary = temporary_directory();
        let variables = StoreVariables {
            datasets: Some("gs://arkad-dev-datasets".into()),
            control: Some(temporary.path().join("control").into()),
            ..StoreVariables::default()
        };

        let expected_result = ["gcs", "filesystem", "filesystem"];

        let stores = RunStores::new(&variables)
            .expect("Given a bucket and a temporary path, the stores should build");
        let result = backends(&stores);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_missing_gcs_location_when_the_datasets_name_a_path_on_cloud_run() {
        let variables = StoreVariables {
            datasets: Some("/mnt/datasets".into()),
            ..gcs_variables(true)
        };

        let expected_result = "[MissingGcsLocation] Cloud Run runs the task, but 'ARKAD_DATASET_ROOT' names the path '/mnt/datasets' and no 'gs://' location";

        let result = RunStores::new(&variables)
            .expect_err("Given a path on Cloud Run, the build should fail")
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_missing_gcs_location_when_the_control_store_is_unset_on_cloud_run() {
        let variables = StoreVariables {
            control: None,
            ..gcs_variables(true)
        };

        let expected_result = "[MissingGcsLocation] Cloud Run runs the task, but 'ARKAD_CONTROL_ROOT' names the path 'control' and no 'gs://' location";

        let result = RunStores::new(&variables)
            .expect_err("Given the default path on Cloud Run, the build should fail")
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_unsupported_prefix_when_a_bucket_location_names_a_prefix() {
        let variables = StoreVariables {
            control: Some("gs://arkad-dev-control/silver".into()),
            ..gcs_variables(false)
        };

        let expected_result = "[UnsupportedPrefix] Variable 'ARKAD_CONTROL_ROOT' names 'gs://arkad-dev-control/silver', but a GCS store takes only a bucket, as 'gs://bucket'";

        let result = RunStores::new(&variables)
            .expect_err("Given a prefix, the build should fail")
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_store_location_when_a_variable_has_another_scheme() {
        let variables = StoreVariables {
            datasets: Some("s3://arkad-dev-datasets".into()),
            ..gcs_variables(false)
        };

        let expected_result = "[InvalidStoreLocation] Variable 'ARKAD_DATASET_ROOT' names no store location, Caused by: [UnsupportedScheme] Location 's3://arkad-dev-datasets' has a scheme other than 'gs://'";

        let result = RunStores::new(&variables)
            .expect_err("Given an S3 location, the build should fail")
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_storage_url_is_empty() {
        let variables = StoreVariables {
            gcs_storage_url: Some(String::new()),
            ..gcs_variables(false)
        };

        let expected_result =
            "[InvalidSetting] Variable 'ARKAD_GCS_STORAGE_URL' holds no valid value, Input: ''";

        let result = RunStores::new(&variables)
            .expect_err("Given an empty storage URL, the build should fail")
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[cfg(unix)]
    #[test]
    fn should_return_invalid_setting_when_a_store_variable_is_not_unicode() {
        use std::os::unix::ffi::OsStringExt;

        let variables = StoreVariables {
            datasets: Some(OsString::from_vec(vec![0xff])),
            ..gcs_variables(false)
        };

        let expected_result = "[InvalidSetting] Variable 'ARKAD_DATASET_ROOT' holds no valid value, Input: '\u{fffd}'";

        let result = RunStores::new(&variables)
            .expect_err("Given a value that is not Unicode, the build should fail")
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_failed_root_creation_when_the_root_is_a_file() {
        let temporary = temporary_directory();
        let file = temporary.path().join("file");
        fs::write(&file, b"")
            .expect("Given a writable temporary directory, the write should succeed");
        let variables = StoreVariables {
            datasets: Some(file.join("datasets").into()),
            control: Some(temporary.path().join("control").into()),
            ..StoreVariables::default()
        };

        let expected_result = Some(file.join("datasets").display().to_string());

        let result = match RunStores::new(&variables) {
            Err(RunStoresError::FailedRootCreation { root, .. }) => Some(root),
            _ => None,
        };

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_build_filesystem_stores_when_the_storage_url_is_empty_and_no_store_names_a_bucket() {
        let temporary = temporary_directory();
        let variables = StoreVariables {
            datasets: Some(temporary.path().join("datasets").into()),
            control: Some(temporary.path().join("control").into()),
            gcs_storage_url: Some(String::new()),
            on_cloud_run: false,
        };

        let expected_result = ["filesystem", "filesystem", "filesystem"];

        let stores = RunStores::new(&variables)
            .expect("Given no bucket, the build should not read the storage URL");
        let result = backends(&stores);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_create_no_root_when_the_control_location_names_a_prefix() {
        let temporary = temporary_directory();
        let variables = StoreVariables {
            datasets: Some(temporary.path().join("datasets").into()),
            control: Some("gs://arkad-dev-control/silver".into()),
            ..StoreVariables::default()
        };

        let expected_result = false;

        let _error = RunStores::new(&variables);
        let result = temporary.path().join("datasets").exists();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_create_no_root_when_the_gcs_client_of_the_control_store_fails() {
        let temporary = temporary_directory();
        let variables = StoreVariables {
            datasets: Some(temporary.path().join("datasets").into()),
            control: Some("gs://arkad-dev-control".into()),
            gcs_storage_url: Some(String::new()),
            on_cloud_run: false,
        };

        let expected_result = (true, false);

        let outcome = RunStores::new(&variables);
        let result = (
            matches!(outcome, Err(RunStoresError::InvalidSetting(_))),
            temporary.path().join("datasets").exists(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_order_two_stores_by_their_location_when_the_buckets_differ() {
        let first = RunStores::new(&gcs_variables(false))
            .expect("Given two valid buckets, the stores should build without a request");

        let expected_result = Ordering::Less;

        let result = first.control.cmp(&first.datasets);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_emulator_token_when_the_storage_url_is_set_on_cloud_run() {
        let variables = StoreVariables {
            gcs_storage_url: Some("http://localhost:4443".to_owned()),
            ..gcs_variables(true)
        };
        let mut clients = GcsClients::new(&variables);

        let expected_result = true;

        clients
            .client("arkad-dev-control")
            .expect("Given a valid bucket and URL, the client should build without a request");
        let result = matches!(
            clients.shared.as_ref().map(|(_, token)| token.as_ref()),
            Some(RunToken::Emulator)
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_create_the_raw_root_when_the_variable_names_a_path() {
        let temporary = temporary_directory();
        let root = temporary.path().join("raw");
        let variables = StoreVariables::default();
        let store = RawStore::new(Some(root.clone().into()), &variables)
            .expect("Given a path, the raw store should always build");

        let expected_result = true;

        store
            .create_root()
            .expect("Given a writable path, the root should always be created");
        let result = root.is_dir();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_succeed_without_a_request_when_the_raw_store_names_a_bucket() {
        let value = Some(OsString::from("gs://arkad-dev-raw/raw"));
        let variables = StoreVariables::default();
        let store = RawStore::new(value, &variables)
            .expect("Given a valid bucket, the raw store should build without a request");

        let expected_result = true;

        let result = store.create_root().is_ok();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_create_no_raw_root_when_the_raw_store_is_built() {
        let temporary = temporary_directory();
        let root = temporary.path().join("raw");
        let variables = StoreVariables::default();

        let expected_result = false;

        RawStore::new(Some(root.clone().into()), &variables)
            .expect("Given a path, the raw store should always build");
        let result = root.exists();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_build_a_writer_at_the_raw_root_when_the_variable_names_a_path() {
        let temporary = temporary_directory();
        let variables = StoreVariables::default();
        let store = RawStore::new(Some(temporary.path().into()), &variables)
            .expect("Given a writable path, the raw store should always build");

        let expected_result = format!(
            "Filesystem repository at '{}' (Write)",
            temporary.path().display()
        );

        let result = store.writer::<RawNotesArchive>().to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_build_a_writer_under_the_prefix_when_the_variable_names_a_bucket_and_a_prefix() {
        let value = Some(OsString::from("gs://arkad-dev-raw/raw"));
        let variables = StoreVariables::default();
        let store = RawStore::new(value, &variables)
            .expect("Given a valid bucket, the raw store should build without a request");

        let expected_result = "GCS repository at 'gs://arkad-dev-raw/raw' (Write)";

        let result = store.writer::<RawNotesArchive>().to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_build_a_reader_under_the_prefix_when_the_variable_names_a_bucket_and_a_prefix() {
        let value = Some(OsString::from("gs://arkad-dev-raw/raw"));
        let variables = StoreVariables::default();
        let store = RawStore::new(value, &variables)
            .expect("Given a valid bucket, the raw store should build without a request");

        let expected_result = "GCS repository at 'gs://arkad-dev-raw/raw' (Read)";

        let result = store.reader::<RawNotesArchive>().to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_default_raw_location_when_the_variable_is_empty() {
        let value = Some(OsString::new());

        let expected_result = StoreLocation::Filesystem(PathBuf::from("data"));

        let result = location_of(STORAGE_ROOT_ENV_VAR, value, DEFAULT_STORAGE_ROOT)
            .expect("Given an empty value, the default location should always apply");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_build_a_writer_at_the_bucket_root_when_the_variable_names_only_a_bucket() {
        let value = Some(OsString::from("gs://arkad-dev-raw"));
        let variables = StoreVariables::default();
        let store = RawStore::new(value, &variables)
            .expect("Given a valid bucket, the raw store should build without a request");

        let expected_result = "GCS repository at 'gs://arkad-dev-raw' (Write)";

        let result = store.writer::<RawNotesArchive>().to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_raw_store_names_a_bucket_and_the_storage_url_is_empty()
     {
        let value = Some(OsString::from("gs://arkad-dev-raw"));
        let variables = StoreVariables {
            gcs_storage_url: Some(String::new()),
            ..StoreVariables::default()
        };

        let expected_result = true;

        let result = matches!(
            RawStore::new(value, &variables),
            Err(RunStoresError::InvalidSetting(_))
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_store_location_when_the_raw_store_names_another_scheme() {
        let value = Some(OsString::from("s3://arkad-dev-raw"));
        let variables = StoreVariables::default();

        let expected_result = true;

        let result = matches!(
            RawStore::new(value, &variables),
            Err(RunStoresError::InvalidStoreLocation {
                variable: STORAGE_ROOT_ENV_VAR,
                ..
            })
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_treat_two_stores_as_equal_when_they_have_the_same_location() {
        let variables = gcs_variables(false);
        let first = RunStores::new(&variables)
            .expect("Given two valid buckets, the stores should build without a request");
        let second = RunStores::new(&variables)
            .expect("Given two valid buckets, the stores should build without a request");

        let expected_result = first.datasets;

        let result = second.datasets;

        assert_eq!(result, expected_result);
    }
}
