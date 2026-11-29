//! # Temporary File
//!
//! Provides the hidden temporary file that a write fills and syncs before it moves the file to its
//! key.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::fs::{self, File, OpenOptions};
use tokio::io::AsyncWriteExt;

use crate::implementations::repository::filesystem::error::{
    FailedFilesystemOperation, FilesystemOperation,
};

/// Counter that gives every temporary file of this process a distinct name.
static TEMPORARY_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Number of names [`create_temporary_file`] tries before it reports a name clash.
///
/// A clash needs a second process with the same process ID, or a file left by a crashed process.
const MAX_TEMPORARY_FILE_ATTEMPTS: u32 = 16;

/// Prefix of the name of every temporary file.
const TEMPORARY_FILE_PREFIX: &str = ".";

/// Suffix of the name of every temporary file.
const TEMPORARY_FILE_SUFFIX: &str = ".tmp";

/// Returns whether a file name has the form of a temporary file: a hidden name that ends in `.tmp`.
pub fn is_temporary_file_name(name: &str) -> bool {
    name.len() > TEMPORARY_FILE_PREFIX.len() + TEMPORARY_FILE_SUFFIX.len()
        && name.starts_with(TEMPORARY_FILE_PREFIX)
        && name.ends_with(TEMPORARY_FILE_SUFFIX)
}

/// Writes bytes to a new temporary file beside the target and syncs them to disk.
///
/// Returns the path of the temporary file. If a step fails, the function removes the file.
pub async fn write_temporary_file(
    target: &Path,
    bytes: &[u8],
) -> Result<PathBuf, FailedFilesystemOperation> {
    let (temporary, mut file) = create_temporary_file(target).await?;
    let result = write_and_sync(&mut file, &temporary, bytes).await;
    drop(file);

    match result {
        Ok(()) => Ok(temporary),
        Err(error) => {
            remove_temporary_file(&temporary).await;
            Err(error)
        }
    }
}

/// Creates a new temporary file beside the target and opens it for writing.
///
/// Opens the file only if no file exists at its path, so two writers never share one temporary
/// file. If the path exists, the function tries the next name.
async fn create_temporary_file(
    target: &Path,
) -> Result<(PathBuf, File), FailedFilesystemOperation> {
    let mut attempt = 1;
    loop {
        let temporary = temporary_path(target);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .await
        {
            Ok(file) => return Ok((temporary, file)),
            Err(error)
                if error.kind() == io::ErrorKind::AlreadyExists
                    && attempt < MAX_TEMPORARY_FILE_ATTEMPTS =>
            {
                attempt += 1;
            }
            Err(error) => {
                return Err(FailedFilesystemOperation::from_io(
                    FilesystemOperation::CreateFile,
                    &temporary,
                    &error,
                ));
            }
        }
    }
}

/// Writes all bytes to the file and syncs them to disk.
///
/// The flush comes before the sync because tokio reports an error from its last buffered write
/// only to a flush, not to a sync.
async fn write_and_sync(
    file: &mut File,
    path: &Path,
    bytes: &[u8],
) -> Result<(), FailedFilesystemOperation> {
    let write_error =
        |error| FailedFilesystemOperation::from_io(FilesystemOperation::Write, path, &error);
    file.write_all(bytes).await.map_err(write_error)?;
    file.flush().await.map_err(write_error)?;
    file.sync_all().await.map_err(|error| {
        FailedFilesystemOperation::from_io(FilesystemOperation::Sync, path, &error)
    })
}

/// Removes a temporary file that a write no longer needs.
pub async fn remove_temporary_file(temporary: &Path) {
    // Deviation: the removal result is ignored. The caller reports the result of its write, and a
    // listing skips the hidden name of a temporary file that stays.
    let _ = fs::remove_file(temporary).await;
}

/// Returns a hidden path beside the target that no other write of this process uses.
fn temporary_path(target: &Path) -> PathBuf {
    let counter = TEMPORARY_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);

    let mut file_name = OsString::from(TEMPORARY_FILE_PREFIX);
    file_name.push(target.file_name().unwrap_or_default());
    file_name.push(format!(
        ".{}.{counter}{TEMPORARY_FILE_SUFFIX}",
        process::id()
    ));

    target.with_file_name(file_name)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::{assert_eq, assert_ne};

    use super::*;

    #[test]
    fn should_place_the_temporary_file_beside_the_target_for_a_target_path() {
        let target = Path::new("/data/arkad/sec/CIK0000320193.json");

        let expected_result = Some(Path::new("/data/arkad/sec"));

        let path = temporary_path(target);
        let result = path.parent();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_distinct_paths_for_two_calls_with_one_target() {
        let target = Path::new("/data/arkad/sec/CIK0000320193.json");

        let first_path = temporary_path(target);

        let result = temporary_path(target);

        assert_ne!(result, first_path);
    }

    #[test]
    fn should_return_true_for_the_name_of_a_temporary_path() {
        let target = Path::new("/data/arkad/sec/part-0.parquet");
        let name = temporary_path(target)
            .file_name()
            .expect("Given a target with a file name, the temporary path should always have one")
            .to_string_lossy()
            .into_owned();

        let expected_result = true;

        let result = is_temporary_file_name(&name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_false_when_the_name_is_not_hidden() {
        let name = "part-0.tmp";

        let expected_result = false;

        let result = is_temporary_file_name(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_false_when_the_hidden_name_does_not_end_in_tmp() {
        let name = ".part-0.parquet";

        let expected_result = false;

        let result = is_temporary_file_name(name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_false_when_the_name_is_only_the_prefix_and_the_suffix() {
        let name = ".tmp";

        let expected_result = false;

        let result = is_temporary_file_name(name);

        assert_eq!(result, expected_result);
    }
}
