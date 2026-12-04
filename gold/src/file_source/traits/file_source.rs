//! # File Source Port
//!
//! Provides the [`FileSource`] trait.

use async_trait::async_trait;

use crate::file_source::{FilePage, FileSourceError};

/// Gives the rows of the files table, one page at a time.
///
/// The export calls [`FileSource::page`] with `None` first, then with each
/// [`FilePage::next_page_token`], until a page has no next token. A source returns each row once
/// over all pages, in any order.
///
/// [`TableDataSource`](crate::file_source::TableDataSource) reads the table through the `BigQuery`
/// API. The tests use a fake source that holds the rows in memory.
#[async_trait]
pub trait FileSource: Send + Sync {
    /// Returns the page that the token names, or the first page if the token is `None`.
    ///
    /// # Errors
    ///
    /// Returns a [`FileSourceError`] if the source cannot read the page.
    async fn page(&self, page_token: Option<&str>) -> Result<FilePage, FileSourceError>;
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::{AlwaysFailingFileSource, FakeFileSource, fixture_rows};

    #[tokio::test]
    async fn should_name_the_next_page_when_the_first_page_holds_fewer_rows_than_the_source() {
        let source = FakeFileSource::new(fixture_rows(), 3);

        let expected_result = Some("3".to_owned());

        let result = source
            .page(None)
            .await
            .expect("Given a fake source, the read of the first page should always succeed")
            .next_page_token;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_error_of_the_source_when_the_read_fails() {
        let source = AlwaysFailingFileSource;

        let expected_result = Some(FileSourceError::FailedTableRead {
            table: "project.dataset.files".to_owned(),
            reason: "Simulated network error".to_owned(),
        });

        let result = source.page(None).await.err();

        assert_eq!(result, expected_result);
    }
}
