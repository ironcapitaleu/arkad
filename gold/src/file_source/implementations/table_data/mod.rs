//! # Table Data Source
//!
//! Provides the [`TableDataSource`], which reads the files table page by page with the method
//! `tabledata.list` of the `BigQuery` API.
//!
//! `tabledata.list` reads the stored rows of a table and runs no query, so a read bills no bytes.
//!
//! ## Modules
//!
//! - [`constants`]: The endpoint, the page size, and the columns of a read.

use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

use async_trait::async_trait;
use reqwest::{Client, RequestBuilder, StatusCode, Url};
use serde::Deserialize;
use storage::implementations::repository::gcs::AccessTokenSource;
use storage::implementations::repository::gcs::constants::{
    CONNECT_TIMEOUT, MAX_ERROR_BODY_CHARACTERS, READ_TIMEOUT,
};

use crate::file_source::{FilePage, FileRow, FileSource, FileSourceError};
use constants::{CELLS_PER_ROW, ROWS_PER_PAGE, SELECTED_FIELDS};

pub mod constants;

/// The ID of a `BigQuery` table: its project, its dataset, and its name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TableId {
    /// The ID of the project, such as `arkad-dev-516509`.
    pub project: String,
    /// The ID of the dataset.
    pub dataset: String,
    /// The name of the table, such as `files`.
    pub table: String,
}

impl Display for TableId {
    /// Writes the ID as `project.dataset.table`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.project, self.dataset, self.table)
    }
}

/// Reads the rows of the files table through the method `tabledata.list` of the `BigQuery` API.
///
/// Each request carries a token of the [`AccessTokenSource`]. The account of the token needs read
/// access to the table, such as `roles/bigquery.dataViewer` on its dataset.
#[derive(Clone)]
pub struct TableDataSource {
    http: Client,
    url: Url,
    table: TableId,
    token_source: Arc<dyn AccessTokenSource>,
}

impl TableDataSource {
    /// Creates a [`TableDataSource`] that reads the table through the `BigQuery` API at the base URL,
    /// with the tokens of the source.
    ///
    /// # Errors
    ///
    /// Returns [`FileSourceError::FailedClientCreation`] if the base URL cannot take a path, or if
    /// the HTTP client cannot start its TLS backend.
    pub fn new(
        api_url: &Url,
        table: TableId,
        token_source: Arc<dyn AccessTokenSource>,
    ) -> Result<Self, FileSourceError> {
        let failed = |reason: String| FileSourceError::FailedClientCreation {
            table: table.to_string(),
            reason,
        };
        let mut url = api_url.clone();
        url.path_segments_mut()
            .map_err(|()| failed(format!("The API URL '{api_url}' cannot take a path")))?
            .pop_if_empty()
            .extend([
                "bigquery",
                "v2",
                "projects",
                &table.project,
                "datasets",
                &table.dataset,
                "tables",
                &table.table,
                "data",
            ]);
        let http = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .build()
            .map_err(|error| failed(format!("Failed to build the HTTP client: {error}")))?;
        Ok(Self {
            http,
            url,
            table,
            token_source,
        })
    }

    /// Returns the URL of the method `tabledata.list` of the table.
    #[must_use]
    pub const fn url(&self) -> &Url {
        &self.url
    }

    /// Builds the `GET` of one page: the token, the page size, the columns, and the page token if
    /// there is one.
    fn page_request(&self, page_token: Option<&str>, token: &str) -> RequestBuilder {
        let request = self.http.get(self.url.clone()).bearer_auth(token).query(&[
            ("maxResults", ROWS_PER_PAGE.to_string()),
            ("selectedFields", SELECTED_FIELDS.to_owned()),
        ]);
        match page_token {
            Some(page_token) => request.query(&[("pageToken", page_token)]),
            None => request,
        }
    }
}

