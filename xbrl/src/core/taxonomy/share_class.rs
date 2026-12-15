//! # Share Class
//!
//! Provides the [`ShareClassAxes`] trait, which a plug-in implements next to [`Taxonomy`] to name
//! the axes whose members split the shares of a company.
//!
//! `core` names no axis and no member of a taxonomy. It reads only the [`ShareClassAxisKind`] of an
//! axis and the [`ComponentRole`] of a member.

use super::Taxonomy;

/// The axes whose members split the shares of a company, and the role of each equity component.
///
/// A plug-in without share classes does not implement this trait. Each [`ComponentMember`] names
/// an axis that [`ShareClassAxes::share_class_axes`] returns with kind
/// [`ShareClassAxisKind::EquityComponents`].
///
/// # Required Traits
///
/// - [`Taxonomy`]: the registry reads the axes of the plug-in that resolves the concept of a fact.
pub trait ShareClassAxes: Taxonomy {
    /// Returns each share-class axis, as written in `dimensions`, with its kind.
    fn share_class_axes(&self) -> &[ShareClassAxis];

    /// Returns each member of an axis of kind [`ShareClassAxisKind::EquityComponents`] that has a
    /// role.
    fn component_members(&self) -> &[ComponentMember];
}

named_variants! {
    /// What the members of a share-class axis are.
    #[non_exhaustive]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum ShareClassAxisKind {
        /// Classes of stock, such as class A and class C. The total of shares is the sum of the
        /// classes.
        ClassOfStock => "class_of_stock",
        /// Components of equity. One component, such as common stock, holds the total of shares.
        EquityComponents => "equity_components",
    }
    all: "Every kind, in the order of the variants.",
    as_str: "Returns the name of the kind in snake case, such as `class_of_stock`.",
}

named_variants! {
    /// The role of an equity component that can hold the total of shares.
    ///
    /// `ALL` lists the roles in priority order: if a filing reports both, the first role holds
    /// the total.
    #[non_exhaustive]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum ComponentRole {
        /// Common stock.
        CommonStock => "common_stock",
        /// Common stock together with its additional paid-in capital.
        CommonStockWithCapital => "common_stock_with_capital",
    }
    all: "Every role, in priority order.",
    as_str: "Returns the name of the role in snake case, such as `common_stock`.",
}

/// One share-class axis of a taxonomy, as written in `dimensions`, without prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShareClassAxis {
    name: &'static str,
    kind: ShareClassAxisKind,
}

impl ShareClassAxis {
    /// Creates a [`ShareClassAxis`] from the axis name without prefix, for example
    /// `ClassOfStock`, and its kind.
    #[must_use]
    pub const fn new(name: &'static str, kind: ShareClassAxisKind) -> Self {
        Self { name, kind }
    }

    /// Returns the axis name without prefix.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Returns the kind of the axis.
    #[must_use]
    pub const fn kind(&self) -> ShareClassAxisKind {
        self.kind
    }
}

/// The role of one member of an axis of kind [`ShareClassAxisKind::EquityComponents`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ComponentMember {
    axis: &'static str,
    member: &'static str,
    role: ComponentRole,
}

impl ComponentMember {
    /// Creates a [`ComponentMember`] from the axis and member names without prefix, for example
    /// `EquityComponents` and `CommonStock`, and the role of the member.
    #[must_use]
    pub const fn new(axis: &'static str, member: &'static str, role: ComponentRole) -> Self {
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
    pub const fn role(&self) -> ComponentRole {
        self.role
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_share_class_axis() {
        implements_auto_traits::<ShareClassAxis>();
    }

    #[test]
    const fn should_implement_auto_traits_for_component_member() {
        implements_auto_traits::<ComponentMember>();
    }

    #[test]
    const fn should_implement_auto_traits_for_share_class_axis_kind() {
        implements_auto_traits::<ShareClassAxisKind>();
    }

    #[test]
    const fn should_implement_auto_traits_for_component_role() {
        implements_auto_traits::<ComponentRole>();
    }

    #[test]
    fn should_return_name_and_kind_when_share_class_axis_is_created() {
        let axis = ShareClassAxis::new("ClassOfStock", ShareClassAxisKind::ClassOfStock);

        let expected_result = ("ClassOfStock", ShareClassAxisKind::ClassOfStock);

        let result = (axis.name(), axis.kind());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_axis_member_and_role_when_component_member_is_created() {
        let component = ComponentMember::new(
            "EquityComponents",
            "CommonStock",
            ComponentRole::CommonStock,
        );

        let expected_result = (
            "EquityComponents",
            "CommonStock",
            ComponentRole::CommonStock,
        );

        let result = (component.axis(), component.member(), component.role());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_snake_case_name_for_every_share_class_axis_kind() {
        let kinds = ShareClassAxisKind::ALL;

        let expected_result = vec!["class_of_stock", "equity_components"];

        let result: Vec<&str> = kinds.into_iter().map(ShareClassAxisKind::as_str).collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_common_stock_first_for_component_role() {
        let roles = ComponentRole::ALL;

        let expected_result = vec!["common_stock", "common_stock_with_capital"];

        let result: Vec<&str> = roles.into_iter().map(ComponentRole::as_str).collect();

        assert_eq!(result, expected_result);
    }
}
