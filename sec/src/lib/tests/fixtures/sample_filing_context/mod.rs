//! # Sample Filing Context
//!
//! Provides [`fixture_context`], a [`FilingContext`] on a registry of the families of the `xbrl`
//! fixture filing, and [`us_gaap_context`], a [`FilingContext`] on the `us-gaap` plug-in.

use jiff::Timestamp;
use uuid::Uuid;
use xbrl::core::taxonomy::Taxonomy;
use xbrl::core::taxonomy::registry::Registry;
use xbrl::tests::fixtures::data::fixture_taxonomy;

use crate::shared::filing_context::{FilingContext, RegistryHandle};

/// Returns a [`FilingContext`] whose registry declares `us-gaap`, `dei`, `srt`, and `ecd`. The
/// function leaks the plug-in and the registry, so the handle lives for `'static`.
///
/// # Panics
///
/// Never panics: one plug-in with four distinct families always gives a registry.
#[must_use]
pub fn fixture_context() -> FilingContext {
    let plugin: &'static dyn Taxonomy = Box::leak(Box::new(fixture_taxonomy()));
    context_of_plugin(plugin)
}

/// Returns a [`FilingContext`] on [`RegistryHandle::us_gaap`], the registry of a transform task.
#[must_use]
pub fn us_gaap_context() -> FilingContext {
    context_of(RegistryHandle::us_gaap())
}

fn context_of_plugin(plugin: &'static dyn Taxonomy) -> FilingContext {
    let registry = Registry::new(vec![plugin])
        .expect("Given one plug-in with distinct families, the creation should always succeed");
    context_of(RegistryHandle::new(Box::leak(Box::new(registry))))
}

fn context_of(registry: RegistryHandle) -> FilingContext {
    FilingContext {
        registry,
        transform_version: 1,
        execution_id: Uuid::nil(),
        loaded_at: Timestamp::UNIX_EPOCH,
    }
}
