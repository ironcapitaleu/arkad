//! # Fake File Sources
//!
//! Provides the [`FakeFileSource`], which pages through rows in memory, and the
//! [`AlwaysFailingFileSource`].

use async_trait::async_trait;

use crate::file_source::{FilePage, FileRow, FileSource, FileSourceError};

/// A [`FileSource`] that returns its rows in pages of a fixed size.
///
/// The token of a page is the index of its first row, as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeFileSource {
    rows: Vec<FileRow>,
    page_size: usize,
}

impl FakeFileSource {
    /// Creates a source that returns the rows in pages of at most `page_size` rows.
    #[must_use]
    pub const fn new(rows: Vec<FileRow>, page_size: usize) -> Self {
        Self { rows, page_size }
    }
}

#[async_trait]
impl FileSource for FakeFileSource {
    async fn page(&self, page_token: Option<&str>) -> Result<FilePage, FileSourceError> {
        let start: usize = page_token.map_or(0, |token| {
            token
                .parse()
                .expect("Given a token that this fake wrote, the token should be a number")
        });
        let end = (start + self.page_size).min(self.rows.len());
        Ok(FilePage {
            rows: self.rows[start..end].to_vec(),
            next_page_token: (end < self.rows.len()).then(|| end.to_string()),
        })
    }
}

/// A [`FileSource`] whose read of each page fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlwaysFailingFileSource;

#[async_trait]
impl FileSource for AlwaysFailingFileSource {
    async fn page(&self, _page_token: Option<&str>) -> Result<FilePage, FileSourceError> {
        Err(FileSourceError::FailedTableRead {
            table: "project.dataset.files".to_owned(),
            reason: "Simulated network error".to_owned(),
        })
    }
}
