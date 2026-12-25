//! # Filing Day Reader
//!
//! Provides [`read_filing_day`], which reads the stored documents of one day and sends one
//! [`InstanceFilingInput`] per filing to a channel, the stores [`FilingDayStores`] that it reads,
//! and its end value [`FilingDayEnd`].
//!
//! The reader reads the stored daily index of the date, and keeps the filings of
//! [`SELECTED_FORMS`](crate::shared::form::SELECTED_FORMS) and their amendments. It reads the stored
//! instance, label file, and calculation file of each filing, one after the other, and the stored
//! `submissions` file of each CIK once. If that file gives no SIC, the filing takes the SIC of the latest Notes filing of
//! the company.
//!
//! ## Modules
//!
//! - [`filing_day_reader_error`]: The [`FilingDayReaderError`] of a read.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::SyncSender;

use jiff::civil::Date;
use storage::ReadRepository;
use storage::implementations::repository::filesystem::{Document, DocumentKey, InputDocument};

use crate::datasets::SourceKind;
use crate::implementations::states::extract::store_daily_index::daily_index_key;
use crate::shared::cik::Cik;
use crate::shared::filing_documents_ref::{calculations_key, instance_key, labels_key};
use crate::shared::filing_input::{InstanceFilingInput, StoredIndustry};
use crate::shared::filing_ref::{FilingRef, parse_selected_filings};
use crate::shared::notes_industries::NotesIndustries;
use crate::shared::raw_document::RawDocument;
use crate::shared::raw_source::{
    RawDailyIndex, RawSource, RawSubmissions, RawXbrlCalculations, RawXbrlInstance, RawXbrlLabels,
};
use crate::shared::source_document::SourceDocument;
use crate::shared::stored_submissions::{StoredSubmissionsError, industry_code, submissions_key};

pub mod filing_day_reader_error;

pub use filing_day_reader_error::FilingDayReaderError;

/// The five raw stores that [`read_filing_day`] reads. The thread of the reader takes ownership of
/// the stores, so clone them to read the day twice.
#[derive(Debug, Clone)]
pub struct FilingDayStores<D, I, L, K, S> {
    /// The store of the daily indexes.
    pub daily_indexes: D,
    /// The store of the main instances.
    pub instances: I,
    /// The store of the label files.
    pub labels: L,
    /// The store of the calculation files.
    pub calculations: K,
    /// The store of the `submissions` files.
    pub submissions: S,
}

/// What the writer of a filing day needs once the reader sent every filing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilingDayEnd {
    /// The key and the SHA-256 of each input, in the order of the key. The inputs are each instance,
    /// label file, calculation file, and `submissions` file that the reader read, and each Notes file that gives a
    /// SIC.
    pub inputs: Vec<InputDocument>,
}