#[async_trait]
impl FileSource for TableDataSource {
    /// Asks the `BigQuery` API for one page of at most [`ROWS_PER_PAGE`] rows, with the columns of
    /// the files table.
    async fn page(&self, page_token: Option<&str>) -> Result<FilePage, FileSourceError> {
        let table = self.table.to_string();
        let token = self.token_source.access_token().await.map_err(|source| {
            FileSourceError::FailedAccessToken {
                table: table.clone(),
                source,
            }
        })?;
        let request = self.page_request(page_token, &token);
        let failed = |reason: String| FileSourceError::FailedTableRead {
            table: table.clone(),
            reason,
        };
        let response = request
            .send()
            .await
            .map_err(|error| failed(format!("The request failed: {error}")))?;
        let status = response.status();
        let body = response
            .bytes()
            .await
            .map_err(|error| failed(format!("The read of the answer failed: {error}")))?;
        if status != StatusCode::OK {
            let body: String = String::from_utf8_lossy(&body)
                .chars()
                .take(MAX_ERROR_BODY_CHARACTERS)
                .collect();
            return Err(failed(format!(
                "BigQuery answered status {} with the body {body}",
                status.as_u16()
            )));
        }
        parse_page(&body).map_err(|reason| FileSourceError::InvalidTablePage { table, reason })
    }
}

impl fmt::Debug for TableDataSource {
    /// Prints the URL and the table. The token source has no `Debug`, so it is left out.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TableDataSource")
            .field("url", &self.url.as_str())
            .field("table", &self.table)
            .finish_non_exhaustive()
    }
}

/// The JSON body of an answer of `tabledata.list`.
#[derive(Deserialize)]
struct TableDataPage {
    #[serde(rename = "pageToken")]
    page_token: Option<String>,
    #[serde(default)]
    rows: Vec<TableDataRow>,
}

/// One row of a page: its cells in the order of the selected fields.
#[derive(Deserialize)]
struct TableDataRow {
    f: Vec<TableDataCell>,
}

/// One cell of a row. `BigQuery` writes each value as a JSON string, or `null`.
#[derive(Deserialize)]
struct TableDataCell {
    v: Option<String>,
}

