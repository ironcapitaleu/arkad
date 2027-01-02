//! # Registry
//!
//! Provides [`Registry`], which routes each fact to the plug-in that resolves its namespace family,
//! and splits a namespace URI or a Notes `version` into a family and a taxonomy version.

use std::collections::BTreeMap;

use thiserror::Error;

use super::Taxonomy;
use super::balance_line::BalanceLineRules;
use super::family::FamilyDeclaration;
use super::filed_sum::FiledSumRules;
use super::flow_part::FlowPartRules;
use super::per_share_class::PerShareClassRules;
use super::per_share_sum::PerShareSumRules;
use super::segment::SegmentAxes;
use super::share_class::ShareClassAxes;
use super::template::TemplateRules;
use crate::core::concept::NamespaceFamily;
use crate::core::fact::TaxonomyVersion;
use crate::core::release::TaxonomyReleaseId;

/// The plug-ins of one run, keyed by the namespace families they declare.
///
/// A filing can mix families, for example a 20-F with `ifrs-full` and `dei`, so the registry routes
/// per fact. Two rules hold for every family:
///
/// - At most one plug-in resolves the family.
/// - Every declaration of the family agrees: the same URI patterns and the same Notes `version`
///   prefix. So a plug-in can declare, without resolving, a family that another plug-in resolves.
///
/// Two different families must not overlap: they share no Notes `version` prefix, and no URI can
/// match a pattern of each. So a URI or a Notes `version` splits into at most one family.
///
/// A family that no plug-in declares has no split. The parser keeps its facts with the full URI or
/// Notes `version` as family and version, and returns a finding that names the family. Such facts
/// do not join between sources or across releases until a plug-in declares the family.
pub struct Registry<'a> {
    plugins: Vec<Plugin<'a>>,
    families: BTreeMap<NamespaceFamily, Entry>,
    share_class_axes: BTreeMap<usize, &'a dyn ShareClassAxes>,
    template_rules: BTreeMap<usize, &'a dyn TemplateRules>,
    filed_sum_rules: BTreeMap<usize, &'a dyn FiledSumRules>,
    balance_line_rules: BTreeMap<usize, &'a dyn BalanceLineRules>,
    per_share_class_rules: BTreeMap<usize, &'a dyn PerShareClassRules>,
    per_share_sum_rules: BTreeMap<usize, &'a dyn PerShareSumRules>,
    flow_part_rules: BTreeMap<usize, &'a dyn FlowPartRules>,
}

/// One plug-in of a [`Registry`], with or without segment axes.
#[derive(Clone, Copy)]
pub enum Plugin<'a> {
    /// A plug-in whose segment axes, if any, the registry does not read.
    Taxonomy(&'a dyn Taxonomy),
    /// A plug-in that names its segment axes.
    WithSegmentAxes(&'a dyn SegmentAxes),
}

impl<'a> Plugin<'a> {
    /// Returns the plug-in as [`Taxonomy`].
    #[must_use]
    pub fn taxonomy(self) -> &'a dyn Taxonomy {
        match self {
            Self::Taxonomy(plugin) => plugin,
            Self::WithSegmentAxes(plugin) => plugin,
        }
    }
}

struct Entry {
    declaration: FamilyDeclaration,
    first_declarer: usize,
    resolver: Option<usize>,
}

