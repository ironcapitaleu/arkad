//! # Release Archive
//!
//! Provides the [`ReleaseArchive`], the gzip-compressed tar archive of all files of a release.

use bytes::Bytes;
use flate2::Compression;
use flate2::write::GzEncoder;
use tar::{Builder, EntryType, Header};

use super::ExportError;
use super::constants::ARCHIVE_FILE_MODE;

/// The gzip-compressed tar archive of all files of a release, built in memory.
///
/// Each file sits at the path that the frontend serves, such as `companies/0000320193.json`.
/// Each entry has the time 0 and the mode `0644`, so the same files in the same order give the
/// same bytes.
pub struct ReleaseArchive {
    builder: Builder<GzEncoder<Vec<u8>>>,
}

impl ReleaseArchive {
    /// Creates an empty archive.
    #[must_use]
    pub fn new() -> Self {
        Self {
            builder: Builder::new(GzEncoder::new(Vec::new(), Compression::default())),
        }
    }

    /// Adds the bytes as the file at the path.
    ///
    /// # Errors
    ///
    /// Returns [`ExportError::FailedArchiveWrite`] if the tar format cannot hold the path, such
    /// as an absolute path.
    pub fn append(&mut self, path: &str, bytes: &[u8]) -> Result<(), ExportError> {
        let mut header = Header::new_gnu();
        header.set_entry_type(EntryType::Regular);
        header.set_size(bytes.len() as u64);
        header.set_mode(ARCHIVE_FILE_MODE);
        header.set_mtime(0);
        self.builder
            .append_data(&mut header, path, bytes)
            .map_err(|error| ExportError::FailedArchiveWrite {
                reason: format!("Failed to add file '{path}': {error}"),
            })
    }

    /// Ends the archive and returns its bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ExportError::FailedArchiveWrite`] if the tar stream or the gzip stream cannot
    /// end.
    pub fn finish(self) -> Result<Bytes, ExportError> {
        let failed = |error: std::io::Error| ExportError::FailedArchiveWrite {
            reason: format!("Failed to end the archive: {error}"),
        };
        let encoder = self.builder.into_inner().map_err(failed)?;
        encoder.finish().map(Bytes::from).map_err(failed)
    }
}

impl Default for ReleaseArchive {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use flate2::read::GzDecoder;
    use pretty_assertions::assert_eq;
    use tar::Archive;

    use super::*;

    #[test]
    fn should_hold_each_file_at_its_path_when_the_archive_ends() {
        let mut archive = ReleaseArchive::new();
        archive
            .append("companies.json", b"{}")
            .expect("Given a relative path, the append should always succeed");
        archive
            .append("companies/0000320193.json", b"[]")
            .expect("Given a relative path, the append should always succeed");
        let bytes = archive
            .finish()
            .expect("Given an archive in memory, the end should always succeed");

        let expected_result = vec![
            ("companies.json".to_owned(), "{}".to_owned()),
            ("companies/0000320193.json".to_owned(), "[]".to_owned()),
        ];

        let mut reader = Archive::new(GzDecoder::new(bytes.as_ref()));
        let result: Vec<(String, String)> = reader
            .entries()
            .expect("Given an archive that `finish` wrote, its entries should always be readable")
            .map(|entry| {
                let mut entry =
                    entry.expect("Given a valid archive, each entry should be readable");
                let path = entry
                    .path()
                    .expect("Given a path that `append` wrote, the path should be readable")
                    .display()
                    .to_string();
                let mut body = String::new();
                entry
                    .read_to_string(&mut body)
                    .expect("Given a UTF-8 body, the read should always succeed");
                (path, body)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_path_is_absolute() {
        let mut archive = ReleaseArchive::new();
        let path = "/etc/passwd";
        // The end of the reason is the text of the tar library, so the test compares only the
        // start of the message.
        let start = "[FailedArchiveWrite] Failed to write the archive, Reason: 'Failed to add file '/etc/passwd': ";

        let expected_result = Some(start.to_owned());

        let result = archive.append(path, b"{}").err().map(|error| {
            error
                .to_string()
                .chars()
                .take(start.len())
                .collect::<String>()
        });

        assert_eq!(result, expected_result);
    }
}
