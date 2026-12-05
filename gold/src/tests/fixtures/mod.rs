//! # Common Test Fixtures
//!
//! Provides the rows of the fixture files and fakes of the [`FileSource`] and [`ReleaseStore`]
//! ports.
//!
//! ## Modules
//!
//! - [`fake_file_source`]: The [`FakeFileSource`] that pages through rows in memory, and the
//!   [`AlwaysFailingFileSource`].
//! - [`fixture_rows`]: The rows of the eight fixture files of the six companies.
//! - [`recording_release_store`]: The [`RecordingReleaseStore`] that records each write, and can
//!   fail on one object.
//!
//! [`FileSource`]: crate::file_source::FileSource
//! [`ReleaseStore`]: crate::release_store::ReleaseStore

pub mod fake_file_source;
pub mod fixture_rows;
pub mod recording_release_store;

pub use fake_file_source::{AlwaysFailingFileSource, FakeFileSource};
pub use fixture_rows::{fixture_rows, replace_body};
pub use recording_release_store::RecordingReleaseStore;
