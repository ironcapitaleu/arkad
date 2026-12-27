//! # Last Report
//!
//! Provides [`last_report()`], which reads the plausibility report of the release that the pointer
//! names.
//!
//! ## Modules
//!
//! - [`last_report_error`]: The [`LastReportError`] of a failed read.

use bytes::Bytes;
use data_quality::PlausibilityReport;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::constants::{PLAUSIBILITY_NAME, POINTER_NAME};
use super::release_object_name;
use crate::release_store::ReleaseReader;

pub mod last_report_error;

pub use last_report_error::LastReportError;

/// The fields of the pointer that name the folder of the release.
#[derive(Deserialize)]
struct Pointer {
    as_of: String,
    build_id: String,
}

/// Returns the plausibility report of the release that `latest.json` names, or `None` if no
/// pointer exists or its release has no report.
///
/// Call it before [`export()`](super::export), which replaces the pointer.
///
/// # Errors
///
/// Returns:
/// - [`LastReportError::FailedObjectRead`] if the store cannot read an object.
/// - [`LastReportError::InvalidReleaseObject`] if the pointer or the report is not the expected
///   JSON.
pub async fn last_report<R>(store: &R) -> Result<Option<PlausibilityReport>, LastReportError>
where
    R: ReleaseReader + ?Sized,
{
    let Some(bytes) = store.get(POINTER_NAME).await? else {
        return Ok(None);
    };
    let pointer: Pointer = parse(POINTER_NAME, &bytes)?;
    let name = release_object_name(&pointer.as_of, &pointer.build_id, PLAUSIBILITY_NAME);
    let report = store.get(&name).await?;
    report.map(|bytes| parse(&name, &bytes)).transpose()
}

/// Parses the bytes of the object as JSON.
fn parse<T: DeserializeOwned>(object: &str, bytes: &Bytes) -> Result<T, LastReportError> {
    serde_json::from_slice(bytes).map_err(|error| LastReportError::InvalidReleaseObject {
        object: object.to_owned(),
        reason: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::release_store::{ReleaseObject, ReleaseStore, ReleaseStoreError};
    use crate::tests::fixtures::RecordingReleaseStore;

    async fn store_with(objects: &[(&str, &str)]) -> RecordingReleaseStore {
        let store = RecordingReleaseStore::new();
        for (name, body) in objects {
            store
                .put(ReleaseObject {
                    name: (*name).to_owned(),
                    bytes: Bytes::copy_from_slice(body.as_bytes()),
                    content_type: "application/json",
                    cache_control: None,
                })
                .await
                .expect("Given a recording store, the write should always succeed");
        }
        store
    }

    #[tokio::test]
    async fn should_return_the_report_when_the_pointer_names_its_release() {
        let store = store_with(&[
            (
                "latest.json",
                r#"{"as_of": "2026-12-04", "build_id": "run_1"}"#,
            ),
            (
                "releases/2026-12-04-run_1/plausibility.json",
                r#"{"checks": {}}"#,
            ),
        ])
        .await;

        let expected_result = Ok(Some(PlausibilityReport { checks: [].into() }));

        let result = last_report(&store).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_none_when_the_last_release_has_no_report() {
        let store = store_with(&[(
            "latest.json",
            r#"{"as_of": "2026-12-04", "build_id": "run_1"}"#,
        )])
        .await;

        let expected_result = Ok(None);

        let result = last_report(&store).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_none_when_the_store_has_no_pointer() {
        let store = RecordingReleaseStore::new();

        let expected_result = Ok(None);

        let result = last_report(&store).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_the_store_cannot_read_the_pointer() {
        let store = RecordingReleaseStore::failing_on("latest.json");

        let expected_result = Err(LastReportError::FailedObjectRead(
            ReleaseStoreError::FailedObjectRead {
                object: "latest.json".to_owned(),
                reason: "Simulated read error".to_owned(),
            },
        ));

        let result = last_report(&store).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_report_when_it_is_not_json() {
        let name = "releases/2026-12-04-run_1/plausibility.json";
        let store = store_with(&[
            (
                "latest.json",
                r#"{"as_of": "2026-12-04", "build_id": "run_1"}"#,
            ),
            (name, "{"),
        ])
        .await;

        let expected_result = Some(name.to_owned());

        // The reason holds the text of the JSON parser, so the test leaves it out.
        let result = match last_report(&store).await {
            Err(LastReportError::InvalidReleaseObject { object, .. }) => Some(object),
            _ => None,
        };

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_pointer_when_it_is_not_json() {
        let store = store_with(&[("latest.json", "{")]).await;

        let expected_result = Some("latest.json".to_owned());

        // The reason holds the text of the JSON parser, so the test leaves it out.
        let result = match last_report(&store).await {
            Err(LastReportError::InvalidReleaseObject { object, .. }) => Some(object),
            _ => None,
        };

        assert_eq!(result, expected_result);
    }
}
