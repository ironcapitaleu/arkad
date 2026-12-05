//! # Company Tickers
//!
//! Copies the SEC file `company_tickers.json` to the raw store once per run, and logs the result.
//! A failed copy logs a warning and does not fail the batch, so the latest copy of an earlier run
//! stays in place.

use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use sec::implementations::company_tickers_copy::{PRODUCER_NAME, copy_company_tickers};
use sec::shared::build_info::producer;
use sec::shared::http_client::implementations::sec_client::SecClient;
use sec::shared::raw_source::RawCompanyTickers;
use sec::shared::run_fields::RunFields;
use storage::implementations::repository::filesystem::IngestionMode;
use uuid::Uuid;

use crate::run_stores::RawStore;

/// The events of the copy of `company_tickers.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanyTickersEvent {
    /// The copy wrote the dated copy and the latest copy.
    Copied,
    /// The copy failed. The latest copy of an earlier run stays in place.
    CopyFailed,
}

impl Display for CompanyTickersEvent {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Copied => write!(f, "company_tickers_copied"),
            Self::CopyFailed => write!(f, "company_tickers_copy_failed"),
        }
    }
}

/// Copies `company_tickers.json` with `sec_client` to `raw_store`, under the UTC date of `now`.
///
/// Logs an `info` event with the keys and the size if the copy succeeds, else a `warn` event with
/// the error.
pub async fn copy_company_tickers_and_log(
    sec_client: &SecClient,
    raw_store: &RawStore,
    execution_id: Uuid,
    now: Timestamp,
) {
    let date = copy_date(now);
    let run = RunFields {
        produced_at: now,
        execution_id,
        producer: producer(PRODUCER_NAME),
        ingestion_mode: IngestionMode::Incremental,
    };
    let repository = raw_store.writer::<RawCompanyTickers>();
    match copy_company_tickers(sec_client, &repository, date, run).await {
        Ok(copy) => tracing::info!(
            event = %CompanyTickersEvent::Copied,
            message = %format!("Copied 'company_tickers.json' of {date}"),
            context = %serde_json::json!({
                "execution_id": execution_id.to_string(),
                "dated_key": copy.dated_key.as_path().display().to_string(),
                "latest_key": copy.latest_key.as_path().display().to_string(),
                "bytes": copy.bytes,
            }),
        ),
        Err(error) => tracing::warn!(
            event = %CompanyTickersEvent::CopyFailed,
            message = %error,
            context = %serde_json::json!({
                "execution_id": execution_id.to_string(),
                "date": date.to_string(),
            }),
        ),
    }
}

/// Returns the UTC date of `now`, the date in the key of the dated copy.
fn copy_date(now: Timestamp) -> Date {
    TimeZone::UTC.to_datetime(now).date()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_return_the_utc_date_when_the_run_starts_after_midnight_utc() {
        let now: Timestamp = "2026-12-04T07:13:00Z"
            .parse()
            .expect("Given a hardcoded RFC 3339 time, the parse should always succeed");

        let expected_result = date(2026, 12, 4);

        let result = copy_date(now);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_copied_event_for_a_copy_that_succeeds() {
        let event = CompanyTickersEvent::Copied;

        let expected_result = "company_tickers_copied";

        let result = event.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_copy_failed_event_for_a_copy_that_fails() {
        let event = CompanyTickersEvent::CopyFailed;

        let expected_result = "company_tickers_copy_failed";

        let result = event.to_string();

        assert_eq!(result, expected_result);
    }
}
