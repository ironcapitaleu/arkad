//! # Call Source
//!
//! Provides [`CallSource`], what an API call of an account came from.

use crate::shared::api_key_id::ApiKeyId;

/// What an API call of an account came from.
///
/// [`check_access`](crate::middleware::authentication::check_access) puts the value into the
/// extensions of each request that counts as [`Channel::ApiKey`](crate::shared::channel::Channel::ApiKey).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CallSource {
    /// An API key of the account.
    ApiKey(ApiKeyId),
    /// An app that a person connected with a sign-in, such as Claude. All connected apps of an
    /// account are one source.
    ConnectedApp,
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;
    use std::hash::Hash;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_call_source() {
        implements_auto_traits::<CallSource>();
    }

    const fn implements_value_traits<T: Debug + Copy + Eq + Hash>() {}
    #[test]
    const fn should_implement_value_traits_for_call_source() {
        implements_value_traits::<CallSource>();
    }
}
