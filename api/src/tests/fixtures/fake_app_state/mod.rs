//! # Fake App State
//!
//! Provides [`fake_app_state`], an [`AppState`] for tests whose routes check no credential.

use std::sync::Arc;

use crate::routes::AppState;
use crate::tests::fixtures::fake_token_verifier::FakeTokenVerifier;
use crate::tests::fixtures::sample_plan_limits::sample_plan_limits;

/// Returns an [`AppState`] with a default [`FakeTokenVerifier`], which rejects every token, the
/// sample plan limits, and no store.
#[must_use]
pub fn fake_app_state() -> AppState {
    AppState::new(Arc::new(FakeTokenVerifier::default()), sample_plan_limits())
}