/// Reads the stored documents of the day `date`, and sends one [`InstanceFilingInput`] per
/// selected filing to `sender`, in the order of the daily index.
///
/// A filing whose instance the store does not hold is not part of the day. If the store holds no
/// label file for a filing, `labels` is `None`. If it holds no calculation file, `calculations` is
/// `None`.
///
/// `industry` is the SIC of the stored `submissions` file of the CIK. If the store holds no such
/// file, or its SIC is missing, empty, not a string, or breaks a rule of an industry code,
/// `industry` is the SIC of the CIK in `notes_industries`. If that has none, `industry` is `None`.
///
/// The function blocks its thread on each send while the channel is full. Run it with `block_on`
/// on a thread of its own, never as a task of the runtime that runs the receiver.
///
/// # Errors
///
/// Returns [`FilingDayReaderError::FailedDocumentRead`] if a read fails, for example on a timeout
/// or a SHA-256 that differs from the metadata. Returns
/// [`FilingDayReaderError::MissingDailyIndex`] if the store holds no daily index for the date,
/// [`FilingDayReaderError::InvalidDailyIndex`] if the daily index does not parse,
/// [`FilingDayReaderError::InvalidSubmissions`] if a `submissions` file is not a JSON object with
/// at most one `sic` field, or a JSON array with at most one element. Returns
/// [`FilingDayReaderError::ClosedChannel`] if the receiver of `sender` is gone.
pub async fn read_filing_day<D, I, L, K, S>(
    date: Date,
    stores: &FilingDayStores<D, I, L, K, S>,
    notes_industries: &NotesIndustries,
    sender: &SyncSender<InstanceFilingInput>,
) -> Result<FilingDayEnd, FilingDayReaderError>
where
    D: ReadRepository<Record = RawDocument<RawDailyIndex>, Key = DocumentKey>,
    I: ReadRepository<Record = RawDocument<RawXbrlInstance>, Key = DocumentKey>,
    L: ReadRepository<Record = RawDocument<RawXbrlLabels>, Key = DocumentKey>,
    K: ReadRepository<Record = RawDocument<RawXbrlCalculations>, Key = DocumentKey>,
    S: ReadRepository<Record = RawDocument<RawSubmissions>, Key = DocumentKey>,
{
    let mut inputs = BTreeSet::new();
    let mut industries: BTreeMap<Cik, Option<StoredIndustry>> = BTreeMap::new();
    for filing in selected_filings(&stores.daily_indexes, date).await? {
        let Some(instance) = read(&stores.instances, instance_key(&filing)).await? else {
            continue;
        };
        inputs.insert(input_document(&instance));
        let labels = read_bytes(&stores.labels, labels_key(&filing), &mut inputs).await?;
        let calculations =
            read_bytes(&stores.calculations, calculations_key(&filing), &mut inputs).await?;
        let industry = match industries.entry(filing.cik().clone()) {
            Entry::Occupied(entry) => entry.get().clone(),
            Entry::Vacant(entry) => {
                let submitted =
                    read_industry(&stores.submissions, filing.cik(), &mut inputs).await?;
                let industry = submitted.or_else(|| notes_industries.get(filing.cik()).cloned());
                entry.insert(industry).clone()
            }
        };
        if let Some(industry) = &industry {
            inputs.insert(industry.source.clone());
        }
        let source = SourceDocument {
            kind: SourceKind::Instance,
            key: instance.key().clone(),
            sha256: instance.metadata().sha256().clone(),
            ingestion_mode: instance.metadata().ingestion_mode(),
        };
        let input = InstanceFilingInput {
            document: Vec::from(instance.into_bytes()),
            source,
            labels,
            calculations,
            industry,
            filing,
        };
        sender
            .send(input)
            .map_err(|_| FilingDayReaderError::ClosedChannel)?;
    }
    Ok(FilingDayEnd {
        inputs: inputs.into_iter().collect(),
    })
}

/// Reads the stored daily index of `date`, and returns its filings of the selected forms.
async fn selected_filings<D>(
    daily_indexes: &D,
    date: Date,
) -> Result<Vec<FilingRef>, FilingDayReaderError>
where
    D: ReadRepository<Record = RawDocument<RawDailyIndex>, Key = DocumentKey>,
{
    let key = daily_index_key(date);
    let index = read(daily_indexes, key.clone()).await?.ok_or_else(|| {
        FilingDayReaderError::MissingDailyIndex {
            key: display_key(&key),
        }
    })?;
    parse_selected_filings(index.bytes()).map_err(|source| {
        FilingDayReaderError::InvalidDailyIndex {
            key: display_key(&key),
            source,
        }
    })
}

/// Reads the stored `submissions` file of `cik`, adds it to `inputs`, and returns its SIC. Returns
/// `None` if the store holds no file for the CIK, or if the file has no valid SIC.
async fn read_industry<S>(
    submissions: &S,
    cik: &Cik,
    inputs: &mut BTreeSet<InputDocument>,
) -> Result<Option<StoredIndustry>, FilingDayReaderError>
where
    S: ReadRepository<Record = RawDocument<RawSubmissions>, Key = DocumentKey>,
{
    let key = submissions_key(cik);
    let Some(document) = read(submissions, key.clone()).await? else {
        return Ok(None);
    };
    let source = input_document(&document);
    inputs.insert(source.clone());
    let code = match industry_code(document.bytes()) {
        Ok(code) => code,
        Err(
            StoredSubmissionsError::InvalidIndustryCode(_)
            | StoredSubmissionsError::UnexpectedSicType { .. },
        ) => None,
        Err(source) => {
            return Err(FilingDayReaderError::InvalidSubmissions {
                key: display_key(&key),
                source,
            });
        }
    };
    Ok(code.map(|code| StoredIndustry {
        code,
        source,
        retrieved_at: document.metadata().produced_at(),
    }))
}