impl<'a> Registry<'a> {
    /// Creates a [`Registry`] from the plug-ins of one run, each as [`Plugin::Taxonomy`].
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError`] if a plug-in declares one family twice, two plug-ins resolve one
    /// family, two declarations of one family disagree, or two families overlap.
    pub fn new(plugins: Vec<&'a dyn Taxonomy>) -> Result<Self, RegistryError> {
        Self::with_plugins(plugins.into_iter().map(Plugin::Taxonomy).collect())
    }

    /// Creates a [`Registry`] from the plug-ins of one run, with or without segment axes.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError`] if a plug-in declares one family twice, two plug-ins resolve one
    /// family, two declarations of one family disagree, or two families overlap.
    pub fn with_plugins(plugins: Vec<Plugin<'a>>) -> Result<Self, RegistryError> {
        let mut families: BTreeMap<NamespaceFamily, Entry> = BTreeMap::new();
        for (index, plugin) in plugins.iter().enumerate() {
            let taxonomy = plugin.taxonomy();
            reject_repeated_family(taxonomy)?;
            for declaration in taxonomy.families() {
                add_declaration(&mut families, &plugins, index, declaration)?;
            }
        }
        reject_overlap(&families)?;
        Ok(Self {
            plugins,
            families,
            share_class_axes: BTreeMap::new(),
            template_rules: BTreeMap::new(),
            filed_sum_rules: BTreeMap::new(),
            balance_line_rules: BTreeMap::new(),
            per_share_class_rules: BTreeMap::new(),
            per_share_sum_rules: BTreeMap::new(),
            flow_part_rules: BTreeMap::new(),
        })
    }

    /// Returns the registry with the share-class axes of one of its plug-ins.
    ///
    /// `axes` must be the same object as a plug-in of the registry, so the axes and the alias lists
    /// of a family always come from one taxonomy.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::MissingShareClassPlugin`] if no plug-in of the registry is `axes`,
    /// and [`RegistryError::DuplicateShareClassAxes`] if the plug-in has share-class axes already.
    pub fn with_share_class_axes(
        mut self,
        axes: &'a dyn ShareClassAxes,
    ) -> Result<Self, RegistryError> {
        let index = self
            .index_of(axes)
            .ok_or_else(|| RegistryError::MissingShareClassPlugin {
                release: axes.release().id.clone(),
            })?;
        if self.share_class_axes.insert(index, axes).is_some() {
            return Err(RegistryError::DuplicateShareClassAxes {
                release: axes.release().id.clone(),
            });
        }
        Ok(self)
    }

    /// Returns the registry with the template rules of one of its plug-ins.
    ///
    /// `rules` must be the same object as a plug-in of the registry, so the rules and the release of
    /// a template always come from one taxonomy.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::MissingTemplatePlugin`] if no plug-in of the registry is `rules`,
    /// and [`RegistryError::DuplicateTemplateRules`] if the plug-in has template rules already.
    pub fn with_template_rules(
        mut self,
        rules: &'a dyn TemplateRules,
    ) -> Result<Self, RegistryError> {
        let index = self
            .index_of(rules)
            .ok_or_else(|| RegistryError::MissingTemplatePlugin {
                release: rules.release().id.clone(),
            })?;
        if self.template_rules.insert(index, rules).is_some() {
            return Err(RegistryError::DuplicateTemplateRules {
                release: rules.release().id.clone(),
            });
        }
        Ok(self)
    }

    /// Returns the registry with the filed sum rules of one of its plug-ins.
    ///
    /// `rules` must be the same object as a plug-in of the registry, so the rules and the release of
    /// a candidate always come from one taxonomy.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::MissingFiledSumPlugin`] if no plug-in of the registry is `rules`,
    /// and [`RegistryError::DuplicateFiledSumRules`] if the plug-in has filed sum rules already.
    pub fn with_filed_sum_rules(
        mut self,
        rules: &'a dyn FiledSumRules,
    ) -> Result<Self, RegistryError> {
        let index = self
            .index_of(rules)
            .ok_or_else(|| RegistryError::MissingFiledSumPlugin {
                release: rules.release().id.clone(),
            })?;
        if self.filed_sum_rules.insert(index, rules).is_some() {
            return Err(RegistryError::DuplicateFiledSumRules {
                release: rules.release().id.clone(),
            });
        }
        Ok(self)
    }

    /// Returns the registry with the flow part rules of one of its plug-ins.
    ///
    /// `rules` must be the same object as a plug-in of the registry, so the rules and the release of
    /// a candidate always come from one taxonomy.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::MissingFlowPartPlugin`] if no plug-in of the registry is `rules`,
    /// and [`RegistryError::DuplicateFlowPartRules`] if the plug-in has flow part rules already.
    pub fn with_flow_part_rules(
        mut self,
        rules: &'a dyn FlowPartRules,
    ) -> Result<Self, RegistryError> {
        let index = self
            .index_of(rules)
            .ok_or_else(|| RegistryError::MissingFlowPartPlugin {
                release: rules.release().id.clone(),
            })?;
        if self.flow_part_rules.insert(index, rules).is_some() {
            return Err(RegistryError::DuplicateFlowPartRules {
                release: rules.release().id.clone(),
            });
        }
        Ok(self)
    }

    /// Returns the registry with the balance line rules of one of its plug-ins.
    ///
    /// `rules` must be the same object as a plug-in of the registry, so the rules and the release of
    /// a candidate always come from one taxonomy.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::MissingBalanceLinePlugin`] if no plug-in of the registry is `rules`,
    /// and [`RegistryError::DuplicateBalanceLineRules`] if the plug-in has balance line rules already.
    pub fn with_balance_line_rules(
        mut self,
        rules: &'a dyn BalanceLineRules,
    ) -> Result<Self, RegistryError> {
        let index =
            self.index_of(rules)
                .ok_or_else(|| RegistryError::MissingBalanceLinePlugin {
                    release: rules.release().id.clone(),
                })?;
        if self.balance_line_rules.insert(index, rules).is_some() {
            return Err(RegistryError::DuplicateBalanceLineRules {
                release: rules.release().id.clone(),
            });
        }
        Ok(self)
    }

    /// Returns the registry with the per-share class rules of one of its plug-ins.
    ///
    /// `rules` must be the same object as a plug-in of the registry, so the rules and the release of
    /// a candidate always come from one taxonomy.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::MissingPerShareClassPlugin`] if no plug-in of the registry is `rules`,
    /// and [`RegistryError::DuplicatePerShareClassRules`] if the plug-in has per-share class rules already.
    pub fn with_per_share_class_rules(
        mut self,
        rules: &'a dyn PerShareClassRules,
    ) -> Result<Self, RegistryError> {
        let index =
            self.index_of(rules)
                .ok_or_else(|| RegistryError::MissingPerShareClassPlugin {
                    release: rules.release().id.clone(),
                })?;
        if self.per_share_class_rules.insert(index, rules).is_some() {
            return Err(RegistryError::DuplicatePerShareClassRules {
                release: rules.release().id.clone(),
            });
        }
        Ok(self)
    }

    /// Returns the registry with the per-share sum rules of one of its plug-ins.
    ///
    /// `rules` must be the same object as a plug-in of the registry, so the rules and the release of
    /// a candidate always come from one taxonomy.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::MissingPerShareSumPlugin`] if no plug-in of the registry is `rules`,
    /// and [`RegistryError::DuplicatePerShareSumRules`] if the plug-in has per-share sum rules already.
    pub fn with_per_share_sum_rules(
        mut self,
        rules: &'a dyn PerShareSumRules,
    ) -> Result<Self, RegistryError> {
        let index =
            self.index_of(rules)
                .ok_or_else(|| RegistryError::MissingPerShareSumPlugin {
                    release: rules.release().id.clone(),
                })?;
        if self.per_share_sum_rules.insert(index, rules).is_some() {
            return Err(RegistryError::DuplicatePerShareSumRules {
                release: rules.release().id.clone(),
            });
        }
        Ok(self)
    }

    /// Returns the index of the plug-in that is the same object as `taxonomy`.
    fn index_of(&self, taxonomy: &dyn Taxonomy) -> Option<usize> {
        self.plugins
            .iter()
            .position(|plugin| std::ptr::addr_eq(plugin.taxonomy(), taxonomy))
    }

    /// Returns the plug-in that resolves the family, or `None` if no plug-in resolves it.
    #[must_use]
    pub fn resolver(&self, family: &NamespaceFamily) -> Option<&'a dyn Taxonomy> {
        let index = self.families.get(family)?.resolver?;
        Some(self.plugins[index].taxonomy())
    }

    /// Returns the segment axes of the plug-in that resolves the family, or `None` if no plug-in
    /// resolves it or the resolver has no segment axes.
    #[must_use]
    pub fn segment_axes(&self, family: &NamespaceFamily) -> Option<&'a dyn SegmentAxes> {
        let index = self.families.get(family)?.resolver?;
        match self.plugins[index] {
            Plugin::WithSegmentAxes(plugin) => Some(plugin),
            Plugin::Taxonomy(_) => None,
        }
    }

    /// Returns the share-class axes of the plug-in that resolves the family, or `None` if no
    /// plug-in resolves it or the resolver has no share-class axes.
    #[must_use]
    pub fn share_class_axes(&self, family: &NamespaceFamily) -> Option<&'a dyn ShareClassAxes> {
        let index = self.families.get(family)?.resolver?;
        self.share_class_axes.get(&index).copied()
    }

    /// Returns the template rules of the plug-in that resolves the family, or `None` if no plug-in
    /// resolves it or the resolver has no template rules.
    #[must_use]
    pub fn template_rules(&self, family: &NamespaceFamily) -> Option<&'a dyn TemplateRules> {
        let index = self.families.get(family)?.resolver?;
        self.template_rules.get(&index).copied()
    }

    /// Returns the filed sum rules of the plug-in that resolves the family, or `None` if no plug-in
    /// resolves it or the resolver has no filed sum rules.
    #[must_use]
    pub fn filed_sum_rules(&self, family: &NamespaceFamily) -> Option<&'a dyn FiledSumRules> {
        let index = self.families.get(family)?.resolver?;
        self.filed_sum_rules.get(&index).copied()
    }

    /// Returns the flow part rules of the plug-in that resolves the family, or `None` if no plug-in
    /// resolves it or the resolver has no flow part rules.
    #[must_use]
    pub fn flow_part_rules(&self, family: &NamespaceFamily) -> Option<&'a dyn FlowPartRules> {
        let index = self.families.get(family)?.resolver?;
        self.flow_part_rules.get(&index).copied()
    }

    /// Returns the balance line rules of each plug-in that has them, in the order the registry received the
    /// plug-ins.
    pub(in crate::core) fn attached_balance_line_rules(
        &self,
    ) -> impl Iterator<Item = &'a dyn BalanceLineRules> {
        self.balance_line_rules.values().copied()
    }

    /// Returns the per-share class rules of each plug-in that has them, in the order the registry received the
    /// plug-ins.
    pub(in crate::core) fn attached_per_share_class_rules(
        &self,
    ) -> impl Iterator<Item = &'a dyn PerShareClassRules> {
        self.per_share_class_rules.values().copied()
    }

    /// Returns the per-share sum rules of each plug-in that has them, in the order the registry received the
    /// plug-ins.
    pub(in crate::core) fn attached_per_share_sum_rules(
        &self,
    ) -> impl Iterator<Item = &'a dyn PerShareSumRules> {
        self.per_share_sum_rules.values().copied()
    }

    /// Returns the template rules of each plug-in that resolves its own concept of total assets, in
    /// the order the registry received the plug-ins.
    pub(crate) fn routed_template_rules(&self) -> impl Iterator<Item = &'a dyn TemplateRules> {
        self.template_rules
            .iter()
            .filter(|(index, rules)| {
                self.families
                    .get(rules.total_assets().family())
                    .is_some_and(|entry| entry.resolver == Some(**index))
            })
            .map(|(_, rules)| *rules)
    }

    /// Returns the release IDs of the plug-ins, in the order the registry received them.
    pub fn release_ids(&self) -> impl Iterator<Item = &'a TaxonomyReleaseId> + '_ {
        self.plugins
            .iter()
            .map(|plugin| &plugin.taxonomy().release().id)
    }

    /// Returns the declaration of the family, or `None` if no plug-in declares it.
    #[must_use]
    pub fn declaration(&self, family: &NamespaceFamily) -> Option<&FamilyDeclaration> {
        Some(&self.families.get(family)?.declaration)
    }

    /// Splits a namespace URI into a declared family and a taxonomy version, for example
    /// `http://fasb.org/us-gaap/2017-01-31` into `us-gaap` and `us-gaap/2017`.
    ///
    /// Returns `None` if no declared pattern matches. The parser then decides whether the URI is an
    /// extension of the filing or an undeclared family.
    #[must_use]
    pub fn split_uri(&self, uri: &str) -> Option<(NamespaceFamily, TaxonomyVersion)> {
        self.families.iter().find_map(|(family, entry)| {
            entry
                .declaration
                .version_of_uri(uri)
                .map(|version| (family.clone(), version))
        })
    }

    /// Splits a Notes `version`, for example `us-gaap/2017`, into a declared family and a
    /// taxonomy version.
    ///
    /// Returns `None` if no declared prefix matches. The parser then decides whether the `version`
    /// marks an extension tag or an undeclared family.
    #[must_use]
    pub fn split_notes_version(
        &self,
        notes_version: &str,
    ) -> Option<(NamespaceFamily, TaxonomyVersion)> {
        self.families.iter().find_map(|(family, entry)| {
            entry
                .declaration
                .version_of_notes(notes_version)
                .map(|version| (family.clone(), version))
        })
    }
}