/// Parses the body of an answer of `tabledata.list` into a [`FilePage`], or returns the reason
/// why the body is not a page of the files table.
fn parse_page(body: &[u8]) -> Result<FilePage, String> {
    let page: TableDataPage = serde_json::from_slice(body).map_err(|error| error.to_string())?;
    let rows = page
        .rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| parse_row(row).map_err(|reason| format!("Row {index}: {reason}")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(FilePage {
        rows,
        next_page_token: page.page_token,
    })
}

/// Turns the cells of one row into a [`FileRow`].
fn parse_row(row: TableDataRow) -> Result<FileRow, String> {
    let cells: [TableDataCell; CELLS_PER_ROW] = row.f.try_into().map_err(|cells: Vec<_>| {
        format!("The row has {} cells, not {CELLS_PER_ROW}", cells.len())
    })?;
    let [path, cik, kind, schema_version, body] = cells.map(|cell| cell.v);
    let required = |value: Option<String>, name: &str| {
        value.ok_or_else(|| format!("The column '{name}' is null"))
    };
    let schema_version = schema_version
        .map(|text| {
            text.parse::<i64>()
                .map_err(|_| format!("The column 'schema_version' holds '{text}', not a number"))
        })
        .transpose()?;
    Ok(FileRow {
        path: required(path, "path")?,
        cik,
        kind: required(kind, "kind")?,
        schema_version,
        body: required(body, "body")?,
    })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::gcs::GcloudToken;

    use super::*;

    #[test]
    fn should_parse_the_rows_and_the_next_page_token_when_the_page_is_valid() {
        let body = br#"{
            "kind": "bigquery#tableDataList",
            "totalRows": "2",
            "pageToken": "BEHG2ZQ",
            "rows": [
                {"f": [{"v": "companies.json"}, {"v": null}, {"v": "companies"}, {"v": "2"}, {"v": "{}"}]},
                {"f": [{"v": "companies/0000320193.json"}, {"v": "0000320193"}, {"v": "company"}, {"v": "2"}, {"v": "{}"}]}
            ]
        }"#;

        let expected_result = Ok(FilePage {
            rows: vec![
                FileRow {
                    path: "companies.json".to_owned(),
                    cik: None,
                    kind: "companies".to_owned(),
                    schema_version: Some(2),
                    body: "{}".to_owned(),
                },
                FileRow {
                    path: "companies/0000320193.json".to_owned(),
                    cik: Some("0000320193".to_owned()),
                    kind: "company".to_owned(),
                    schema_version: Some(2),
                    body: "{}".to_owned(),
                },
            ],
            next_page_token: Some("BEHG2ZQ".to_owned()),
        });

        let result = parse_page(body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_empty_last_page_when_the_table_is_empty() {
        let body = br#"{"kind": "bigquery#tableDataList", "totalRows": "0"}"#;

        let expected_result = Ok(FilePage {
            rows: vec![],
            next_page_token: None,
        });

        let result = parse_page(body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_row_has_a_null_body() {
        let body = br#"{"rows": [{"f": [{"v": "screener.json"}, {"v": null}, {"v": "screener"}, {"v": "2"}, {"v": null}]}]}"#;

        let expected_result = Err("Row 0: The column 'body' is null".to_owned());

        let result = parse_page(body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_row_has_fewer_cells_than_the_selected_fields() {
        let body = br#"{"rows": [{"f": [{"v": "screener.json"}]}]}"#;

        let expected_result = Err("Row 0: The row has 1 cells, not 5".to_owned());

        let result = parse_page(body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_schema_version_is_not_a_number() {
        let body = br#"{"rows": [{"f": [{"v": "screener.json"}, {"v": null}, {"v": "screener"}, {"v": "two"}, {"v": "{}"}]}]}"#;

        let expected_result =
            Err("Row 0: The column 'schema_version' holds 'two', not a number".to_owned());

        let result = parse_page(body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_build_the_url_of_the_table_data_when_creating_the_source() {
        let api_url = Url::parse(constants::BIGQUERY_API_URL)
            .expect("Given the hardcoded BigQuery API URL, the parse should always succeed");
        let table = TableId {
            project: "arkad-dev-516509".to_owned(),
            dataset: "exports".to_owned(),
            table: "files".to_owned(),
        };
        let source = TableDataSource::new(&api_url, table, Arc::new(GcloudToken::new()))
            .expect("Given a valid API URL, the creation of the source should always succeed");

        let expected_result = "https://bigquery.googleapis.com/bigquery/v2/projects/arkad-dev-516509/datasets/exports/tables/files/data";

        let result = source.url().as_str();

        assert_eq!(result, expected_result);
    }

    fn source() -> TableDataSource {
        let api_url = Url::parse(constants::BIGQUERY_API_URL)
            .expect("Given the hardcoded BigQuery API URL, the parse should always succeed");
        let table = TableId {
            project: "arkad-dev-516509".to_owned(),
            dataset: "gold".to_owned(),
            table: "files".to_owned(),
        };
        TableDataSource::new(&api_url, table, Arc::new(GcloudToken::new()))
            .expect("Given a valid API URL, the creation of the source should always succeed")
    }

    #[test]
    fn should_ask_for_the_page_size_and_the_columns_when_the_read_starts_at_the_first_page() {
        let source = source();
        let page_token = None;

        let expected_result = Some(
            "maxResults=50&selectedFields=path%2Ccik%2Ckind%2Cschema_version%2Cbody".to_owned(),
        );

        let request = source
            .page_request(page_token, "token")
            .build()
            .expect("Given a valid URL and valid query pairs, the build of the request should always succeed");
        let result = request.url().query().map(str::to_owned);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_send_the_page_token_when_the_read_asks_for_a_later_page() {
        let source = source();
        let page_token = Some("BEHG2ZQ");

        let expected_result = Some(
            "maxResults=50&selectedFields=path%2Ccik%2Ckind%2Cschema_version%2Cbody&pageToken=BEHG2ZQ"
                .to_owned(),
        );

        let request = source
            .page_request(page_token, "token")
            .build()
            .expect("Given a valid URL and valid query pairs, the build of the request should always succeed");
        let result = request.url().query().map(str::to_owned);

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_table_data_source() {
        implements_auto_traits::<TableDataSource>();
    }
}