/// Reads the document under `key`, adds it to `inputs`, and returns its bytes. Returns `None` if the
/// store holds no document under the key.
async fn read_bytes<R, T>(
    repository: &R,
    key: DocumentKey,
    inputs: &mut BTreeSet<InputDocument>,
) -> Result<Option<Vec<u8>>, FilingDayReaderError>
where
    R: ReadRepository<Record = RawDocument<T>, Key = DocumentKey>,
    T: RawSource,
{
    let document = read(repository, key).await?;
    if let Some(document) = &document {
        inputs.insert(input_document(document));
    }
    Ok(document.map(|document| Vec::from(document.into_bytes())))
}

/// Reads the document under `key`, and names the key in the error of a failed read.
async fn read<R>(
    repository: &R,
    key: DocumentKey,
) -> Result<Option<R::Record>, FilingDayReaderError>
where
    R: ReadRepository<Key = DocumentKey>,
{
    repository
        .get(key.clone())
        .await
        .map_err(|source| FilingDayReaderError::FailedDocumentRead {
            key: display_key(&key),
            source,
        })
}

/// Returns the key and the SHA-256 of a stored document.
fn input_document<D: Document>(document: &D) -> InputDocument {
    InputDocument::new(document.key().clone(), document.metadata().sha256().clone())
}