fn reject_repeated_family(plugin: &dyn Taxonomy) -> Result<(), RegistryError> {
    let declarations = plugin.families();
    for (index, declaration) in declarations.iter().enumerate() {
        if declarations[..index]
            .iter()
            .any(|earlier| earlier.family() == declaration.family())
        {
            return Err(RegistryError::RepeatedFamilyDeclaration {
                family: declaration.family().clone(),
                release: plugin.release().id.clone(),
            });
        }
    }
    Ok(())
}

fn add_declaration(
    families: &mut BTreeMap<NamespaceFamily, Entry>,
    plugins: &[Plugin<'_>],
    index: usize,
    declaration: &FamilyDeclaration,
) -> Result<(), RegistryError> {
    let resolver = declaration.resolves().then_some(index);
    let Some(entry) = families.get_mut(declaration.family()) else {
        families.insert(
            declaration.family().clone(),
            Entry {
                declaration: declaration.clone(),
                first_declarer: index,
                resolver,
            },
        );
        return Ok(());
    };
    if !entry.declaration.agrees_with(declaration) {
        return Err(RegistryError::InconsistentFamilyDeclaration {
            family: declaration.family().clone(),
            first: release_id(plugins, entry.first_declarer),
            second: release_id(plugins, index),
        });
    }
    match (entry.resolver, resolver) {
        (Some(first), Some(_)) => Err(RegistryError::DuplicateFamilyResolver {
            family: declaration.family().clone(),
            first: release_id(plugins, first),
            second: release_id(plugins, index),
        }),
        (None, Some(_)) => {
            entry.resolver = resolver;
            Ok(())
        }
        _ => Ok(()),
    }
}

fn reject_overlap(families: &BTreeMap<NamespaceFamily, Entry>) -> Result<(), RegistryError> {
    let entries: Vec<&Entry> = families.values().collect();
    for (index, entry) in entries.iter().enumerate() {
        if let Some(other) = entries[index + 1..]
            .iter()
            .find(|other| entry.declaration.overlaps(&other.declaration))
        {
            return Err(RegistryError::OverlappingFamilyDeclaration {
                first: entry.declaration.family().clone(),
                second: other.declaration.family().clone(),
            });
        }
    }
    Ok(())
}

fn release_id(plugins: &[Plugin<'_>], index: usize) -> TaxonomyReleaseId {
    plugins[index].taxonomy().release().id.clone()
}

/// The error of [`Registry::new`] and of the functions that attach the axes or the rules of a plug-in, such as
/// [`Registry::with_plugins`] and [`Registry::with_template_rules`].
///
/// The declarations of the plug-ins conflict, or an attach fails. An attach fails if the axes or
/// rules are not a plug-in of the registry, or if the plug-in has them already.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RegistryError {
    /// Two plug-ins resolve one family, so a fact of the family has no single resolver.
    #[error(
        "[DuplicateFamilyResolver] Plug-ins '{first}' and '{second}' both resolve the family '{family}'"
    )]
    DuplicateFamilyResolver {
        /// The family.
        family: NamespaceFamily,
        /// The release of the first plug-in that resolves the family.
        first: TaxonomyReleaseId,
        /// The release of the second plug-in that resolves the family.
        second: TaxonomyReleaseId,
    },

    /// Two plug-ins declare one family with other URI patterns or another Notes `version` prefix,
    /// so the split of a URI would depend on the order of the plug-ins.
    #[error(
        "[InconsistentFamilyDeclaration] Plug-ins '{first}' and '{second}' declare the family '{family}' with different URI patterns or Notes version prefixes"
    )]
    InconsistentFamilyDeclaration {
        /// The family.
        family: NamespaceFamily,
        /// The release of the plug-in that declared the family first.
        first: TaxonomyReleaseId,
        /// The release of the plug-in whose declaration disagrees.
        second: TaxonomyReleaseId,
    },

    /// Two families share a Notes `version` prefix, or have URI patterns whose text before and after
    /// the release overlaps, so the split would depend on the order of the families.
    #[error(
        "[OverlappingFamilyDeclaration] The families '{first}' and '{second}' share a Notes version prefix or have URI patterns whose text before and after the release overlaps"
    )]
    OverlappingFamilyDeclaration {
        /// The first family, in sort order.
        first: NamespaceFamily,
        /// The second family, in sort order.
        second: NamespaceFamily,
    },

    /// The share-class axes are not a plug-in of the registry, so no family routes to them.
    #[error(
        "[MissingShareClassPlugin] The share-class axes of release '{release}' are not a plug-in of the registry"
    )]
    MissingShareClassPlugin {
        /// The release of the share-class axes.
        release: TaxonomyReleaseId,
    },

    /// The share-class axes of one plug-in were attached twice.
    #[error(
        "[DuplicateShareClassAxes] The share-class axes of release '{release}' were attached twice"
    )]
    DuplicateShareClassAxes {
        /// The release of the plug-in.
        release: TaxonomyReleaseId,
    },

    /// The template rules are not a plug-in of the registry, so no family routes to them.
    #[error(
        "[MissingTemplatePlugin] The template rules of release '{release}' are not a plug-in of the registry"
    )]
    MissingTemplatePlugin {
        /// The release of the template rules.
        release: TaxonomyReleaseId,
    },

    /// The template rules of one plug-in were attached twice.
    #[error(
        "[DuplicateTemplateRules] The template rules of release '{release}' were attached twice"
    )]
    DuplicateTemplateRules {
        /// The release of the plug-in.
        release: TaxonomyReleaseId,
    },

    /// The filed sum rules are not a plug-in of the registry, so no family routes to them.
    #[error(
        "[MissingFiledSumPlugin] The filed sum rules of release '{release}' are not a plug-in of the registry"
    )]
    MissingFiledSumPlugin {
        /// The release of the filed sum rules.
        release: TaxonomyReleaseId,
    },

    /// The filed sum rules of one plug-in were attached twice.
    #[error(
        "[DuplicateFiledSumRules] The filed sum rules of release '{release}' were attached twice"
    )]
    DuplicateFiledSumRules {
        /// The release of the plug-in.
        release: TaxonomyReleaseId,
    },

    /// The flow part rules are not a plug-in of the registry, so no family routes to them.
    #[error(
        "[MissingFlowPartPlugin] The flow part rules of release '{release}' are not a plug-in of the registry"
    )]
    MissingFlowPartPlugin {
        /// The release of the flow part rules.
        release: TaxonomyReleaseId,
    },

    /// The flow part rules of one plug-in were attached twice.
    #[error(
        "[DuplicateFlowPartRules] The flow part rules of release '{release}' were attached twice"
    )]
    DuplicateFlowPartRules {
        /// The release of the plug-in.
        release: TaxonomyReleaseId,
    },

    /// The balance line rules are not a plug-in of the registry.
    #[error(
        "[MissingBalanceLinePlugin] The balance line rules of release '{release}' are not a plug-in of the registry"
    )]
    MissingBalanceLinePlugin {
        /// The release of the balance line rules.
        release: TaxonomyReleaseId,
    },

    /// The balance line rules of one plug-in were attached twice.
    #[error(
        "[DuplicateBalanceLineRules] The balance line rules of release '{release}' were attached twice"
    )]
    DuplicateBalanceLineRules {
        /// The release of the plug-in.
        release: TaxonomyReleaseId,
    },

    /// The per-share class rules are not a plug-in of the registry.
    #[error(
        "[MissingPerShareClassPlugin] The per-share class rules of release '{release}' are not a plug-in of the registry"
    )]
    MissingPerShareClassPlugin {
        /// The release of the per-share class rules.
        release: TaxonomyReleaseId,
    },

    /// The per-share class rules of one plug-in were attached twice.
    #[error(
        "[DuplicatePerShareClassRules] The per-share class rules of release '{release}' were attached twice"
    )]
    DuplicatePerShareClassRules {
        /// The release of the plug-in.
        release: TaxonomyReleaseId,
    },

    /// The per-share sum rules are not a plug-in of the registry.
    #[error(
        "[MissingPerShareSumPlugin] The per-share sum rules of release '{release}' are not a plug-in of the registry"
    )]
    MissingPerShareSumPlugin {
        /// The release of the per-share sum rules.
        release: TaxonomyReleaseId,
    },

    /// The per-share sum rules of one plug-in were attached twice.
    #[error(
        "[DuplicatePerShareSumRules] The per-share sum rules of release '{release}' were attached twice"
    )]
    DuplicatePerShareSumRules {
        /// The release of the plug-in.
        release: TaxonomyReleaseId,
    },

    /// One plug-in declares one family twice.
    #[error("[RepeatedFamilyDeclaration] Plug-in '{release}' declares the family '{family}' twice")]
    RepeatedFamilyDeclaration {
        /// The family.
        family: NamespaceFamily,
        /// The release of the plug-in.
        release: TaxonomyReleaseId,
    },
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::taxonomy::family::UriPattern;
    use crate::tests::fixtures::sample_taxonomy::{FakeTaxonomy, declaration, plugin};
    use crate::us_gaap::UsGaap;

    fn family(text: &str) -> NamespaceFamily {
        NamespaceFamily::new(text).expect(
            "Given a hardcoded family without whitespace, the creation should always succeed",
        )
    }

    fn release_id(text: &str) -> TaxonomyReleaseId {
        TaxonomyReleaseId::new(text)
            .expect("Given a hardcoded release ID with a year, the creation should always succeed")
    }

    fn us_gaap() -> FakeTaxonomy {
        plugin(
            "us-gaap/2026",
            vec![
                declaration("us-gaap", "http://fasb.org/us-gaap/{release}", true),
                declaration("dei", "http://xbrl.sec.gov/dei/{release}", true),
                declaration("country", "http://xbrl.sec.gov/country/{release}", false),
            ],
        )
    }

    fn version(text: &str) -> TaxonomyVersion {
        TaxonomyVersion::new(text).expect(
            "Given a hardcoded version without whitespace, the creation should always succeed",
        )
    }

    fn resolver_release(registry: &Registry<'_>, name: &str) -> Option<TaxonomyReleaseId> {
        registry
            .resolver(&family(name))
            .map(|plugin| plugin.release().id.clone())
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_registry() {
        implements_auto_traits::<Registry<'static>>();
    }

    #[test]
    const fn should_implement_auto_traits_for_registry_error() {
        implements_auto_traits::<RegistryError>();
    }

    #[test]
    const fn should_implement_auto_traits_for_plugin() {
        implements_auto_traits::<Plugin<'static>>();
    }

    #[test]
    fn should_return_release_ids_in_plugin_order_when_registry_has_two_plugins() {
        let us_gaap = us_gaap();
        let srt = plugin(
            "srt/2026",
            vec![declaration("srt", "http://fasb.org/srt/{release}", true)],
        );
        let registry = Registry::new(vec![&us_gaap, &srt]).expect(
            "Given two plug-ins with distinct families, the creation should always succeed",
        );

        let expected_result = vec![release_id("us-gaap/2026"), release_id("srt/2026")];

        let result: Vec<TaxonomyReleaseId> = registry.release_ids().cloned().collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_share_class_axes_when_none_are_attached() {
        let us_gaap = us_gaap();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");

        let expected_result = None;

        let result = registry
            .share_class_axes(&family("us-gaap"))
            .map(|plugin| plugin.release().id.clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_share_class_axes_of_the_resolver_when_attached_by_release() {
        let us_gaap = us_gaap();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_share_class_axes(&us_gaap)
            .expect("Given the axes of the one plug-in, the registry should always take them");

        let expected_result = Some(release_id("us-gaap/2026"));

        let result = registry
            .share_class_axes(&family("us-gaap"))
            .map(|plugin| plugin.release().id.clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_share_class_axes_when_another_plugin_resolves_the_family() {
        let us_gaap = us_gaap();
        let srt = plugin(
            "srt/2026",
            vec![declaration("srt", "http://fasb.org/srt/{release}", true)],
        );
        let registry = Registry::new(vec![&us_gaap, &srt])
            .expect("Given two plug-ins with distinct families, the creation should always succeed")
            .with_share_class_axes(&us_gaap)
            .expect(
                "Given the axes of a plug-in of the registry, the registry should always take them",
            );

        let expected_result = None;

        let result = registry
            .share_class_axes(&family("srt"))
            .map(|plugin| plugin.release().id.clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_share_class_axes_of_the_second_plugin_when_attached_to_it() {
        let us_gaap = us_gaap();
        let srt = plugin(
            "srt/2026",
            vec![declaration("srt", "http://fasb.org/srt/{release}", true)],
        );
        let registry = Registry::new(vec![&us_gaap, &srt])
            .expect("Given two plug-ins with distinct families, the creation should always succeed")
            .with_share_class_axes(&srt)
            .expect(
                "Given the axes of a plug-in of the registry, the registry should always take them",
            );

        let expected_result = Some(release_id("srt/2026"));

        let result = registry
            .share_class_axes(&family("srt"))
            .map(|plugin| plugin.release().id.clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_share_class_plugin_when_another_object_has_the_release() {
        let other_build = us_gaap();
        let us_gaap = us_gaap();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");

        let expected_result = Err(RegistryError::MissingShareClassPlugin {
            release: release_id("us-gaap/2026"),
        });

        let result = registry.with_share_class_axes(&other_build).map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_duplicate_share_class_axes_when_attached_twice() {
        let us_gaap = us_gaap();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_share_class_axes(&us_gaap)
            .expect("Given the axes of the one plug-in, the registry should always take them");

        let expected_result = Err(RegistryError::DuplicateShareClassAxes {
            release: release_id("us-gaap/2026"),
        });

        let result = registry.with_share_class_axes(&us_gaap).map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_release_when_the_share_class_axes_are_not_a_plugin() {
        let error = RegistryError::MissingShareClassPlugin {
            release: release_id("srt/2026"),
        };

        let expected_result = "[MissingShareClassPlugin] The share-class axes of release 'srt/2026' are not a plug-in of the registry";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_release_when_the_share_class_axes_are_attached_twice() {
        let error = RegistryError::DuplicateShareClassAxes {
            release: release_id("us-gaap/2026"),
        };

        let expected_result = "[DuplicateShareClassAxes] The share-class axes of release 'us-gaap/2026' were attached twice";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_share_class_plugin_when_no_plugin_has_the_release() {
        let us_gaap = us_gaap();
        let srt = plugin(
            "srt/2026",
            vec![declaration("srt", "http://fasb.org/srt/{release}", true)],
        );
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");

        let expected_result = Err(RegistryError::MissingShareClassPlugin {
            release: release_id("srt/2026"),
        });

        let result = registry.with_share_class_axes(&srt).map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_template_rules_when_none_are_attached() {
        let us_gaap = us_gaap();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");

        let expected_result = None;

        let result = registry
            .template_rules(&family("us-gaap"))
            .map(|plugin| plugin.release().id.clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_template_rules_of_the_second_plugin_when_attached_to_it() {
        let us_gaap = us_gaap();
        let srt = plugin(
            "srt/2026",
            vec![declaration("srt", "http://fasb.org/srt/{release}", true)],
        );
        let registry = Registry::new(vec![&us_gaap, &srt])
            .expect("Given two plug-ins with distinct families, the creation should always succeed")
            .with_template_rules(&srt)
            .expect(
                "Given the rules of a plug-in of the registry, the registry should always take them",
            );

        let expected_result = (None, Some(release_id("srt/2026")));

        let release_of = |name| {
            registry
                .template_rules(&family(name))
                .map(|plugin| plugin.release().id.clone())
        };
        let result = (release_of("us-gaap"), release_of("srt"));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_template_plugin_when_another_object_has_the_release() {
        let other_build = us_gaap();
        let us_gaap = us_gaap();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");

        let expected_result = Err(RegistryError::MissingTemplatePlugin {
            release: release_id("us-gaap/2026"),
        });

        let result = registry.with_template_rules(&other_build).map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_duplicate_template_rules_when_attached_twice() {
        let us_gaap = us_gaap();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_template_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");

        let expected_result = Err(RegistryError::DuplicateTemplateRules {
            release: release_id("us-gaap/2026"),
        });

        let result = registry.with_template_rules(&us_gaap).map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_release_when_the_template_rules_are_not_a_plugin() {
        let error = RegistryError::MissingTemplatePlugin {
            release: release_id("srt/2026"),
        };

        let expected_result = "[MissingTemplatePlugin] The template rules of release 'srt/2026' are not a plug-in of the registry";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_release_when_the_template_rules_are_attached_twice() {
        let error = RegistryError::DuplicateTemplateRules {
            release: release_id("us-gaap/2026"),
        };

        let expected_result = "[DuplicateTemplateRules] The template rules of release 'us-gaap/2026' were attached twice";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_segment_axes_when_resolver_implements_only_taxonomy() {
        let us_gaap = us_gaap();
        let plugins = vec![Plugin::Taxonomy(&us_gaap)];

        let expected_result = None;

        let registry = Registry::with_plugins(plugins)
            .expect("Given one plug-in, the creation should always succeed");
        let result = registry
            .segment_axes(&family("us-gaap"))
            .map(|plugin| plugin.release().id.clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_registry_from_plugins_when_two_plugins_resolve_one_family() {
        let first = us_gaap();
        let second = plugin(
            "ifrs-full/2025",
            vec![declaration(
                "dei",
                "http://xbrl.sec.gov/dei/{release}",
                true,
            )],
        );
        let plugins = vec![Plugin::Taxonomy(&first), Plugin::Taxonomy(&second)];

        let expected_result = Some(RegistryError::DuplicateFamilyResolver {
            family: family("dei"),
            first: release_id("us-gaap/2026"),
            second: release_id("ifrs-full/2025"),
        });

        let result = Registry::with_plugins(plugins).err();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_registry_when_two_plugins_resolve_one_family() {
        let first = us_gaap();
        let second = plugin(
            "ifrs-full/2025",
            vec![declaration(
                "dei",
                "http://xbrl.sec.gov/dei/{release}",
                true,
            )],
        );
        let plugins: Vec<&dyn Taxonomy> = vec![&first, &second];

        let expected_result = Some(RegistryError::DuplicateFamilyResolver {
            family: family("dei"),
            first: release_id("us-gaap/2026"),
            second: release_id("ifrs-full/2025"),
        });

        let result = Registry::new(plugins).err();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_accept_registry_when_two_plugins_declare_one_family_they_do_not_resolve() {
        let first = us_gaap();
        let second = plugin(
            "ifrs-full/2025",
            vec![declaration(
                "country",
                "http://xbrl.sec.gov/country/{release}",
                false,
            )],
        );
        let plugins: Vec<&dyn Taxonomy> = vec![&first, &second];

        Registry::new(plugins).expect("Given two agreeing declarations without a second resolver, the creation should always succeed");
    }

    #[test]
    fn should_route_to_resolver_when_another_plugin_only_declares_the_family() {
        let declaring = plugin(
            "ifrs-full/2025",
            vec![declaration(
                "dei",
                "http://xbrl.sec.gov/dei/{release}",
                false,
            )],
        );
        let resolving = us_gaap();
        let plugins: Vec<&dyn Taxonomy> = vec![&declaring, &resolving];

        let expected_result = Some(release_id("us-gaap/2026"));

        let registry = Registry::new(plugins).expect(
            "Given agreeing declarations and one resolver, the creation should always succeed",
        );
        let result = resolver_release(&registry, "dei");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_registry_when_two_declarations_of_one_family_disagree() {
        let first = us_gaap();
        let second = plugin(
            "ifrs-full/2025",
            vec![declaration(
                "country",
                "https://xbrl.sec.gov/country/{release}",
                false,
            )],
        );
        let plugins: Vec<&dyn Taxonomy> = vec![&first, &second];

        let expected_result = Some(RegistryError::InconsistentFamilyDeclaration {
            family: family("country"),
            first: release_id("us-gaap/2026"),
            second: release_id("ifrs-full/2025"),
        });

        let result = Registry::new(plugins).err();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_route_no_fact_when_family_is_only_declared() {
        let us_gaap = us_gaap();
        let plugins: Vec<&dyn Taxonomy> = vec![&us_gaap];

        let expected_result = None;

        let registry =
            Registry::new(plugins).expect("Given one plug-in, the creation should always succeed");
        let result = resolver_release(&registry, "country");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_split_uri_when_a_declared_pattern_matches() {
        let us_gaap = us_gaap();
        let plugins: Vec<&dyn Taxonomy> = vec![&us_gaap];
        let uri = "http://fasb.org/us-gaap/2017-01-31";

        let expected_result = Some((family("us-gaap"), version("us-gaap/2017")));

        let registry =
            Registry::new(plugins).expect("Given one plug-in, the creation should always succeed");
        let result = registry.split_uri(uri);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_split_notes_version_when_family_is_only_declared() {
        let us_gaap = us_gaap();
        let plugins: Vec<&dyn Taxonomy> = vec![&us_gaap];
        let notes_version = "country/2024";

        let expected_result = Some((family("country"), version("country/2024")));

        let registry =
            Registry::new(plugins).expect("Given one plug-in, the creation should always succeed");
        let result = registry.split_notes_version(notes_version);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_split_uri_when_no_plugin_declares_its_family() {
        let us_gaap = us_gaap();
        let plugins: Vec<&dyn Taxonomy> = vec![&us_gaap];
        let uri = "http://xbrl.sec.gov/ecd/2023";

        let expected_result = None;

        let registry =
            Registry::new(plugins).expect("Given one plug-in, the creation should always succeed");
        let result = registry.split_uri(uri);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_both_releases_when_two_plugins_resolve_one_family() {
        let error = RegistryError::DuplicateFamilyResolver {
            family: family("dei"),
            first: release_id("us-gaap/2026"),
            second: release_id("ifrs-full/2025"),
        };

        let expected_result = "[DuplicateFamilyResolver] Plug-ins 'us-gaap/2026' and 'ifrs-full/2025' both resolve the family 'dei'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_registry_when_two_families_share_a_notes_prefix() {
        let first = us_gaap();
        let second = plugin(
            "ifrs-full/2025",
            vec![
                FamilyDeclaration::new(
                    family("ifrs-full"),
                    vec![UriPattern::new("https://xbrl.ifrs.org/taxonomy/{release}/ifrs-full")
                        .expect("Given a hardcoded pattern with one placeholder, the creation should always succeed")],
                    "dei",
                    true,
                )
                .expect("Given a hardcoded declaration, the creation should always succeed"),
            ],
        );
        let plugins: Vec<&dyn Taxonomy> = vec![&first, &second];

        let expected_result = Some(RegistryError::OverlappingFamilyDeclaration {
            first: family("dei"),
            second: family("ifrs-full"),
        });

        let result = Registry::new(plugins).err();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_registry_when_one_uri_matches_patterns_of_two_families() {
        let first = us_gaap();
        let second = plugin(
            "us-gaap-full/2026",
            vec![declaration(
                "us-gaap-full",
                "http://fasb.org/us-gaap/{release}-full",
                false,
            )],
        );
        let plugins: Vec<&dyn Taxonomy> = vec![&first, &second];

        let expected_result = Some(RegistryError::OverlappingFamilyDeclaration {
            first: family("us-gaap"),
            second: family("us-gaap-full"),
        });

        let result = Registry::new(plugins).err();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_registry_when_one_plugin_declares_a_family_twice() {
        let repeating = plugin(
            "us-gaap/2026",
            vec![
                declaration("dei", "http://xbrl.sec.gov/dei/{release}", true),
                declaration("dei", "http://xbrl.sec.gov/dei/{release}", false),
            ],
        );
        let plugins: Vec<&dyn Taxonomy> = vec![&repeating];

        let expected_result = Some(RegistryError::RepeatedFamilyDeclaration {
            family: family("dei"),
            release: release_id("us-gaap/2026"),
        });

        let result = Registry::new(plugins).err();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_both_releases_when_two_declarations_disagree() {
        let error = RegistryError::InconsistentFamilyDeclaration {
            family: family("country"),
            first: release_id("us-gaap/2026"),
            second: release_id("ifrs-full/2025"),
        };

        let expected_result = "[InconsistentFamilyDeclaration] Plug-ins 'us-gaap/2026' and 'ifrs-full/2025' declare the family 'country' with different URI patterns or Notes version prefixes";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_declaration_when_family_is_declared() {
        let us_gaap = us_gaap();
        let plugins: Vec<&dyn Taxonomy> = vec![&us_gaap];

        let dei = family("dei");

        let expected_result = Some(&declaration(
            "dei",
            "http://xbrl.sec.gov/dei/{release}",
            true,
        ));

        let registry =
            Registry::new(plugins).expect("Given one plug-in, the creation should always succeed");
        let result = registry.declaration(&dei);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_filed_sum_rules_when_none_are_attached() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");

        let expected_result = None;

        let result = registry
            .filed_sum_rules(&family("us-gaap"))
            .map(|plugin| plugin.release().id.clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_filed_sum_rules_of_the_resolver_when_attached() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_filed_sum_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");

        let expected_result = Some(us_gaap.release().id.clone());

        let result = registry
            .filed_sum_rules(&family("us-gaap"))
            .map(|plugin| plugin.release().id.clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_filed_sum_plugin_when_another_object_has_the_release() {
        let other_build = UsGaap::new();
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");

        let expected_result = Err(RegistryError::MissingFiledSumPlugin {
            release: us_gaap.release().id.clone(),
        });

        let result = registry.with_filed_sum_rules(&other_build).map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_duplicate_filed_sum_rules_when_attached_twice() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_filed_sum_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");

        let expected_result = Err(RegistryError::DuplicateFiledSumRules {
            release: us_gaap.release().id.clone(),
        });

        let result = registry.with_filed_sum_rules(&us_gaap).map(|_| ());

        assert_eq!(result, expected_result);
    }
    #[test]
    fn should_return_no_flow_part_rules_when_none_are_attached() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");

        let expected_result = None;

        let result = registry
            .flow_part_rules(&family("us-gaap"))
            .map(|plugin| plugin.release().id.clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_flow_part_rules_of_the_resolver_when_attached() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_flow_part_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");

        let expected_result = Some(us_gaap.release().id.clone());

        let result = registry
            .flow_part_rules(&family("us-gaap"))
            .map(|plugin| plugin.release().id.clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_flow_part_plugin_when_another_object_has_the_release() {
        let other_build = UsGaap::new();
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");

        let expected_result = Err(RegistryError::MissingFlowPartPlugin {
            release: us_gaap.release().id.clone(),
        });

        let result = registry.with_flow_part_rules(&other_build).map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_duplicate_flow_part_rules_when_attached_twice() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_flow_part_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");

        let expected_result = Err(RegistryError::DuplicateFlowPartRules {
            release: us_gaap.release().id.clone(),
        });

        let result = registry.with_flow_part_rules(&us_gaap).map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_balance_line_plugin_when_another_object_has_the_release() {
        let other_build = UsGaap::new();
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");

        let expected_result = Err(RegistryError::MissingBalanceLinePlugin {
            release: us_gaap.release().id.clone(),
        });

        let result = registry.with_balance_line_rules(&other_build).map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_duplicate_balance_line_rules_when_attached_twice() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_balance_line_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");

        let expected_result = Err(RegistryError::DuplicateBalanceLineRules {
            release: us_gaap.release().id.clone(),
        });

        let result = registry.with_balance_line_rules(&us_gaap).map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_per_share_class_plugin_when_another_object_has_the_release() {
        let other_build = UsGaap::new();
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");

        let expected_result = Err(RegistryError::MissingPerShareClassPlugin {
            release: us_gaap.release().id.clone(),
        });

        let result = registry
            .with_per_share_class_rules(&other_build)
            .map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_duplicate_per_share_class_rules_when_attached_twice() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_per_share_class_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");

        let expected_result = Err(RegistryError::DuplicatePerShareClassRules {
            release: us_gaap.release().id.clone(),
        });

        let result = registry.with_per_share_class_rules(&us_gaap).map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_missing_per_share_sum_plugin_when_another_object_has_the_release() {
        let other_build = UsGaap::new();
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");

        let expected_result = Err(RegistryError::MissingPerShareSumPlugin {
            release: us_gaap.release().id.clone(),
        });

        let result = registry.with_per_share_sum_rules(&other_build).map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_duplicate_per_share_sum_rules_when_attached_twice() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_per_share_sum_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");

        let expected_result = Err(RegistryError::DuplicatePerShareSumRules {
            release: us_gaap.release().id.clone(),
        });

        let result = registry.with_per_share_sum_rules(&us_gaap).map(|_| ());

        assert_eq!(result, expected_result);
    }
}
