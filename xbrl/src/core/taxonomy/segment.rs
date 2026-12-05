//! # Segment
//!
//! Provides the [`SegmentAxes`] trait, which a plug-in implements next to
//! [`Taxonomy`] to name the axes whose members split a company.
//!
//! `core` names no axis and no member of a taxonomy. It reads only the [`SegmentAxisKind`] of an
//! axis and the [`ReconciliationRole`] of a member.

use super::Taxonomy;

/// Defines an enum whose variants each have a snake case name.
///
/// The input is the enum with its attributes, and each variant with its attributes and its name.
/// The macro writes the enum, `ALL`, and `as_str()` from this one list, so `ALL` holds every
/// variant.
macro_rules! named_variants {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $(
                $(#[$variant_meta:meta])*
                $variant:ident => $text:literal
            ),+ $(,)?
        }
        all: $all_doc:literal,
        as_str: $as_str_doc:literal,
    ) => {
        $(#[$meta])*
        pub enum $name {
            $(
                $(#[$variant_meta])*
                $variant,
            )+
        }

        impl $name {
            #[doc = $all_doc]
            pub const ALL: [Self; [$($text),+].len()] = [$(Self::$variant),+];

            #[doc = $as_str_doc]
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }
        }
    };
}

/// The axes whose members split a company, and the role of each member in the reconciliation.
///
/// A plug-in without segment data implements only [`Taxonomy`]. Each [`MemberRole`] names an axis
/// that [`SegmentAxes::segment_axes`] returns with kind [`SegmentAxisKind::ConsolidationItems`].
///
/// # Required Traits
///
/// - [`Taxonomy`]: the registry reads the axes of the plug-in that resolves the concept of a fact.
pub trait SegmentAxes: Taxonomy {
    /// Returns each segment axis, as written in `dimensions`, with its kind.
    fn segment_axes(&self) -> &[SegmentAxis];

    /// Returns each member of an axis of kind [`SegmentAxisKind::ConsolidationItems`] that has a
    /// role.
    fn member_roles(&self) -> &[MemberRole];
}

named_variants! {
    /// What the members of a segment axis are.
    #[non_exhaustive]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum SegmentAxisKind {
        /// Business segments.
        BusinessSegment => "business_segment",
        /// Countries and regions.
        Geography => "geography",
        /// Products and services.
        Product => "product",
        /// The role of a value in the reconciliation.
        ConsolidationItems => "consolidation_items",
        /// Parts of one segment.
        Subsegment => "subsegment",
        /// Eliminations below one segment.
        SubsegmentConsolidationItems => "subsegment_consolidation_items",
    }
    all: "Every kind, in the order of the variants.",
    as_str: "Returns the name of the kind in snake case, such as `business_segment`.",
}

named_variants! {
    /// The role of a member in the reconciliation of the business segments to the consolidated
    /// value.
    #[non_exhaustive]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum ReconciliationRole {
        /// The value of a business segment.
        Segment => "segment",
        /// An amount that removes transactions between segments.
        Elimination => "elimination",
        /// An amount outside the segments, such as corporate costs.
        Corporate => "corporate",
    }
    all: "Every role, in the order of the variants.",
    as_str: "Returns the name of the role in snake case: `segment`, `elimination`, or `corporate`.",
}

/// One segment axis of a taxonomy, as written in `dimensions`, without prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SegmentAxis {
    name: &'static str,
    kind: SegmentAxisKind,
}

impl SegmentAxis {
    /// Creates a [`SegmentAxis`] from the axis name without prefix, for example
    /// `BusinessSegments`, and its kind.
    #[must_use]
    pub const fn new(name: &'static str, kind: SegmentAxisKind) -> Self {
        Self { name, kind }
    }

    /// Returns the axis name without prefix.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Returns the kind of the axis.
    #[must_use]
    pub const fn kind(&self) -> SegmentAxisKind {
        self.kind
    }
}

/// The role of one member of an axis of kind [`SegmentAxisKind::ConsolidationItems`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MemberRole {
    axis: &'static str,
    member: &'static str,
    role: ReconciliationRole,
}

