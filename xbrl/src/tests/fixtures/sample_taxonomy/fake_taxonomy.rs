//! # Fake Taxonomy
//!
//! Provides [`FakeTaxonomy`], a plug-in that declares families and holds alias lists, for unit tests
//! that need a [`Registry`](crate::core::taxonomy::registry::Registry).

use crate::core::concept::{ConceptName, NamespaceFamily};
use crate::core::release::{Sha256, TaxonomyRelease, TaxonomyReleaseId};
use crate::core::taxonomy::Taxonomy;
use crate::core::taxonomy::family::{FamilyDeclaration, UriPattern};
use crate::core::taxonomy::reference::{CalculationTree, ConceptAliases, ElementReference};
use crate::core::taxonomy::segment::{MemberRole, SegmentAxes, SegmentAxis, SegmentAxisKind};
use crate::core::taxonomy::share_class::{
    ComponentMember, ComponentRole, ShareClassAxes, ShareClassAxis, ShareClassAxisKind,
};

/// The segment axis of every [`FakeTaxonomy`]: `BusinessSegments`.
const SEGMENT_AXES: &[SegmentAxis] = &[SegmentAxis::new(
    "BusinessSegments",
    SegmentAxisKind::BusinessSegment,
)];

/// The share-class axes of every [`FakeTaxonomy`]: `ClassOfStock` and `EquityComponents`.
const SHARE_CLASS_AXES: &[ShareClassAxis] = &[
    ShareClassAxis::new("ClassOfStock", ShareClassAxisKind::ClassOfStock),
    ShareClassAxis::new("EquityComponents", ShareClassAxisKind::EquityComponents),
];

/// The equity component of every [`FakeTaxonomy`] that holds the total of shares: `CommonStock`.
const COMPONENT_MEMBERS: &[ComponentMember] = &[ComponentMember::new(
    "EquityComponents",
    "CommonStock",
    ComponentRole::CommonStock,
)];

/// A plug-in with a release, family declarations, and alias lists, and with no tree or elements.
///
/// Its one segment axis is `BusinessSegments`. A registry reads it only if the plug-in is a
/// [`Plugin::WithSegmentAxes`](crate::core::taxonomy::registry::Plugin::WithSegmentAxes).
pub struct FakeTaxonomy {
    release: TaxonomyRelease,
    families: Vec<FamilyDeclaration>,
    aliases: Vec<ConceptAliases>,
    tree: CalculationTree,
}

impl Taxonomy for FakeTaxonomy {
    fn release(&self) -> &TaxonomyRelease {
        &self.release
    }

    fn families(&self) -> &[FamilyDeclaration] {
        &self.families
    }

    fn aliases(&self) -> &[ConceptAliases] {
        &self.aliases
    }

    fn calculation_tree(&self) -> &CalculationTree {
        &self.tree
    }

    fn element(&self, _concept: &ConceptName) -> Option<&ElementReference> {
        None
    }

    fn elements(&self) -> &[ElementReference] {
        &[]
    }
}

impl SegmentAxes for FakeTaxonomy {
    fn segment_axes(&self) -> &[SegmentAxis] {
        SEGMENT_AXES
    }

    fn member_roles(&self) -> &[MemberRole] {
        &[]
    }
}

impl ShareClassAxes for FakeTaxonomy {
    fn share_class_axes(&self) -> &[ShareClassAxis] {
        SHARE_CLASS_AXES
    }

    fn component_members(&self) -> &[ComponentMember] {
        COMPONENT_MEMBERS
    }
}

/// Returns a declaration of the family `name` with one URI pattern and `name` as Notes prefix.
///
/// # Panics
///
/// Panics if `name` is not a family or a Notes `version` prefix, or if `pattern` is not a URI pattern.
#[must_use]
pub fn declaration(name: &str, pattern: &str, resolves: bool) -> FamilyDeclaration {
    let family = NamespaceFamily::new(name)
        .expect("Given a hardcoded family without whitespace, the creation should always succeed");
    let pattern = UriPattern::new(pattern).expect(
        "Given a hardcoded pattern with one placeholder, the creation should always succeed",
    );
    FamilyDeclaration::new(family, vec![pattern], name, resolves)
        .expect("Given a hardcoded declaration, the creation should always succeed")
}

/// Returns a [`FakeTaxonomy`] of the release `release` that declares `families` and has no alias
/// lists.
///
/// # Panics
///
/// Panics if `release` is not a release ID.
#[must_use]
pub fn plugin(release: &str, families: Vec<FamilyDeclaration>) -> FakeTaxonomy {
    plugin_with_aliases(release, families, Vec::new())
}

/// Returns a [`FakeTaxonomy`] of the release `release` that declares `families` and has the alias
/// lists `aliases`.
///
/// # Panics
///
/// Panics if `release` is not a release ID.
#[must_use]
pub fn plugin_with_aliases(
    release: &str,
    families: Vec<FamilyDeclaration>,
    aliases: Vec<ConceptAliases>,
) -> FakeTaxonomy {
    FakeTaxonomy {
        release: TaxonomyRelease {
            id: TaxonomyReleaseId::new(release).expect(
                "Given a hardcoded release ID with a year, the creation should always succeed",
            ),
            checksum: Sha256::new([0; 32]),
        },
        families,
        aliases,
        tree: CalculationTree::default(),
    }
}
