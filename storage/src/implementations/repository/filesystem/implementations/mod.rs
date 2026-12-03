//! # Implementations
//!
//! Provides the [`FilesystemRepositoryBuilder`](builder::FilesystemRepositoryBuilder), the file
//! layout constants, and the repository ports for [`FilesystemRepository`].
//!
//! ## Modules
//!
//! - [`builder`]: The [`FilesystemRepositoryBuilder`](builder::FilesystemRepositoryBuilder) and the
//!   markers for its missing steps.
//! - [`constants`]: The constants that fix the file layout, such as
//!   [`METADATA_SUFFIX`](constants::METADATA_SUFFIX).
//! - `key_walk`: The sorted walk over the directories under a
//!   [`KeyPrefix`](crate::implementations::repository::filesystem::KeyPrefix).
//! - `list_repository`: Implements [`ListRepository`](crate::ListRepository).
//! - `read_repository`: Implements [`ReadRepository`](crate::ReadRepository).
//! - `temporary_file`: The hidden temporary file that a write fills before it moves the file to its
//!   key.
//! - `write_repository`: Implements [`WriteRepository`](crate::WriteRepository).
//!
//! [`FilesystemRepository`]: crate::implementations::repository::filesystem::FilesystemRepository

pub mod builder;
pub mod constants;
pub(crate) mod key_walk;
pub(crate) mod list_repository;
pub(crate) mod read_repository;
pub(crate) mod temporary_file;
pub(crate) mod write_repository;