impl MemberRole {
    /// Creates a [`MemberRole`] from the axis and member names without prefix, for example
    /// `ConsolidationItems` and `IntersegmentElimination`, and the role of the member.
    #[must_use]
    pub const fn new(axis: &'static str, member: &'static str, role: ReconciliationRole) -> Self {
        Self { axis, member, role }
    }

    /// Returns the axis name without prefix.
    #[must_use]
    pub const fn axis(&self) -> &'static str {
        self.axis
    }

    /// Returns the member name without prefix.
    #[must_use]
    pub const fn member(&self) -> &'static str {
        self.member
    }

    /// Returns the role of the member.
    #[must_use]
    pub const fn role(&self) -> ReconciliationRole {
        self.role
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_segment_axis() {
        implements_auto_traits::<SegmentAxis>();
    }

    #[test]
    const fn should_implement_auto_traits_for_member_role() {
        implements_auto_traits::<MemberRole>();
    }

    #[test]
    const fn should_implement_auto_traits_for_segment_axis_kind() {
        implements_auto_traits::<SegmentAxisKind>();
    }

    #[test]
    const fn should_implement_auto_traits_for_reconciliation_role() {
        implements_auto_traits::<ReconciliationRole>();
    }

    #[test]
    fn should_return_name_and_kind_when_segment_axis_is_created() {
        let axis = SegmentAxis::new("Geographical", SegmentAxisKind::Geography);

        let expected_result = ("Geographical", SegmentAxisKind::Geography);

        let result = (axis.name(), axis.kind());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_axis_member_and_role_when_member_role_is_created() {
        let member_role = MemberRole::new(
            "ConsolidationItems",
            "CorporateNonSegment",
            ReconciliationRole::Corporate,
        );

        let expected_result = (
            "ConsolidationItems",
            "CorporateNonSegment",
            ReconciliationRole::Corporate,
        );

        let result = (member_role.axis(), member_role.member(), member_role.role());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_snake_case_name_for_every_segment_axis_kind() {
        let kinds = SegmentAxisKind::ALL;

        let expected_result = vec![
            "business_segment",
            "geography",
            "product",
            "consolidation_items",
            "subsegment",
            "subsegment_consolidation_items",
        ];

        let result: Vec<&str> = kinds.into_iter().map(SegmentAxisKind::as_str).collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_snake_case_name_for_every_reconciliation_role() {
        let roles = ReconciliationRole::ALL;

        let expected_result = vec!["segment", "elimination", "corporate"];

        let result: Vec<&str> = roles.into_iter().map(ReconciliationRole::as_str).collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_each_kind_by_its_name_in_all_for_segment_axis_kind() {
        let names = SegmentAxisKind::ALL.map(SegmentAxisKind::as_str);

        let expected_result = vec![
            Some(SegmentAxisKind::BusinessSegment),
            Some(SegmentAxisKind::Geography),
            Some(SegmentAxisKind::Product),
            Some(SegmentAxisKind::ConsolidationItems),
            Some(SegmentAxisKind::Subsegment),
            Some(SegmentAxisKind::SubsegmentConsolidationItems),
        ];

        let result: Vec<Option<SegmentAxisKind>> = names
            .into_iter()
            .map(|name| {
                SegmentAxisKind::ALL
                    .into_iter()
                    .find(|kind| kind.as_str() == name)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_each_role_by_its_name_in_all_for_reconciliation_role() {
        let names = ReconciliationRole::ALL.map(ReconciliationRole::as_str);

        let expected_result = vec![
            Some(ReconciliationRole::Segment),
            Some(ReconciliationRole::Elimination),
            Some(ReconciliationRole::Corporate),
        ];

        let result: Vec<Option<ReconciliationRole>> = names
            .into_iter()
            .map(|name| {
                ReconciliationRole::ALL
                    .into_iter()
                    .find(|role| role.as_str() == name)
            })
            .collect();

        assert_eq!(result, expected_result);
    }
}
