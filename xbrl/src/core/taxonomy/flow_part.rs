//! # Flow Part Rules
//!
//! Provides the [`FlowPartRules`] trait, which a plug-in implements next to [`Taxonomy`] to name the two parts of
//! each cash flow total: the flow of the continuing and the flow of the discontinued operations.
//!
//! The rules are data. The core runs them, so it names no concept of a taxonomy.

use serde::Serialize;

use super::Taxonomy;
use crate::core::concept::ConceptName;
use crate::core::elements::CanonicalElementKind;
use crate::core::rule::RuleId;

/// The rules that name the two parts of each cash flow total.
///
/// A plug-in without such rules does not implement this trait.
///
/// # Required Traits
///
/// - [`Taxonomy`]: a candidate carries the release of its plug-in, and the registry routes by the families of
///   the plug-in.
pub trait FlowPartRules: Taxonomy {
    /// Returns the rules, at most one per cash flow total.
    fn flow_part_rules(&self) -> &[FlowPartRule];
}

/// The two parts of one cash flow total.
///
/// [`add_flow_parts`](crate::core::flow_part::add_flow_parts) applies it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct FlowPartRule {
    /// The cash flow total.
    pub total: CanonicalElementKind,
    /// The flow of the continuing operations.
    pub continuing: ConceptName,
    /// The flow of the discontinued operations.
    pub discontinued: ConceptName,
    /// The word that names the activity in a label, in lowercase, for example `operating`.
    pub activity: &'static str,
    /// The ID of the rule that adds the two flows, of the kind [`RuleId::PROVEN_SUM_KIND`].
    pub sum_rule: RuleId,
    /// The ID of the rule for a flow of the continuing operations that already holds the discontinued operations,
    /// of the kind [`RuleId::PROVEN_PART_KIND`].
    pub part_rule: RuleId,
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_flow_part_rule() {
        implements_auto_traits::<FlowPartRule>();
    }
}
