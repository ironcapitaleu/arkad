//! # Store Location
//!
//! Provides [`StoreLocation`], the place of one store that a store variable names: a local path or
//! a `gs://` bucket and prefix.

use std::path::PathBuf;
use std::str::FromStr;

use thiserror::Error;

/// The scheme that names a location in GCS.
pub const GCS_SCHEME: &str = "gs://";

/// The place of one store. The scheme of the value picks the backend.
///
/// A value that starts with `gs://` names a GCS bucket and an optional prefix, as
/// `gs://bucket/a/b`. The store writes through the GCS JSON API. A value with no scheme is a path,
/// and the store writes to the filesystem.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StoreLocation {
    /// A directory of the filesystem.
    Filesystem(PathBuf),
    /// A bucket of GCS, and the prefix of the object names under it.
    Gcs {
        /// The name of the bucket.
        bucket: String,
        /// The prefix of the object names, with no empty segment and no leading or trailing `/`.
        /// Empty for the whole bucket.
        prefix: String,
    },
}

/// The error of a value that names no valid [`StoreLocation`].
#[derive(Debug, Clone, Error, PartialEq, Eq, Hash)]
pub enum StoreLocationError {
    /// The value starts with `gs://` but names no bucket.
    #[error("[MissingBucket] Location '{location}' names no bucket after '{GCS_SCHEME}'")]
    MissingBucket {
        /// The value of the store variable.
        location: String,
    },
    /// The bucket name holds a character other than `a-z`, `0-9`, `.`, `_`, and `-`.
    #[error("[InvalidBucket] Location '{location}' names a bucket that GCS does not allow")]
    InvalidBucket {
        /// The value of the store variable.
        location: String,
    },
    /// The prefix holds an empty segment, as in `a//b`.
    #[error("[InvalidPrefix] Location '{location}' has an empty segment in its prefix")]
    InvalidPrefix {
        /// The value of the store variable.
        location: String,
    },
    /// The value has a scheme other than `gs://`, or a near miss of it, such as `GS://`, `gs:/`, or
    /// `gs//`.
    #[error("[UnsupportedScheme] Location '{location}' has a scheme other than '{GCS_SCHEME}'")]
    UnsupportedScheme {
        /// The value of the store variable.
        location: String,
    },
}

impl FromStr for StoreLocation {
    type Err = StoreLocationError;

    /// Parses the value of a store variable.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`StoreLocationError::MissingBucket`] if the value starts with `gs://` and no bucket name
    ///   follows.
    /// - [`StoreLocationError::InvalidBucket`] if the bucket name holds a character that GCS does
    ///   not allow.
    /// - [`StoreLocationError::InvalidPrefix`] if the prefix holds an empty segment.
    /// - [`StoreLocationError::UnsupportedScheme`] if the value contains `://` or starts with `gs:`
    ///   or `gs/` in any letter case, and does not start with `gs://`.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let location = || value.to_owned();
        let Some(rest) = value.strip_prefix(GCS_SCHEME) else {
            if has_scheme(value) {
                return Err(StoreLocationError::UnsupportedScheme {
                    location: location(),
                });
            }
            return Ok(Self::Filesystem(PathBuf::from(value)));
        };
        let (bucket, prefix) = rest.split_once('/').unwrap_or((rest, ""));
        if bucket.is_empty() {
            return Err(StoreLocationError::MissingBucket {
                location: location(),
            });
        }
        if !bucket.bytes().all(is_bucket_byte) {
            return Err(StoreLocationError::InvalidBucket {
                location: location(),
            });
        }
        let trimmed = prefix.strip_suffix('/').unwrap_or(prefix);
        if !prefix.is_empty() && trimmed.split('/').any(str::is_empty) {
            return Err(StoreLocationError::InvalidPrefix {
                location: location(),
            });
        }
        Ok(Self::Gcs {
            bucket: bucket.to_owned(),
            prefix: trimmed.to_owned(),
        })
    }
}

/// Returns whether `value` names a scheme or a near miss of `gs://`: it contains `://`, or starts
/// with `gs:` or `gs/` in any letter case.
fn has_scheme(value: &str) -> bool {
    value.contains("://")
        || value.get(..3).is_some_and(|start| {
            start.eq_ignore_ascii_case("gs:") || start.eq_ignore_ascii_case("gs/")
        })
}

