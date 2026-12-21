//! # Pipeline Coverage Integration Test
//!
//! Runs the extract pipeline against SEC EDGAR, from `ValidateCikFormat` to
//! `StoreCompanyFacts`, and measures how many companies pass.
//!
//! ## Running
//! ```sh
//! # Run both tests sequentially with live output
//! cargo test -p sec --test it -- pipeline_coverage:: --ignored --nocapture --test-threads=1
//! ```
//!
//! The S&P 500 test writes about 469 documents of several MB each under
//! `$TMPDIR/arkad-pipeline-coverage`. A second run replaces the same keys.

mod builder;
mod constants;
// The test builds its client the same way the binaries do. `#[path]` compiles their shared file
// into this test as a private module.
#[path = "../../../src/bin/shared/sec_client.rs"]
mod sec_client;

use std::collections::HashMap;
use std::io::Write;

use futures_util::StreamExt;

use builder::{Pipeline, raw_company_facts_writer};
use constants::{MUST_PASS_CIKS, SP500_CIKS};
use sec_client::{default_user_agent_warning, sec_client};

/// Writes directly to stderr, bypassing the test framework's output capture.
fn write_progress(msg: &str) {
    let _ = std::io::stderr().write_all(msg.as_bytes());
    let _ = std::io::stderr().flush();
}

/// Looks up the company name for a CIK in the must-pass list.
///
/// Returns "Unknown" if the CIK is not in the list.
fn lookup_must_pass_name(cik: &str) -> &str {
    MUST_PASS_CIKS
        .iter()
        .find(|(c, _)| *c == cik)
        .map_or("Unknown", |(_, name)| name)
}

/// Minimum number of S&P 500 companies whose Company Facts the pipeline fetches and stores.
const MINIMUM_STORED_THRESHOLD: usize = 450;

// ---------------------------------------------------------------------------
// Clean end-to-end test — mirrors the production binary
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
#[ignore = "Hits the live SEC API for must-pass companies (~10 seconds)"]
async fn should_succeed_for_must_pass_companies() {
    let sec_client = sec_client().expect(
        "Given ARKAD_SEC_USER_AGENT is unset, empty or SEC-formatted, building the client should succeed",
    );
    if let Some(warning) = default_user_agent_warning(&sec_client) {
        write_progress(&format!("Warning: {warning}\n"));
    }
    let repository = raw_company_facts_writer();
    let ciks: Vec<&str> = MUST_PASS_CIKS.iter().map(|(cik, _)| *cik).collect();
    let stream_results: Vec<_> = futures_util::stream::iter(ciks.iter())
        .map(|cik| {
            let client = sec_client.clone();
            let repository = repository.clone();
            async move {
                (
                    *cik,
                    Pipeline::builder()
                        .cik(*cik)
                        .sec_client(client)
                        .repository(repository)
                        .build()
                        .run()
                        .await,
                )
            }
        })
        .buffer_unordered(10)
        .collect()
        .await;

    let expected_result: Vec<String> = vec![];

    let result: Vec<String> = stream_results
        .iter()
        .filter_map(|(cik, r)| {
            r.as_ref().err().map(|e| {
                let name = lookup_must_pass_name(cik);
                format!("{name} (CIK {cik}): {e}")
            })
        })
        .collect();

    assert_eq!(result, expected_result);
}

// ---------------------------------------------------------------------------
// Diagnostic test — live progress, per-CIK errors, aggregated breakdown
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
#[ignore = "Hits the live SEC API for all S&P 500 CIKs (~3 minutes)"]
async fn should_store_company_facts_for_sp500_companies() {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let sec_client = sec_client().expect(
        "Given ARKAD_SEC_USER_AGENT is unset, empty or SEC-formatted, building the client should succeed",
    );
    if let Some(warning) = default_user_agent_warning(&sec_client) {
        write_progress(&format!("Warning: {warning}\n"));
    }
    let repository = raw_company_facts_writer();
    let ciks: Vec<&str> = SP500_CIKS.to_vec();
    let total = ciks.len();
    let completed = AtomicUsize::new(0);
    let successes = AtomicUsize::new(0);
    let failures: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

    let expected_result = true;

    futures_util::stream::iter(ciks.iter())
        .for_each_concurrent(10, |cik| {
            let completed = &completed;
            let successes = &successes;
            let failures = &failures;
            let client = sec_client.clone();
            let repository = repository.clone();
            async move {
                let result = Pipeline::builder()
                    .cik(*cik)
                    .sec_client(client)
                    .repository(repository)
                    .build()
                    .run()
                    .await;
                let n = completed.fetch_add(1, Ordering::Relaxed) + 1;
                match result {
                    Ok(()) => {
                        successes.fetch_add(1, Ordering::Relaxed);
                        write_progress(&format!("[{n:>4}/{total}] CIK {cik} ✓\n"));
                    }
                    Err(e) => {
                        write_progress(&format!("[{n:>4}/{total}] CIK {cik} ✗\n"));
                        failures
                            .lock()
                            .expect("Mutex should not be poisoned")
                            .push(((*cik).to_string(), e.to_string()));
                    }
                }
            }
        })
        .await;

    let success_count = successes.load(Ordering::Relaxed);
    let failure_list = failures.into_inner().expect("Mutex should not be poisoned");

    write_progress(&format!(
        "\n{}\nPipeline Coverage: {success_count}/{total} passed ({} failed)\n{}\n",
        "=".repeat(60),
        failure_list.len(),
        "=".repeat(60),
    ));

    if !failure_list.is_empty() {
        write_progress("\nFailed CIKs:\n");
        for (cik, error_chain) in &failure_list {
            write_progress(&format!("\n  CIK {cik}:\n    {error_chain}\n"));
        }

        // Counts the XBRL fields that Transform reports as missing. It prints nothing while the
        // stream ends before Transform, and counts again once Transform runs in the stream.
        let mut field_counts: HashMap<String, usize> = HashMap::new();
        for (_, error_chain) in &failure_list {
            if let Some(start) = error_chain.find("Missing fields: [\"") {
                let fields_start = start + "Missing fields: [\"".len();
                if let Some(end) = error_chain[fields_start..].find("\"]") {
                    let fields_str = &error_chain[fields_start..fields_start + end];
                    for field in fields_str.split("\", \"") {
                        *field_counts.entry(field.to_string()).or_default() += 1;
                    }
                }
            }
        }
        if !field_counts.is_empty() {
            let mut sorted: Vec<_> = field_counts.into_iter().collect();
            sorted.sort_by_key(|entry| std::cmp::Reverse(entry.1));
            write_progress("\nMissing Field Breakdown:\n");
            for (field, count) in &sorted {
                write_progress(&format!("  {count:>4}x {field}\n"));
            }
        }
    }

    write_progress(&format!(
        "\nThreshold: {success_count} >= {MINIMUM_STORED_THRESHOLD}\n"
    ));

    let result = success_count >= MINIMUM_STORED_THRESHOLD;

    assert_eq!(result, expected_result);
}
