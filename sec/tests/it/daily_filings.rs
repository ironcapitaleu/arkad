//! # `daily_filings` Tests
//!
//! Runs the `Extraction` facade that the `daily_filings` binary calls: offline against a fake SEC,
//! and for one date live.
//!
//! ## External Dependencies
//!
//! - `www.sec.gov` and `data.sec.gov`: the daily index of [`live::DATE`], and the folders and the
//!   `submissions` files of its filings
//!
//! The live test is `#[ignore]`. Run it with
//! `cargo test -p sec --test it -- daily_filings:: --ignored`.

/// Runs the facade offline, with a fake SEC client and stores in a temp dir.
mod run_loop {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use jiff::civil::Date;
    use pretty_assertions::assert_eq;
    use sec::implementations::extraction::{
        DailyFilingsRepositories, DailyRunSummary, Extraction, FailedDailyRun, RunEvent,
        SubmissionsMode, Unit,
    };
    use sec::shared::raw_document::RawDocument;
    use sec::tests::fixtures::sample_http_client::sample_sec_client::routing::RoutingSecClient;
    use serde_json::{Value, json};
    use storage::implementations::repository::filesystem::FilesystemRepository;
    use tempfile::TempDir;
    use uuid::Uuid;

    const INDEX_URL: &str =
        "https://www.sec.gov/Archives/edgar/daily-index/2026/QTR4/index.20261026.json";
    const QTR4_LISTING_URL: &str =
        "https://www.sec.gov/Archives/edgar/daily-index/2026/QTR4/index.json";
    const QTR4_LISTING: &[u8] = br#"{"directory":{"item":[{"name":"index.20261026.json"}]}}"#;
    const DAILY_INDEX: &[u8] = br#"[
{"cik":"3545","companyName":"ALCO STORES INC","formType":"10-Q","dateFiled":"20261026","fileName":"edgar/data/3545/0000003545-26-000047.txt"}
]"#;
    const FOLDER_INDEX_URL: &str =
        "https://www.sec.gov/Archives/edgar/data/3545/000000354526000047/index.json";
    const FOLDER_INDEX: &[u8] = br#"{"directory":{"item":[{"name":"alco-20260908_htm.xml"},{"name":"alco-20260908_lab.xml"}]}}"#;
    const INSTANCE_URL: &str =
        "https://www.sec.gov/Archives/edgar/data/3545/000000354526000047/alco-20260908_htm.xml";
    const LABEL_FILE_URL: &str =
        "https://www.sec.gov/Archives/edgar/data/3545/000000354526000047/alco-20260908_lab.xml";
    const SUBMISSIONS_URL: &str = "https://data.sec.gov/submissions/CIK0000003545.json";
    const SUBMISSIONS: &[u8] = br#"{"cik":"3545","name":"ALCO STORES INC","filings":{"recent":{"accessionNumber":["0000003545-26-000047"],"filingDate":["2026-10-26"],"form":["10-Q"]}}}"#;

    fn date(value: &str) -> Date {
        value
            .parse()
            .expect("Given a hardcoded valid date, parsing should always succeed")
    }

    /// Returns a client that serves the index of 2026-10-26 with one 10-Q, its folder, its two
    /// files, and the `submissions` file of its company. Every other URL answers 404.
    fn sec_client_with_folder(folder_index: &[(u16, &str, &[u8])]) -> RoutingSecClient {
        RoutingSecClient::new()
            .route(INDEX_URL, 200, "application/octet-stream", DAILY_INDEX)
            .route(QTR4_LISTING_URL, 200, "application/json", QTR4_LISTING)
            .route_sequence(FOLDER_INDEX_URL, folder_index)
            .route(INSTANCE_URL, 200, "text/xml", b"<xbrl/>")
            .route(LABEL_FILE_URL, 200, "text/xml", b"<labels/>")
            .route(SUBMISSIONS_URL, 200, "application/json", SUBMISSIONS)
    }

    /// The index of 2026-10-26 with a 10-Q and a 10-Q/A of the same company.
    const DAILY_INDEX_WITH_TWO_FILINGS: &[u8] = br#"[
{"cik":"3545","companyName":"ALCO STORES INC","formType":"10-Q","dateFiled":"20261026","fileName":"edgar/data/3545/0000003545-26-000047.txt"},
{"cik":"3545","companyName":"ALCO STORES INC","formType":"10-Q/A","dateFiled":"20261026","fileName":"edgar/data/3545/0000003545-26-000048.txt"}
]"#;

    /// The folder and the files of the 10-Q/A of [`DAILY_INDEX_WITH_TWO_FILINGS`].
    const SECOND_FOLDER_INDEX_URL: &str =
        "https://www.sec.gov/Archives/edgar/data/3545/000000354526000048/index.json";
    const SECOND_INSTANCE_URL: &str =
        "https://www.sec.gov/Archives/edgar/data/3545/000000354526000048/alco-20260908_htm.xml";
    const SECOND_LABEL_FILE_URL: &str =
        "https://www.sec.gov/Archives/edgar/data/3545/000000354526000048/alco-20260908_lab.xml";

    /// The index of 2026-10-26 with three filings of the same company.
    const DAILY_INDEX_WITH_THREE_FILINGS: &[u8] = br#"[
{"cik":"3545","companyName":"ALCO STORES INC","formType":"10-Q","dateFiled":"20261026","fileName":"edgar/data/3545/0000003545-26-000047.txt"},
{"cik":"3545","companyName":"ALCO STORES INC","formType":"10-Q/A","dateFiled":"20261026","fileName":"edgar/data/3545/0000003545-26-000048.txt"},
{"cik":"3545","companyName":"ALCO STORES INC","formType":"10-K","dateFiled":"20261026","fileName":"edgar/data/3545/0000003545-26-000049.txt"}
]"#;

    /// The folder and the files of the 10-K of [`DAILY_INDEX_WITH_THREE_FILINGS`].
    const THIRD_FOLDER_INDEX_URL: &str =
        "https://www.sec.gov/Archives/edgar/data/3545/000000354526000049/index.json";
    const THIRD_INSTANCE_URL: &str =
        "https://www.sec.gov/Archives/edgar/data/3545/000000354526000049/alco-20260908_htm.xml";
    const THIRD_LABEL_FILE_URL: &str =
        "https://www.sec.gov/Archives/edgar/data/3545/000000354526000049/alco-20260908_lab.xml";

    /// The wait before the second attempt of the slow first machine. It is long enough for the
    /// other machines to finish in a filesystem store on a loaded runner.
    const SLOW_RETRY_DELAY: Duration = Duration::from_secs(2);

    /// Returns a client that serves [`DAILY_INDEX_WITH_THREE_FILINGS`], answers the folder of the
    /// first filing with `first_folder_index`, and answers the folders of the second and the third
    /// filing with `other_folder_index`.
    fn sec_client_with_three_filings(
        first_folder_index: &[(u16, &str, &[u8])],
        other_folder_index: (u16, &str, &[u8]),
    ) -> RoutingSecClient {
        let (status, content_type, body) = other_folder_index;
        RoutingSecClient::new()
            .route(
                INDEX_URL,
                200,
                "application/octet-stream",
                DAILY_INDEX_WITH_THREE_FILINGS,
            )
            .route(QTR4_LISTING_URL, 200, "application/json", QTR4_LISTING)
            .route_sequence(FOLDER_INDEX_URL, first_folder_index)
            .route(INSTANCE_URL, 200, "text/xml", b"<xbrl/>")
            .route(LABEL_FILE_URL, 200, "text/xml", b"<labels/>")
            .route(SECOND_FOLDER_INDEX_URL, status, content_type, body)
            .route(SECOND_INSTANCE_URL, 200, "text/xml", b"<xbrl/>")
            .route(SECOND_LABEL_FILE_URL, 200, "text/xml", b"<labels/>")
            .route(THIRD_FOLDER_INDEX_URL, status, content_type, body)
            .route(THIRD_INSTANCE_URL, 200, "text/xml", b"<xbrl/>")
            .route(THIRD_LABEL_FILE_URL, 200, "text/xml", b"<labels/>")
            .route(SUBMISSIONS_URL, 200, "application/json", SUBMISSIONS)
    }

    /// Runs 2026-10-26 with `sec_client`, two machines in flight, and [`SLOW_RETRY_DELAY`]
    /// before a second attempt, and passes each event to `observer`.
    async fn run_two_in_flight_with_slow_retry(
        sec_client: RoutingSecClient,
        observer: impl Fn(&Unit, RunEvent<'_>) + Send + Sync + 'static,
    ) -> DailyRunSummary {
        Extraction::incremental()
            .daily_filings()
            .dates([date("2026-10-26")])
            .as_of(date("2026-10-28"))
            .sec_client(sec_client)
            .repositories(repositories(&temporary_root()))
            .retry_delays([SLOW_RETRY_DELAY])
            .in_flight(2)
            .run(observer)
            .await
    }

    /// The index of 2026-10-26 with a 10-Q of each of two companies.
    const DAILY_INDEX_WITH_TWO_COMPANIES: &[u8] = br#"[
{"cik":"3545","companyName":"ALCO STORES INC","formType":"10-Q","dateFiled":"20261026","fileName":"edgar/data/3545/0000003545-26-000047.txt"},
{"cik":"320193","companyName":"APPLE INC","formType":"10-Q","dateFiled":"20261026","fileName":"edgar/data/320193/0000320193-26-000001.txt"}
]"#;
    const SECOND_SUBMISSIONS_URL: &str = "https://data.sec.gov/submissions/CIK0000320193.json";
    const SECOND_SUBMISSIONS: &[u8] = br#"{"cik":"320193","name":"APPLE INC","filings":{"recent":{"accessionNumber":["0000320193-26-000001"],"filingDate":["2026-10-26"],"form":["10-Q"]}}}"#;

    fn sec_client() -> RoutingSecClient {
        sec_client_with_folder(&[(200, "application/json", FOLDER_INDEX)])
    }

    fn temporary_root() -> TempDir {
        TempDir::new().expect(
            "Given a writable system temp directory, creating a directory in it should always succeed",
        )
    }

    fn repositories(root: &TempDir) -> DailyFilingsRepositories {
        DailyFilingsRepositories {
            daily_index: FilesystemRepository::builder()
                .writer()
                .document_type::<RawDocument<_>>()
                .root(root.path())
                .build()
                .into(),
            filing_index: FilesystemRepository::builder()
                .writer()
                .document_type::<RawDocument<_>>()
                .root(root.path())
                .build()
                .into(),
            instance: FilesystemRepository::builder()
                .writer()
                .document_type::<RawDocument<_>>()
                .root(root.path())
                .build()
                .into(),
            labels: FilesystemRepository::builder()
                .writer()
                .document_type::<RawDocument<_>>()
                .root(root.path())
                .build()
                .into(),
            calculations: FilesystemRepository::builder()
                .writer()
                .document_type::<RawDocument<_>>()
                .root(root.path())
                .build()
                .into(),
            submissions: FilesystemRepository::builder()
                .writer()
                .document_type::<RawDocument<_>>()
                .root(root.path())
                .build()
                .into(),
        }
    }

    /// Runs `dates` with the stores under `root`, `as_of` on 2026-10-28, and no wait between
    /// attempts, and passes each event to `observer`.
    async fn run_observed(
        root: &TempDir,
        dates: &[Date],
        sec_client: &RoutingSecClient,
        observer: impl Fn(&Unit, RunEvent<'_>) + Send + Sync + 'static,
    ) -> DailyRunSummary {
        Extraction::incremental()
            .execution_id(Uuid::from_u128(7))
            .daily_filings()
            .dates(dates.iter().copied())
            .as_of(date("2026-10-28"))
            .sec_client(sec_client.clone())
            .repositories(repositories(root))
            .retry_delays([Duration::ZERO, Duration::ZERO])
            .run(observer)
            .await
    }

    /// Runs `dates` as `run_observed` does, without an observer, in a new temp dir.
    async fn run_offline(dates: &[Date], sec_client: &RoutingSecClient) -> DailyRunSummary {
        run_offline_in(&temporary_root(), dates, sec_client).await
    }

    /// Runs `dates` as `run_observed` does, without an observer.
    async fn run_offline_in(
        root: &TempDir,
        dates: &[Date],
        sec_client: &RoutingSecClient,
    ) -> DailyRunSummary {
        run_observed(root, dates, sec_client, |_, _| {}).await
    }

    const LOCK_EXPECT: &str = "Given an observer that never panics while it holds the lock, the lock should never be poisoned";

    /// Reads the metadata file at `file` under `root` as JSON.
    fn stored_metadata(root: &TempDir, file: &str) -> Value {
        serde_json::from_slice(
            &std::fs::read(root.path().join(file)).expect(
                "Given a run that stored the document, its metadata file should always exist",
            ),
        )
        .expect("Given a metadata file that the store wrote, it should always parse as JSON")
    }

    /// Runs `dates` as `run_offline` does, and returns the unit and the kind of each error.
    async fn reported_errors(dates: &[Date], sec_client: &RoutingSecClient) -> Vec<Value> {
        run_reporting_errors(dates, sec_client).await.0
    }

    /// Runs `dates` as `run_offline` does, and returns the unit and the kind of each error, and
    /// the summary.
    async fn run_reporting_errors(
        dates: &[Date],
        sec_client: &RoutingSecClient,
    ) -> (Vec<Value>, DailyRunSummary) {
        let errors = Arc::new(Mutex::new(Vec::new()));
        let observed_errors = Arc::clone(&errors);
        let summary = run_observed(&temporary_root(), dates, sec_client, move |unit, event| {
            if let RunEvent::Error(_, kind) = event {
                observed_errors
                    .lock()
                    .expect(LOCK_EXPECT)
                    .push(json!({ "context": unit, "kind": kind.to_string() }));
            }
        })
        .await;
        let errors = errors.lock().expect(LOCK_EXPECT).clone();
        (errors, summary)
    }

    /// Returns the detection outcome of each date, and for each date the counts of stored
    /// filings, unextractable filings, failed filings, and stored `submissions` files.
    fn outcomes(summary: &DailyRunSummary) -> Vec<Value> {
        summary
            .entries()
            .iter()
            .map(|entry| {
                json!({
                    "detection": entry["detection"],
                    "stored": entry["filings"]["stored"],
                    "unextractable": entry["filings"]["unextractable"].as_array().map(Vec::len),
                    "failed": entry["filings"]["failed"].as_array().map(Vec::len),
                    "submissions_stored": entry["submissions"]["stored"],
                })
            })
            .collect()
    }

    #[tokio::test]
    async fn should_store_the_filing_and_its_company_when_the_date_has_an_index() {
        let dates = [date("2026-10-26")];
        let sec_client = sec_client();

        let expected_result = vec![json!({
            "detection": "processed",
            "stored": 1,
            "unextractable": 0,
            "failed": 0,
            "submissions_stored": 1,
        })];

        let result = outcomes(&run_offline(&dates, &sec_client).await);

        assert_eq!(result, expected_result);
    }

    /// The stored XBRL instance of the 10-Q of 2026-10-26, under the storage root.
    const STORED_INSTANCE: &str = "sec/filings/CIK0000003545/0000003545-26-000047/instance.xml";

    /// Runs 2026-10-26 once with `sec_client()` in `root`, so the store holds its filing.
    async fn store_first_run(root: &TempDir) {
        let _ = run_offline_in(root, &[date("2026-10-26")], &sec_client()).await;
    }

    #[tokio::test]
    async fn should_request_only_the_daily_index_and_submissions_when_a_stored_date_runs_again() {
        let root = temporary_root();
        store_first_run(&root).await;
        let second_client = sec_client();
        let _ = run_offline_in(&root, &[date("2026-10-26")], &second_client).await;

        let expected_result =
            BTreeMap::from([(INDEX_URL.to_string(), 1), (SUBMISSIONS_URL.to_string(), 1)]);

        let result = second_client.inner.request_counts.per_key();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_request_the_filing_but_not_submissions_when_a_new_date_runs_without_submissions()
     {
        let root = temporary_root();
        let sec_client = sec_client();
        let submissions = SubmissionsMode::Skip;

        let expected_result = BTreeMap::from([
            (INDEX_URL.to_string(), 1),
            (FOLDER_INDEX_URL.to_string(), 1),
            (INSTANCE_URL.to_string(), 1),
            (LABEL_FILE_URL.to_string(), 1),
        ]);

        let _ = Extraction::incremental()
            .daily_filings()
            .dates([date("2026-10-26")])
            .as_of(date("2026-10-28"))
            .sec_client(sec_client.clone())
            .repositories(repositories(&root))
            .submissions(submissions)
            .run(|_, _| {})
            .await;
        let result = sec_client.inner.request_counts.per_key();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_request_only_the_daily_index_when_a_stored_date_runs_again_without_submissions()
    {
        let root = temporary_root();
        store_first_run(&root).await;
        let second_client = sec_client();
        let submissions = SubmissionsMode::Skip;

        let expected_result = BTreeMap::from([(INDEX_URL.to_string(), 1)]);

        let _ = Extraction::incremental()
            .daily_filings()
            .dates([date("2026-10-26")])
            .as_of(date("2026-10-28"))
            .sec_client(second_client.clone())
            .repositories(repositories(&root))
            .submissions(submissions)
            .run(|_, _| {})
            .await;
        let result = second_client.inner.request_counts.per_key();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_list_the_filing_as_already_stored_when_a_stored_date_runs_again() {
        let root = temporary_root();
        store_first_run(&root).await;
        let summary = run_offline_in(&root, &[date("2026-10-26")], &sec_client()).await;

        let expected_result = json!({
            "selected": 1,
            "stored": 0,
            "already_stored": 1,
            "skipped_unextractable": 0,
            "unextractable": [],
            "failed": [],
        });

        let result = summary.entries()[0]["filings"].clone();

        assert_eq!(result, expected_result);
    }

    /// The stored label file of the 10-Q of 2026-10-26, under the storage root.
    const STORED_LABEL_FILE: &str = "sec/filings/CIK0000003545/0000003545-26-000047/lab.xml";

    /// The stored folder index of the 10-Q of 2026-10-26, under the storage root.
    const STORED_FOLDER_INDEX: &str = "sec/filings/CIK0000003545/0000003545-26-000047/index.json";

    /// Runs 2026-10-26 twice in one store, and calls `change` with the storage root between the
    /// runs. Returns the filing counts of the second run.
    async fn second_run_after(change: impl FnOnce(&std::path::Path)) -> Value {
        let root = temporary_root();
        store_first_run(&root).await;
        change(root.path());
        let summary = run_offline_in(&root, &[date("2026-10-26")], &sec_client()).await;
        summary.entries()[0]["filings"].clone()
    }

    /// Runs 2026-10-26 twice in one store, and overwrites the stored `file` with `bytes` between
    /// the runs. Returns the filing counts of the second run.
    async fn second_run_after_overwriting(file: &str, bytes: &[u8]) -> Value {
        second_run_after(|root| {
            std::fs::write(root.join(file), bytes).expect(
                "Given a file that the first run stored, overwriting it should always succeed",
            );
        })
        .await
    }

    /// Runs 2026-10-26 twice in one store, and removes each stored file of `files` between the
    /// runs. Returns the filing counts of the second run.
    async fn second_run_after_removing(files: &[&str]) -> Value {
        second_run_after(|root| {
            for file in files {
                std::fs::remove_file(root.join(file)).expect(
                    "Given a file that the first run stored, removing it should always succeed",
                );
            }
        })
        .await
    }

    #[tokio::test]
    async fn should_fetch_the_filing_again_when_the_stored_instance_fails_the_sha256_check() {
        // The same 7 bytes as the stored `<xbrl/>`, so the size check passes and the SHA-256 check
        // fails.
        let bytes = b"<xbrX/>";

        let expected_result = json!({
            "selected": 1,
            "stored": 1,
            "already_stored": 0,
            "skipped_unextractable": 0,
            "unextractable": [],
            "failed": [],
        });

        let result = second_run_after_overwriting(STORED_INSTANCE, bytes).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fetch_the_filing_again_when_the_stored_instance_fails_the_size_check() {
        let bytes = b"<xbrl-corrupt/>";

        let expected_result = json!({
            "selected": 1,
            "stored": 1,
            "already_stored": 0,
            "skipped_unextractable": 0,
            "unextractable": [],
            "failed": [],
        });

        let result = second_run_after_overwriting(STORED_INSTANCE, bytes).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fetch_the_filing_again_when_the_stored_label_file_fails_the_sha256_check() {
        // The same 9 bytes as the stored `<labels/>`, so the size check passes and the SHA-256
        // check fails.
        let bytes = b"<labelX/>";

        let expected_result = json!({
            "selected": 1,
            "stored": 1,
            "already_stored": 0,
            "skipped_unextractable": 0,
            "unextractable": [],
            "failed": [],
        });

        let result = second_run_after_overwriting(STORED_LABEL_FILE, bytes).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fetch_the_filing_again_when_the_stored_label_file_is_missing() {
        let files = [STORED_LABEL_FILE];

        let expected_result = json!({
            "selected": 1,
            "stored": 1,
            "already_stored": 0,
            "skipped_unextractable": 0,
            "unextractable": [],
            "failed": [],
        });

        let result = second_run_after_removing(&files).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fetch_the_filing_again_when_the_stored_label_file_and_folder_index_are_missing()
    {
        let files = [STORED_LABEL_FILE, STORED_FOLDER_INDEX];

        let expected_result = json!({
            "selected": 1,
            "stored": 1,
            "already_stored": 0,
            "skipped_unextractable": 0,
            "unextractable": [],
            "failed": [],
        });

        let result = second_run_after_removing(&files).await;

        assert_eq!(result, expected_result);
    }

    /// A folder with an XBRL instance and no label file.
    const FOLDER_INDEX_WITHOUT_LABEL_FILE: &[u8] =
        br#"{"directory":{"item":[{"name":"alco-20260908_htm.xml"}]}}"#;

    #[tokio::test]
    async fn should_request_only_the_daily_index_and_submissions_when_a_stored_filing_without_a_label_file_runs_again()
     {
        let root = temporary_root();
        let dates = [date("2026-10-26")];
        let folder = [(200, "application/json", FOLDER_INDEX_WITHOUT_LABEL_FILE)];
        let _ = run_offline_in(&root, &dates, &sec_client_with_folder(&folder)).await;
        let second_client = sec_client_with_folder(&folder);
        let _ = run_offline_in(&root, &dates, &second_client).await;

        let expected_result =
            BTreeMap::from([(INDEX_URL.to_string(), 1), (SUBMISSIONS_URL.to_string(), 1)]);

        let result = second_client.inner.request_counts.per_key();

        assert_eq!(result, expected_result);
    }

    /// A folder with an XBRL instance and a calculation file.
    const FOLDER_INDEX_WITH_CALCULATION_FILE: &[u8] = br#"{"directory":{"item":[{"name":"alco-20260908_htm.xml"},{"name":"alco-20260908_cal.xml"}]}}"#;
    const CALCULATION_FILE_URL: &str =
        "https://www.sec.gov/Archives/edgar/data/3545/000000354526000047/alco-20260908_cal.xml";

    /// The stored calculation file of the 10-Q of 2026-10-26, under the storage root.
    const STORED_CALCULATION_FILE: &str = "sec/filings/CIK0000003545/0000003545-26-000047/cal.xml";

    /// Runs 2026-10-26 twice in one store with a folder that lists a calculation file, and calls
    /// `change` with the path of the stored calculation file between the runs. Returns how often the
    /// second run requests the calculation file.
    async fn calculation_file_requests_after(
        change: impl FnOnce(&std::path::Path) -> std::io::Result<()>,
    ) -> Option<usize> {
        let root = temporary_root();
        let dates = [date("2026-10-26")];
        let folder = [(200, "application/json", FOLDER_INDEX_WITH_CALCULATION_FILE)];
        let client = || {
            sec_client_with_folder(&folder).route(CALCULATION_FILE_URL, 200, "text/xml", b"<cal/>")
        };
        let _ = run_offline_in(&root, &dates, &client()).await;
        change(&root.path().join(STORED_CALCULATION_FILE))
            .expect("Given a file that the first run stored, changing it should always succeed");
        let second_client = client();
        let _ = run_offline_in(&root, &dates, &second_client).await;
        second_client
            .inner
            .request_counts
            .per_key()
            .get(CALCULATION_FILE_URL)
            .copied()
    }

    #[tokio::test]
    async fn should_fetch_the_calculation_file_again_when_the_stored_file_is_missing() {
        let expected_result = Some(1);

        let result = calculation_file_requests_after(|file| std::fs::remove_file(file)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fetch_the_calculation_file_again_when_the_stored_file_fails_the_sha256_check() {
        // The same 6 bytes as the stored `<cal/>`, so the size check passes and the SHA-256 check
        // fails.
        let expected_result = Some(1);

        let result = calculation_file_requests_after(|file| std::fs::write(file, b"<caX/>")).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_not_fetch_the_calculation_file_again_when_the_stored_file_is_intact() {
        let expected_result = None;

        let result = calculation_file_requests_after(|_| Ok(())).await;

        assert_eq!(result, expected_result);
    }

    /// A folder with a label file and no XBRL instance, so its filing is unextractable.
    const FOLDER_INDEX_WITHOUT_INSTANCE: &[u8] =
        br#"{"directory":{"item":[{"name":"alco-20260908_lab.xml"}]}}"#;

    /// Returns a client that serves the index of 2026-10-26 with two filings of one company: the
    /// 10-Q with its files, and the 10-Q/A, whose folder holds no XBRL instance.
    fn sec_client_with_an_unextractable_filing() -> RoutingSecClient {
        RoutingSecClient::new()
            .route(
                INDEX_URL,
                200,
                "application/octet-stream",
                DAILY_INDEX_WITH_TWO_FILINGS,
            )
            .route(QTR4_LISTING_URL, 200, "application/json", QTR4_LISTING)
            .route(FOLDER_INDEX_URL, 200, "application/json", FOLDER_INDEX)
            .route(INSTANCE_URL, 200, "text/xml", b"<xbrl/>")
            .route(LABEL_FILE_URL, 200, "text/xml", b"<labels/>")
            .route(SUBMISSIONS_URL, 200, "application/json", SUBMISSIONS)
            .route(
                SECOND_FOLDER_INDEX_URL,
                200,
                "application/json",
                FOLDER_INDEX_WITHOUT_INSTANCE,
            )
    }

    /// Runs 2026-10-26 twice in one store, with a new client of
    /// `sec_client_with_an_unextractable_filing` each time. Returns the second client and the
    /// summary of the second run.
    async fn second_run_of_a_date_with_an_unextractable_filing()
    -> (RoutingSecClient, DailyRunSummary) {
        let root = temporary_root();
        let dates = [date("2026-10-26")];
        let _ = run_offline_in(&root, &dates, &sec_client_with_an_unextractable_filing()).await;
        let second_client = sec_client_with_an_unextractable_filing();
        let summary = run_offline_in(&root, &dates, &second_client).await;
        (second_client, summary)
    }

    #[tokio::test]
    async fn should_request_no_folder_again_when_a_date_with_an_unextractable_filing_runs_again() {
        let (second_client, _) = second_run_of_a_date_with_an_unextractable_filing().await;

        let expected_result =
            BTreeMap::from([(INDEX_URL.to_string(), 1), (SUBMISSIONS_URL.to_string(), 1)]);

        let result = second_client.inner.request_counts.per_key();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_list_the_unextractable_filing_as_skipped_when_its_date_runs_again() {
        let (_, summary) = second_run_of_a_date_with_an_unextractable_filing().await;

        let expected_result = json!({
            "selected": 2,
            "stored": 0,
            "already_stored": 1,
            "skipped_unextractable": 1,
            "unextractable": [],
            "failed": [],
        });

        let result = summary.entries()[0]["filings"].clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fetch_the_filing_again_when_its_stored_folder_index_lists_an_instance() {
        let root = temporary_root();
        let dates = [date("2026-10-26")];
        // The first run stores the folder index, then gets 404 for the instance.
        let client_without_instance = RoutingSecClient::new()
            .route(INDEX_URL, 200, "application/octet-stream", DAILY_INDEX)
            .route(QTR4_LISTING_URL, 200, "application/json", QTR4_LISTING)
            .route(FOLDER_INDEX_URL, 200, "application/json", FOLDER_INDEX)
            .route(SUBMISSIONS_URL, 200, "application/json", SUBMISSIONS);
        let _ = run_offline_in(&root, &dates, &client_without_instance).await;

        let expected_result = json!({
            "selected": 1,
            "stored": 1,
            "already_stored": 0,
            "skipped_unextractable": 0,
            "unextractable": [],
            "failed": [],
        });

        let result =
            run_offline_in(&root, &dates, &sec_client()).await.entries()[0]["filings"].clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_a_closed_day_as_empty_when_a_later_index_exists() {
        let dates = [date("2026-10-25"), date("2026-10-26")];
        let sec_client = sec_client();

        let expected_result = vec!["empty", "processed"];

        let result: Vec<String> = run_offline(&dates, &sec_client)
            .await
            .entries()
            .iter()
            .map(|entry| entry["detection"].as_str().unwrap_or_default().to_string())
            .collect();

        assert_eq!(result, expected_result);
    }

    /// Returns `sec_client()` with a daily index that answers 503 once, then the index.
    fn sec_client_with_an_unavailable_index_once() -> RoutingSecClient {
        RoutingSecClient::new()
            .route_sequence(
                INDEX_URL,
                &[
                    (503, "text/html", b""),
                    (200, "application/octet-stream", DAILY_INDEX),
                ],
            )
            .route(QTR4_LISTING_URL, 200, "application/json", QTR4_LISTING)
            .route(FOLDER_INDEX_URL, 200, "application/json", FOLDER_INDEX)
            .route(INSTANCE_URL, 200, "text/xml", b"<xbrl/>")
            .route(LABEL_FILE_URL, 200, "text/xml", b"<labels/>")
            .route(SUBMISSIONS_URL, 200, "application/json", SUBMISSIONS)
    }

    #[tokio::test]
    async fn should_process_the_date_when_the_daily_index_answers_503_once() {
        let dates = [date("2026-10-26")];
        let sec_client = sec_client_with_an_unavailable_index_once();

        let expected_result = vec![json!({
            "detection": "processed",
            "stored": 1,
            "unextractable": 0,
            "failed": 0,
            "submissions_stored": 1,
        })];

        let result = outcomes(&run_offline(&dates, &sec_client).await);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_report_a_retried_error_with_the_date_when_the_daily_index_answers_503_once() {
        let dates = [date("2026-10-26")];
        let sec_client = sec_client_with_an_unavailable_index_once();

        let expected_result =
            vec![json!({ "context": { "date": "2026-10-26" }, "kind": "retried" })];

        let result = reported_errors(&dates, &sec_client).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_store_the_filing_when_the_sec_answers_503_once() {
        let dates = [date("2026-10-26")];
        let sec_client = sec_client_with_folder(&[
            (503, "text/html", b""),
            (200, "application/json", FOLDER_INDEX),
        ]);

        let expected_result = Ok(());

        let result = run_offline(&dates, &sec_client).await.result();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_the_filing_and_still_store_the_company_when_every_attempt_gets_503() {
        let dates = [date("2026-10-26")];
        let sec_client = sec_client_with_folder(&[(503, "text/html", b"")]);

        let expected_result = vec![json!({
            "detection": "processed",
            "stored": 0,
            "unextractable": 0,
            "failed": 1,
            "submissions_stored": 1,
        })];

        let result = outcomes(&run_offline(&dates, &sec_client).await);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_ok_when_the_only_filing_has_no_instance() {
        let dates = [date("2026-10-26")];
        let sec_client = sec_client_with_folder(&[(
            200,
            "application/json",
            br#"{"directory":{"item":[{"name":"alco-20260908.htm"}]}}"#,
        )]);

        let expected_result = Ok(());

        let result = run_offline(&dates, &sec_client).await.result();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_the_run_when_the_folder_holds_two_instances() {
        let dates = [date("2026-10-26")];
        let sec_client = sec_client_with_folder(&[(
            200,
            "application/json",
            br#"{"directory":{"item":[{"name":"a_htm.xml"},{"name":"b_htm.xml"}]}}"#,
        )]);

        let expected_result = Err(FailedDailyRun {
            failures: 1,
            missing_daily_indexes: 0,
            dates: 1,
        });

        let result = run_offline(&dates, &sec_client).await.result();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_recent_missing_indexes_as_pending_when_the_first_date_has_an_index() {
        let dates = [date("2026-10-26"), date("2026-10-27"), date("2026-10-28")];
        let sec_client = sec_client();

        let expected_result = vec!["processed", "pending", "pending"];

        let result: Vec<String> = run_offline(&dates, &sec_client)
            .await
            .entries()
            .iter()
            .map(|entry| entry["detection"].as_str().unwrap_or_default().to_string())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_the_run_when_the_first_date_has_no_index() {
        let dates = [date("2026-10-27"), date("2026-10-28")];
        let sec_client = sec_client();

        let expected_result = Err(FailedDailyRun {
            failures: 1,
            missing_daily_indexes: 1,
            dates: 2,
        });

        let result = run_offline(&dates, &sec_client).await.result();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_run_one_submissions_machine_when_two_filings_share_a_company() {
        let dates = [date("2026-10-26")];
        let sec_client = RoutingSecClient::new()
            .route(
                INDEX_URL,
                200,
                "application/octet-stream",
                DAILY_INDEX_WITH_TWO_FILINGS,
            )
            .route(QTR4_LISTING_URL, 200, "application/json", QTR4_LISTING)
            .route(SUBMISSIONS_URL, 200, "application/json", SUBMISSIONS);

        let expected_result = json!({ "companies": 1, "stored": 1, "failed": [] });

        let result = run_offline(&dates, &sec_client).await.entries()[0]["submissions"].clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_report_a_retried_and_a_failed_error_with_the_filing_when_a_503_is_followed_by_a_404()
     {
        let dates = [date("2026-10-26")];
        let sec_client =
            sec_client_with_folder(&[(503, "text/html", b""), (404, "text/html", b"")]);

        let expected_result = vec![
            json!({
                "context": { "date": "2026-10-26", "accession_number": "0000003545-26-000047" },
                "kind": "retried",
            }),
            json!({
                "context": { "date": "2026-10-26", "accession_number": "0000003545-26-000047" },
                "kind": "failed",
            }),
        ];

        let result = reported_errors(&dates, &sec_client).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_report_pending_with_the_date_when_a_recent_index_is_missing() {
        let dates = [date("2026-10-26"), date("2026-10-27")];
        let sec_client = sec_client();

        let expected_result = vec![json!({
            "context": { "date": "2026-10-27" },
            "kind": "pending",
        })];

        let result = reported_errors(&dates, &sec_client).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_report_unextractable_with_the_filing_when_the_folder_has_no_instance() {
        let dates = [date("2026-10-26")];
        let sec_client = sec_client_with_folder(&[(
            200,
            "application/json",
            br#"{"directory":{"item":[{"name":"alco-20260908.htm"}]}}"#,
        )]);

        let expected_result = vec![json!({
            "context": { "date": "2026-10-26", "accession_number": "0000003545-26-000047" },
            "kind": "unextractable",
        })];

        let result = reported_errors(&dates, &sec_client).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_daily_index_as_the_input_of_a_stored_filing() {
        let root = temporary_root();
        let dates = [date("2026-10-26")];
        let sec_client = sec_client();
        let metadata_file = "sec/filings/CIK0000003545/0000003545-26-000047/instance.xml.meta.json";

        let expected_result = json!([{
            "key": "sec/daily-index/index.20261026.json",
            "sha256": "693b37a9d99201ef56d5fc3333ce0d12bc6ead890745d8dee9941cacb4fcb827",
        }]);

        run_offline_in(&root, &dates, &sec_client).await;
        let result = stored_metadata(&root, metadata_file)["inputs"].clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_same_daily_index_as_the_input_of_the_folder_index_and_the_instance() {
        let root = temporary_root();
        let dates = [date("2026-10-26")];
        let sec_client = sec_client();
        let metadata_files = [
            "sec/filings/CIK0000003545/0000003545-26-000047/index.json.meta.json",
            "sec/filings/CIK0000003545/0000003545-26-000047/instance.xml.meta.json",
        ];

        let expected_result = json!([
            [{
                "key": "sec/daily-index/index.20261026.json",
                "sha256": "693b37a9d99201ef56d5fc3333ce0d12bc6ead890745d8dee9941cacb4fcb827",
            }],
            [{
                "key": "sec/daily-index/index.20261026.json",
                "sha256": "693b37a9d99201ef56d5fc3333ce0d12bc6ead890745d8dee9941cacb4fcb827",
            }],
        ]);

        run_offline_in(&root, &dates, &sec_client).await;
        let result: Value = metadata_files
            .iter()
            .map(|file| stored_metadata(&root, file)["inputs"].clone())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_no_input_for_the_stored_submissions_of_a_run() {
        let root = temporary_root();
        let dates = [date("2026-10-26")];
        let sec_client = sec_client();
        let metadata_file = "sec/submissions/CIK0000003545.json.meta.json";

        let expected_result = json!([]);

        run_offline_in(&root, &dates, &sec_client).await;
        let result = stored_metadata(&root, metadata_file)["inputs"].clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_record_the_incremental_ingestion_mode_for_every_document_type_of_a_run() {
        let root = temporary_root();
        let dates = [date("2026-10-26")];
        let sec_client = sec_client();
        let metadata_files = [
            "sec/daily-index/index.20261026.json.meta.json",
            "sec/filings/CIK0000003545/0000003545-26-000047/instance.xml.meta.json",
            "sec/filings/CIK0000003545/0000003545-26-000047/lab.xml.meta.json",
            "sec/submissions/CIK0000003545.json.meta.json",
        ];

        let expected_result = json!(["incremental", "incremental", "incremental", "incremental"]);

        run_offline_in(&root, &dates, &sec_client).await;
        let result: Value = metadata_files
            .iter()
            .map(|file| stored_metadata(&root, file)["ingestion_mode"].clone())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_run_each_date_once_oldest_first_when_the_dates_are_unsorted_and_repeated() {
        let dates = [date("2026-10-27"), date("2026-10-26"), date("2026-10-27")];
        let sec_client = sec_client();

        let expected_result = json!(["2026-10-26", "2026-10-27"]);

        let result: Value = run_offline(&dates, &sec_client)
            .await
            .entries()
            .iter()
            .map(|entry| entry["date"].clone())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_run_one_filing_at_a_time_when_in_flight_is_one() {
        let root = temporary_root();
        let dates = [date("2026-10-26")];
        let sec_client = RoutingSecClient::new()
            .route(
                INDEX_URL,
                200,
                "application/octet-stream",
                DAILY_INDEX_WITH_TWO_FILINGS,
            )
            .route(QTR4_LISTING_URL, 200, "application/json", QTR4_LISTING)
            .route(FOLDER_INDEX_URL, 200, "application/json", FOLDER_INDEX)
            .route(INSTANCE_URL, 200, "text/xml", b"<xbrl/>")
            .route(LABEL_FILE_URL, 200, "text/xml", b"<labels/>")
            .route(
                SECOND_FOLDER_INDEX_URL,
                200,
                "application/json",
                FOLDER_INDEX,
            )
            .route(SECOND_INSTANCE_URL, 200, "text/xml", b"<xbrl/>")
            .route(SECOND_LABEL_FILE_URL, 200, "text/xml", b"<labels/>")
            .route(SUBMISSIONS_URL, 200, "application/json", SUBMISSIONS);
        let filing_events = Arc::new(Mutex::new(Vec::new()));
        let observed_filings = Arc::clone(&filing_events);
        let observer = move |unit: &Unit, _: RunEvent<'_>| {
            if let Unit::Filing {
                accession_number, ..
            } = unit
            {
                observed_filings
                    .lock()
                    .expect(LOCK_EXPECT)
                    .push(accession_number.to_string());
            }
        };

        let expected_result = vec!["0000003545-26-000047", "0000003545-26-000048"];

        Extraction::incremental()
            .daily_filings()
            .dates(dates)
            .as_of(date("2026-10-28"))
            .sec_client(sec_client)
            .repositories(repositories(&root))
            .retry_delays([Duration::ZERO, Duration::ZERO])
            .in_flight(1)
            .run(observer)
            .await;
        let mut result = filing_events.lock().expect(LOCK_EXPECT).clone();
        result.dedup();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_start_a_later_filing_while_an_earlier_filing_waits_for_its_retry() {
        let sec_client = sec_client_with_three_filings(
            &[
                (503, "text/html", b""),
                (200, "application/json", FOLDER_INDEX),
            ],
            (200, "application/json", FOLDER_INDEX),
        );
        let stored_filings = Arc::new(Mutex::new(Vec::new()));
        let observed_filings = Arc::clone(&stored_filings);
        let observer = move |unit: &Unit, event: RunEvent<'_>| {
            if let (
                Unit::Filing {
                    accession_number, ..
                },
                RunEvent::Item(item),
            ) = (unit, event)
                && item.state_name == "Store Filing Documents"
                && item.event.to_string() == "state_completed"
            {
                observed_filings
                    .lock()
                    .expect(LOCK_EXPECT)
                    .push(accession_number.to_string());
            }
        };

        let expected_result = vec![
            "0000003545-26-000048",
            "0000003545-26-000049",
            "0000003545-26-000047",
        ];

        run_two_in_flight_with_slow_retry(sec_client, observer).await;
        let result = stored_filings.lock().expect(LOCK_EXPECT).clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_list_the_failed_filings_in_index_order_when_the_first_filing_fails_last() {
        let sec_client =
            sec_client_with_three_filings(&[(503, "text/html", b"")], (404, "text/html", b""));

        let expected_result = json!([
            "0000003545-26-000047",
            "0000003545-26-000048",
            "0000003545-26-000049",
        ]);

        let summary = run_two_in_flight_with_slow_retry(sec_client, |_, _| {}).await;
        let result: Value = summary.entries()[0]["filings"]["failed"]
            .as_array()
            .map(|failed| {
                failed
                    .iter()
                    .map(|filing| filing["accession_number"].clone())
                    .collect()
            })
            .unwrap_or_default();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_list_the_failed_companies_in_index_order_when_the_first_company_fails_last() {
        let sec_client = RoutingSecClient::new()
            .route(
                INDEX_URL,
                200,
                "application/octet-stream",
                DAILY_INDEX_WITH_TWO_COMPANIES,
            )
            .route(QTR4_LISTING_URL, 200, "application/json", QTR4_LISTING)
            .route(SUBMISSIONS_URL, 503, "text/html", b"")
            .route(SECOND_SUBMISSIONS_URL, 404, "text/html", b"");

        let expected_result = json!(["0000003545", "0000320193"]);

        let summary = run_two_in_flight_with_slow_retry(sec_client, |_, _| {}).await;
        let result: Value = summary.entries()[0]["submissions"]["failed"]
            .as_array()
            .map(|failed| {
                failed
                    .iter()
                    .map(|company| company["cik"].clone())
                    .collect()
            })
            .unwrap_or_default();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_run_one_submissions_machine_at_a_time_when_in_flight_is_one() {
        let root = temporary_root();
        let dates = [date("2026-10-26")];
        let sec_client = RoutingSecClient::new()
            .route(
                INDEX_URL,
                200,
                "application/octet-stream",
                DAILY_INDEX_WITH_TWO_COMPANIES,
            )
            .route(QTR4_LISTING_URL, 200, "application/json", QTR4_LISTING)
            .route(SUBMISSIONS_URL, 200, "application/json", SUBMISSIONS)
            .route(
                SECOND_SUBMISSIONS_URL,
                200,
                "application/json",
                SECOND_SUBMISSIONS,
            );
        let company_events = Arc::new(Mutex::new(Vec::new()));
        let observed_companies = Arc::clone(&company_events);
        let observer = move |unit: &Unit, _: RunEvent<'_>| {
            if let Unit::Company { cik, .. } = unit {
                observed_companies
                    .lock()
                    .expect(LOCK_EXPECT)
                    .push(cik.to_string());
            }
        };

        let expected_result = vec!["0000003545", "0000320193"];

        Extraction::incremental()
            .daily_filings()
            .dates(dates)
            .as_of(date("2026-10-28"))
            .sec_client(sec_client)
            .repositories(repositories(&root))
            .retry_delays([Duration::ZERO, Duration::ZERO])
            .in_flight(1)
            .run(observer)
            .await;
        let mut result = company_events.lock().expect(LOCK_EXPECT).clone();
        result.dedup();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_report_every_event_of_a_date_before_the_next_date_starts() {
        let dates = [date("2026-10-26"), date("2026-10-27")];
        let sec_client = sec_client();
        let event_dates = Arc::new(Mutex::new(Vec::new()));
        let observed_dates = Arc::clone(&event_dates);
        let observer = move |unit: &Unit, _: RunEvent<'_>| {
            let unit_date = match unit {
                Unit::Date(date) | Unit::Filing { date, .. } | Unit::Company { date, .. } => *date,
                _ => Date::MIN,
            };
            observed_dates.lock().expect(LOCK_EXPECT).push(unit_date);
        };

        let expected_result = vec![date("2026-10-26"), date("2026-10-27")];

        run_observed(&temporary_root(), &dates, &sec_client, observer).await;
        let mut result = event_dates.lock().expect(LOCK_EXPECT).clone();
        result.dedup();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_record_one_execution_id_for_every_document_type_of_a_run() {
        let root = temporary_root();
        let dates = [date("2026-10-26")];
        let sec_client = sec_client();
        let metadata_files = [
            "sec/daily-index/index.20261026.json.meta.json",
            "sec/filings/CIK0000003545/0000003545-26-000047/instance.xml.meta.json",
            "sec/filings/CIK0000003545/0000003545-26-000047/lab.xml.meta.json",
            "sec/submissions/CIK0000003545.json.meta.json",
        ];

        let expected_result = json!([
            "00000000-0000-0000-0000-000000000007",
            "00000000-0000-0000-0000-000000000007",
            "00000000-0000-0000-0000-000000000007",
            "00000000-0000-0000-0000-000000000007",
        ]);

        run_offline_in(&root, &dates, &sec_client).await;
        let result: Value = metadata_files
            .iter()
            .map(|file| stored_metadata(&root, file)["execution_id"].clone())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_report_a_retried_error_and_store_the_filing_when_a_503_is_followed_by_a_200() {
        let dates = [date("2026-10-26")];
        let sec_client = sec_client_with_folder(&[
            (503, "text/html", b""),
            (200, "application/json", FOLDER_INDEX),
        ]);

        let expected_result = json!({
            "errors": [{
                "context": { "date": "2026-10-26", "accession_number": "0000003545-26-000047" },
                "kind": "retried",
            }],
            "stored": 1,
        });

        let (errors, summary) = run_reporting_errors(&dates, &sec_client).await;
        let result =
            json!({ "errors": errors, "stored": summary.entries()[0]["filings"]["stored"] });

        assert_eq!(result, expected_result);
    }
}

/// Runs the facade for one past date against the live SEC, as the binary does.
mod live {
    use jiff::civil::Date;
    use pretty_assertions::assert_eq;
    use sec::implementations::extraction::{DailyFilingsRepositories, Extraction};
    use sec::shared::http_client::implementations::reqwest_client::ReqwestClient;
    use sec::shared::http_client::implementations::sec_client::SecClient;
    use sec::shared::raw_document::RawDocument;
    use sec::shared::raw_source::RawSource;
    use sec::shared::user_agent::UserAgent;
    use serde_json::json;
    use storage::implementations::repository::filesystem::{FilesystemRepository, Write};
    use tempfile::TempDir;

    /// A past weekday with few filings, so the test stays short: the Friday after Thanksgiving
    /// 2025. A run of it took 10 s on 2026-11-01.
    pub const DATE: &str = "2025-11-28";

    fn sec_client() -> SecClient {
        let user_agent = UserAgent::new("ArkadTest admin@example.com")
            .expect("A hardcoded SEC-format string should always validate");
        let http_client = ReqwestClient::new(user_agent)
            .expect("Given a validated user agent, building the HTTP client fails only if the TLS backend cannot initialize");
        SecClient::new(http_client)
    }

    fn writer<S: RawSource>(root: &TempDir) -> FilesystemRepository<Write, RawDocument<S>> {
        FilesystemRepository::builder()
            .writer()
            .document_type::<RawDocument<S>>()
            .root(root.path())
            .build()
    }

    fn repositories(root: &TempDir) -> DailyFilingsRepositories {
        DailyFilingsRepositories {
            daily_index: writer(root).into(),
            filing_index: writer(root).into(),
            instance: writer(root).into(),
            labels: writer(root).into(),
            calculations: writer(root).into(),
            submissions: writer(root).into(),
        }
    }

    #[tokio::test]
    #[ignore = "Runs a date against the live SEC archive and API"]
    async fn should_store_filings_and_submissions_files_when_a_past_weekday_runs_live() {
        let root = TempDir::new().expect(
            "Given a writable system temp directory, creating a directory in it should always succeed",
        );
        let date: Date = DATE
            .parse()
            .expect("Given a hardcoded valid date, parsing should always succeed");

        let expected_result = json!({
            "detection": "processed",
            "stored_a_filing": true,
            "stored_a_submissions_file": true,
        });

        let summary = Extraction::incremental()
            .daily_filings()
            .dates([date])
            // The first date of a run is never pending, so `as_of` does not change this run.
            .as_of(date)
            .sec_client(sec_client())
            .repositories(repositories(&root))
            .run(|_, _| {})
            .await;
        let entry = &summary.entries()[0];
        let result = json!({
            "detection": entry["detection"],
            "stored_a_filing": entry["filings"]["stored"].as_u64() > Some(0),
            "stored_a_submissions_file": entry["submissions"]["stored"].as_u64() > Some(0),
        });

        assert_eq!(result, expected_result);
    }
}