/// Returns the text of a key for an error.
fn display_key(key: &DocumentKey) -> String {
    key.as_path().display().to_string()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::sync::mpsc::sync_channel;

    use async_trait::async_trait;
    use jiff::Timestamp;
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::{
        DocumentMetadata, IngestionMode, MediaType, Producer,
    };
    use storage::{BackendError, ReadError, Sha256Digest};
    use uuid::Uuid;
    use xbrl::core::filing::IndustryCode;

    use super::*;
    use crate::shared::form_index_row::FormIndexError;
    use crate::shared::raw_document::RawDocumentMetadataContext;
    use crate::shared::raw_source::RawSource;
    use crate::shared::status_code::StatusCode;
    use crate::shared::stored_submissions::StoredSubmissionsError;
    use crate::shared::url::Url;
    use crate::shared::user_agent::UserAgent;
    use crate::tests::fixtures::sample_notes_filings::notes_industry;

    const DAY: Date = date(2026, 10, 27);
    const DAILY_INDEX_KEY: &str = "sec/daily-index/index.20261027.json";
    const APPLE_SUBMISSIONS_KEY: &str = "sec/submissions/CIK0000320193.json";
    const APPLE_10Q_KEY: &str = "sec/filings/CIK0000320193/0000320193-26-000106/instance.xml";
    const APPLE_10Q_LABELS_KEY: &str = "sec/filings/CIK0000320193/0000320193-26-000106/lab.xml";
    const APPLE_10Q_CALCULATIONS_KEY: &str =
        "sec/filings/CIK0000320193/0000320193-26-000106/cal.xml";
    const APPLE_10KA_KEY: &str = "sec/filings/CIK0000320193/0000320193-26-000107/instance.xml";
    const APPLE_10Q_LABELS: &[u8] = b"<link:linkbase/>";
    const APPLE_10Q_CALCULATIONS: &[u8] = b"<link:linkbase/>";
    const BERKSHIRE_KEY: &str = "sec/filings/CIK0001067983/0000950170-26-012345/instance.xml";
    const CARMAX_KEY: &str = "sec/filings/CIK0001170010/0001170010-26-000104/instance.xml";
    const APPLE_SUBMISSIONS: &[u8] = br#"{"cik":"320193","sic":"3571"}"#;

    /// Two Apple filings, a Berkshire filing whose CIK has no `submissions` file, an 8-K that is
    /// not selected, and a filing whose instance the store does not hold.
    const DAILY_INDEX: &str = r#"[
{"cik":"320193","companyName":"APPLE INC","formType":"10-Q","dateFiled":"20261027","fileName":"edgar/data/320193/0000320193-26-000106.txt"},
{"cik":"1170010","companyName":"CARMAX INC","formType":"8-K","dateFiled":"20261027","fileName":"edgar/data/1170010/0001170010-26-000104.txt"},
{"cik":"320193","companyName":"APPLE INC","formType":"10-K/A","dateFiled":"20261027","fileName":"edgar/data/320193/0000320193-26-000107.txt"},
{"cik":"1067983","companyName":"BERKSHIRE HATHAWAY INC","formType":"10-K","dateFiled":"20261027","fileName":"edgar/data/1067983/0000950170-26-012345.txt"},
{"cik":"1234567","companyName":"NO INSTANCE INC","formType":"10-Q","dateFiled":"20261027","fileName":"edgar/data/1234567/0001234567-26-000001.txt"}
]"#;

    /// A store that returns a fixed read result per key, `Ok(None)` for every other key, and
    /// records each key it reads.
    struct FakeStore<S: RawSource> {
        documents: HashMap<String, Result<RawDocument<S>, ReadError>>,
        reads: Mutex<Vec<String>>,
    }

    impl<S: RawSource> FakeStore<S> {
        fn new(documents: &[(&str, &[u8])]) -> Self {
            let documents = documents
                .iter()
                .map(|&(key, bytes)| ((*key).to_owned(), Ok(raw_document(key, bytes))))
                .collect();
            Self {
                documents,
                reads: Mutex::new(Vec::new()),
            }
        }

        fn failing(key: &str, error: ReadError) -> Self {
            Self {
                documents: HashMap::from([(key.to_owned(), Err(error))]),
                reads: Mutex::new(Vec::new()),
            }
        }

        fn reads(&self) -> Vec<String> {
            self.reads
                .lock()
                .expect("Given no test thread panics while holding the lock, it should never be poisoned")
                .clone()
        }
    }

    #[async_trait]
    impl<S: RawSource + Send + Sync> ReadRepository for FakeStore<S> {
        type Record = RawDocument<S>;
        type Key = DocumentKey;

        async fn get(&self, key: DocumentKey) -> Result<Option<Self::Record>, ReadError> {
            let key = display_key(&key);
            self.reads
                .lock()
                .expect("Given no test thread panics while holding the lock, it should never be poisoned")
                .push(key.clone());
            self.documents.get(&key).cloned().transpose()
        }
    }

    fn raw_document<S: RawSource>(key: &str, bytes: &[u8]) -> RawDocument<S> {
        let url: Url = "https://www.sec.gov/Archives/edgar/daily-index/form.20261027.idx"
            .parse()
            .expect("A hardcoded valid URL string should always parse");
        let metadata = DocumentMetadata::builder()
            .document_type::<RawDocument<S>>()
            .media_type(MediaType::octet_stream())
            .content(bytes)
            .produced_at(Timestamp::UNIX_EPOCH)
            .run(
                Uuid::nil(),
                Producer::new("Store Daily Filings", "0.1.0", "63c1f59"),
            )
            .ingestion_mode(IngestionMode::Incremental)
            .context(RawDocumentMetadataContext {
                requested_url: url.clone(),
                final_url: url,
                http_status: StatusCode::Ok,
                user_agent: UserAgent::new("arkad contact@example.com")
                    .expect("A hardcoded SEC-format string should always validate"),
                filing: None,
            })
            .build();
        let key = DocumentKey::new(key)
            .expect("Given a hardcoded valid relative path, the key should always build");
        RawDocument::from_parts(key, bytes.to_vec(), metadata)
    }

    fn key(key: &str) -> DocumentKey {
        DocumentKey::new(key)
            .expect("Given a hardcoded valid relative path, the key should always build")
    }

    fn cik(cik: &str) -> Cik {
        Cik::new(cik).expect("Given a hardcoded valid CIK, parsing should always succeed")
    }

    /// Fakes of the stores that the reader reads.
    type FakeDayStores = FilingDayStores<
        FakeStore<RawDailyIndex>,
        FakeStore<RawXbrlInstance>,
        FakeStore<RawXbrlLabels>,
        FakeStore<RawXbrlCalculations>,
        FakeStore<RawSubmissions>,
    >;

    struct Stores {
        documents: FakeDayStores,
        notes_industries: NotesIndustries,
    }

    fn sample_stores() -> Stores {
        let documents = FilingDayStores {
            daily_indexes: FakeStore::new(&[(DAILY_INDEX_KEY, DAILY_INDEX.as_bytes())]),
            instances: FakeStore::new(&[
                (APPLE_10Q_KEY, b"<xbrl>10-Q</xbrl>"),
                (APPLE_10KA_KEY, b"<xbrl>10-K/A</xbrl>"),
                (BERKSHIRE_KEY, b"<xbrl>10-K</xbrl>"),
                (CARMAX_KEY, b"<xbrl>8-K</xbrl>"),
            ]),
            labels: FakeStore::new(&[(APPLE_10Q_LABELS_KEY, APPLE_10Q_LABELS)]),
            calculations: FakeStore::new(&[(APPLE_10Q_CALCULATIONS_KEY, APPLE_10Q_CALCULATIONS)]),
            submissions: FakeStore::new(&[(APPLE_SUBMISSIONS_KEY, APPLE_SUBMISSIONS)]),
        };
        Stores {
            documents,
            notes_industries: NotesIndustries::default(),
        }
    }

    /// Runs the reader on the stores, and returns its result and the filings it sent.
    async fn run(
        stores: &Stores,
    ) -> (
        Result<FilingDayEnd, FilingDayReaderError>,
        Vec<InstanceFilingInput>,
    ) {
        // The reader returns before the test drains the channel, so the channel holds every
        // filing of the sample day.
        let (sender, receiver) = sync_channel(64);
        let result =
            read_filing_day(DAY, &stores.documents, &stores.notes_industries, &sender).await;
        drop(sender);
        (result, receiver.iter().collect())
    }

    fn apple_industry() -> StoredIndustry {
        StoredIndustry {
            code: IndustryCode::new(IndustryCode::SIC_SCHEME, "3571")
                .expect("Given a hardcoded SIC of four digits, the code should always build"),
            source: InputDocument::new(
                key(APPLE_SUBMISSIONS_KEY),
                Sha256Digest::of(APPLE_SUBMISSIONS),
            ),
            retrieved_at: Timestamp::UNIX_EPOCH,
        }
    }

    #[tokio::test]
    async fn should_send_the_selected_filings_with_their_instance_and_industry_when_the_store_holds_them()
     {
        let stores = sample_stores();

        let expected_result = vec![
            (
                APPLE_10Q_KEY.to_owned(),
                b"<xbrl>10-Q</xbrl>".to_vec(),
                Some(apple_industry()),
            ),
            (
                APPLE_10KA_KEY.to_owned(),
                b"<xbrl>10-K/A</xbrl>".to_vec(),
                Some(apple_industry()),
            ),
            (
                BERKSHIRE_KEY.to_owned(),
                b"<xbrl>10-K</xbrl>".to_vec(),
                None,
            ),
        ];

        let (_, sent) = run(&stores).await;
        let result: Vec<(String, Vec<u8>, Option<StoredIndustry>)> = sent
            .into_iter()
            .map(|input| {
                (
                    display_key(&input.source.key),
                    input.document,
                    input.industry,
                )
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_the_sic_of_the_notes_filings_only_when_the_submissions_files_give_none() {
        let mut stores = sample_stores();
        stores.notes_industries = NotesIndustries::from_iter([
            (cik("320193"), notes_industry("2026q3", "3663")),
            (cik("1067983"), notes_industry("2026q3", "6331")),
        ]);

        let expected_result = vec![
            Some(apple_industry()),
            Some(apple_industry()),
            Some(notes_industry("2026q3", "6331")),
        ];

        let (_, sent) = run(&stores).await;
        let result: Vec<Option<StoredIndustry>> =
            sent.into_iter().map(|input| input.industry).collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_the_sic_of_the_notes_filings_when_the_submissions_file_has_an_empty_sic() {
        let mut stores = sample_stores();
        stores.documents.submissions = FakeStore::new(&[(APPLE_SUBMISSIONS_KEY, br#"{"sic":""}"#)]);
        stores.notes_industries =
            NotesIndustries::from_iter([(cik("320193"), notes_industry("2026q3", "3571"))]);

        let expected_result = vec![
            Some(notes_industry("2026q3", "3571")),
            Some(notes_industry("2026q3", "3571")),
            None,
        ];

        let (_, sent) = run(&stores).await;
        let result: Vec<Option<StoredIndustry>> =
            sent.into_iter().map(|input| input.industry).collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_list_a_notes_file_in_the_inputs_only_when_a_filing_takes_its_sic() {
        let mut stores = sample_stores();
        stores.notes_industries = NotesIndustries::from_iter([
            (cik("320193"), notes_industry("2026_09", "3663")),
            (cik("1067983"), notes_industry("2026q3", "6331")),
        ]);

        let expected_result = vec!["sec/notes/2026q3_notes.zip".to_owned()];

        let (end, _) = run(&stores).await;
        let result: Vec<String> = end
            .expect("Given a sample day whose documents all parse, the read should always succeed")
            .inputs
            .iter()
            .map(|input| display_key(input.key()))
            .filter(|key| key.starts_with("sec/notes/"))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_the_label_file_only_with_the_filing_whose_label_file_the_store_holds() {
        let stores = sample_stores();

        let expected_result = vec![
            (APPLE_10Q_KEY.to_owned(), Some(APPLE_10Q_LABELS.to_vec())),
            (APPLE_10KA_KEY.to_owned(), None),
            (BERKSHIRE_KEY.to_owned(), None),
        ];

        let (_, sent) = run(&stores).await;
        let result: Vec<(String, Option<Vec<u8>>)> = sent
            .into_iter()
            .map(|input| (display_key(&input.source.key), input.labels))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_the_calculation_file_only_with_the_filing_whose_calculation_file_the_store_holds()
     {
        let stores = sample_stores();

        let expected_result = vec![
            (
                APPLE_10Q_KEY.to_owned(),
                Some(APPLE_10Q_CALCULATIONS.to_vec()),
            ),
            (APPLE_10KA_KEY.to_owned(), None),
            (BERKSHIRE_KEY.to_owned(), None),
        ];

        let (_, sent) = run(&stores).await;
        let result: Vec<(String, Option<Vec<u8>>)> = sent
            .into_iter()
            .map(|input| (display_key(&input.source.key), input.calculations))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_instance_as_the_source_when_sending_a_filing() {
        let stores = sample_stores();

        let expected_result = Some(SourceDocument {
            kind: SourceKind::Instance,
            key: key(APPLE_10Q_KEY),
            sha256: Sha256Digest::of(b"<xbrl>10-Q</xbrl>"),
            ingestion_mode: IngestionMode::Incremental,
        });

        let (_, sent) = run(&stores).await;
        let result = sent.into_iter().next().map(|input| input.source);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_list_each_file_read_in_key_order_for_the_inputs() {
        let stores = sample_stores();

        let expected_result = Ok(FilingDayEnd {
            inputs: vec![
                InputDocument::new(
                    key(APPLE_10Q_CALCULATIONS_KEY),
                    Sha256Digest::of(APPLE_10Q_CALCULATIONS),
                ),
                InputDocument::new(key(APPLE_10Q_KEY), Sha256Digest::of(b"<xbrl>10-Q</xbrl>")),
                InputDocument::new(
                    key(APPLE_10Q_LABELS_KEY),
                    Sha256Digest::of(APPLE_10Q_LABELS),
                ),
                InputDocument::new(
                    key(APPLE_10KA_KEY),
                    Sha256Digest::of(b"<xbrl>10-K/A</xbrl>"),
                ),
                InputDocument::new(key(BERKSHIRE_KEY), Sha256Digest::of(b"<xbrl>10-K</xbrl>")),
                InputDocument::new(
                    key(APPLE_SUBMISSIONS_KEY),
                    Sha256Digest::of(APPLE_SUBMISSIONS),
                ),
            ],
        });

        let (result, _) = run(&stores).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_submissions_file_once_per_cik_when_a_cik_has_two_filings() {
        let stores = sample_stores();

        let expected_result = vec![
            APPLE_SUBMISSIONS_KEY.to_owned(),
            "sec/submissions/CIK0001067983.json".to_owned(),
        ];

        let _ = run(&stores).await;
        let result = stores.documents.submissions.reads();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_only_the_instances_of_the_selected_filings_when_the_index_holds_an_eight_k()
     {
        let stores = sample_stores();

        let expected_result = vec![
            APPLE_10Q_KEY.to_owned(),
            APPLE_10KA_KEY.to_owned(),
            BERKSHIRE_KEY.to_owned(),
            "sec/filings/CIK0001234567/0001234567-26-000001/instance.xml".to_owned(),
        ];

        let _ = run(&stores).await;
        let result = stores.documents.instances.reads();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_the_day_when_the_read_of_an_instance_fails() {
        let mut stores = sample_stores();
        let error = ReadError::Backend(BackendError::failed_operation("read timed out"));
        stores.documents.instances = FakeStore::failing(BERKSHIRE_KEY, error.clone());

        let expected_result = Err(FilingDayReaderError::FailedDocumentRead {
            key: BERKSHIRE_KEY.to_owned(),
            source: error,
        });

        let (result, _) = run(&stores).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_the_day_when_the_read_of_a_submissions_file_fails() {
        let mut stores = sample_stores();
        let error = ReadError::Backend(BackendError::failed_operation("read timed out"));
        stores.documents.submissions = FakeStore::failing(APPLE_SUBMISSIONS_KEY, error.clone());

        let expected_result = Err(FilingDayReaderError::FailedDocumentRead {
            key: APPLE_SUBMISSIONS_KEY.to_owned(),
            source: error,
        });

        let (result, _) = run(&stores).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_list_a_submissions_file_in_the_inputs_when_its_sic_is_empty() {
        let mut stores = sample_stores();
        stores.documents.submissions = FakeStore::new(&[(APPLE_SUBMISSIONS_KEY, br#"{"sic":""}"#)]);

        let expected_result = true;

        let (result, _) = run(&stores).await;
        let result = result
            .expect("Given a sample day whose documents all parse, the read should always succeed")
            .inputs
            .contains(&InputDocument::new(
                key(APPLE_SUBMISSIONS_KEY),
                Sha256Digest::of(br#"{"sic":""}"#),
            ));

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_no_industry_when_the_sic_breaks_a_rule_of_an_industry_code() {
        let mut stores = sample_stores();
        stores.documents.submissions =
            FakeStore::new(&[(APPLE_SUBMISSIONS_KEY, br#"{"sic":"35 71"}"#)]);

        let expected_result = vec![None, None, None];

        let (_, sent) = run(&stores).await;
        let result: Vec<Option<StoredIndustry>> =
            sent.into_iter().map(|input| input.industry).collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_no_industry_when_the_sic_is_not_a_string() {
        let mut stores = sample_stores();
        stores.documents.submissions =
            FakeStore::new(&[(APPLE_SUBMISSIONS_KEY, br#"{"sic":3571}"#)]);

        let expected_result = vec![None, None, None];

        let (_, sent) = run(&stores).await;
        let result: Vec<Option<StoredIndustry>> =
            sent.into_iter().map(|input| input.industry).collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_the_day_when_the_store_holds_no_daily_index() {
        let mut stores = sample_stores();
        stores.documents.daily_indexes = FakeStore::new(&[]);

        let expected_result = Err(FilingDayReaderError::MissingDailyIndex {
            key: DAILY_INDEX_KEY.to_owned(),
        });

        let (result, _) = run(&stores).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_the_day_when_the_daily_index_does_not_parse() {
        let mut stores = sample_stores();
        stores.documents.daily_indexes = FakeStore::new(&[(DAILY_INDEX_KEY, b"{}")]);

        let expected_result = Err(FilingDayReaderError::InvalidDailyIndex {
            key: DAILY_INDEX_KEY.to_owned(),
            source: FormIndexError::InvalidJsonIndex {
                reason: "invalid type: map, expected a sequence at line 1 column 0".to_owned(),
            },
        });

        let (result, _) = run(&stores).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_the_day_when_a_submissions_file_does_not_parse() {
        let mut stores = sample_stores();
        stores.documents.submissions = FakeStore::new(&[(APPLE_SUBMISSIONS_KEY, br#"{"sic":"#)]);

        let expected_result = Err(FilingDayReaderError::InvalidSubmissions {
            key: APPLE_SUBMISSIONS_KEY.to_owned(),
            source: StoredSubmissionsError::InvalidSubmissionsJson {
                reason: "EOF while parsing a value at line 1 column 7".to_owned(),
            },
        });

        let (result, _) = run(&stores).await;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_closed_channel_when_the_receiver_is_gone() {
        let stores = sample_stores();
        let (sender, receiver) = sync_channel(8);
        drop(receiver);

        let expected_result = Err(FilingDayReaderError::ClosedChannel);

        let result = tokio::runtime::Runtime::new()
            .expect("Given a test process, a runtime should always start")
            .block_on(read_filing_day(
                DAY,
                &stores.documents,
                &stores.notes_industries,
                &sender,
            ));

        assert_eq!(result, expected_result);
    }
}