/// Returns whether GCS allows `byte` in a bucket name.
const fn is_bucket_byte(byte: u8) -> bool {
    matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-')
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_store_location() {
        implements_auto_traits::<StoreLocation>();
    }

    #[test]
    const fn should_implement_auto_traits_for_store_location_error() {
        implements_auto_traits::<StoreLocationError>();
    }

    #[test]
    fn should_return_a_filesystem_location_when_the_value_is_a_relative_path() {
        let value = "data/silver";

        let expected_result = Ok(StoreLocation::Filesystem(PathBuf::from("data/silver")));

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_filesystem_location_when_the_value_is_an_absolute_path() {
        let value = "/mnt/raw";

        let expected_result = Ok(StoreLocation::Filesystem(PathBuf::from("/mnt/raw")));

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_gcs_location_with_no_prefix_when_the_value_names_only_a_bucket() {
        let value = "gs://arkad-dev-datasets";

        let expected_result = Ok(StoreLocation::Gcs {
            bucket: "arkad-dev-datasets".to_owned(),
            prefix: String::new(),
        });

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_gcs_location_with_no_prefix_when_the_bucket_ends_with_a_slash() {
        let value = "gs://arkad-dev-datasets/";

        let expected_result = Ok(StoreLocation::Gcs {
            bucket: "arkad-dev-datasets".to_owned(),
            prefix: String::new(),
        });

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_gcs_location_with_the_prefix_when_the_value_names_a_bucket_and_a_prefix() {
        let value = "gs://arkad-dev-datasets/a/b";

        let expected_result = Ok(StoreLocation::Gcs {
            bucket: "arkad-dev-datasets".to_owned(),
            prefix: "a/b".to_owned(),
        });

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_drop_the_trailing_slash_of_the_prefix_when_the_value_ends_with_a_slash() {
        let value = "gs://arkad-dev-datasets/a/b/";

        let expected_result = Ok(StoreLocation::Gcs {
            bucket: "arkad-dev-datasets".to_owned(),
            prefix: "a/b".to_owned(),
        });

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_missing_bucket_when_the_value_is_only_the_scheme() {
        let value = "gs://";

        let expected_result = Err(StoreLocationError::MissingBucket {
            location: "gs://".to_owned(),
        });

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_missing_bucket_when_a_slash_follows_the_scheme() {
        let value = "gs:///a/b";

        let expected_result = Err(StoreLocationError::MissingBucket {
            location: "gs:///a/b".to_owned(),
        });

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_location_when_the_bucket_is_missing() {
        let error = StoreLocationError::MissingBucket {
            location: "gs://".to_owned(),
        };

        let expected_result = "[MissingBucket] Location 'gs://' names no bucket after 'gs://'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
    #[test]
    fn should_return_invalid_prefix_when_two_slashes_follow_the_bucket() {
        let value = "gs://arkad-dev-datasets//a/b";

        let expected_result = Err(StoreLocationError::InvalidPrefix {
            location: "gs://arkad-dev-datasets//a/b".to_owned(),
        });

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_prefix_when_the_prefix_has_an_empty_segment() {
        let value = "gs://arkad-dev-datasets/a//b";

        let expected_result = Err(StoreLocationError::InvalidPrefix {
            location: "gs://arkad-dev-datasets/a//b".to_owned(),
        });

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_bucket_when_the_bucket_has_an_upper_case_letter() {
        let value = "gs://Arkad-Datasets/a";

        let expected_result = Err(StoreLocationError::InvalidBucket {
            location: "gs://Arkad-Datasets/a".to_owned(),
        });

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_unsupported_scheme_when_the_scheme_is_upper_case() {
        let value = "GS://arkad-dev-datasets";

        let expected_result = Err(StoreLocationError::UnsupportedScheme {
            location: "GS://arkad-dev-datasets".to_owned(),
        });

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_unsupported_scheme_when_one_slash_follows_the_scheme() {
        let value = "gs:/arkad-dev-datasets";

        let expected_result = Err(StoreLocationError::UnsupportedScheme {
            location: "gs:/arkad-dev-datasets".to_owned(),
        });

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_unsupported_scheme_when_the_scheme_is_another_backend() {
        let value = "s3://arkad-dev-datasets";

        let expected_result = Err(StoreLocationError::UnsupportedScheme {
            location: "s3://arkad-dev-datasets".to_owned(),
        });

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_scheme_when_the_scheme_is_unsupported() {
        let error = StoreLocationError::UnsupportedScheme {
            location: "s3://b".to_owned(),
        };

        let expected_result =
            "[UnsupportedScheme] Location 's3://b' has a scheme other than 'gs://'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_unsupported_scheme_when_the_colon_of_the_scheme_is_missing() {
        let value = "gs//arkad-dev-datasets/silver";

        let expected_result = Err(StoreLocationError::UnsupportedScheme {
            location: "gs//arkad-dev-datasets/silver".to_owned(),
        });

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_prefix_when_the_prefix_is_only_slashes() {
        let value = "gs://arkad-dev-datasets//";

        let expected_result = Err(StoreLocationError::InvalidPrefix {
            location: "gs://arkad-dev-datasets//".to_owned(),
        });

        let result = value.parse::<StoreLocation>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_location_when_the_prefix_has_an_empty_segment() {
        let error = StoreLocationError::InvalidPrefix {
            location: "gs://b/a//b".to_owned(),
        };

        let expected_result =
            "[InvalidPrefix] Location 'gs://b/a//b' has an empty segment in its prefix";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_location_when_the_bucket_is_invalid() {
        let error = StoreLocationError::InvalidBucket {
            location: "gs://B".to_owned(),
        };

        let expected_result =
            "[InvalidBucket] Location 'gs://B' names a bucket that GCS does not allow";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}
