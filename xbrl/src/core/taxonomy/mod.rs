//! # Taxonomy
//!
//! Provides the [`Taxonomy`] trait that each plug-in implements, and the [`registry::Registry`] that
//! routes facts to the plug-ins.
//!
//! The core resolves facts through this trait only, so it knows no taxonomy. A plug-in implements
//! the trait with static data compiled into the binary.
//!
//! ## Modules
//!
//! - [`balance_line`]: The [`balance_line::BalanceLineRules`] trait that finds a line of the balance sheet with
//!   another element.
//! - [`family`]: How a plug-in declares a namespace family.
//! - [`filed_sum`]: The [`filed_sum::FiledSumRules`] trait that finds the lines of a standard concept in the
//!   calculation linkbase of the filer.
//! - [`flow_part`]: The [`flow_part::FlowPartRules`] trait that names the two parts of each cash flow total.
//! - [`per_share_class`]: The [`per_share_class::PerShareClassRules`] trait that finds an amount per share that the filer
//!   reports only per class of shares.
//! - [`per_share_sum`]: The [`per_share_sum::PerShareSumRules`] trait that finds an amount per share that the filer
//!   reports only in two parts.
//! - [`reference`](mod@reference): The alias lists, the calculation tree, and the element reference data.
//! - [`removed`]: The [`removed::RemovedElements`] trait that gives the elements a release removed.
//! - [`registry`]: Routes a fact to the plug-in that resolves its family, and splits namespaces.
//! - [`segment`]: The [`segment::SegmentAxes`] trait that names the axes whose members split a company.
//! - [`share_class`]: The [`share_class::ShareClassAxes`] trait that names the axes whose members
//!   split the shares of a company.
//! - [`template`]: The [`template::TemplateRules`] trait that tells the industry of a filing.

use self::family::FamilyDeclaration;
use self::reference::{CalculationTree, ConceptAliases, ElementReference};
use super::concept::ConceptName;
use super::release::TaxonomyRelease;

// Stays above the module declarations: `segment` and `share_class` use it, and `macro_rules!`
// scope follows the order of the text. A module outside `taxonomy` imports it by its path.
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

pub(super) use named_variants;

pub mod balance_line;
pub mod family;
pub mod filed_sum;
pub mod flow_part;
pub mod per_share_class;
pub mod per_share_sum;
pub mod reference;
pub mod registry;
pub mod removed;
pub mod segment;
pub mod share_class;
pub mod template;

/// The knowledge of one taxonomy, for example US GAAP.
///
/// Accounting identities and period identities are not part of the trait. They are core rules, the
/// same for every taxonomy.
pub trait Taxonomy: Send + Sync {
    /// Returns the release that the tables of this plug-in come from, for example `us-gaap/2026`.
    fn release(&self) -> &TaxonomyRelease;

    /// Returns every family this plug-in declares: its URI patterns, its Notes `version` prefix,
    /// and whether the plug-in resolves its facts.
    fn families(&self) -> &[FamilyDeclaration];

    /// Returns, per standard concept, the taxonomy concepts in priority order, with the rule ID.
    fn aliases(&self) -> &[ConceptAliases];

    /// Returns the arcs of the calculation linkbase.
    fn calculation_tree(&self) -> &CalculationTree;

    /// Returns the reference data of one element, or `None` if the plug-in has none, as for an
    /// extension concept.
    fn element(&self, concept: &ConceptName) -> Option<&ElementReference>;

    /// Returns the reference data of every element of the release, the deprecated ones included.
    fn elements(&self) -> &[ElementReference];
}
