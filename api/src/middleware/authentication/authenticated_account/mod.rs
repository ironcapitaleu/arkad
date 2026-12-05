//! # Authenticated Account
//!
//! Provides the [`AuthenticatedAccount`] extractor, which gives a handler the account, the
//! credential kind, the plan, and the depth of a request.
//!
//! The [`check_access`](super::check_access) middleware builds the value. A handler that takes an
//! [`AuthenticatedAccount`] runs only for a request that passed the middleware, so no handler
//! checks the credential itself.

use std::future::{Future, ready};

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use serde_json::json;

use crate::error::ApiError;
use crate::logging::ApiEvent;
use crate::shared::account_id::AccountId;
use crate::shared::account_plan::AccountPlan;
use crate::shared::channel::Channel;
use crate::shared::depth::Depth;

/// The account of a request that passed the access check, with what its plan allows.
///
/// The extractor reads the value that [`check_access`](super::check_access) puts into the
/// extensions of the request. On a route without that middleware, the extractor rejects the
/// request with [`ApiError::InternalError`], so a route that misses the middleware fails closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthenticatedAccount {
    account_id: AccountId,
    channel: Channel,
    plan: AccountPlan,
    depth: Depth,
}

impl AuthenticatedAccount {
    /// Creates the account of a request that arrived on `channel`, with the `plan` of the account
    /// and the `depth` that the plan gives the channel.
    #[must_use]
    pub(crate) const fn new(
        account_id: AccountId,
        channel: Channel,
        plan: AccountPlan,
        depth: Depth,
    ) -> Self {
        Self {
            account_id,
            channel,
            plan,
            depth,
        }
    }

    /// Returns the account: the account of the API key, or the `sub` claim of the login token.
    #[must_use]
    pub const fn account_id(&self) -> AccountId {
        self.account_id
    }

    /// Returns the kind of credential the request arrived with.
    #[must_use]
    pub const fn channel(&self) -> Channel {
        self.channel
    }

    /// Returns the plan of the account.
    #[must_use]
    pub const fn plan(&self) -> AccountPlan {
        self.plan
    }

    /// Returns the data that the plan gives the channel of the request.
    #[must_use]
    pub const fn depth(&self) -> Depth {
        self.depth
    }
}

impl<S: Send + Sync> FromRequestParts<S> for AuthenticatedAccount {
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        ready(parts.extensions.get::<Self>().copied().ok_or_else(|| {
            tracing::error!(
                event = %ApiEvent::RequestFailed,
                message = %"[MissingAuthenticatedAccount] The route runs without the access check",
                context = %json!({ "path": parts.uri.path() }),
            );
            ApiError::InternalError
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use axum::http::Request;
    use pretty_assertions::assert_eq;
    use uuid::Uuid;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_authenticated_account() {
        implements_auto_traits::<AuthenticatedAccount>();
    }

    fn account() -> AuthenticatedAccount {
        let fiscal_years = NonZeroU16::new(3)
            .expect("Given the hardcoded nonzero number 3, building it should always succeed");
        AuthenticatedAccount::new(
            AccountId::from_uuid(Uuid::from_u128(1)),
            Channel::ApiKey,
            AccountPlan::Free,
            Depth::Recent { fiscal_years },
        )
    }

    /// Returns the parts of a `GET /` request.
    fn parts() -> Parts {
        Request::get("/")
            .body(())
            .expect("Given a hardcoded method and path, building the request should always succeed")
            .into_parts()
            .0
    }

    #[tokio::test]
    async fn should_return_the_account_of_the_extensions_when_the_access_check_ran() {
        let mut parts = parts();
        parts.extensions.insert(account());

        let expected_result = Ok(account());

        let result = AuthenticatedAccount::from_request_parts(&mut parts, &()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_internal_error_when_the_access_check_did_not_run() {
        let mut parts = parts();

        let expected_result = Err(ApiError::InternalError);

        let result = AuthenticatedAccount::from_request_parts(&mut parts, &()).await;

        assert_eq!(result, expected_result);
    }
}
