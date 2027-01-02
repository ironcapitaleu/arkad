//! # US-GAAP Taxonomy
//!
//! Provides [`UsGaap`], the plug-in for the US GAAP taxonomy of the FASB and the other SEC
//! taxonomies that US GAAP filings use.
//!
//! The plug-in builds its data from the tables of one FASB release, which the generator
//! writes into [`taxonomy`]. It resolves the families `us-gaap`, `srt`, and `dei`. It declares
//! the other SEC taxonomies without resolving them, so the registry can split their URIs.
//!
//! ## Modules
//!
//! - [`mappings`]: The alias lists of the standard concepts.
//! - [`removed`]: The generated table of the elements that earlier releases define and the
//!   release does not.
//! - [`table`]: The row types of the generated tables.
//! - [`taxonomy`]: The generated tables of the release: calculation arcs and element data.
//! - `template`: The rules that tell the industry of a filing.
//! - [`generator`]: Writes [`taxonomy`] from the vendored FASB files. Only with the `generator`
//!   feature.

use std::collections::BTreeSet;
use std::str::FromStr;

use bigdecimal::BigDecimal;

use crate::core::concept::{ConceptName, NamespaceFamily};
use crate::core::elements::{
    BalanceSheetConcept, CanonicalElementKind, CashFlowConcept, PerShareConcept,
};
use crate::core::filing::EntityId;
use crate::core::release::{Sha256, TaxonomyRelease, TaxonomyReleaseId};
use crate::core::rule::RuleId;
use crate::core::scope::Scope;
use crate::core::taxonomy::Taxonomy;
use crate::core::taxonomy::balance_line::{
    BalanceLineRule, BalanceLineRules, ClosingBalance, EntitySplit, OutsideLine,
};
use crate::core::taxonomy::family::{FamilyDeclaration, UriPattern};
use crate::core::taxonomy::filed_sum::{FiledSumRule, FiledSumRules};
use crate::core::taxonomy::flow_part::{FlowPartRule, FlowPartRules};
use crate::core::taxonomy::per_share_class::{PerShareClassRule, PerShareClassRules};
use crate::core::taxonomy::per_share_sum::{PerShareSumRule, PerShareSumRules};
use crate::core::taxonomy::reference::{
    CalculationArc, CalculationTree, ConceptAliases, DetailAxis, ElementReference, ExtensionAlias,
    LineTotal, PartAliases,
};
use crate::core::taxonomy::removed::{RemovedElement, RemovedElements};
use crate::core::taxonomy::segment::{
    MemberRole, ReconciliationRole, SegmentAxes, SegmentAxis, SegmentAxisKind,
};
use crate::core::taxonomy::share_class::{
    ComponentMember, ComponentRole, ShareClassAxes, ShareClassAxis, ShareClassAxisKind,
};
use crate::core::taxonomy::template::{TemplateRule, TemplateRules};

// rustdoc sees the generator too, so the doc check covers it. A normal build leaves it out.
#[cfg(any(doc, feature = "generator"))]
pub mod generator;
pub mod mappings;
// The generator writes this file. rustfmt must not reflow it, so a run of the generator gives the
// checked-in bytes.
#[rustfmt::skip]
pub mod removed;
pub mod table;
// The generator writes this file. rustfmt must not reflow it, so a run of the generator gives the
// checked-in bytes.
#[rustfmt::skip]
pub mod taxonomy;
mod template;

/// The scheme of the entities of [`mappings::EXTENSION_CONCEPTS`], as a filing with the SEC names it.
const CIK_SCHEME: &str = "http://www.sec.gov/CIK";

/// The family of the US GAAP concepts.
const US_GAAP_FAMILY: &str = "us-gaap";

/// The axis of kind [`SegmentAxisKind::ConsolidationItems`].
const CONSOLIDATION_ITEMS_AXIS: &str = "ConsolidationItems";

/// The segment axes of the plug-in, as written in `dimensions`. `SegmentReportingInformationBySegment`
/// is the business-segment axis of filings of 2011.
const SEGMENT_AXES: &[SegmentAxis] = &[
    SegmentAxis::new("BusinessSegments", SegmentAxisKind::BusinessSegment),
    SegmentAxis::new(
        "SegmentReportingInformationBySegment",
        SegmentAxisKind::BusinessSegment,
    ),
    SegmentAxis::new("Geographical", SegmentAxisKind::Geography),
    SegmentAxis::new("ProductOrService", SegmentAxisKind::Product),
    SegmentAxis::new(
        CONSOLIDATION_ITEMS_AXIS,
        SegmentAxisKind::ConsolidationItems,
    ),
    SegmentAxis::new("Subsegments", SegmentAxisKind::Subsegment),
    SegmentAxis::new(
        "SubsegmentsConsolidationItems",
        SegmentAxisKind::SubsegmentConsolidationItems,
    ),
];

/// The axis of kind [`ShareClassAxisKind::EquityComponents`].
const EQUITY_COMPONENTS_AXIS: &str = "EquityComponents";

/// The axis of the classes of shares.
const CLASS_OF_STOCK_AXIS: &str = "ClassOfStock";

/// The axes that filers use for the classes of an amount per share or per unit, in priority order. A partnership uses the
/// last two.
const PER_SHARE_CLASS_AXES: &[&str] = &[
    CLASS_OF_STOCK_AXIS,
    "LimitedPartnersCapitalAccountByClass",
    "PartnerCapitalComponents",
];

/// The share-class axes of the plug-in, as written in `dimensions`.
const SHARE_CLASS_AXES: &[ShareClassAxis] = &[
    ShareClassAxis::new(CLASS_OF_STOCK_AXIS, ShareClassAxisKind::ClassOfStock),
    ShareClassAxis::new(EQUITY_COMPONENTS_AXIS, ShareClassAxisKind::EquityComponents),
];

/// The members of [`EQUITY_COMPONENTS_AXIS`] that can hold the total of shares.
const COMPONENT_MEMBERS: &[ComponentMember] = &[
    ComponentMember::new(
        EQUITY_COMPONENTS_AXIS,
        "CommonStock",
        ComponentRole::CommonStock,
    ),
    ComponentMember::new(
        EQUITY_COMPONENTS_AXIS,
        "CommonStockIncludingAdditionalPaidInCapital",
        ComponentRole::CommonStockWithCapital,
    ),
];

/// The members of [`CONSOLIDATION_ITEMS_AXIS`] that have a role in the reconciliation.
const MEMBER_ROLES: &[MemberRole] = &[
    MemberRole::new(
        CONSOLIDATION_ITEMS_AXIS,
        "OperatingSegments",
        ReconciliationRole::Segment,
    ),
    MemberRole::new(
        CONSOLIDATION_ITEMS_AXIS,
        "IntersegmentElimination",
        ReconciliationRole::Elimination,
    ),
    MemberRole::new(
        CONSOLIDATION_ITEMS_AXIS,
        "ConsolidationEliminations",
        ReconciliationRole::Elimination,
    ),
    MemberRole::new(
        CONSOLIDATION_ITEMS_AXIS,
        "CorporateNonSegment",
        ReconciliationRole::Corporate,
    ),
    MemberRole::new(
        CONSOLIDATION_ITEMS_AXIS,
        "MaterialReconcilingItems",
        ReconciliationRole::Corporate,
    ),
];

/// One family that the plug-in declares.
struct FamilySpec {
    /// The family, which is also the prefix of its Notes `version`.
    name: &'static str,
    /// The URI patterns of the family.
    uri_patterns: &'static [&'static str],
    /// Whether the plug-in resolves the facts of the family.
    resolves: bool,
}

/// The families that the plug-in declares. The URI patterns name the hosts of the FASB, of the
/// SEC, and of XBRL US, which published the `us-gaap` and `dei` releases of 2009 and 2010.
const FAMILIES: &[FamilySpec] = &[
    FamilySpec {
        name: US_GAAP_FAMILY,
        uri_patterns: &[
            "http://fasb.org/us-gaap/{release}",
            "http://xbrl.us/us-gaap/{release}",
        ],
        resolves: true,
    },
    FamilySpec {
        name: "srt",
        uri_patterns: &["http://fasb.org/srt/{release}"],
        resolves: true,
    },
    FamilySpec {
        name: "dei",
        uri_patterns: &[
            "http://xbrl.sec.gov/dei/{release}",
            "http://xbrl.us/dei/{release}",
        ],
        resolves: true,
    },
    FamilySpec {
        name: "country",
        uri_patterns: &["http://xbrl.sec.gov/country/{release}"],
        resolves: false,
    },
    FamilySpec {
        name: "currency",
        uri_patterns: &["http://xbrl.sec.gov/currency/{release}"],
        resolves: false,
    },
    FamilySpec {
        name: "cyd",
        uri_patterns: &["http://xbrl.sec.gov/cyd/{release}"],
        resolves: false,
    },
    FamilySpec {
        name: "ecd",
        uri_patterns: &["http://xbrl.sec.gov/ecd/{release}"],
        resolves: false,
    },
    FamilySpec {
        name: "exch",
        uri_patterns: &["http://xbrl.sec.gov/exch/{release}"],
        resolves: false,
    },
    FamilySpec {
        name: "ffd",
        uri_patterns: &["http://xbrl.sec.gov/ffd/{release}"],
        resolves: false,
    },
    FamilySpec {
        name: "invest",
        uri_patterns: &["http://xbrl.sec.gov/invest/{release}"],
        resolves: false,
    },
    FamilySpec {
        name: "naics",
        uri_patterns: &["http://xbrl.sec.gov/naics/{release}"],
        resolves: false,
    },
    FamilySpec {
        name: "rxp",
        uri_patterns: &["http://xbrl.sec.gov/rxp/{release}"],
        resolves: false,
    },
    FamilySpec {
        name: "sic",
        uri_patterns: &["http://xbrl.sec.gov/sic/{release}"],
        resolves: false,
    },
    FamilySpec {
        name: "snj",
        uri_patterns: &["http://xbrl.sec.gov/snj/{release}"],
        resolves: false,
    },
    FamilySpec {
        name: "spac",
        uri_patterns: &["http://xbrl.sec.gov/spac/{release}"],
        resolves: false,
    },
    FamilySpec {
        name: "stpr",
        uri_patterns: &["http://xbrl.sec.gov/stpr/{release}"],
        resolves: false,
    },
];

/// The plug-in for US GAAP filings.
///
/// It holds the release, the family declarations, the alias lists of [`mappings`], the
/// calculation tree, the element reference data of the generated tables, and the template rules.
///
/// [`Taxonomy::aliases`] returns one alias list per definition of
/// [`mappings::REQUIRED_CONCEPTS`] and [`mappings::OPTIONAL_CONCEPTS`], in that order.
/// [`Taxonomy::elements`] holds the elements of the `us-gaap`, `srt`, and `dei` 2026 schemas,
/// including the ones a schema marks as deprecated. It holds no element that an earlier release
/// removed, such as `SalesRevenueNet`. [`RemovedElements::removed_elements`] holds those, the
/// elements of the `us-gaap` schemas 2012 to 2025 that the 2026 schema does not define.
///
/// # Examples
///
/// ```
/// use xbrl::core::taxonomy::Taxonomy;
/// use xbrl::us_gaap::UsGaap;
///
/// let us_gaap = UsGaap::new();
///
/// let expected_result = "us-gaap/2026";
///
/// let result = us_gaap.release().id.as_str();
///
/// assert_eq!(result, expected_result);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsGaap {
    release: TaxonomyRelease,
    families: Vec<FamilyDeclaration>,
    aliases: Vec<ConceptAliases>,
    filed_sum_rules: Vec<FiledSumRule>,
    flow_part_rules: Vec<FlowPartRule>,
    balance_line_rules: Vec<BalanceLineRule>,
    per_share_class_rules: Vec<PerShareClassRule>,
    per_share_sum_rules: Vec<PerShareSumRule>,
    calculation_tree: CalculationTree,
    elements: Vec<ElementReference>,
    removed_elements: Vec<RemovedElement>,
    template_rules: Vec<TemplateRule>,
    total_assets: ConceptName,
    classified_concepts: Vec<ConceptName>,
}

impl UsGaap {
    /// Creates a [`UsGaap`] from the generated tables, the definitions of [`mappings`], and the
    /// rules of the module `template`.
    ///
    /// # Panics
    ///
    /// Panics if a value of the generated tables, of the family declarations, of the
    /// definitions, or of the template rules breaks the rule of its type. The unit tests build the
    /// plug-in, so a bad value fails them.
    #[must_use]
    pub fn new() -> Self {
        let release_id = TaxonomyReleaseId::new(taxonomy::RELEASE_ID)
            .expect("Given the generated release ID, the creation should always succeed");
        let checksum = Sha256::from_str(taxonomy::RELEASE_CHECKSUM)
            .expect("Given the generated hex digest, the parse should always succeed");
        let calculation_tree = CalculationTree {
            arcs: taxonomy::CALCULATION_ARCS
                .iter()
                .map(calculation_arc)
                .collect(),
        };
        Self {
            release: TaxonomyRelease {
                id: release_id.clone(),
                checksum,
            },
            families: FAMILIES.iter().map(declaration).collect(),
            aliases: alias_lists(
                mappings::LINE_TOTAL_CONCEPTS,
                mappings::PARTS_TOTAL_CONCEPTS,
                &calculation_tree,
            ),
            filed_sum_rules: vec![capital_expenditures_filed_sum()],
            balance_line_rules: vec![cash_balance_line()],
            per_share_class_rules: earnings_per_share_of_a_class(),
            per_share_sum_rules: earnings_per_share_of_two_parts(),
            flow_part_rules: mappings::FLOW_PARTS.iter().map(flow_part_rule).collect(),
            calculation_tree,
            elements: taxonomy::ELEMENTS
                .iter()
                .map(|row| element_reference(row, &release_id))
                .collect(),
            removed_elements: removed::REMOVED_ELEMENTS
                .iter()
                .map(removed_element)
                .collect(),
            template_rules: template::template_rules(),
            total_assets: template::total_assets(),
            classified_concepts: template::classified_concepts(),
        }
    }
}

impl UsGaap {
    /// Returns the standard concepts whose definition in [`mappings`] has the flag `required`, in
    /// the order of [`mappings::REQUIRED_CONCEPTS`], then [`mappings::OPTIONAL_CONCEPTS`].
    ///
    /// [`standardize_series`](crate::core::series::standardize_series) takes them to report a
    /// [`Finding::MissingRequired`](crate::core::finding::Finding::MissingRequired).
    #[must_use]
    pub fn required_concepts(&self) -> Vec<CanonicalElementKind> {
        mappings::REQUIRED_CONCEPTS
            .iter()
            .chain(mappings::OPTIONAL_CONCEPTS)
            .filter(|definition| definition.required())
            .map(mappings::ConceptDefinition::canonical_element)
            .collect()
    }
}

impl Default for UsGaap {
    fn default() -> Self {
        Self::new()
    }
}

impl Taxonomy for UsGaap {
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
        &self.calculation_tree
    }

    /// Finds the element by a binary search, because the generator sorts the elements by family
    /// and name.
    fn element(&self, concept: &ConceptName) -> Option<&ElementReference> {
        let key = (concept.family().as_str(), concept.local_name());
        self.elements
            .binary_search_by(|element| {
                (
                    element.concept.family().as_str(),
                    element.concept.local_name(),
                )
                    .cmp(&key)
            })
            .ok()
            .map(|index| &self.elements[index])
    }

    fn elements(&self) -> &[ElementReference] {
        &self.elements
    }
}

impl RemovedElements for UsGaap {
    /// Finds the element by a binary search, because the generator sorts the elements by name.
    fn removed_element(&self, concept: &ConceptName) -> Option<&RemovedElement> {
        if concept.family().as_str() != US_GAAP_FAMILY {
            return None;
        }
        self.removed_elements
            .binary_search_by(|element| {
                element
                    .reference
                    .concept
                    .local_name()
                    .cmp(concept.local_name())
            })
            .ok()
            .map(|index| &self.removed_elements[index])
    }

    fn removed_elements(&self) -> &[RemovedElement] {
        &self.removed_elements
    }
}

impl SegmentAxes for UsGaap {
    fn segment_axes(&self) -> &[SegmentAxis] {
        SEGMENT_AXES
    }

    fn member_roles(&self) -> &[MemberRole] {
        MEMBER_ROLES
    }
}

impl ShareClassAxes for UsGaap {
    fn share_class_axes(&self) -> &[ShareClassAxis] {
        SHARE_CLASS_AXES
    }

    fn component_members(&self) -> &[ComponentMember] {
        COMPONENT_MEMBERS
    }
}

impl FiledSumRules for UsGaap {
    fn filed_sum_rules(&self) -> &[FiledSumRule] {
        &self.filed_sum_rules
    }
}

impl FlowPartRules for UsGaap {
    fn flow_part_rules(&self) -> &[FlowPartRule] {
        &self.flow_part_rules
    }
}

impl PerShareClassRules for UsGaap {
    fn per_share_class_rules(&self) -> &[PerShareClassRule] {
        &self.per_share_class_rules
    }
}

impl PerShareSumRules for UsGaap {
    fn per_share_sum_rules(&self) -> &[PerShareSumRule] {
        &self.per_share_sum_rules
    }
}

impl BalanceLineRules for UsGaap {
    fn balance_line_rules(&self) -> &[BalanceLineRule] {
        &self.balance_line_rules
    }
}

impl TemplateRules for UsGaap {
    fn template_rules(&self) -> &[TemplateRule] {
        &self.template_rules
    }

    fn total_assets(&self) -> &ConceptName {
        &self.total_assets
    }

    fn classified_concepts(&self) -> &[ConceptName] {
        &self.classified_concepts
    }
}

/// Returns the family of the text `name`.
fn family(name: &str) -> NamespaceFamily {
    NamespaceFamily::new(name)
        .expect("Given a family of the plug-in or the tables, the creation should always succeed")
}

/// Returns the concept `name` of the family `family_name`.
fn concept(family_name: &str, name: &str) -> ConceptName {
    ConceptName::new(family(family_name), name)
        .expect("Given a concept name of the tables, the creation should always succeed")
}

/// Returns the declaration of one family of [`FAMILIES`].
fn declaration(spec: &FamilySpec) -> FamilyDeclaration {
    let uri_patterns = spec
        .uri_patterns
        .iter()
        .map(|pattern| {
            UriPattern::new(pattern)
                .expect("Given a pattern of the plug-in, the creation should always succeed")
        })
        .collect();
    FamilyDeclaration::new(family(spec.name), uri_patterns, spec.name, spec.resolves)
        .expect("Given a declaration of the plug-in, the creation should always succeed")
}

/// Returns one alias list per definition of [`mappings::REQUIRED_CONCEPTS`] and
/// [`mappings::OPTIONAL_CONCEPTS`], each with its parts of [`mappings::PART_CONCEPTS`] and its line
/// total of `line_totals` and its parts total of `parts_totals`.
fn alias_lists(
    line_totals: &[mappings::LineTotalDefinition],
    parts_totals: &[mappings::LineTotalDefinition],
    tree: &CalculationTree,
) -> Vec<ConceptAliases> {
    mappings::REQUIRED_CONCEPTS
        .iter()
        .chain(mappings::OPTIONAL_CONCEPTS)
        .map(|definition| {
            let element = definition.canonical_element();
            let parts = mappings::PART_CONCEPTS
                .iter()
                .find(|parts| parts.canonical_element() == element);
            let total_in = |totals: &[mappings::LineTotalDefinition]| {
                totals
                    .iter()
                    .find(|total| total.canonical_element() == element)
                    .map(|total| line_total(total, tree))
            };
            concept_aliases(
                definition,
                parts,
                total_in(line_totals),
                total_in(parts_totals),
                tree,
            )
        })
        .collect()
}

/// Returns the alias list of one definition of [`mappings`], with the parts of `part_definition`
/// and the two sums.
///
/// The scopes hold the scopes of the definition, then the scopes of the parts.
fn concept_aliases(
    definition: &mappings::ConceptDefinition,
    part_definition: Option<&mappings::PartDefinition>,
    line_total: Option<LineTotal>,
    parts_total: Option<LineTotal>,
    tree: &CalculationTree,
) -> ConceptAliases {
    ConceptAliases {
        element: definition.canonical_element(),
        rule: RuleId::from_str(definition.alias_rule())
            .expect("Given a rule ID of the definitions, the parse should always succeed"),
        concepts: definition
            .xbrl_keys()
            .iter()
            .map(|name| concept(US_GAAP_FAMILY, name))
            .collect(),
        parts: part_definition.map(|parts| part_aliases(parts, tree)),
        line_total,
        parts_total,
        scopes: definition
            .scopes()
            .iter()
            .chain(
                part_definition
                    .into_iter()
                    .flat_map(mappings::PartDefinition::scopes),
            )
            .map(|(name, scope)| (concept(US_GAAP_FAMILY, name), *scope))
            .collect(),
        extensions: mappings::EXTENSION_CONCEPTS
            .iter()
            .filter(|extension| extension.canonical_element == definition.canonical_element())
            .map(extension_alias)
            .collect(),
    }
}

/// Returns the extension alias of one definition of [`mappings::EXTENSION_CONCEPTS`].
fn extension_alias(definition: &mappings::ExtensionDefinition) -> ExtensionAlias {
    ExtensionAlias {
        entity: EntityId::new(CIK_SCHEME, definition.cik)
            .expect("Given a CIK of the definitions, the creation should always succeed"),
        local_name: definition.local_name.to_owned(),
        rule: RuleId::from_str(definition.rule)
            .expect("Given a rule ID of the definitions, the parse should always succeed"),
    }
}

/// Returns the parts of one definition of [`mappings::PART_CONCEPTS`].
///
/// The own other parts of each part count alone, without the concepts below them.
fn part_aliases(definition: &mappings::PartDefinition, tree: &CalculationTree) -> PartAliases {
    PartAliases {
        rule: RuleId::from_str(definition.part_rule())
            .expect("Given a rule ID of the definitions, the parse should always succeed"),
        parts: concepts(definition.parts()),
        other_parts: concepts_and_trees(
            definition.other_parts(),
            definition.other_part_trees(),
            tree,
        ),
        own_other_parts: definition
            .own_other_parts()
            .iter()
            .map(|(part, others)| (concept(US_GAAP_FAMILY, part), concepts(others)))
            .collect(),
        other_part_totals: concepts(definition.other_part_totals()),
        parts_checked_for_segments: concepts(definition.parts_checked_for_segments()),
        parts_only_proven: concepts(definition.parts_only_proven()),
        narrow_parts: concepts(definition.narrow_parts()),
        parts_proven_on_axis: definition
            .parts_proven_on_axis()
            .iter()
            .map(|(part, axis)| (concept(US_GAAP_FAMILY, part), (*axis).to_string()))
            .collect(),
        parts_only_without: definition
            .parts_only_without()
            .iter()
            .map(|(part, others)| (concept(US_GAAP_FAMILY, part), concepts(others)))
            .collect(),
        detail_axes: definition
            .detail_axes()
            .iter()
            .map(|(axis, whole_members)| DetailAxis {
                axis: (*axis).to_string(),
                whole_members: whole_members
                    .iter()
                    .map(|member| (*member).to_string())
                    .collect(),
            })
            .collect(),
    }
}

/// Returns the sum of one definition of [`mappings::LINE_TOTAL_CONCEPTS`] or
/// [`mappings::PARTS_TOTAL_CONCEPTS`].
fn line_total(definition: &mappings::LineTotalDefinition, tree: &CalculationTree) -> LineTotal {
    LineTotal {
        rule: RuleId::from_str(definition.total_rule())
            .expect("Given a rule ID of the definitions, the parse should always succeed"),
        lines: concepts(definition.lines()),
        subtracted_lines: concepts(definition.subtracted_lines()),
        needed_lines: definition.needed_lines(),
        replaced_parts: definition
            .replaced_parts()
            .iter()
            .map(|(upper, parts)| (concept(US_GAAP_FAMILY, upper), concepts(parts)))
            .collect(),
        blocking_lines: concepts_and_trees(
            definition.blocking_lines(),
            definition.blocking_line_trees(),
            tree,
        ),
        only_without: concepts(definition.only_without()),
        own_payment_words: definition.own_payment_words().to_vec(),
        order: definition.order(),
    }
}

/// Returns the rule that finds the capital expenditures in the investing sums of the filer.
fn capital_expenditures_filed_sum() -> FiledSumRule {
    let rule = |id: &str| {
        RuleId::from_str(id)
            .expect("Given a rule ID of the definitions, the parse should always succeed")
    };
    FiledSumRule {
        element: CashFlowConcept::CapitalExpenditures.element(),
        sum_rule: rule(mappings::CAPITAL_EXPENDITURES_FILED_SUM_RULE),
        none_rule: rule(mappings::CAPITAL_EXPENDITURES_NONE_REPORTED_RULE),
        section: CashFlowConcept::InvestingCashFlow.element(),
        section_totals: concepts(mappings::INVESTING_CASH_FLOW_TOTALS),
        discontinued_total: concept(US_GAAP_FAMILY, mappings::DISCONTINUED_INVESTING_CASH_FLOW),
        statement_marks: concepts(mappings::OPERATING_CASH_FLOW_TOTALS),
        words: mappings::CAPITAL_EXPENDITURES_WORDS,
    }
}

/// Returns the flow part rule of one definition.
fn flow_part_rule(definition: &mappings::FlowPartDefinition) -> FlowPartRule {
    let rule = |id: &str| {
        RuleId::from_str(id)
            .expect("Given a rule ID of the definitions, the parse should always succeed")
    };
    FlowPartRule {
        total: definition.total.element(),
        continuing: concept(US_GAAP_FAMILY, definition.continuing),
        discontinued: concept(US_GAAP_FAMILY, definition.discontinued),
        activity: definition.activity,
        sum_rule: rule(definition.sum_rule),
        part_rule: rule(definition.part_rule),
    }
}

/// Returns the rule that takes the cash line of the balance sheet, if the filer reports it with another element than
/// the one for cash and cash equivalents, only per group of entities, or only as the cash lines of a bank.
fn cash_balance_line() -> BalanceLineRule {
    BalanceLineRule {
        element: BalanceSheetConcept::CashAndEquivalents.element(),
        rule: RuleId::from_str(mappings::CASH_AND_EQUIVALENTS_BALANCE_LINE_RULE)
            .expect("Given a rule ID of the definitions, the parse should always succeed"),
        net_rule: RuleId::from_str(mappings::CASH_AND_EQUIVALENTS_NET_BALANCE_LINE_RULE)
            .expect("Given a rule ID of the definitions, the parse should always succeed"),
        lines: concepts(mappings::CASH_WITH_RESTRICTED_CASH),
        scope: Scope::CanIncludeRestrictedCash,
        totals: concepts(mappings::TOTALS_WITH_CASH),
        shares: concepts(mappings::SHARES_OF_CASH),
        word: "cash",
        extra_word: "restrictedcash",
        extras_of_line: concepts(mappings::RESTRICTED_CASH_OF_THE_CASH_LINE),
        extra_label_word: "restricted",
        ignored_starts: mappings::CASH_WITH_RESTRICTED_CASH_STARTS,
        split: Some(EntitySplit {
            rule: RuleId::from_str(mappings::CASH_AND_EQUIVALENTS_ENTITY_SPLIT_RULE)
                .expect("Given a rule ID of the definitions, the parse should always succeed"),
            sum_rule: RuleId::from_str(mappings::CASH_AND_EQUIVALENTS_ENTITY_SUM_RULE)
                .expect("Given a rule ID of the definitions, the parse should always succeed"),
            concept: concept(US_GAAP_FAMILY, "CashAndCashEquivalentsAtCarryingValue"),
            axis: "ConsolidatedEntities",
            start: "ConsolidatedEntityExcluding",
            without_word: "Excluding",
            alone_members: &["ParentCompany"],
            sum_members: mappings::GROUPS_OF_THE_CASH_LINE,
            apart_words: mappings::ENTITIES_APART_FROM_THE_CASH_LINE,
            extras: concepts(mappings::CASH_NEXT_TO_THE_CASH_LINE),
        }),
        closing: Some(ClosingBalance {
            rule: RuleId::from_str(mappings::CASH_AND_EQUIVALENTS_CLOSING_BALANCE_RULE)
                .expect("Given a rule ID of the definitions, the parse should always succeed"),
            line: concept(US_GAAP_FAMILY, "CashAndDueFromBanks"),
            others: concepts(mappings::OTHER_CASH_LINES_OF_A_BANK),
            closings: concepts(mappings::CLOSING_CASH),
            outside: OutsideLine {
                rule: RuleId::from_str(mappings::DEPOSITS_OUTSIDE_CASH_RULE)
                    .expect("Given a rule ID of the definitions, the parse should always succeed"),
                line: concept(US_GAAP_FAMILY, "InterestBearingDepositsInBanks"),
                inside: BalanceSheetConcept::InterestBearingDepositsInBanks.element(),
                outside: BalanceSheetConcept::DepositsOutsideCash.element(),
            },
        }),
    }
}

/// Returns the rules that take the earnings per share of a class of shares, if the filer reports no other.
fn earnings_per_share_of_a_class() -> Vec<PerShareClassRule> {
    [
        (
            PerShareConcept::EarningsPerShareBasic,
            mappings::EARNINGS_PER_SHARE_BASIC_CLASS_RULE,
            mappings::EARNINGS_PER_SHARE_BASIC,
            mappings::WEIGHTED_AVERAGE_SHARES_BASIC,
        ),
        (
            PerShareConcept::EarningsPerShareDiluted,
            mappings::EARNINGS_PER_SHARE_DILUTED_CLASS_RULE,
            mappings::EARNINGS_PER_SHARE_DILUTED,
            mappings::WEIGHTED_AVERAGE_SHARES_DILUTED,
        ),
    ]
    .into_iter()
    .map(|(element, rule, names, average_shares)| PerShareClassRule {
        element: element.element(),
        rule: RuleId::from_str(rule)
            .expect("Given a rule ID of the definitions, the parse should always succeed"),
        concepts: concepts(names),
        average_shares: concepts(average_shares),
        incomes: concepts(mappings::INCOME_OF_THE_COMMON_STOCK),
        axes: PER_SHARE_CLASS_AXES,
        common_stock: "CommonStock",
        other_common_stock: &["CommonClassUndefined", "CommonUnits", "LimitedPartner"],
        first_class: "CommonClassA",
        first_class_word: "classa",
        only_class_words: &["classa", "unitscommon"],
        ignored_words: &["preferred", "warrant"],
        redemption_words: &["redeem", "redempt"],
        depositary_words: &["deposit", "adr", "ads"],
    })
    .collect()
}

/// Returns the rules that add the earnings per share of the continuing and the discontinued operations.
fn earnings_per_share_of_two_parts() -> Vec<PerShareSumRule> {
    [
        (
            PerShareConcept::EarningsPerShareBasic,
            mappings::EARNINGS_PER_SHARE_BASIC_SUM_RULE,
            mappings::CONTINUING_EARNINGS_PER_SHARE_BASIC,
            mappings::DISCONTINUED_EARNINGS_PER_SHARE_BASIC,
            mappings::WEIGHTED_AVERAGE_SHARES_BASIC,
            mappings::INCOME_OF_THE_BASIC_EARNINGS_PER_SHARE,
        ),
        (
            PerShareConcept::EarningsPerShareDiluted,
            mappings::EARNINGS_PER_SHARE_DILUTED_SUM_RULE,
            mappings::CONTINUING_EARNINGS_PER_SHARE_DILUTED,
            mappings::DISCONTINUED_EARNINGS_PER_SHARE_DILUTED,
            mappings::WEIGHTED_AVERAGE_SHARES_DILUTED,
            mappings::INCOME_OF_THE_DILUTED_EARNINGS_PER_SHARE,
        ),
    ]
    .into_iter()
    .map(
        |(element, rule, continuing, discontinued, average_shares, incomes)| PerShareSumRule {
            element: element.element(),
            rule: RuleId::from_str(rule)
                .expect("Given a rule ID of the definitions, the parse should always succeed"),
            continuing: concepts(continuing),
            discontinued: concepts(discontinued),
            average_shares: concepts(average_shares),
            incomes: concepts(incomes),
            discontinued_incomes: concepts(mappings::INCOME_OF_THE_DISCONTINUED_OPERATIONS),
        },
    )
    .collect()
}

/// Returns the US GAAP concept of each of `names`.
fn concepts(names: &[&str]) -> Vec<ConceptName> {
    names
        .iter()
        .map(|name| concept(US_GAAP_FAMILY, name))
        .collect()
}

/// Returns each concept of `names` in table order. Then each of `roots` follows, with the concepts
/// below it in `tree` in name order. Each concept appears once.
fn concepts_and_trees(names: &[&str], roots: &[&str], tree: &CalculationTree) -> Vec<ConceptName> {
    let mut found = concepts(names);
    for root in concepts(roots) {
        let below = tree.below(&root);
        found.push(root);
        found.extend(below);
    }
    let mut seen = BTreeSet::new();
    found.retain(|concept| seen.insert(concept.clone()));
    found
}

/// Returns the calculation arc of one row of the tables.
fn calculation_arc(row: &table::CalculationRow) -> CalculationArc {
    CalculationArc {
        role: row.role.to_string(),
        parent: concept(row.parent_family, row.parent_name),
        child: concept(row.child_family, row.child_name),
        weight: BigDecimal::from_str(row.weight)
            .expect("Given a weight of the tables, the parse should always succeed"),
    }
}

/// Returns the element reference of one row of the tables.
fn element_reference(row: &table::ElementRow, release: &TaxonomyReleaseId) -> ElementReference {
    ElementReference {
        concept: concept(row.family, row.name),
        release: release.clone(),
        label: row.label.to_string(),
        data_type: row.data_type.to_string(),
        balance: row.balance,
        period_type: row.period_type,
    }
}

/// Returns the removed element of one row of the table of removed elements.
fn removed_element(row: &table::RemovedElementRow) -> RemovedElement {
    let release = |id: &str| {
        TaxonomyReleaseId::new(id)
            .expect("Given a release ID of the generated table, the creation should always succeed")
    };
    RemovedElement {
        reference: ElementReference {
            concept: concept(US_GAAP_FAMILY, row.name),
            release: release(row.last_release),
            label: row.label.to_string(),
            data_type: row.data_type.to_string(),
            balance: row.balance,
            period_type: row.period_type,
        },
        deprecated_in: row.deprecated_in.map(release),
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::Date;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::candidate::CandidateValue;
    use crate::core::confidence::Confidence;
    use crate::core::dedup::{STANDING_LINE_TOTALS, more_precise, newest_filing};
    use crate::core::elements::{
        AverageSharesConcept, BalanceSheetConcept, CanonicalElementKind, CashFlowConcept,
        DebtMaturityConcept, IncomeStatementConcept, PerShareConcept, ShareCountConcept,
    };
    use crate::core::fact::{AsIsFact, Decimals, Dimensions, FactValue, TaxonomyVersion};
    use crate::core::finding::Finding;
    use crate::core::period::{Duration, Period};
    use crate::core::period_identity::derive_q4;
    use crate::core::scope::Scope;
    use crate::core::taxonomy::filed_sum::LineSort;
    use crate::core::taxonomy::reference::{Balance, LineTotalOrder, NeededLines, PeriodType};
    use crate::core::taxonomy::registry::{Plugin, Registry};
    use crate::core::unit::Unit;
    use crate::tests::fixtures::sample_fact::{apple, date, fact, source};
    use crate::tests::fixtures::sample_taxonomy::{declaration, plugin};

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_us_gaap() {
        implements_auto_traits::<UsGaap>();
    }

    fn release_id() -> TaxonomyReleaseId {
        TaxonomyReleaseId::new("us-gaap/2026")
            .expect("Given a hardcoded release ID with a year, the creation should always succeed")
    }

    #[test]
    fn should_return_release_with_checksum_of_joined_manifests_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = TaxonomyRelease {
            id: release_id(),
            checksum: Sha256::from_str(
                "a92083bfe2d99f604c258a3a192602c4e8c8292d08f51cd3d34db30b80353b3c",
            )
            .expect("Given 64 hardcoded hex digits, the parse should always succeed"),
        };

        let result = us_gaap.release().clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_resolve_us_gaap_srt_and_dei_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = vec!["us-gaap", "srt", "dei"];

        let result: Vec<&str> = us_gaap
            .families()
            .iter()
            .filter(|declaration| declaration.resolves())
            .map(|declaration| declaration.family().as_str())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_seven_axes_with_kinds_for_us_gaap() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            ("BusinessSegments", SegmentAxisKind::BusinessSegment),
            (
                "SegmentReportingInformationBySegment",
                SegmentAxisKind::BusinessSegment,
            ),
            ("Geographical", SegmentAxisKind::Geography),
            ("ProductOrService", SegmentAxisKind::Product),
            ("ConsolidationItems", SegmentAxisKind::ConsolidationItems),
            ("Subsegments", SegmentAxisKind::Subsegment),
            (
                "SubsegmentsConsolidationItems",
                SegmentAxisKind::SubsegmentConsolidationItems,
            ),
        ];

        let result: Vec<(&str, SegmentAxisKind)> = us_gaap
            .segment_axes()
            .iter()
            .map(|axis| (axis.name(), axis.kind()))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_five_member_roles_for_us_gaap() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            ("OperatingSegments", ReconciliationRole::Segment),
            ("IntersegmentElimination", ReconciliationRole::Elimination),
            ("ConsolidationEliminations", ReconciliationRole::Elimination),
            ("CorporateNonSegment", ReconciliationRole::Corporate),
            ("MaterialReconcilingItems", ReconciliationRole::Corporate),
        ];

        let result: Vec<(&str, ReconciliationRole)> = us_gaap
            .member_roles()
            .iter()
            .map(|member_role| (member_role.member(), member_role.role()))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_an_axis_of_kind_consolidation_items_for_each_member_role_of_us_gaap() {
        let us_gaap = UsGaap::new();

        let expected_result: Vec<&str> = Vec::new();

        let result: Vec<&str> = us_gaap
            .member_roles()
            .iter()
            .filter(|member_role| {
                !us_gaap.segment_axes().iter().any(|axis| {
                    axis.name() == member_role.axis()
                        && axis.kind() == SegmentAxisKind::ConsolidationItems
                })
            })
            .map(MemberRole::member)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_route_us_gaap_concept_to_us_gaap_when_registered_with_segment_axes() {
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let concept = concept("us-gaap", "Revenues");

        let expected_result = Some(release_id());

        let result = registry
            .resolver(concept.family())
            .map(|plugin| plugin.release().id.clone());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_segment_axes_of_us_gaap_when_registered_with_segment_axes() {
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let us_gaap_family = family("us-gaap");

        let expected_result = Some(SEGMENT_AXES);

        let result = registry
            .segment_axes(&us_gaap_family)
            .map(SegmentAxes::segment_axes);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_share_class_axes_of_us_gaap_when_registered_with_share_class_axes() {
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::Taxonomy(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start")
            .with_share_class_axes(&us_gaap)
            .expect("Given the axes of the one plug-in, the registry should always take them");
        let us_gaap_family = family("us-gaap");

        let expected_result = Some(SHARE_CLASS_AXES);

        let result = registry
            .share_class_axes(&us_gaap_family)
            .map(ShareClassAxes::share_class_axes);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_share_class_axes_of_us_gaap_when_registered_with_segment_axes() {
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start")
            .with_share_class_axes(&us_gaap)
            .expect("Given the axes of the one plug-in, the registry should always take them");
        let us_gaap_family = family("us-gaap");

        let expected_result = Some(SHARE_CLASS_AXES);

        let result = registry
            .share_class_axes(&us_gaap_family)
            .map(ShareClassAxes::share_class_axes);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_an_equity_component_axis_for_every_component_member_of_us_gaap() {
        let us_gaap = UsGaap::new();

        let expected_result: Vec<&str> = vec![];

        let result: Vec<&str> = us_gaap
            .component_members()
            .iter()
            .filter(|component| {
                !us_gaap.share_class_axes().iter().any(|axis| {
                    axis.name() == component.axis()
                        && axis.kind() == ShareClassAxisKind::EquityComponents
                })
            })
            .map(ComponentMember::member)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_segment_axes_of_us_gaap_when_another_plugin_declares_the_family_first() {
        let declarer = plugin(
            "declarer/2025",
            vec![declaration("srt", "http://fasb.org/srt/{release}", false)],
        );
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![
            Plugin::Taxonomy(&declarer),
            Plugin::WithSegmentAxes(&us_gaap),
        ])
        .expect(
            "Given a declaration of srt that agrees with us_gaap and does not resolve, the registry should always start",
        );
        let srt_family = family("srt");

        let expected_result = Some(SEGMENT_AXES);

        let result = registry
            .segment_axes(&srt_family)
            .map(SegmentAxes::segment_axes);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_split_uri_of_old_release_when_registry_holds_us_gaap() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let uri = "http://xbrl.us/us-gaap/2009-01-31";

        let expected_result = Some((
            family("us-gaap"),
            TaxonomyVersion::new("us-gaap/2009").expect(
                "Given a hardcoded version with a year, the creation should always succeed",
            ),
        ));

        let result = registry.split_uri(uri);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_split_notes_version_of_declared_family_when_plugin_does_not_resolve_it() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let notes_version = "ecd/2026";

        let expected_result = Some((
            family("ecd"),
            TaxonomyVersion::new("ecd/2026").expect(
                "Given a hardcoded version with a year, the creation should always succeed",
            ),
        ));

        let result = registry.split_notes_version(notes_version);

        assert_eq!(result, expected_result);
    }

    fn rule(text: &str) -> RuleId {
        RuleId::from_str(text).expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        )
    }

    /// Runs `core/dedup/more-precise@1` and tiers 1 and 2 on `facts`, and returns the standard
    /// concept, the rule ID, and the confidence of each candidate. A blocked candidate has no
    /// confidence.
    fn resolve(
        facts: &[AsIsFact],
        registry: &Registry<'_>,
    ) -> Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> {
        resolve_aliases(&more_precise(facts), registry)
            .candidates
            .into_iter()
            .map(|candidate| {
                let confidence = match candidate.value {
                    CandidateValue::Reported { confidence, .. } => Some(confidence),
                    CandidateValue::Blocked => None,
                };
                (candidate.concept, candidate.rule, confidence)
            })
            .collect()
    }

    /// Runs `core/dedup/more-precise@1` and tiers 1 and 2 on `facts`, and returns the value of
    /// each candidate of [`BalanceSheetConcept::TemporaryEquity`].
    fn temporary_equity_values(facts: &[AsIsFact], registry: &Registry<'_>) -> Vec<CandidateValue> {
        concept_values(
            facts,
            registry,
            BalanceSheetConcept::TemporaryEquity.element(),
        )
    }

    /// Runs `core/dedup/more-precise@1` and tiers 1 and 2 on `facts`, and returns the value of
    /// each candidate of `element`.
    fn concept_values(
        facts: &[AsIsFact],
        registry: &Registry<'_>,
        element: CanonicalElementKind,
    ) -> Vec<CandidateValue> {
        resolve_aliases(&more_precise(facts), registry)
            .candidates
            .into_iter()
            .filter(|candidate| candidate.concept == element)
            .map(|candidate| candidate.value)
            .collect()
    }

    /// Returns one fact per pair of a US GAAP name and a value, all of one filing and period.
    fn facts_of(names_and_values: &[(&str, &str)]) -> Vec<AsIsFact> {
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        names_and_values
            .iter()
            .map(|(name, value)| fact(&filing, name, value))
            .collect()
    }

    /// Runs `core/dedup/more-precise@1` and tiers 1 and 2 of [`UsGaap`] on `facts`, and returns the
    /// rule, the value, and the confidence of each reported candidate of `element`.
    fn reported_values(
        facts: &[AsIsFact],
        element: CanonicalElementKind,
    ) -> Vec<(RuleId, BigDecimal, Confidence)> {
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start");
        resolve_aliases(&more_precise(facts), &registry)
            .candidates
            .into_iter()
            .filter(|candidate| candidate.concept == element)
            .filter_map(|candidate| match candidate.value {
                CandidateValue::Reported {
                    value, confidence, ..
                } => Some((candidate.rule, value, confidence)),
                CandidateValue::Blocked => None,
            })
            .collect()
    }

    #[test]
    fn should_return_the_11_roll_ups_as_required_concepts_for_us_gaap() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            IncomeStatementConcept::Revenue.element(),
            IncomeStatementConcept::NetIncome.element(),
            BalanceSheetConcept::Assets.element(),
            BalanceSheetConcept::Liabilities.element(),
            BalanceSheetConcept::Equity.element(),
            CashFlowConcept::OperatingCashFlow.element(),
            CashFlowConcept::InvestingCashFlow.element(),
            CashFlowConcept::FinancingCashFlow.element(),
            BalanceSheetConcept::LiabilitiesAndEquity.element(),
            IncomeStatementConcept::NetIncomeAttributableToParent.element(),
            CashFlowConcept::NetChangeInCash.element(),
        ];

        let result = us_gaap.required_concepts();

        assert_eq!(result, expected_result);
    }

    // The test writes out every alias list in one place, so a list that goes missing fails it. A
    // split by statement would need a filter, and a list outside every filter would pass.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn should_return_rule_id_of_each_alias_list_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            (
                IncomeStatementConcept::Revenue.element(),
                "us-gaap/alias/revenue@1",
            ),
            (
                IncomeStatementConcept::OperatingIncome.element(),
                "us-gaap/alias/operating-income@1",
            ),
            (
                IncomeStatementConcept::NetIncome.element(),
                "us-gaap/alias/net-income@1",
            ),
            (
                BalanceSheetConcept::Assets.element(),
                "us-gaap/alias/assets@1",
            ),
            (
                BalanceSheetConcept::Liabilities.element(),
                "us-gaap/alias/liabilities@1",
            ),
            (
                BalanceSheetConcept::Equity.element(),
                "us-gaap/alias/equity@1",
            ),
            (
                CashFlowConcept::OperatingCashFlow.element(),
                "us-gaap/alias/operating-cash-flow@1",
            ),
            (
                CashFlowConcept::InvestingCashFlow.element(),
                "us-gaap/alias/investing-cash-flow@1",
            ),
            (
                CashFlowConcept::FinancingCashFlow.element(),
                "us-gaap/alias/financing-cash-flow@1",
            ),
            (
                BalanceSheetConcept::CurrentAssets.element(),
                "us-gaap/alias/current-assets@1",
            ),
            (
                BalanceSheetConcept::NonCurrentAssets.element(),
                "us-gaap/alias/non-current-assets@1",
            ),
            (
                BalanceSheetConcept::CashAndEquivalents.element(),
                "us-gaap/alias/cash-and-equivalents@1",
            ),
            (
                BalanceSheetConcept::ShortTermInvestments.element(),
                "us-gaap/alias/short-term-investments@1",
            ),
            (
                BalanceSheetConcept::AccountsReceivable.element(),
                "us-gaap/alias/accounts-receivable@1",
            ),
            (
                BalanceSheetConcept::Inventory.element(),
                "us-gaap/alias/inventory@1",
            ),
            (
                BalanceSheetConcept::PropertyPlantEquipment.element(),
                "us-gaap/alias/property-plant-equipment@1",
            ),
            (
                BalanceSheetConcept::Goodwill.element(),
                "us-gaap/alias/goodwill@1",
            ),
            (
                BalanceSheetConcept::IntangibleAssets.element(),
                "us-gaap/alias/intangible-assets@1",
            ),
            (
                BalanceSheetConcept::OperatingLeaseAssets.element(),
                "us-gaap/alias/operating-lease-assets@1",
            ),
            (
                BalanceSheetConcept::LiabilitiesAndEquity.element(),
                "us-gaap/alias/liabilities-and-equity@1",
            ),
            (
                BalanceSheetConcept::TemporaryEquity.element(),
                "us-gaap/alias/temporary-equity@1",
            ),
            (
                BalanceSheetConcept::CurrentLiabilities.element(),
                "us-gaap/alias/current-liabilities@1",
            ),
            (
                BalanceSheetConcept::NonCurrentLiabilities.element(),
                "us-gaap/alias/non-current-liabilities@1",
            ),
            (
                BalanceSheetConcept::AccountsPayable.element(),
                "us-gaap/alias/accounts-payable@1",
            ),
            (
                BalanceSheetConcept::ShortTermDebt.element(),
                "us-gaap/alias/short-term-debt@1",
            ),
            (
                BalanceSheetConcept::AccruedLiabilities.element(),
                "us-gaap/alias/accrued-liabilities@1",
            ),
            (
                BalanceSheetConcept::DeferredRevenue.element(),
                "us-gaap/alias/deferred-revenue@1",
            ),
            (
                BalanceSheetConcept::OperatingLeaseLiabilitiesCurrent.element(),
                "us-gaap/alias/operating-lease-liabilities-current@1",
            ),
            (
                BalanceSheetConcept::LongTermDebt.element(),
                "us-gaap/alias/long-term-debt@1",
            ),
            (
                BalanceSheetConcept::OperatingLeaseLiabilitiesNonCurrent.element(),
                "us-gaap/alias/operating-lease-liabilities-non-current@1",
            ),
            (
                BalanceSheetConcept::DeferredTaxLiabilities.element(),
                "us-gaap/alias/deferred-tax-liabilities@1",
            ),
            (
                BalanceSheetConcept::EquityAttributableToParent.element(),
                "us-gaap/alias/equity-attributable-to-parent@1",
            ),
            (
                BalanceSheetConcept::NoncontrollingInterest.element(),
                "us-gaap/alias/noncontrolling-interest@1",
            ),
            (
                BalanceSheetConcept::AdditionalPaidInCapital.element(),
                "us-gaap/alias/additional-paid-in-capital@1",
            ),
            (
                BalanceSheetConcept::RetainedEarnings.element(),
                "us-gaap/alias/retained-earnings@1",
            ),
            (
                BalanceSheetConcept::TreasuryStock.element(),
                "us-gaap/alias/treasury-stock@1",
            ),
            (
                BalanceSheetConcept::AccumulatedOtherComprehensiveIncome.element(),
                "us-gaap/alias/accumulated-other-comprehensive-income@1",
            ),
            (
                IncomeStatementConcept::CostOfRevenue.element(),
                "us-gaap/alias/cost-of-revenue@1",
            ),
            (
                IncomeStatementConcept::GrossProfit.element(),
                "us-gaap/alias/gross-profit@1",
            ),
            (
                IncomeStatementConcept::SellingGeneralAdmin.element(),
                "us-gaap/alias/selling-general-admin@1",
            ),
            (
                IncomeStatementConcept::ResearchDevelopment.element(),
                "us-gaap/alias/research-development@1",
            ),
            (
                IncomeStatementConcept::InterestExpense.element(),
                "us-gaap/alias/interest-expense@1",
            ),
            (
                IncomeStatementConcept::OperatingExpenses.element(),
                "us-gaap/alias/operating-expenses@1",
            ),
            (
                IncomeStatementConcept::PretaxIncome.element(),
                "us-gaap/alias/pretax-income@1",
            ),
            (
                IncomeStatementConcept::IncomeTaxExpense.element(),
                "us-gaap/alias/income-tax-expense@1",
            ),
            (
                IncomeStatementConcept::NetIncomeAttributableToParent.element(),
                "us-gaap/alias/net-income-attributable-to-parent@1",
            ),
            (
                IncomeStatementConcept::NetIncomeAttributableToNoncontrollingInterest.element(),
                "us-gaap/alias/net-income-attributable-to-noncontrolling-interest@1",
            ),
            (
                PerShareConcept::EarningsPerShareBasic.element(),
                "us-gaap/alias/earnings-per-share-basic@1",
            ),
            (
                PerShareConcept::EarningsPerShareDiluted.element(),
                "us-gaap/alias/earnings-per-share-diluted@1",
            ),
            (
                ShareCountConcept::SharesOutstanding.element(),
                "us-gaap/alias/shares-outstanding@1",
            ),
            (
                ShareCountConcept::CommonSharesIssued.element(),
                "us-gaap/alias/common-shares-issued@1",
            ),
            (
                ShareCountConcept::CommonSharesAuthorized.element(),
                "us-gaap/alias/common-shares-authorized@1",
            ),
            (
                ShareCountConcept::PreferredSharesOutstanding.element(),
                "us-gaap/alias/preferred-shares-outstanding@1",
            ),
            (
                ShareCountConcept::PreferredSharesIssued.element(),
                "us-gaap/alias/preferred-shares-issued@1",
            ),
            (
                ShareCountConcept::PreferredSharesAuthorized.element(),
                "us-gaap/alias/preferred-shares-authorized@1",
            ),
            (
                ShareCountConcept::RedeemableSharesOutstanding.element(),
                "us-gaap/alias/redeemable-shares-outstanding@1",
            ),
            (
                ShareCountConcept::RedeemableSharesIssued.element(),
                "us-gaap/alias/redeemable-shares-issued@1",
            ),
            (
                ShareCountConcept::RedeemableSharesAuthorized.element(),
                "us-gaap/alias/redeemable-shares-authorized@1",
            ),
            (
                ShareCountConcept::UnspecifiedSharesOutstanding.element(),
                "us-gaap/alias/unspecified-shares-outstanding@1",
            ),
            (
                ShareCountConcept::UnspecifiedSharesIssued.element(),
                "us-gaap/alias/unspecified-shares-issued@1",
            ),
            (
                ShareCountConcept::TreasurySharesHeld.element(),
                "us-gaap/alias/treasury-shares-held@1",
            ),
            (
                ShareCountConcept::CommonTreasurySharesHeld.element(),
                "us-gaap/alias/common-treasury-shares-held@1",
            ),
            (
                ShareCountConcept::PreferredTreasurySharesHeld.element(),
                "us-gaap/alias/preferred-treasury-shares-held@1",
            ),
            (
                ShareCountConcept::SharesBoughtIntoTreasury.element(),
                "us-gaap/alias/shares-bought-into-treasury@1",
            ),
            (
                ShareCountConcept::SharesBoughtBack.element(),
                "us-gaap/alias/shares-bought-back@1",
            ),
            (
                ShareCountConcept::SharesBoughtAndRetired.element(),
                "us-gaap/alias/shares-bought-and-retired@1",
            ),
            (
                AverageSharesConcept::WeightedAverageSharesBasic.element(),
                "us-gaap/alias/weighted-average-shares-basic@1",
            ),
            (
                AverageSharesConcept::WeightedAverageSharesDiluted.element(),
                "us-gaap/alias/weighted-average-shares-diluted@1",
            ),
            (
                DebtMaturityConcept::LongTermDebtIncludingCurrentMaturities.element(),
                "us-gaap/alias/long-term-debt-including-current-maturities@1",
            ),
            (
                DebtMaturityConcept::DebtDueInYearOne.element(),
                "us-gaap/alias/debt-due-in-year-one@1",
            ),
            (
                DebtMaturityConcept::DebtDueInYearTwo.element(),
                "us-gaap/alias/debt-due-in-year-two@1",
            ),
            (
                DebtMaturityConcept::DebtDueInYearThree.element(),
                "us-gaap/alias/debt-due-in-year-three@1",
            ),
            (
                DebtMaturityConcept::DebtDueInYearFour.element(),
                "us-gaap/alias/debt-due-in-year-four@1",
            ),
            (
                DebtMaturityConcept::DebtDueInYearFive.element(),
                "us-gaap/alias/debt-due-in-year-five@1",
            ),
            (
                DebtMaturityConcept::DebtDueAfterYearFive.element(),
                "us-gaap/alias/debt-due-after-year-five@1",
            ),
            (
                CashFlowConcept::DepreciationAmortization.element(),
                "us-gaap/alias/depreciation-amortization@1",
            ),
            (
                CashFlowConcept::CapitalExpenditures.element(),
                "us-gaap/alias/capital-expenditures@1",
            ),
            (
                CashFlowConcept::Acquisitions.element(),
                "us-gaap/alias/acquisitions@1",
            ),
            (
                CashFlowConcept::InvestmentPurchases.element(),
                "us-gaap/alias/investment-purchases@1",
            ),
            (
                CashFlowConcept::InvestmentProceeds.element(),
                "us-gaap/alias/investment-proceeds@1",
            ),
            (
                CashFlowConcept::DividendsPaid.element(),
                "us-gaap/alias/dividends-paid@1",
            ),
            (
                CashFlowConcept::ShareRepurchases.element(),
                "us-gaap/alias/share-repurchases@1",
            ),
            (
                CashFlowConcept::DebtIssued.element(),
                "us-gaap/alias/debt-issued@1",
            ),
            (
                CashFlowConcept::DebtRepaid.element(),
                "us-gaap/alias/debt-repaid@1",
            ),
            (
                CashFlowConcept::DebtChange.element(),
                "us-gaap/alias/debt-change@1",
            ),
            (
                CashFlowConcept::StockIssued.element(),
                "us-gaap/alias/stock-issued@1",
            ),
            (
                CashFlowConcept::ShareBasedCompensation.element(),
                "us-gaap/alias/share-based-compensation@1",
            ),
            (
                CashFlowConcept::NetChangeInCash.element(),
                "us-gaap/alias/net-change-in-cash@1",
            ),
            (
                CashFlowConcept::ExchangeRateEffect.element(),
                "us-gaap/alias/exchange-rate-effect@1",
            ),
            (
                CashFlowConcept::CashAndRestrictedCash.element(),
                "us-gaap/alias/cash-and-restricted-cash@1",
            ),
            (
                IncomeStatementConcept::OtherComprehensiveIncome.element(),
                "us-gaap/alias/other-comprehensive-income@1",
            ),
            (
                IncomeStatementConcept::ComprehensiveIncome.element(),
                "us-gaap/alias/comprehensive-income@1",
            ),
            (
                BalanceSheetConcept::CashAndDueFromBanks.element(),
                "us-gaap/alias/cash-and-due-from-banks@1",
            ),
            (
                BalanceSheetConcept::InterestBearingDepositsInBanks.element(),
                "us-gaap/alias/interest-bearing-deposits-in-banks@1",
            ),
            (
                BalanceSheetConcept::AvailableForSaleSecurities.element(),
                "us-gaap/alias/available-for-sale-securities@1",
            ),
            (
                BalanceSheetConcept::HeldToMaturitySecurities.element(),
                "us-gaap/alias/held-to-maturity-securities@1",
            ),
            (
                BalanceSheetConcept::LoansNet.element(),
                "us-gaap/alias/loans-net@1",
            ),
            (
                BalanceSheetConcept::Deposits.element(),
                "us-gaap/alias/deposits@1",
            ),
            (
                CashFlowConcept::LoansOriginatedNet.element(),
                "us-gaap/alias/loans-originated-net@1",
            ),
            (
                CashFlowConcept::DepositsChange.element(),
                "us-gaap/alias/deposits-change@1",
            ),
            (
                IncomeStatementConcept::OperatingInterestIncome.element(),
                "us-gaap/alias/operating-interest-income@1",
            ),
            (
                IncomeStatementConcept::OperatingInterestExpense.element(),
                "us-gaap/alias/operating-interest-expense@1",
            ),
            (
                IncomeStatementConcept::NetInterestIncome.element(),
                "us-gaap/alias/net-interest-income@1",
            ),
            (
                IncomeStatementConcept::NoninterestIncome.element(),
                "us-gaap/alias/noninterest-income@1",
            ),
            (
                IncomeStatementConcept::ProvisionForCreditLosses.element(),
                "us-gaap/alias/provision-for-credit-losses@1",
            ),
            (
                IncomeStatementConcept::NoninterestExpense.element(),
                "us-gaap/alias/noninterest-expense@1",
            ),
            (
                IncomeStatementConcept::CompensationExpense.element(),
                "us-gaap/alias/compensation-expense@1",
            ),
            (
                IncomeStatementConcept::OccupancyExpense.element(),
                "us-gaap/alias/occupancy-expense@1",
            ),
            (
                IncomeStatementConcept::PremiumsEarned.element(),
                "us-gaap/alias/premiums-earned@1",
            ),
            (
                IncomeStatementConcept::NetInvestmentIncome.element(),
                "us-gaap/alias/net-investment-income@1",
            ),
            (
                IncomeStatementConcept::CustomerRevenue.element(),
                "us-gaap/alias/customer-revenue@1",
            ),
            (
                IncomeStatementConcept::LeaseIncome.element(),
                "us-gaap/alias/lease-income@1",
            ),
            (
                IncomeStatementConcept::BenefitsLossesAndExpenses.element(),
                "us-gaap/alias/benefits-losses-and-expenses@1",
            ),
            (
                IncomeStatementConcept::PolicyholderBenefitsAndClaims.element(),
                "us-gaap/alias/policyholder-benefits-and-claims@1",
            ),
            (
                IncomeStatementConcept::PolicyAcquisitionCostAmortization.element(),
                "us-gaap/alias/policy-acquisition-cost-amortization@1",
            ),
            (
                IncomeStatementConcept::InterestCreditedToPolicyholders.element(),
                "us-gaap/alias/interest-credited-to-policyholders@1",
            ),
            (
                BalanceSheetConcept::Investments.element(),
                "us-gaap/alias/investments@1",
            ),
            (
                BalanceSheetConcept::PremiumsReceivable.element(),
                "us-gaap/alias/premiums-receivable@1",
            ),
            (
                BalanceSheetConcept::ReinsuranceRecoverables.element(),
                "us-gaap/alias/reinsurance-recoverables@1",
            ),
            (
                BalanceSheetConcept::DeferredPolicyAcquisitionCosts.element(),
                "us-gaap/alias/deferred-policy-acquisition-costs@1",
            ),
            (
                BalanceSheetConcept::SeparateAccountAssets.element(),
                "us-gaap/alias/separate-account-assets@1",
            ),
            (
                CashFlowConcept::PolicyholderDeposits.element(),
                "us-gaap/alias/policyholder-deposits@1",
            ),
            (
                CashFlowConcept::PolicyholderWithdrawals.element(),
                "us-gaap/alias/policyholder-withdrawals@1",
            ),
            (
                BalanceSheetConcept::UnpaidClaims.element(),
                "us-gaap/alias/unpaid-claims@1",
            ),
            (
                BalanceSheetConcept::FuturePolicyBenefits.element(),
                "us-gaap/alias/future-policy-benefits@1",
            ),
            (
                BalanceSheetConcept::UnearnedPremiums.element(),
                "us-gaap/alias/unearned-premiums@1",
            ),
            (
                BalanceSheetConcept::PolicyholderFunds.element(),
                "us-gaap/alias/policyholder-funds@1",
            ),
            (
                BalanceSheetConcept::SeparateAccountLiabilities.element(),
                "us-gaap/alias/separate-account-liabilities@1",
            ),
        ];

        let result: Vec<(CanonicalElementKind, &str)> = us_gaap
            .aliases()
            .iter()
            .map(|aliases| (aliases.element, aliases.rule.as_str()))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_removed_element_for_every_alias_part_and_line_that_the_release_lacks() {
        let us_gaap = UsGaap::new();

        let expected_result: Vec<ConceptName> = Vec::new();

        let result: Vec<ConceptName> = us_gaap
            .aliases()
            .iter()
            .flat_map(|aliases| {
                let parts = aliases.parts.iter().flat_map(|parts| {
                    let own = parts.own_other_parts.iter().flat_map(|(_, others)| others);
                    let absent = parts
                        .parts_only_without
                        .iter()
                        .flat_map(|(_, others)| others);
                    parts
                        .parts
                        .iter()
                        .chain(&parts.parts_only_proven)
                        .chain(&parts.other_parts)
                        .chain(own)
                        .chain(absent)
                });
                let lines = aliases.totals().flat_map(|total| {
                    let replaced = total
                        .replaced_parts
                        .iter()
                        .flat_map(|(upper, parts)| std::iter::once(upper).chain(parts));
                    total
                        .added_and_subtracted_lines()
                        .chain(&total.blocking_lines)
                        .chain(&total.only_without)
                        .chain(replaced)
                });
                aliases.concepts.iter().chain(parts).chain(lines)
            })
            .filter(|concept| {
                us_gaap.element(concept).is_none() && us_gaap.removed_element(concept).is_none()
            })
            .cloned()
            .collect();

        assert_eq!(result, expected_result);
    }

    // The test writes out each removed concept, so a wrong name in an alias list fails it.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn should_find_reference_data_for_every_alias_part_and_line_except_the_removed_ones_when_created()
     {
        let us_gaap = UsGaap::new();

        // The 2026 release does not hold these concepts. A concept in two lists appears once.
        let expected_result = vec![
            concept("us-gaap", "AdmissionsRevenue"),
            concept("us-gaap", "AdvertisingRevenue"),
            concept("us-gaap", "BinderSalesRevenue"),
            concept("us-gaap", "BrokeredNaturalGasMarginRevenue"),
            concept("us-gaap", "CargoAndFreightRevenue"),
            concept("us-gaap", "CashAndCashEquivalentsPeriodIncreaseDecrease"),
            concept("us-gaap", "CashPeriodIncreaseDecrease"),
            concept("us-gaap", "ClearingFeesRevenue"),
            concept("us-gaap", "CompetitiveEnergyRevenue"),
            concept("us-gaap", "ConstructionMaterialsRevenue"),
            concept(
                "us-gaap",
                "CumulativeEffectOfChangeInAccountingPrincipleNetOfTaxPerBasicShare",
            ),
            concept(
                "us-gaap",
                "CumulativeEffectOfChangeInAccountingPrincipleNetOfTaxPerDilutedShare",
            ),
            concept(
                "us-gaap",
                "CumulativeEffectOfChangeInAccountingPrinciplePresentedOnIncomeStatementBeforeTax",
            ),
            concept(
                "us-gaap",
                "CumulativeEffectOfChangeInAccountingPrinciplePresentedOnIncomeStatementNetOfTax",
            ),
            concept(
                "us-gaap",
                "CumulativeEffectOfChangeInAccountingPrinciplePresentedOnIncomeStatementNetOfTaxAttributableToReportingEntity",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationAmountOfOtherIncomeLossFromDispositionOfDiscontinuedOperationNetOfTax",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationAmountOfOtherIncomeLossFromDispositionOfDiscontinuedOperationsBeforeIncomeTax",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationGainLossOnDisposalOfDiscontinuedOperationNetOfTaxPerBasicAndDilutedShare",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTaxPerBasicAndDilutedShare",
            ),
            concept("us-gaap", "EarningsPerShareBasicAndDiluted"),
            concept("us-gaap", "EffectOfExchangeRateOnCashAndCashEquivalents"),
            concept(
                "us-gaap",
                "EffectOfExchangeRateOnCashAndCashEquivalentsContinuingOperations",
            ),
            concept(
                "us-gaap",
                "EffectOfExchangeRateOnCashAndCashEquivalentsDiscontinuedOperations",
            ),
            concept("us-gaap", "ElectricBundledRevenue"),
            concept("us-gaap", "ElectricDomesticRegulatedRevenue"),
            concept("us-gaap", "ElectricUtilityRevenue"),
            concept("us-gaap", "ElectricWorldwideUnregulatedRevenue"),
            concept("us-gaap", "ElectricalDistributionRevenue"),
            concept("us-gaap", "ElectricalGenerationRevenue"),
            concept("us-gaap", "ElectricalTransmissionAndDistributionRevenue"),
            concept("us-gaap", "ElectricalTransmissionRevenue"),
            concept("us-gaap", "ExplorationAndProductionRevenue"),
            concept(
                "us-gaap",
                "ExtraordinaryItemGainOrLossNetOfTaxAttributableToReportingEntity",
            ),
            concept("us-gaap", "ExtraordinaryItemNetOfTax"),
            concept("us-gaap", "ExtraordinaryItemsGross"),
            concept("us-gaap", "FinancialServicesRevenue"),
            concept("us-gaap", "FractionationRevenue"),
            concept("us-gaap", "FranchiseRevenue"),
            concept("us-gaap", "FranchisorRevenue"),
            concept("us-gaap", "GasDomesticRegulatedRevenue"),
            concept(
                "us-gaap",
                "GasGatheringTransportationMarketingAndProcessingRevenue",
            ),
            concept("us-gaap", "HealthCareOrganizationRevenue"),
            concept(
                "us-gaap",
                "IncomeLossFromContinuingOperationsPerBasicAndDilutedShare",
            ),
            concept(
                "us-gaap",
                "IncomeLossFromDiscontinuedOperationsNetOfTaxPerBasicAndDilutedShare",
            ),
            concept(
                "us-gaap",
                "IncomeLossFromExtraordinaryItemsNetOfTaxPerBasicAndDilutedShare",
            ),
            concept(
                "us-gaap",
                "IncomeLossFromExtraordinaryItemsNetOfTaxPerBasicShare",
            ),
            concept(
                "us-gaap",
                "IncomeLossFromExtraordinaryItemsNetOfTaxPerDilutedShare",
            ),
            concept("us-gaap", "LicensesRevenue"),
            concept("us-gaap", "MarineServicesRevenue"),
            concept("us-gaap", "MembershipDuesRevenueOnGoing"),
            concept("us-gaap", "NaturalGasMidstreamRevenue"),
            concept("us-gaap", "NaturalGasProductionRevenue"),
            concept("us-gaap", "NaturalGasStorageRevenue"),
            concept("us-gaap", "OilAndCondensateRevenue"),
            concept("us-gaap", "OilAndGasRevenue"),
            concept("us-gaap", "OilAndGasSalesRevenue"),
            concept("us-gaap", "OtherAlternativeEnergySalesRevenue"),
            concept("us-gaap", "OtherSalesRevenueNet"),
            concept("us-gaap", "PassengerRevenue"),
            concept("us-gaap", "PropaneRevenue"),
            concept("us-gaap", "RealEstateRevenueNet"),
            concept("us-gaap", "RecyclingRevenue"),
            concept("us-gaap", "RefiningAndMarketingRevenue"),
            concept("us-gaap", "ReimbursementRevenue"),
            concept(
                "us-gaap",
                "RevenueFromEnrollmentAndRegistrationFeesExcludingHospitalityEnterprises",
            ),
            concept("us-gaap", "RevenueFromGrants"),
            concept("us-gaap", "RevenueFromLeasedAndOwnedHotels"),
            concept("us-gaap", "RevenueFromPurchasedOilAndGas"),
            concept("us-gaap", "RevenueMineralSales"),
            concept("us-gaap", "RevenueOtherManufacturedProducts"),
            concept("us-gaap", "RevenueSteamProductsAndServices"),
            concept("us-gaap", "RoyaltyRevenue"),
            concept("us-gaap", "SalesOfOilAndGasProspects"),
            concept("us-gaap", "SalesRevenueFromEnergyCommoditiesAndServices"),
            concept("us-gaap", "SalesRevenueGoodsNet"),
            concept("us-gaap", "SalesRevenueNet"),
            concept("us-gaap", "SalesRevenueServicesNet"),
            concept("us-gaap", "SecondaryProcessingRevenue"),
            concept("us-gaap", "SubscriptionRevenue"),
            concept("us-gaap", "SyntheticFuelSalesRevenue"),
            concept("us-gaap", "TimberRevenue"),
            concept("us-gaap", "TreasuryStockShares"),
            concept("us-gaap", "UtilityRevenue"),
            concept("us-gaap", "VehicleTollRevenue"),
            concept(
                "us-gaap",
                "WeightedAverageNumberOfShareOutstandingBasicAndDiluted",
            ),
        ];

        let mut result: Vec<ConceptName> = us_gaap
            .aliases()
            .iter()
            .flat_map(|aliases| {
                let parts = aliases.parts.iter().flat_map(|parts| {
                    let own = parts.own_other_parts.iter().flat_map(|(_, others)| others);
                    let absent = parts
                        .parts_only_without
                        .iter()
                        .flat_map(|(_, others)| others);
                    parts
                        .parts
                        .iter()
                        .chain(&parts.parts_only_proven)
                        .chain(&parts.other_parts)
                        .chain(own)
                        .chain(absent)
                });
                let lines = aliases.totals().flat_map(|total| {
                    let replaced = total
                        .replaced_parts
                        .iter()
                        .flat_map(|(upper, parts)| std::iter::once(upper).chain(parts));
                    total
                        .added_and_subtracted_lines()
                        .chain(&total.blocking_lines)
                        .chain(&total.only_without)
                        .chain(replaced)
                });
                aliases.concepts.iter().chain(parts).chain(lines)
            })
            .filter(|concept| us_gaap.element(concept).is_none())
            .cloned()
            .collect();
        result.sort_by(|left, right| left.local_name().cmp(right.local_name()));
        result.dedup();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_each_part_that_is_an_other_part_of_another_part_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            concept("us-gaap", "SalesRevenueGoodsNet"),
            concept("us-gaap", "SalesRevenueServicesNet"),
            concept("us-gaap", "UtilityRevenue"),
            concept("us-gaap", "ElectricUtilityRevenue"),
            concept("us-gaap", "OilAndGasRevenue"),
            concept("us-gaap", "CashAndDueFromBanks"),
            concept(
                "us-gaap",
                "TemporaryEquityCarryingAmountAttributableToParent",
            ),
            concept(
                "us-gaap",
                "RedeemableNoncontrollingInterestEquityCarryingAmount",
            ),
            concept("us-gaap", "LongTermDebtAndCapitalLeaseObligationsCurrent"),
            concept("us-gaap", "ShortTermBorrowings"),
            concept("us-gaap", "InterestExpenseNonoperating"),
            concept("us-gaap", "InterestExpenseOperating"),
            concept(
                "us-gaap",
                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
            ),
        ];

        let result: Vec<ConceptName> = us_gaap
            .aliases()
            .iter()
            .filter_map(|aliases| aliases.parts.as_ref())
            .flat_map(|parts| {
                parts.parts.iter().filter(|part| {
                    parts.other_parts.contains(part)
                        || parts
                            .own_other_parts
                            .iter()
                            .any(|(_, others)| others.contains(part))
                })
            })
            .cloned()
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_revenue_when_a_bank_reports_contract_revenue_next_to_other_noninterest_revenue()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "RevenueFromContractWithCustomerExcludingAssessedTax",
                "120000000",
            ),
            fact(
                &filing,
                "RevenueNotFromContractWithCustomerExcludingInterestIncome",
                "80000000",
            ),
        ];

        let expected_result = vec![(
            IncomeStatementConcept::CustomerRevenue.element(),
            rule("us-gaap/alias/customer-revenue@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_revenue_when_a_producer_reports_oil_and_gas_revenue_next_to_other_sales_revenue()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0001193125-14-077668", date(2014, 2, 27));
        let facts = vec![
            fact(&filing, "OilAndGasRevenue", "16000000000"),
            fact(&filing, "OtherSalesRevenueNet", "51000000"),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_revenue_when_a_utility_reports_electric_revenue_next_to_regulated_gas_revenue()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0001143068-14-000021", date(2014, 2, 27));
        let facts = vec![
            fact(&filing, "ElectricUtilityRevenue", "2400000000"),
            fact(&filing, "GasDomesticRegulatedRevenue", "40000000"),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_revenue_when_a_producer_reports_oil_and_gas_revenue_next_to_regulated_gas_revenue()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000000001-14-000001", date(2014, 2, 27));
        let facts = vec![
            fact(&filing, "OilAndGasRevenue", "40000000"),
            fact(&filing, "GasDomesticRegulatedRevenue", "2400000000"),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_revenue_when_a_utility_reports_utility_revenue_next_to_exploration_and_production_revenue()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000000001-14-000001", date(2014, 2, 27));
        let facts = vec![
            fact(&filing, "UtilityRevenue", "2400000000"),
            fact(&filing, "ExplorationAndProductionRevenue", "40000000"),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_revenue_when_the_filing_reports_goods_revenue_next_to_other_sales_revenue() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000000001-14-000001", date(2014, 2, 27));
        let facts = vec![
            fact(&filing, "SalesRevenueGoodsNet", "6000000000"),
            fact(&filing, "OtherSalesRevenueNet", "400000000"),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_revenue_when_the_filing_reports_services_revenue_next_to_utility_revenue() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000000001-14-000001", date(2014, 2, 27));
        let facts = vec![
            fact(&filing, "SalesRevenueServicesNet", "300000000"),
            fact(&filing, "UtilityRevenue", "2400000000"),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_revenue_when_the_filing_reports_oil_and_gas_revenue_next_to_franchise_revenue()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000000001-12-000001", date(2012, 2, 27));
        let facts = vec![
            fact(&filing, "OilAndGasRevenue", "2400000000"),
            fact(&filing, "FranchiseRevenue", "40000000"),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_revenue_part_rule_id_when_the_filing_reports_only_utility_revenue()
    {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000000001-14-000001", date(2014, 2, 27));
        let facts = vec![fact(&filing, "UtilityRevenue", "2400000000")];

        let expected_result = vec![(
            IncomeStatementConcept::Revenue.element(),
            rule("us-gaap/part/revenue@2"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_revenue_part_rule_id_when_the_filing_reports_only_oil_and_gas_revenue()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0001193125-14-077668", date(2014, 2, 27));
        let facts = vec![fact(&filing, "OilAndGasRevenue", "16054000000")];

        let expected_result = vec![(
            IncomeStatementConcept::Revenue.element(),
            rule("us-gaap/part/revenue@2"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_utility_revenue_as_revenue_when_the_filing_reports_utility_revenue_next_to_electric_utility_revenue()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000000001-14-000001", date(2014, 2, 27));
        let facts = vec![
            fact(&filing, "UtilityRevenue", "2500000000"),
            fact(&filing, "ElectricUtilityRevenue", "2400000000"),
        ];

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(2_500_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Synonym,
        }];

        let result = concept_values(&facts, &registry, IncomeStatementConcept::Revenue.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_attach_each_line_total_to_the_alias_list_of_its_standard_concept_for_a_table_of_line_totals()
     {
        let line_totals = [mappings::LineTotalDefinition::new(
            IncomeStatementConcept::Revenue.element(),
            &["InterestIncomeExpenseNet", "NoninterestIncome"],
            "us-gaap/total/revenue@1",
        )];
        let tree = CalculationTree::default();

        let expected_result = vec![(
            IncomeStatementConcept::Revenue.element(),
            LineTotal {
                rule: RuleId::from_str("us-gaap/total/revenue@1")
                    .expect("Given a hardcoded rule ID, the parse should always succeed"),
                lines: vec![
                    concept("us-gaap", "InterestIncomeExpenseNet"),
                    concept("us-gaap", "NoninterestIncome"),
                ],
                subtracted_lines: vec![],
                needed_lines: NeededLines::Each,
                replaced_parts: vec![],
                blocking_lines: vec![],
                only_without: vec![],
                own_payment_words: vec![],
                order: LineTotalOrder::AfterParts,
            },
        )];

        let result: Vec<(CanonicalElementKind, LineTotal)> = alias_lists(&line_totals, &[], &tree)
            .into_iter()
            .filter_map(|aliases| Some((aliases.element, aliases.line_total?)))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_rule_and_the_us_gaap_lines_for_a_line_total_definition() {
        let definition = mappings::LineTotalDefinition::new(
            IncomeStatementConcept::Revenue.element(),
            &["InterestIncomeExpenseNet", "NoninterestIncome"],
            "us-gaap/total/revenue@1",
        );

        let expected_result = LineTotal {
            rule: RuleId::from_str("us-gaap/total/revenue@1")
                .expect("Given a hardcoded rule ID, the parse should always succeed"),
            lines: vec![
                concept("us-gaap", "InterestIncomeExpenseNet"),
                concept("us-gaap", "NoninterestIncome"),
            ],
            subtracted_lines: vec![],
            needed_lines: NeededLines::Each,
            replaced_parts: vec![],
            blocking_lines: vec![],
            only_without: vec![],
            own_payment_words: vec![],
            order: LineTotalOrder::AfterParts,
        };

        let result = line_total(&definition, &CalculationTree::default());

        assert_eq!(result, expected_result);
    }

    /// Returns the definition of every line total and of every parts total.
    fn total_definitions() -> impl Iterator<Item = &'static mappings::LineTotalDefinition> {
        mappings::LINE_TOTAL_CONCEPTS
            .iter()
            .chain(mappings::PARTS_TOTAL_CONCEPTS)
    }

    #[test]
    fn should_have_the_kind_of_a_parts_total_for_every_parts_total() {
        let expected_result: Vec<&str> = Vec::new();

        let result: Vec<&str> = mappings::PARTS_TOTAL_CONCEPTS
            .iter()
            .map(mappings::LineTotalDefinition::total_rule)
            .filter(|id| rule(id).kind() != RuleId::PARTS_TOTAL_KIND)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_only_lines_of_the_sum_as_upper_lines_and_replaced_parts_for_every_line_total() {
        let expected_result: Vec<(&str, &str)> = Vec::new();

        let result: Vec<(&str, &str)> = total_definitions()
            .flat_map(|total| {
                total
                    .replaced_parts()
                    .iter()
                    .flat_map(|(upper, parts)| std::iter::once(upper).chain(*parts))
                    .filter(|name| !total.lines().contains(name))
                    .map(|name| (total.total_rule(), *name))
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_let_every_line_total_before_the_aliases_stand_against_a_filed_total() {
        let definitions = mappings::LINE_TOTAL_CONCEPTS;

        let expected_result: Vec<&str> = Vec::new();

        let result: Vec<&str> = definitions
            .iter()
            .filter(|total| total.order() == LineTotalOrder::BeforeAliases)
            .filter(|total| {
                !STANDING_LINE_TOTALS
                    .iter()
                    .any(|concept| concept.element() == total.canonical_element())
            })
            .map(mappings::LineTotalDefinition::total_rule)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_need_each_line_for_every_line_total_with_replaced_parts() {
        let expected_result: Vec<&str> = Vec::new();

        let result: Vec<&str> = total_definitions()
            .filter(|total| {
                !total.replaced_parts().is_empty() && total.needed_lines() == NeededLines::Each
            })
            .map(mappings::LineTotalDefinition::total_rule)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_each_form_for_a_line_total_definition_with_every_form() {
        let definition = mappings::LineTotalDefinition::new(
            CashFlowConcept::DividendsPaid.element(),
            &[
                "PaymentsOfOrdinaryDividends",
                "PaymentsOfDividendsCommonStock",
            ],
            "us-gaap/total/dividends-paid@1",
        )
        .with_subtracted_lines(&["PaymentsOfDividendsMinorityInterest"])
        .with_needed_lines(NeededLines::AtLeastOne)
        .with_replaced_parts(&[(
            "PaymentsOfOrdinaryDividends",
            &["PaymentsOfDividendsCommonStock"],
        )])
        .with_blocking_lines(&["PaymentsOfCapitalDistribution"], &[])
        .with_order(LineTotalOrder::BeforeAliases);

        let expected_result = LineTotal {
            rule: RuleId::from_str("us-gaap/total/dividends-paid@1")
                .expect("Given a hardcoded rule ID, the parse should always succeed"),
            lines: vec![
                concept("us-gaap", "PaymentsOfOrdinaryDividends"),
                concept("us-gaap", "PaymentsOfDividendsCommonStock"),
            ],
            subtracted_lines: vec![concept("us-gaap", "PaymentsOfDividendsMinorityInterest")],
            needed_lines: NeededLines::AtLeastOne,
            replaced_parts: vec![(
                concept("us-gaap", "PaymentsOfOrdinaryDividends"),
                vec![concept("us-gaap", "PaymentsOfDividendsCommonStock")],
            )],
            blocking_lines: vec![concept("us-gaap", "PaymentsOfCapitalDistribution")],
            only_without: vec![],
            own_payment_words: vec![],
            order: LineTotalOrder::BeforeAliases,
        };

        let result = line_total(&definition, &CalculationTree::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_flows_of_the_part_rule_for_each_flow_part_rule() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            "us-gaap/part/operating-cash-flow@1",
            "us-gaap/part/investing-cash-flow@1",
            "us-gaap/part/financing-cash-flow@1",
        ];

        let result: Vec<String> = us_gaap
            .flow_part_rules()
            .iter()
            .filter_map(|flow| {
                let aliases = us_gaap
                    .aliases()
                    .iter()
                    .find(|aliases| aliases.element == flow.total)?;
                aliases.parts.as_ref().filter(|parts| {
                    parts.parts.contains(&flow.continuing)
                        && parts.other_parts.contains(&flow.discontinued)
                })
            })
            .map(|parts| parts.rule.to_string())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_attach_the_parts_of_each_part_definition_to_its_alias_list_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            IncomeStatementConcept::Revenue.element(),
            IncomeStatementConcept::NetIncome.element(),
            BalanceSheetConcept::Equity.element(),
            CashFlowConcept::OperatingCashFlow.element(),
            CashFlowConcept::InvestingCashFlow.element(),
            CashFlowConcept::FinancingCashFlow.element(),
            BalanceSheetConcept::CashAndEquivalents.element(),
            BalanceSheetConcept::ShortTermInvestments.element(),
            BalanceSheetConcept::IntangibleAssets.element(),
            BalanceSheetConcept::TemporaryEquity.element(),
            BalanceSheetConcept::ShortTermDebt.element(),
            BalanceSheetConcept::EquityAttributableToParent.element(),
            BalanceSheetConcept::AdditionalPaidInCapital.element(),
            BalanceSheetConcept::TreasuryStock.element(),
            IncomeStatementConcept::CostOfRevenue.element(),
            IncomeStatementConcept::SellingGeneralAdmin.element(),
            IncomeStatementConcept::ResearchDevelopment.element(),
            IncomeStatementConcept::InterestExpense.element(),
            IncomeStatementConcept::PretaxIncome.element(),
            IncomeStatementConcept::NetIncomeAttributableToParent.element(),
            PerShareConcept::EarningsPerShareBasic.element(),
            PerShareConcept::EarningsPerShareDiluted.element(),
            CashFlowConcept::DepreciationAmortization.element(),
            CashFlowConcept::DividendsPaid.element(),
            CashFlowConcept::ShareRepurchases.element(),
            CashFlowConcept::NetChangeInCash.element(),
            CashFlowConcept::ExchangeRateEffect.element(),
            CashFlowConcept::CashAndRestrictedCash.element(),
            IncomeStatementConcept::OtherComprehensiveIncome.element(),
            IncomeStatementConcept::ComprehensiveIncome.element(),
            BalanceSheetConcept::Deposits.element(),
            IncomeStatementConcept::LeaseIncome.element(),
            BalanceSheetConcept::FuturePolicyBenefits.element(),
        ];

        let result: Vec<CanonicalElementKind> = us_gaap
            .aliases()
            .iter()
            .filter(|aliases| aliases.parts.is_some())
            .map(|aliases| aliases.element)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_scope_of_each_concept_that_covers_less_or_more_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            (
                DebtMaturityConcept::LongTermDebtIncludingCurrentMaturities.element(),
                concept(
                    "us-gaap",
                    "LongTermDebtAndCapitalLeaseObligationsIncludingCurrentMaturities",
                ),
                Scope::IncludesFinanceLeases,
            ),
            (
                CashFlowConcept::ShareRepurchases.element(),
                concept("us-gaap", "TreasuryStockValueAcquiredCostMethod"),
                Scope::CostOfTreasuryShares,
            ),
            (
                CashFlowConcept::NetChangeInCash.element(),
                concept("us-gaap", "CashAndCashEquivalentsPeriodIncreaseDecrease"),
                Scope::ExcludesRestrictedCash,
            ),
            (
                CashFlowConcept::NetChangeInCash.element(),
                concept("us-gaap", "CashPeriodIncreaseDecrease"),
                Scope::ExcludesRestrictedCash,
            ),
            (
                CashFlowConcept::ExchangeRateEffect.element(),
                concept("us-gaap", "EffectOfExchangeRateOnCashAndCashEquivalents"),
                Scope::ExcludesRestrictedCash,
            ),
            (
                CashFlowConcept::ExchangeRateEffect.element(),
                concept(
                    "us-gaap",
                    "EffectOfExchangeRateOnCashAndCashEquivalentsContinuingOperations",
                ),
                Scope::ExcludesRestrictedCash,
            ),
            (
                BalanceSheetConcept::FuturePolicyBenefits.element(),
                concept(
                    "us-gaap",
                    "LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense",
                ),
                Scope::IncludesUnpaidClaims,
            ),
        ];

        let result: Vec<(CanonicalElementKind, ConceptName, Scope)> = us_gaap
            .aliases()
            .iter()
            .flat_map(|aliases| {
                aliases
                    .scopes
                    .iter()
                    .map(|(concept, scope)| (aliases.element, concept.clone(), *scope))
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_scopes_of_the_definition_and_then_of_the_parts_when_both_name_scopes() {
        let definition = mappings::ConceptDefinition::new(
            CashFlowConcept::ExchangeRateEffect.element(),
            &[
                "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                "EffectOfExchangeRateOnCashAndCashEquivalents",
            ],
            "us-gaap/alias/exchange-rate-effect@1",
            false,
        )
        .with_scopes(&[(
            "EffectOfExchangeRateOnCashAndCashEquivalents",
            Scope::ExcludesRestrictedCash,
        )]);
        let parts = mappings::PartDefinition::new(
            CashFlowConcept::ExchangeRateEffect.element(),
            &["EffectOfExchangeRateOnCashAndCashEquivalentsContinuingOperations"],
            &["EffectOfExchangeRateOnCashAndCashEquivalentsDiscontinuedOperations"],
            &[],
            "us-gaap/part/exchange-rate-effect@1",
        )
        .with_scopes(&[(
            "EffectOfExchangeRateOnCashAndCashEquivalentsContinuingOperations",
            Scope::ExcludesRestrictedCash,
        )]);
        let tree = CalculationTree { arcs: Vec::new() };

        let expected_result = vec![
            (
                concept("us-gaap", "EffectOfExchangeRateOnCashAndCashEquivalents"),
                Scope::ExcludesRestrictedCash,
            ),
            (
                concept(
                    "us-gaap",
                    "EffectOfExchangeRateOnCashAndCashEquivalentsContinuingOperations",
                ),
                Scope::ExcludesRestrictedCash,
            ),
        ];

        let result = concept_aliases(&definition, Some(&parts), None, None, &tree).scopes;

        assert_eq!(result, expected_result);
    }

    // The test writes out the whole alias list of `Revenue` with its own other parts, so the
    // reader sees each list without a run of the code.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn should_return_revenue_concepts_and_parts_in_priority_order_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = Some(&ConceptAliases {
            element: IncomeStatementConcept::Revenue.element(),
            rule: rule("us-gaap/alias/revenue@1"),
            concepts: vec![
                concept("us-gaap", "Revenues"),
                concept("us-gaap", "SalesRevenueNet"),
                concept("us-gaap", "RevenuesNetOfInterestExpense"),
                concept("us-gaap", "RegulatedAndUnregulatedOperatingRevenue"),
            ],
            parts: Some(PartAliases {
                rule: rule("us-gaap/part/revenue@2"),
                parts: vec![
                    concept(
                        "us-gaap",
                        "RevenueFromContractWithCustomerExcludingAssessedTax",
                    ),
                    concept(
                        "us-gaap",
                        "RevenueFromContractWithCustomerIncludingAssessedTax",
                    ),
                    concept("us-gaap", "SalesRevenueGoodsNet"),
                    concept("us-gaap", "SalesRevenueServicesNet"),
                    concept("us-gaap", "UtilityRevenue"),
                    concept("us-gaap", "ElectricUtilityRevenue"),
                    concept("us-gaap", "OilAndGasRevenue"),
                ],
                own_other_parts: vec![
                    (
                        concept("us-gaap", "SalesRevenueGoodsNet"),
                        vec![
                            concept("us-gaap", "OilAndGasRevenue"),
                            concept("us-gaap", "UtilityRevenue"),
                            concept("us-gaap", "BinderSalesRevenue"),
                            concept("us-gaap", "BrokeredNaturalGasMarginRevenue"),
                            concept("us-gaap", "ExplorationAndProductionRevenue"),
                            concept("us-gaap", "FractionationRevenue"),
                            concept(
                                "us-gaap",
                                "GasGatheringTransportationMarketingAndProcessingRevenue",
                            ),
                            concept("us-gaap", "MarineServicesRevenue"),
                            concept("us-gaap", "NaturalGasMidstreamRevenue"),
                            concept("us-gaap", "NaturalGasProductionRevenue"),
                            concept("us-gaap", "NaturalGasStorageRevenue"),
                            concept("us-gaap", "OilAndCondensateRevenue"),
                            concept("us-gaap", "OilAndGasSalesRevenue"),
                            concept("us-gaap", "OtherAlternativeEnergySalesRevenue"),
                            concept("us-gaap", "PropaneRevenue"),
                            concept("us-gaap", "RefiningAndMarketingRevenue"),
                            concept("us-gaap", "RevenueFromPurchasedOilAndGas"),
                            concept("us-gaap", "SyntheticFuelSalesRevenue"),
                            concept("us-gaap", "CompetitiveEnergyRevenue"),
                            concept("us-gaap", "ElectricBundledRevenue"),
                            concept("us-gaap", "ElectricDomesticRegulatedRevenue"),
                            concept("us-gaap", "ElectricUtilityRevenue"),
                            concept("us-gaap", "ElectricWorldwideUnregulatedRevenue"),
                            concept("us-gaap", "ElectricalDistributionRevenue"),
                            concept("us-gaap", "ElectricalGenerationRevenue"),
                            concept("us-gaap", "ElectricalTransmissionAndDistributionRevenue"),
                            concept("us-gaap", "ElectricalTransmissionRevenue"),
                            concept("us-gaap", "GasDomesticRegulatedRevenue"),
                            concept("us-gaap", "AdmissionsRevenue"),
                            concept("us-gaap", "AdvertisingRevenue"),
                            concept("us-gaap", "CargoAndFreightRevenue"),
                            concept("us-gaap", "ClearingFeesRevenue"),
                            concept("us-gaap", "ConstructionMaterialsRevenue"),
                            concept("us-gaap", "FranchiseRevenue"),
                            concept("us-gaap", "FranchisorRevenue"),
                            concept("us-gaap", "HealthCareOrganizationRevenue"),
                            concept("us-gaap", "LicensesRevenue"),
                            concept("us-gaap", "MembershipDuesRevenueOnGoing"),
                            concept("us-gaap", "OperatingLeasesIncomeStatementLeaseRevenue"),
                            concept("us-gaap", "OtherSalesRevenueNet"),
                            concept("us-gaap", "PassengerRevenue"),
                            concept("us-gaap", "RealEstateRevenueNet"),
                            concept("us-gaap", "RecyclingRevenue"),
                            concept("us-gaap", "ReimbursementRevenue"),
                            concept(
                                "us-gaap",
                                "RevenueFromEnrollmentAndRegistrationFeesExcludingHospitalityEnterprises",
                            ),
                            concept("us-gaap", "RevenueFromGrants"),
                            concept("us-gaap", "RevenueFromLeasedAndOwnedHotels"),
                            concept("us-gaap", "RevenueMineralSales"),
                            concept("us-gaap", "RevenueOtherManufacturedProducts"),
                            concept("us-gaap", "RevenueSteamProductsAndServices"),
                            concept("us-gaap", "RoyaltyRevenue"),
                            concept("us-gaap", "SalesOfOilAndGasProspects"),
                            concept("us-gaap", "SalesRevenueFromEnergyCommoditiesAndServices"),
                            concept("us-gaap", "SalesRevenueGoodsNet"),
                            concept("us-gaap", "SalesRevenueServicesNet"),
                            concept("us-gaap", "SecondaryProcessingRevenue"),
                            concept("us-gaap", "SubscriptionRevenue"),
                            concept("us-gaap", "TimberRevenue"),
                            concept("us-gaap", "VehicleTollRevenue"),
                            concept("us-gaap", "FinancialServicesRevenue"),
                            concept("us-gaap", "InvestmentBankingRevenue"),
                            concept("us-gaap", "MarketDataRevenue"),
                            concept("us-gaap", "UnderwritingIncomeLoss"),
                        ],
                    ),
                    (
                        concept("us-gaap", "SalesRevenueServicesNet"),
                        vec![
                            concept("us-gaap", "OilAndGasRevenue"),
                            concept("us-gaap", "UtilityRevenue"),
                            concept("us-gaap", "BinderSalesRevenue"),
                            concept("us-gaap", "BrokeredNaturalGasMarginRevenue"),
                            concept("us-gaap", "ExplorationAndProductionRevenue"),
                            concept("us-gaap", "FractionationRevenue"),
                            concept(
                                "us-gaap",
                                "GasGatheringTransportationMarketingAndProcessingRevenue",
                            ),
                            concept("us-gaap", "MarineServicesRevenue"),
                            concept("us-gaap", "NaturalGasMidstreamRevenue"),
                            concept("us-gaap", "NaturalGasProductionRevenue"),
                            concept("us-gaap", "NaturalGasStorageRevenue"),
                            concept("us-gaap", "OilAndCondensateRevenue"),
                            concept("us-gaap", "OilAndGasSalesRevenue"),
                            concept("us-gaap", "OtherAlternativeEnergySalesRevenue"),
                            concept("us-gaap", "PropaneRevenue"),
                            concept("us-gaap", "RefiningAndMarketingRevenue"),
                            concept("us-gaap", "RevenueFromPurchasedOilAndGas"),
                            concept("us-gaap", "SyntheticFuelSalesRevenue"),
                            concept("us-gaap", "CompetitiveEnergyRevenue"),
                            concept("us-gaap", "ElectricBundledRevenue"),
                            concept("us-gaap", "ElectricDomesticRegulatedRevenue"),
                            concept("us-gaap", "ElectricUtilityRevenue"),
                            concept("us-gaap", "ElectricWorldwideUnregulatedRevenue"),
                            concept("us-gaap", "ElectricalDistributionRevenue"),
                            concept("us-gaap", "ElectricalGenerationRevenue"),
                            concept("us-gaap", "ElectricalTransmissionAndDistributionRevenue"),
                            concept("us-gaap", "ElectricalTransmissionRevenue"),
                            concept("us-gaap", "GasDomesticRegulatedRevenue"),
                            concept("us-gaap", "AdmissionsRevenue"),
                            concept("us-gaap", "AdvertisingRevenue"),
                            concept("us-gaap", "CargoAndFreightRevenue"),
                            concept("us-gaap", "ClearingFeesRevenue"),
                            concept("us-gaap", "ConstructionMaterialsRevenue"),
                            concept("us-gaap", "FranchiseRevenue"),
                            concept("us-gaap", "FranchisorRevenue"),
                            concept("us-gaap", "HealthCareOrganizationRevenue"),
                            concept("us-gaap", "LicensesRevenue"),
                            concept("us-gaap", "MembershipDuesRevenueOnGoing"),
                            concept("us-gaap", "OperatingLeasesIncomeStatementLeaseRevenue"),
                            concept("us-gaap", "OtherSalesRevenueNet"),
                            concept("us-gaap", "PassengerRevenue"),
                            concept("us-gaap", "RealEstateRevenueNet"),
                            concept("us-gaap", "RecyclingRevenue"),
                            concept("us-gaap", "ReimbursementRevenue"),
                            concept(
                                "us-gaap",
                                "RevenueFromEnrollmentAndRegistrationFeesExcludingHospitalityEnterprises",
                            ),
                            concept("us-gaap", "RevenueFromGrants"),
                            concept("us-gaap", "RevenueFromLeasedAndOwnedHotels"),
                            concept("us-gaap", "RevenueMineralSales"),
                            concept("us-gaap", "RevenueOtherManufacturedProducts"),
                            concept("us-gaap", "RevenueSteamProductsAndServices"),
                            concept("us-gaap", "RoyaltyRevenue"),
                            concept("us-gaap", "SalesOfOilAndGasProspects"),
                            concept("us-gaap", "SalesRevenueFromEnergyCommoditiesAndServices"),
                            concept("us-gaap", "SalesRevenueGoodsNet"),
                            concept("us-gaap", "SalesRevenueServicesNet"),
                            concept("us-gaap", "SecondaryProcessingRevenue"),
                            concept("us-gaap", "SubscriptionRevenue"),
                            concept("us-gaap", "TimberRevenue"),
                            concept("us-gaap", "VehicleTollRevenue"),
                            concept("us-gaap", "FinancialServicesRevenue"),
                            concept("us-gaap", "InvestmentBankingRevenue"),
                            concept("us-gaap", "MarketDataRevenue"),
                            concept("us-gaap", "UnderwritingIncomeLoss"),
                        ],
                    ),
                    (
                        concept("us-gaap", "UtilityRevenue"),
                        vec![
                            concept("us-gaap", "OilAndGasRevenue"),
                            concept("us-gaap", "BinderSalesRevenue"),
                            concept("us-gaap", "BrokeredNaturalGasMarginRevenue"),
                            concept("us-gaap", "ExplorationAndProductionRevenue"),
                            concept("us-gaap", "FractionationRevenue"),
                            concept(
                                "us-gaap",
                                "GasGatheringTransportationMarketingAndProcessingRevenue",
                            ),
                            concept("us-gaap", "MarineServicesRevenue"),
                            concept("us-gaap", "NaturalGasMidstreamRevenue"),
                            concept("us-gaap", "NaturalGasProductionRevenue"),
                            concept("us-gaap", "NaturalGasStorageRevenue"),
                            concept("us-gaap", "OilAndCondensateRevenue"),
                            concept("us-gaap", "OilAndGasSalesRevenue"),
                            concept("us-gaap", "OtherAlternativeEnergySalesRevenue"),
                            concept("us-gaap", "PropaneRevenue"),
                            concept("us-gaap", "RefiningAndMarketingRevenue"),
                            concept("us-gaap", "RevenueFromPurchasedOilAndGas"),
                            concept("us-gaap", "SyntheticFuelSalesRevenue"),
                            concept("us-gaap", "AdmissionsRevenue"),
                            concept("us-gaap", "AdvertisingRevenue"),
                            concept("us-gaap", "CargoAndFreightRevenue"),
                            concept("us-gaap", "ClearingFeesRevenue"),
                            concept("us-gaap", "ConstructionMaterialsRevenue"),
                            concept("us-gaap", "FranchiseRevenue"),
                            concept("us-gaap", "FranchisorRevenue"),
                            concept("us-gaap", "HealthCareOrganizationRevenue"),
                            concept("us-gaap", "LicensesRevenue"),
                            concept("us-gaap", "MembershipDuesRevenueOnGoing"),
                            concept("us-gaap", "OperatingLeasesIncomeStatementLeaseRevenue"),
                            concept("us-gaap", "OtherSalesRevenueNet"),
                            concept("us-gaap", "PassengerRevenue"),
                            concept("us-gaap", "RealEstateRevenueNet"),
                            concept("us-gaap", "RecyclingRevenue"),
                            concept("us-gaap", "ReimbursementRevenue"),
                            concept(
                                "us-gaap",
                                "RevenueFromEnrollmentAndRegistrationFeesExcludingHospitalityEnterprises",
                            ),
                            concept("us-gaap", "RevenueFromGrants"),
                            concept("us-gaap", "RevenueFromLeasedAndOwnedHotels"),
                            concept("us-gaap", "RevenueMineralSales"),
                            concept("us-gaap", "RevenueOtherManufacturedProducts"),
                            concept("us-gaap", "RevenueSteamProductsAndServices"),
                            concept("us-gaap", "RoyaltyRevenue"),
                            concept("us-gaap", "SalesOfOilAndGasProspects"),
                            concept("us-gaap", "SalesRevenueFromEnergyCommoditiesAndServices"),
                            concept("us-gaap", "SalesRevenueGoodsNet"),
                            concept("us-gaap", "SalesRevenueServicesNet"),
                            concept("us-gaap", "SecondaryProcessingRevenue"),
                            concept("us-gaap", "SubscriptionRevenue"),
                            concept("us-gaap", "TimberRevenue"),
                            concept("us-gaap", "VehicleTollRevenue"),
                            concept("us-gaap", "FinancialServicesRevenue"),
                            concept("us-gaap", "InvestmentBankingRevenue"),
                            concept("us-gaap", "MarketDataRevenue"),
                            concept("us-gaap", "UnderwritingIncomeLoss"),
                        ],
                    ),
                    (
                        concept("us-gaap", "ElectricUtilityRevenue"),
                        vec![
                            concept("us-gaap", "GasDomesticRegulatedRevenue"),
                            concept("us-gaap", "OilAndGasRevenue"),
                            concept("us-gaap", "BinderSalesRevenue"),
                            concept("us-gaap", "BrokeredNaturalGasMarginRevenue"),
                            concept("us-gaap", "ExplorationAndProductionRevenue"),
                            concept("us-gaap", "FractionationRevenue"),
                            concept(
                                "us-gaap",
                                "GasGatheringTransportationMarketingAndProcessingRevenue",
                            ),
                            concept("us-gaap", "MarineServicesRevenue"),
                            concept("us-gaap", "NaturalGasMidstreamRevenue"),
                            concept("us-gaap", "NaturalGasProductionRevenue"),
                            concept("us-gaap", "NaturalGasStorageRevenue"),
                            concept("us-gaap", "OilAndCondensateRevenue"),
                            concept("us-gaap", "OilAndGasSalesRevenue"),
                            concept("us-gaap", "OtherAlternativeEnergySalesRevenue"),
                            concept("us-gaap", "PropaneRevenue"),
                            concept("us-gaap", "RefiningAndMarketingRevenue"),
                            concept("us-gaap", "RevenueFromPurchasedOilAndGas"),
                            concept("us-gaap", "SyntheticFuelSalesRevenue"),
                            concept("us-gaap", "AdmissionsRevenue"),
                            concept("us-gaap", "AdvertisingRevenue"),
                            concept("us-gaap", "CargoAndFreightRevenue"),
                            concept("us-gaap", "ClearingFeesRevenue"),
                            concept("us-gaap", "ConstructionMaterialsRevenue"),
                            concept("us-gaap", "FranchiseRevenue"),
                            concept("us-gaap", "FranchisorRevenue"),
                            concept("us-gaap", "HealthCareOrganizationRevenue"),
                            concept("us-gaap", "LicensesRevenue"),
                            concept("us-gaap", "MembershipDuesRevenueOnGoing"),
                            concept("us-gaap", "OperatingLeasesIncomeStatementLeaseRevenue"),
                            concept("us-gaap", "OtherSalesRevenueNet"),
                            concept("us-gaap", "PassengerRevenue"),
                            concept("us-gaap", "RealEstateRevenueNet"),
                            concept("us-gaap", "RecyclingRevenue"),
                            concept("us-gaap", "ReimbursementRevenue"),
                            concept(
                                "us-gaap",
                                "RevenueFromEnrollmentAndRegistrationFeesExcludingHospitalityEnterprises",
                            ),
                            concept("us-gaap", "RevenueFromGrants"),
                            concept("us-gaap", "RevenueFromLeasedAndOwnedHotels"),
                            concept("us-gaap", "RevenueMineralSales"),
                            concept("us-gaap", "RevenueOtherManufacturedProducts"),
                            concept("us-gaap", "RevenueSteamProductsAndServices"),
                            concept("us-gaap", "RoyaltyRevenue"),
                            concept("us-gaap", "SalesOfOilAndGasProspects"),
                            concept("us-gaap", "SalesRevenueFromEnergyCommoditiesAndServices"),
                            concept("us-gaap", "SalesRevenueGoodsNet"),
                            concept("us-gaap", "SalesRevenueServicesNet"),
                            concept("us-gaap", "SecondaryProcessingRevenue"),
                            concept("us-gaap", "SubscriptionRevenue"),
                            concept("us-gaap", "TimberRevenue"),
                            concept("us-gaap", "VehicleTollRevenue"),
                            concept("us-gaap", "FinancialServicesRevenue"),
                            concept("us-gaap", "InvestmentBankingRevenue"),
                            concept("us-gaap", "MarketDataRevenue"),
                            concept("us-gaap", "UnderwritingIncomeLoss"),
                        ],
                    ),
                    (
                        concept("us-gaap", "OilAndGasRevenue"),
                        vec![
                            concept("us-gaap", "UtilityRevenue"),
                            concept("us-gaap", "CompetitiveEnergyRevenue"),
                            concept("us-gaap", "ElectricBundledRevenue"),
                            concept("us-gaap", "ElectricDomesticRegulatedRevenue"),
                            concept("us-gaap", "ElectricUtilityRevenue"),
                            concept("us-gaap", "ElectricWorldwideUnregulatedRevenue"),
                            concept("us-gaap", "ElectricalDistributionRevenue"),
                            concept("us-gaap", "ElectricalGenerationRevenue"),
                            concept("us-gaap", "ElectricalTransmissionAndDistributionRevenue"),
                            concept("us-gaap", "ElectricalTransmissionRevenue"),
                            concept("us-gaap", "GasDomesticRegulatedRevenue"),
                            concept("us-gaap", "AdmissionsRevenue"),
                            concept("us-gaap", "AdvertisingRevenue"),
                            concept("us-gaap", "CargoAndFreightRevenue"),
                            concept("us-gaap", "ClearingFeesRevenue"),
                            concept("us-gaap", "ConstructionMaterialsRevenue"),
                            concept("us-gaap", "FranchiseRevenue"),
                            concept("us-gaap", "FranchisorRevenue"),
                            concept("us-gaap", "HealthCareOrganizationRevenue"),
                            concept("us-gaap", "LicensesRevenue"),
                            concept("us-gaap", "MembershipDuesRevenueOnGoing"),
                            concept("us-gaap", "OperatingLeasesIncomeStatementLeaseRevenue"),
                            concept("us-gaap", "OtherSalesRevenueNet"),
                            concept("us-gaap", "PassengerRevenue"),
                            concept("us-gaap", "RealEstateRevenueNet"),
                            concept("us-gaap", "RecyclingRevenue"),
                            concept("us-gaap", "ReimbursementRevenue"),
                            concept(
                                "us-gaap",
                                "RevenueFromEnrollmentAndRegistrationFeesExcludingHospitalityEnterprises",
                            ),
                            concept("us-gaap", "RevenueFromGrants"),
                            concept("us-gaap", "RevenueFromLeasedAndOwnedHotels"),
                            concept("us-gaap", "RevenueMineralSales"),
                            concept("us-gaap", "RevenueOtherManufacturedProducts"),
                            concept("us-gaap", "RevenueSteamProductsAndServices"),
                            concept("us-gaap", "RoyaltyRevenue"),
                            concept("us-gaap", "SalesOfOilAndGasProspects"),
                            concept("us-gaap", "SalesRevenueFromEnergyCommoditiesAndServices"),
                            concept("us-gaap", "SalesRevenueGoodsNet"),
                            concept("us-gaap", "SalesRevenueServicesNet"),
                            concept("us-gaap", "SecondaryProcessingRevenue"),
                            concept("us-gaap", "SubscriptionRevenue"),
                            concept("us-gaap", "TimberRevenue"),
                            concept("us-gaap", "VehicleTollRevenue"),
                            concept("us-gaap", "FinancialServicesRevenue"),
                            concept("us-gaap", "InvestmentBankingRevenue"),
                            concept("us-gaap", "MarketDataRevenue"),
                            concept("us-gaap", "UnderwritingIncomeLoss"),
                        ],
                    ),
                ],
                other_part_totals: vec![],
                parts_checked_for_segments: vec![
                    concept("us-gaap", "RegulatedAndUnregulatedOperatingRevenue"),
                    concept("us-gaap", "SalesRevenueGoodsNet"),
                    concept("us-gaap", "SalesRevenueServicesNet"),
                    concept("us-gaap", "UtilityRevenue"),
                    concept("us-gaap", "ElectricUtilityRevenue"),
                    concept("us-gaap", "OilAndGasRevenue"),
                ],
                parts_only_proven: vec![concept("us-gaap", "RegulatedOperatingRevenue")],
                narrow_parts: vec![],
                parts_proven_on_axis: vec![],
                parts_only_without: vec![],
                detail_axes: vec![],
                other_parts: vec![
                    concept(
                        "us-gaap",
                        "ContractuallySpecifiedServicingFeesLateFeesAndAncillaryFeesEarnedInExchangeForServicingFinancialAssets",
                    ),
                    concept("us-gaap", "DirectFinancingLeaseInterestIncome"),
                    concept("us-gaap", "DirectFinancingLeaseRevenue"),
                    concept("us-gaap", "DirectFinancingLeaseVariableLeaseIncome"),
                    concept("us-gaap", "FeeIncome"),
                    concept("us-gaap", "InsuranceAgencyManagementFee"),
                    concept("us-gaap", "InsuranceCommissionsAndFees"),
                    concept("us-gaap", "InterestIncomeExpenseAfterProvisionForLoanLoss"),
                    concept("us-gaap", "NetInvestmentIncome"),
                    concept("us-gaap", "NoninterestIncome"),
                    concept("us-gaap", "RevenueNotFromContractWithCustomer"),
                    concept(
                        "us-gaap",
                        "RevenueNotFromContractWithCustomerExcludingInterestIncome",
                    ),
                    concept("us-gaap", "RevenuesExcludingInterestAndDividends"),
                    concept("us-gaap", "SaleOfTrustAssetsToPayExpenses"),
                    concept("us-gaap", "SalesTypeLeaseInterestIncome"),
                    concept("us-gaap", "SalesTypeLeaseRevenue"),
                    concept("us-gaap", "SalesTypeLeaseVariableLeaseIncome"),
                    concept("us-gaap", "OperatingLeaseLeaseIncome"),
                    concept("us-gaap", "OperatingLeaseLeaseIncomeLeasePayments"),
                    concept("us-gaap", "OperatingLeaseVariableLeaseIncome"),
                    concept("us-gaap", "PremiumsEarnedNet"),
                    concept("us-gaap", "AssumedPremiumsEarned"),
                    concept("us-gaap", "CededPremiumsEarned"),
                    concept("us-gaap", "DirectPremiumsEarned"),
                ],
            }),
            line_total: Some(LineTotal {
                rule: rule("us-gaap/total/revenue@1"),
                lines: vec![
                    concept("us-gaap", "InterestIncomeExpenseNet"),
                    concept("us-gaap", "NoninterestIncome"),
                ],
                subtracted_lines: vec![],
                needed_lines: NeededLines::Each,
                replaced_parts: vec![],
                blocking_lines: vec![],
                only_without: vec![],
                own_payment_words: vec![],
                order: LineTotalOrder::AfterParts,
            }),
            parts_total: None,
            scopes: Vec::new(),
            extensions: Vec::new(),
        });

        let result = us_gaap
            .aliases()
            .iter()
            .find(|aliases| aliases.element == IncomeStatementConcept::Revenue.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_attach_net_interest_income_and_noninterest_income_as_the_line_total_of_revenue_when_created()
     {
        let us_gaap = UsGaap::new();

        let expected_result = Some(&LineTotal {
            rule: rule("us-gaap/total/revenue@1"),
            lines: vec![
                concept("us-gaap", "InterestIncomeExpenseNet"),
                concept("us-gaap", "NoninterestIncome"),
            ],
            subtracted_lines: vec![],
            needed_lines: NeededLines::Each,
            replaced_parts: vec![],
            blocking_lines: vec![],
            only_without: vec![],
            own_payment_words: vec![],
            order: LineTotalOrder::AfterParts,
        });

        let result = us_gaap
            .aliases()
            .iter()
            .find(|aliases| aliases.element == IncomeStatementConcept::Revenue.element())
            .and_then(|aliases| aliases.line_total.as_ref());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_net_income_concepts_and_parts_in_priority_order_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = Some(&ConceptAliases {
            element: IncomeStatementConcept::NetIncome.element(),
            rule: rule("us-gaap/alias/net-income@1"),
            concepts: vec![concept("us-gaap", "ProfitLoss")],
            parts: Some(PartAliases {
                rule: rule("us-gaap/part/net-income@1"),
                parts: vec![concept("us-gaap", "NetIncomeLoss")],
                own_other_parts: vec![],
                other_part_totals: vec![],
                parts_checked_for_segments: vec![],
                parts_only_proven: vec![],
                narrow_parts: vec![],
                parts_proven_on_axis: vec![],
                parts_only_without: vec![],
                detail_axes: vec![],
                other_parts: vec![
                    concept("us-gaap", "ProfitLoss"),
                    concept(
                        "us-gaap",
                        "NetIncomeLossAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "NetIncomeLossAttributableToNonredeemableNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "NetIncomeLossAttributableToRedeemableNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossJointVenturePartnersNonredeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossJointVenturePartnersRedeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossLimitedPartnershipsNonredeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossLimitedPartnershipsRedeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossOperatingPartnershipsNonredeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossOperatingPartnershipsRedeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossOtherNoncontrollingInterestsNonredeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossOtherNoncontrollingInterestsRedeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossPreferredUnitHoldersNonredeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossPreferredUnitHoldersRedeemable",
                    ),
                ],
            }),
            line_total: None,
            parts_total: None,
            scopes: Vec::new(),
            extensions: Vec::new(),
        });

        let result = us_gaap
            .aliases()
            .iter()
            .find(|aliases| aliases.element == IncomeStatementConcept::NetIncome.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_equity_concepts_and_parts_in_priority_order_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = Some(&ConceptAliases {
            element: BalanceSheetConcept::Equity.element(),
            rule: rule("us-gaap/alias/equity@1"),
            concepts: vec![concept(
                "us-gaap",
                "StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest",
            )],
            parts: Some(PartAliases {
                rule: rule("us-gaap/part/equity@1"),
                parts: vec![concept("us-gaap", "StockholdersEquity")],
                own_other_parts: vec![],
                other_part_totals: vec![],
                parts_checked_for_segments: vec![],
                parts_only_proven: vec![],
                narrow_parts: vec![],
                parts_proven_on_axis: vec![],
                parts_only_without: vec![],
                detail_axes: vec![],
                other_parts: vec![
                    concept(
                        "us-gaap",
                        "StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest",
                    ),
                    concept("us-gaap", "MinorityInterest"),
                    concept("us-gaap", "MinorityInterestInJointVentures"),
                    concept("us-gaap", "MinorityInterestInLimitedPartnerships"),
                    concept("us-gaap", "MinorityInterestInOperatingPartnerships"),
                    concept("us-gaap", "MinorityInterestInPreferredUnitHolders"),
                    concept("us-gaap", "NoncontrollingInterestInVariableInterestEntity"),
                    concept("us-gaap", "NonredeemableNoncontrollingInterest"),
                    concept("us-gaap", "OtherMinorityInterests"),
                ],
            }),
            line_total: None,
            parts_total: None,
            scopes: Vec::new(),
            extensions: Vec::new(),
        });

        let result = us_gaap
            .aliases()
            .iter()
            .find(|aliases| aliases.element == BalanceSheetConcept::Equity.element());

        assert_eq!(result, expected_result);
    }

    /// The balance sheet concepts of [`mappings::OPTIONAL_CONCEPTS`].
    const BALANCE_SHEET: [CanonicalElementKind; 44] = [
        BalanceSheetConcept::CurrentAssets.element(),
        BalanceSheetConcept::NonCurrentAssets.element(),
        BalanceSheetConcept::CashAndEquivalents.element(),
        BalanceSheetConcept::ShortTermInvestments.element(),
        BalanceSheetConcept::AccountsReceivable.element(),
        BalanceSheetConcept::Inventory.element(),
        BalanceSheetConcept::PropertyPlantEquipment.element(),
        BalanceSheetConcept::Goodwill.element(),
        BalanceSheetConcept::IntangibleAssets.element(),
        BalanceSheetConcept::OperatingLeaseAssets.element(),
        BalanceSheetConcept::LiabilitiesAndEquity.element(),
        BalanceSheetConcept::TemporaryEquity.element(),
        BalanceSheetConcept::CurrentLiabilities.element(),
        BalanceSheetConcept::NonCurrentLiabilities.element(),
        BalanceSheetConcept::AccountsPayable.element(),
        BalanceSheetConcept::ShortTermDebt.element(),
        BalanceSheetConcept::AccruedLiabilities.element(),
        BalanceSheetConcept::DeferredRevenue.element(),
        BalanceSheetConcept::OperatingLeaseLiabilitiesCurrent.element(),
        BalanceSheetConcept::LongTermDebt.element(),
        BalanceSheetConcept::OperatingLeaseLiabilitiesNonCurrent.element(),
        BalanceSheetConcept::DeferredTaxLiabilities.element(),
        BalanceSheetConcept::EquityAttributableToParent.element(),
        BalanceSheetConcept::NoncontrollingInterest.element(),
        BalanceSheetConcept::AdditionalPaidInCapital.element(),
        BalanceSheetConcept::RetainedEarnings.element(),
        BalanceSheetConcept::TreasuryStock.element(),
        BalanceSheetConcept::AccumulatedOtherComprehensiveIncome.element(),
        BalanceSheetConcept::CashAndDueFromBanks.element(),
        BalanceSheetConcept::InterestBearingDepositsInBanks.element(),
        BalanceSheetConcept::AvailableForSaleSecurities.element(),
        BalanceSheetConcept::HeldToMaturitySecurities.element(),
        BalanceSheetConcept::LoansNet.element(),
        BalanceSheetConcept::Deposits.element(),
        BalanceSheetConcept::Investments.element(),
        BalanceSheetConcept::PremiumsReceivable.element(),
        BalanceSheetConcept::ReinsuranceRecoverables.element(),
        BalanceSheetConcept::DeferredPolicyAcquisitionCosts.element(),
        BalanceSheetConcept::SeparateAccountAssets.element(),
        BalanceSheetConcept::UnpaidClaims.element(),
        BalanceSheetConcept::FuturePolicyBenefits.element(),
        BalanceSheetConcept::UnearnedPremiums.element(),
        BalanceSheetConcept::PolicyholderFunds.element(),
        BalanceSheetConcept::SeparateAccountLiabilities.element(),
    ];

    /// The income statement concepts of [`mappings::OPTIONAL_CONCEPTS`].
    const INCOME_STATEMENT: [CanonicalElementKind; 28] = [
        IncomeStatementConcept::CostOfRevenue.element(),
        IncomeStatementConcept::GrossProfit.element(),
        IncomeStatementConcept::SellingGeneralAdmin.element(),
        IncomeStatementConcept::ResearchDevelopment.element(),
        IncomeStatementConcept::InterestExpense.element(),
        IncomeStatementConcept::OperatingExpenses.element(),
        IncomeStatementConcept::PretaxIncome.element(),
        IncomeStatementConcept::IncomeTaxExpense.element(),
        IncomeStatementConcept::NetIncomeAttributableToParent.element(),
        IncomeStatementConcept::NetIncomeAttributableToNoncontrollingInterest.element(),
        PerShareConcept::EarningsPerShareBasic.element(),
        PerShareConcept::EarningsPerShareDiluted.element(),
        IncomeStatementConcept::OperatingInterestIncome.element(),
        IncomeStatementConcept::OperatingInterestExpense.element(),
        IncomeStatementConcept::NetInterestIncome.element(),
        IncomeStatementConcept::NoninterestIncome.element(),
        IncomeStatementConcept::ProvisionForCreditLosses.element(),
        IncomeStatementConcept::NoninterestExpense.element(),
        IncomeStatementConcept::CompensationExpense.element(),
        IncomeStatementConcept::OccupancyExpense.element(),
        IncomeStatementConcept::PremiumsEarned.element(),
        IncomeStatementConcept::NetInvestmentIncome.element(),
        IncomeStatementConcept::CustomerRevenue.element(),
        IncomeStatementConcept::LeaseIncome.element(),
        IncomeStatementConcept::BenefitsLossesAndExpenses.element(),
        IncomeStatementConcept::PolicyholderBenefitsAndClaims.element(),
        IncomeStatementConcept::PolicyAcquisitionCostAmortization.element(),
        IncomeStatementConcept::InterestCreditedToPolicyholders.element(),
    ];

    /// The cash flow concepts of [`mappings::OPTIONAL_CONCEPTS`].
    const CASH_FLOW: [CanonicalElementKind; 19] = [
        CashFlowConcept::DepreciationAmortization.element(),
        CashFlowConcept::CapitalExpenditures.element(),
        CashFlowConcept::Acquisitions.element(),
        CashFlowConcept::InvestmentPurchases.element(),
        CashFlowConcept::InvestmentProceeds.element(),
        CashFlowConcept::DividendsPaid.element(),
        CashFlowConcept::ShareRepurchases.element(),
        CashFlowConcept::DebtIssued.element(),
        CashFlowConcept::DebtRepaid.element(),
        CashFlowConcept::DebtChange.element(),
        CashFlowConcept::StockIssued.element(),
        CashFlowConcept::ShareBasedCompensation.element(),
        CashFlowConcept::NetChangeInCash.element(),
        CashFlowConcept::ExchangeRateEffect.element(),
        CashFlowConcept::CashAndRestrictedCash.element(),
        CashFlowConcept::LoansOriginatedNet.element(),
        CashFlowConcept::DepositsChange.element(),
        CashFlowConcept::PolicyholderDeposits.element(),
        CashFlowConcept::PolicyholderWithdrawals.element(),
    ];

    /// The project owner approves each entry. A second entry needs the approval first.
    #[test]
    fn should_hold_only_the_investment_income_of_berkshire_hathaway_for_extension_aliases() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![(
            IncomeStatementConcept::NetInvestmentIncome.element(),
            ExtensionAlias {
                entity: EntityId::new("http://www.sec.gov/CIK", "0001067983")
                    .expect("Given a hardcoded CIK, the creation should always succeed"),
                local_name: "InvestmentIncomeInterestDividendAndOther".to_owned(),
                rule: RuleId::from_str("us-gaap/extension/net-investment-income@1")
                    .expect("Given a hardcoded rule ID, the parse should always succeed"),
            },
        )];

        let result: Vec<_> = us_gaap
            .aliases()
            .iter()
            .flat_map(|aliases| {
                aliases
                    .extensions
                    .iter()
                    .map(|alias| (aliases.element, alias.clone()))
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    // The test writes out every cash flow concept with its alias list in one place, so a list that
    // goes missing fails it.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn should_return_cash_flow_concepts_in_priority_order_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            (
                CashFlowConcept::DepreciationAmortization.element(),
                rule("us-gaap/alias/depreciation-amortization@1"),
                vec![concept("us-gaap", "DepreciationDepletionAndAmortization")],
            ),
            (
                CashFlowConcept::CapitalExpenditures.element(),
                rule("us-gaap/alias/capital-expenditures@1"),
                vec![concept("us-gaap", "PaymentsToAcquireProductiveAssets")],
            ),
            (
                CashFlowConcept::Acquisitions.element(),
                rule("us-gaap/alias/acquisitions@1"),
                vec![concept(
                    "us-gaap",
                    "PaymentsToAcquireBusinessesNetOfCashAcquired",
                )],
            ),
            (
                CashFlowConcept::InvestmentPurchases.element(),
                rule("us-gaap/alias/investment-purchases@1"),
                vec![concept("us-gaap", "PaymentsToAcquireInvestments")],
            ),
            (
                CashFlowConcept::InvestmentProceeds.element(),
                rule("us-gaap/alias/investment-proceeds@1"),
                vec![concept(
                    "us-gaap",
                    "ProceedsFromSaleMaturityAndCollectionsOfInvestments",
                )],
            ),
            (
                CashFlowConcept::DividendsPaid.element(),
                rule("us-gaap/alias/dividends-paid@1"),
                vec![concept("us-gaap", "PaymentsOfDividends")],
            ),
            (
                CashFlowConcept::ShareRepurchases.element(),
                rule("us-gaap/alias/share-repurchases@1"),
                vec![concept("us-gaap", "PaymentsForRepurchaseOfEquity")],
            ),
            (
                CashFlowConcept::DebtIssued.element(),
                rule("us-gaap/alias/debt-issued@1"),
                vec![],
            ),
            (
                CashFlowConcept::DebtRepaid.element(),
                rule("us-gaap/alias/debt-repaid@1"),
                vec![],
            ),
            (
                CashFlowConcept::DebtChange.element(),
                rule("us-gaap/alias/debt-change@1"),
                vec![
                    concept("us-gaap", "ProceedsFromRepaymentsOfDebt"),
                    concept("us-gaap", "ProceedsFromRepaymentsOfShortTermDebt"),
                    concept("us-gaap", "ProceedsFromRepaymentsOfCommercialPaper"),
                ],
            ),
            (
                CashFlowConcept::StockIssued.element(),
                rule("us-gaap/alias/stock-issued@1"),
                vec![
                    concept("us-gaap", "ProceedsFromIssuanceOrSaleOfEquity"),
                    concept("us-gaap", "ProceedsFromIssuanceOfCommonStock"),
                ],
            ),
            (
                CashFlowConcept::ShareBasedCompensation.element(),
                rule("us-gaap/alias/share-based-compensation@1"),
                vec![concept("us-gaap", "ShareBasedCompensation")],
            ),
            (
                CashFlowConcept::NetChangeInCash.element(),
                rule("us-gaap/alias/net-change-in-cash@1"),
                vec![
                    concept(
                        "us-gaap",
                        "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseIncludingExchangeRateEffect",
                    ),
                    concept("us-gaap", "CashAndCashEquivalentsPeriodIncreaseDecrease"),
                    concept("us-gaap", "CashPeriodIncreaseDecrease"),
                ],
            ),
            (
                CashFlowConcept::ExchangeRateEffect.element(),
                rule("us-gaap/alias/exchange-rate-effect@1"),
                vec![
                    concept(
                        "us-gaap",
                        "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations",
                    ),
                    concept("us-gaap", "EffectOfExchangeRateOnCashAndCashEquivalents"),
                ],
            ),
            (
                CashFlowConcept::CashAndRestrictedCash.element(),
                rule("us-gaap/alias/cash-and-restricted-cash@1"),
                vec![concept(
                    "us-gaap",
                    "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations",
                )],
            ),
            (
                CashFlowConcept::LoansOriginatedNet.element(),
                rule("us-gaap/alias/loans-originated-net@1"),
                vec![
                    concept("us-gaap", "PaymentsForProceedsFromLoansAndLeases"),
                    concept("us-gaap", "PaymentsForProceedsFromLoansReceivable"),
                ],
            ),
            (
                CashFlowConcept::DepositsChange.element(),
                rule("us-gaap/alias/deposits-change@1"),
                vec![concept("us-gaap", "IncreaseDecreaseInDeposits")],
            ),
            (
                CashFlowConcept::PolicyholderDeposits.element(),
                rule("us-gaap/alias/policyholder-deposits@1"),
                vec![
                    concept("us-gaap", "AdditionsToContractHoldersFunds"),
                    concept("us-gaap", "ProceedsFromAnnuitiesAndInvestmentCertificates"),
                ],
            ),
            (
                CashFlowConcept::PolicyholderWithdrawals.element(),
                rule("us-gaap/alias/policyholder-withdrawals@1"),
                vec![
                    concept("us-gaap", "WithdrawalFromContractHoldersFunds"),
                    concept("us-gaap", "RepaymentsOfAnnuitiesAndInvestmentCertificates"),
                ],
            ),
        ];

        let result: Vec<(CanonicalElementKind, RuleId, Vec<ConceptName>)> = us_gaap
            .aliases()
            .iter()
            .filter(|aliases| CASH_FLOW.contains(&aliases.element))
            .map(|aliases| {
                (
                    aliases.element,
                    aliases.rule.clone(),
                    aliases.concepts.clone(),
                )
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_parts_of_depreciation_amortization_in_priority_order_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = Some(PartAliases {
            rule: rule("us-gaap/part/depreciation-amortization@1"),
            parts: vec![concept("us-gaap", "Depreciation")],
            own_other_parts: vec![],
            other_part_totals: vec![],
            parts_checked_for_segments: vec![],
            parts_only_proven: vec![],
            narrow_parts: vec![],
            parts_proven_on_axis: vec![],
            parts_only_without: vec![],
            detail_axes: vec![],
            other_parts: vec![
                concept("us-gaap", "AdjustmentForAmortization"),
                concept(
                    "us-gaap",
                    "AmortizationAndDepreciationOfDecontaminatingAndDecommissioningAssets",
                ),
                concept("us-gaap", "AmortizationOfAcquisitionCosts"),
                concept("us-gaap", "AmortizationOfAdvanceRoyalty"),
                concept("us-gaap", "AmortizationOfDeferredPropertyTaxes"),
                concept("us-gaap", "AmortizationOfDeferredSalesCommissions"),
                concept("us-gaap", "AmortizationOfIntangibleAssets"),
                concept("us-gaap", "AmortizationOfMortgageServicingRightsMSRs"),
                concept("us-gaap", "AmortizationOfNuclearFuelLease"),
                concept("us-gaap", "AmortizationOfPowerContractsEmissionCredits"),
                concept("us-gaap", "AmortizationOfRateDeferral"),
                concept("us-gaap", "AmortizationOfRegulatoryAsset"),
                concept("us-gaap", "AmortizationOfValueOfBusinessAcquiredVOBA"),
                concept("us-gaap", "CostOfGoodsAndServicesSoldAmortization"),
                concept(
                    "us-gaap",
                    "DeferredPolicyAcquisitionCostAmortizationExpense",
                ),
                concept(
                    "us-gaap",
                    "DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1",
                ),
                concept("us-gaap", "DeferredSalesInducementsAmortizationExpense"),
                concept("us-gaap", "FinanceLeaseRightOfUseAssetAmortization"),
                concept("us-gaap", "OtherAmortizationOfDeferredCharges"),
                concept(
                    "us-gaap",
                    "PresentValueOfFutureInsuranceProfitsAmortizationExpense1",
                ),
                concept("us-gaap", "OtherDepreciationAndAmortization"),
                concept("us-gaap", "Depletion"),
                concept("us-gaap", "CostDepletion"),
                concept("us-gaap", "DepletionOfOilAndGasProperties"),
            ],
        });

        let result = us_gaap
            .aliases()
            .iter()
            .find(|aliases| aliases.element == CashFlowConcept::DepreciationAmortization.element())
            .and_then(|aliases| aliases.parts.clone());

        assert_eq!(result, expected_result);
    }

    // The test writes out the parts of each cash flow concept, so it passes 100 lines.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn should_return_parts_of_cash_flow_concepts_in_priority_order_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            (
                CashFlowConcept::DividendsPaid.element(),
                PartAliases {
                    rule: rule("us-gaap/part/dividends-paid@2"),
                    parts: vec![
                        concept("us-gaap", "PaymentsOfOrdinaryDividends"),
                        concept("us-gaap", "PaymentsOfDividendsCommonStock"),
                    ],
                    own_other_parts: vec![(
                        concept("us-gaap", "PaymentsOfDividendsCommonStock"),
                        vec![
                            concept("us-gaap", "PaymentsOfDividendsMinorityInterest"),
                            concept(
                                "us-gaap",
                                "PaymentsOfDividendsPreferredStockAndPreferenceStock",
                            ),
                        ],
                    )],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![
                        concept("us-gaap", "PaymentsOfOrdinaryDividends"),
                        concept("us-gaap", "PaymentsOfDividendsCommonStock"),
                    ],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![concept("us-gaap", "PaymentsOfCapitalDistribution")],
                },
            ),
            (
                CashFlowConcept::ShareRepurchases.element(),
                PartAliases {
                    rule: rule("us-gaap/part/share-repurchases@3"),
                    parts: vec![
                        concept("us-gaap", "PaymentsForRepurchaseOfCommonStock"),
                        concept("us-gaap", "TreasuryStockValueAcquiredCostMethod"),
                    ],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![concept("us-gaap", "TreasuryStockValueAcquiredCostMethod")],
                    parts_proven_on_axis: vec![(
                        concept("us-gaap", "TreasuryStockValueAcquiredCostMethod"),
                        EQUITY_COMPONENTS_AXIS.to_string(),
                    )],
                    parts_only_without: vec![(
                        concept("us-gaap", "TreasuryStockValueAcquiredCostMethod"),
                        vec![
                            concept("us-gaap", "PaymentsForRepurchaseOfEquity"),
                            concept("us-gaap", "PaymentsForRepurchaseOfCommonStock"),
                            concept(
                                "us-gaap",
                                "PaymentsForRepurchaseOfConvertiblePreferredStock",
                            ),
                            concept("us-gaap", "PaymentsForRepurchaseOfInitialPublicOffering"),
                            concept("us-gaap", "PaymentsForRepurchaseOfOtherEquity"),
                            concept(
                                "us-gaap",
                                "PaymentsForRepurchaseOfPreferredStockAndPreferenceStock",
                            ),
                            concept("us-gaap", "PaymentsForRepurchaseOfPrivatePlacement"),
                            concept("us-gaap", "PaymentsForRepurchaseOfWarrants"),
                            concept("us-gaap", "StockRepurchasedAndRetiredDuringPeriodValue"),
                            concept("us-gaap", "StockRepurchasedDuringPeriodValue"),
                        ],
                    )],
                    detail_axes: vec![
                        DetailAxis {
                            axis: "RelatedPartyTransaction".to_string(),
                            whole_members: vec![],
                        },
                        DetailAxis {
                            axis: "RelatedPartyTransactionsByRelatedParty".to_string(),
                            whole_members: vec!["NonrelatedParty".to_string()],
                        },
                    ],
                    other_parts: vec![
                        concept(
                            "us-gaap",
                            "PaymentsForRepurchaseOfConvertiblePreferredStock",
                        ),
                        concept("us-gaap", "PaymentsForRepurchaseOfInitialPublicOffering"),
                        concept("us-gaap", "PaymentsForRepurchaseOfOtherEquity"),
                        concept(
                            "us-gaap",
                            "PaymentsForRepurchaseOfPreferredStockAndPreferenceStock",
                        ),
                        concept("us-gaap", "PaymentsForRepurchaseOfPrivatePlacement"),
                        concept("us-gaap", "PaymentsForRepurchaseOfWarrants"),
                    ],
                },
            ),
            (
                CashFlowConcept::CashAndRestrictedCash.element(),
                PartAliases {
                    rule: rule("us-gaap/part/cash-and-restricted-cash@1"),
                    parts: vec![concept(
                        "us-gaap",
                        "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                    )],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![concept(
                        "us-gaap",
                        "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsDisposalGroupIncludingDiscontinuedOperations",
                    )],
                },
            ),
        ];

        let result: Vec<(CanonicalElementKind, PartAliases)> = us_gaap
            .aliases()
            .iter()
            .filter(|aliases| {
                CASH_FLOW.contains(&aliases.element)
                    && !CASH_CHANGE.contains(&aliases.element)
                    && aliases.element != CashFlowConcept::DepreciationAmortization.element()
            })
            .filter_map(|aliases| Some((aliases.element, aliases.parts.clone()?)))
            .collect();

        assert_eq!(result, expected_result);
    }

    /// The cash flow concepts of the change in cash.
    const CASH_CHANGE: [CanonicalElementKind; 2] = [
        CashFlowConcept::NetChangeInCash.element(),
        CashFlowConcept::ExchangeRateEffect.element(),
    ];

    #[test]
    fn should_return_parts_of_the_change_in_cash_in_priority_order_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            (
                CashFlowConcept::NetChangeInCash.element(),
                PartAliases {
                    rule: rule("us-gaap/part/net-change-in-cash@1"),
                    parts: vec![concept(
                        "us-gaap",
                        "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseExcludingExchangeRateEffect",
                    )],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![
                        concept(
                            "us-gaap",
                            "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations",
                        ),
                        concept(
                            "us-gaap",
                            "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                        ),
                        concept(
                            "us-gaap",
                            "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsDisposalGroupIncludingDiscontinuedOperations",
                        ),
                    ],
                },
            ),
            (
                CashFlowConcept::ExchangeRateEffect.element(),
                PartAliases {
                    rule: rule("us-gaap/part/exchange-rate-effect@1"),
                    parts: vec![
                        concept(
                            "us-gaap",
                            "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                        ),
                        concept(
                            "us-gaap",
                            "EffectOfExchangeRateOnCashAndCashEquivalentsContinuingOperations",
                        ),
                    ],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![
                        concept(
                            "us-gaap",
                            "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsDisposalGroupIncludingDiscontinuedOperations",
                        ),
                        concept(
                            "us-gaap",
                            "EffectOfExchangeRateOnCashAndCashEquivalentsDiscontinuedOperations",
                        ),
                    ],
                },
            ),
        ];

        let result: Vec<(CanonicalElementKind, PartAliases)> = us_gaap
            .aliases()
            .iter()
            .filter(|aliases| CASH_CHANGE.contains(&aliases.element))
            .filter_map(|aliases| Some((aliases.element, aliases.parts.clone()?)))
            .collect();

        assert_eq!(result, expected_result);
    }

    // The test writes out the expanded other parts, so it passes 100 lines.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn should_return_other_comprehensive_income_concepts_and_parts_in_priority_order_when_created()
    {
        let us_gaap = UsGaap::new();

        let expected_result = Some(&ConceptAliases {
            element: IncomeStatementConcept::OtherComprehensiveIncome.element(),
            rule: rule("us-gaap/alias/other-comprehensive-income@1"),
            concepts: vec![concept("us-gaap", "OtherComprehensiveIncomeLossNetOfTax")],
            parts: Some(PartAliases {
                rule: rule("us-gaap/part/other-comprehensive-income@1"),
                parts: vec![concept(
                    "us-gaap",
                    "OtherComprehensiveIncomeLossNetOfTaxPortionAttributableToParent",
                )],
                own_other_parts: vec![],
                other_part_totals: vec![],
                parts_checked_for_segments: vec![],
                parts_only_proven: vec![],
                narrow_parts: vec![],
                parts_proven_on_axis: vec![],
                parts_only_without: vec![],
                detail_axes: vec![],
                other_parts: vec![
                    concept("us-gaap", "OtherComprehensiveIncomeLossNetOfTax"),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossNetOfTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciEquityMethodInvestmentAfterTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciEquityMethodInvestmentBeforeTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciEquityMethodInvestmentTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciLiabilityForFuturePolicyBenefitGainLossAfterReclassificationAdjustmentAndTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciLiabilityForFuturePolicyBenefitGainLossAfterReclassificationAdjustmentBeforeTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciLiabilityForFuturePolicyBenefitGainLossAfterReclassificationAdjustmentTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciMarketRiskBenefitInstrumentSpecificCreditRiskGainLossAfterAdjustmentsAndTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciMarketRiskBenefitInstrumentSpecificCreditRiskGainLossAfterAdjustmentsBeforeTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciMarketRiskBenefitInstrumentSpecificCreditRiskGainLossAfterAdjustmentsTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeAvailableforsaleSecuritiesAdjustmentBeforeTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeAvailableforsaleSecuritiesAdjustmentNetOfTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeAvailableforsaleSecuritiesTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeDefinedBenefitPlansAdjustmentBeforeTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeDefinedBenefitPlansAdjustmentNetOfTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeDefinedBenefitPlansTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeForeignCurrencyTransactionAndTranslationAdjustmentBeforeTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeForeignCurrencyTransactionAndTranslationAdjustmentNetOfTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeForeignCurrencyTranslationAdjustmentTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossBeforeTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossCashFlowHedgeGainLossAfterReclassificationAndTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossCashFlowHedgeGainLossAfterReclassificationBeforeTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossCashFlowHedgeGainLossAfterReclassificationTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossDerivativeExcludedComponentIncreaseDecreaseAfterAdjustmentsAndTaxNoncontrollingInterest1",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossDerivativeExcludedComponentIncreaseDecreaseAfterAdjustmentsBeforeTaxNoncontrollingInterest1",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossDerivativeExcludedComponentIncreaseDecreaseAfterAdjustmentsTaxNoncontrollingInterest1",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossFinancialLiabilityFairValueOptionAfterReclassificationAdjustmentTaxAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossFinancialLiabilityFairValueOptionAfterTaxAndReclassificationAdjustmentAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossFinancialLiabilityFairValueOptionBeforeTaxAfterReclassificationAdjustmentAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossTaxPortionAttributableToNoncontrollingInterest",
                    ),
                ],
            }),
            line_total: None,
            parts_total: None,
            scopes: Vec::new(),
            extensions: Vec::new(),
        });

        let result = us_gaap.aliases().iter().find(|aliases| {
            aliases.element == IncomeStatementConcept::OtherComprehensiveIncome.element()
        });

        assert_eq!(result, expected_result);
    }

    // The test writes out the expanded other parts, so it passes 100 lines.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn should_return_comprehensive_income_concepts_and_parts_in_priority_order_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = Some(&ConceptAliases {
            element: IncomeStatementConcept::ComprehensiveIncome.element(),
            rule: rule("us-gaap/alias/comprehensive-income@1"),
            concepts: vec![concept(
                "us-gaap",
                "ComprehensiveIncomeNetOfTaxIncludingPortionAttributableToNoncontrollingInterest",
            )],
            parts: Some(PartAliases {
                rule: rule("us-gaap/part/comprehensive-income@1"),
                parts: vec![concept("us-gaap", "ComprehensiveIncomeNetOfTax")],
                own_other_parts: vec![],
                other_part_totals: vec![],
                parts_checked_for_segments: vec![],
                parts_only_proven: vec![],
                narrow_parts: vec![],
                parts_proven_on_axis: vec![],
                parts_only_without: vec![],
                detail_axes: vec![],
                other_parts: vec![
                    concept(
                        "us-gaap",
                        "ComprehensiveIncomeNetOfTaxIncludingPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "ComprehensiveIncomeNetOfTaxAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "NetIncomeLossAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "NetIncomeLossAttributableToNonredeemableNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "NetIncomeLossAttributableToRedeemableNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossJointVenturePartnersNonredeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossJointVenturePartnersRedeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossLimitedPartnershipsNonredeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossLimitedPartnershipsRedeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossOperatingPartnershipsNonredeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossOperatingPartnershipsRedeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossOtherNoncontrollingInterestsNonredeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossOtherNoncontrollingInterestsRedeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossPreferredUnitHoldersNonredeemable",
                    ),
                    concept(
                        "us-gaap",
                        "NoncontrollingInterestInNetIncomeLossPreferredUnitHoldersRedeemable",
                    ),
                    concept(
                        "us-gaap",
                        "OciEquityMethodInvestmentAfterTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciEquityMethodInvestmentBeforeTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciEquityMethodInvestmentTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciLiabilityForFuturePolicyBenefitGainLossAfterReclassificationAdjustmentAndTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciLiabilityForFuturePolicyBenefitGainLossAfterReclassificationAdjustmentBeforeTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciLiabilityForFuturePolicyBenefitGainLossAfterReclassificationAdjustmentTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciMarketRiskBenefitInstrumentSpecificCreditRiskGainLossAfterAdjustmentsAndTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciMarketRiskBenefitInstrumentSpecificCreditRiskGainLossAfterAdjustmentsBeforeTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OciMarketRiskBenefitInstrumentSpecificCreditRiskGainLossAfterAdjustmentsTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeAvailableforsaleSecuritiesAdjustmentBeforeTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeAvailableforsaleSecuritiesAdjustmentNetOfTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeAvailableforsaleSecuritiesTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeDefinedBenefitPlansAdjustmentBeforeTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeDefinedBenefitPlansAdjustmentNetOfTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeDefinedBenefitPlansTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeForeignCurrencyTransactionAndTranslationAdjustmentBeforeTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeForeignCurrencyTransactionAndTranslationAdjustmentNetOfTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeForeignCurrencyTranslationAdjustmentTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossBeforeTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossCashFlowHedgeGainLossAfterReclassificationAndTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossCashFlowHedgeGainLossAfterReclassificationBeforeTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossCashFlowHedgeGainLossAfterReclassificationTaxNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossDerivativeExcludedComponentIncreaseDecreaseAfterAdjustmentsAndTaxNoncontrollingInterest1",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossDerivativeExcludedComponentIncreaseDecreaseAfterAdjustmentsBeforeTaxNoncontrollingInterest1",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossDerivativeExcludedComponentIncreaseDecreaseAfterAdjustmentsTaxNoncontrollingInterest1",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossFinancialLiabilityFairValueOptionAfterReclassificationAdjustmentTaxAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossFinancialLiabilityFairValueOptionAfterTaxAndReclassificationAdjustmentAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossFinancialLiabilityFairValueOptionBeforeTaxAfterReclassificationAdjustmentAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossNetOfTaxPortionAttributableToNoncontrollingInterest",
                    ),
                    concept(
                        "us-gaap",
                        "OtherComprehensiveIncomeLossTaxPortionAttributableToNoncontrollingInterest",
                    ),
                ],
            }),
            line_total: None,
            parts_total: None,
            scopes: Vec::new(),
            extensions: Vec::new(),
        });

        let result = us_gaap.aliases().iter().find(|aliases| {
            aliases.element == IncomeStatementConcept::ComprehensiveIncome.element()
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_revenue_rule_id_when_the_filing_reports_only_revenues_net_of_interest_expense()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000019617-25-000421", date(2025, 5, 1));
        let facts = vec![fact(&filing, "RevenuesNetOfInterestExpense", "45310000000")];

        let expected_result = vec![(
            IncomeStatementConcept::Revenue.element(),
            rule("us-gaap/alias/revenue@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_filed_total_of_a_utility_when_a_lease_line_stops_its_contract_revenue() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        // NextEra Energy, fiscal year 2025.
        let filing = source("0000753308-26-000015", date(2026, 2, 13));
        let facts = vec![
            fact(
                &filing,
                "RegulatedAndUnregulatedOperatingRevenue",
                "27412000000",
            ),
            fact(
                &filing,
                "RevenueFromContractWithCustomerIncludingAssessedTax",
                "25800000000",
            ),
            fact(
                &filing,
                "OperatingLeaseLeaseIncomeLeasePayments",
                "286000000",
            ),
        ];

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(27_412_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Synonym,
        }];

        let result = concept_values(&facts, &registry, IncomeStatementConcept::Revenue.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_revenues_when_the_filing_also_reports_one_line_as_the_total_of_a_utility() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        // Alliant Energy, first quarter of 2026. The small line is its other utility revenue.
        let filing = source("0000352541-26-000033", date(2026, 5, 8));
        let facts = vec![
            fact(&filing, "Revenues", "1184000000"),
            fact(
                &filing,
                "RegulatedAndUnregulatedOperatingRevenue",
                "25000000",
            ),
        ];

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(1_184_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Exact,
        }];

        let result = concept_values(&facts, &registry, IncomeStatementConcept::Revenue.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_debt_due_in_year_two_rule_id_when_the_filing_reports_only_the_rolling_concept()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearTwo",
            "500000000",
        )];

        let expected_result = vec![(
            DebtMaturityConcept::DebtDueInYearTwo.element(),
            rule("us-gaap/alias/debt-due-in-year-two@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_exact_with_debt_due_in_year_two_rule_id_when_the_filing_reports_both_the_fiscal_year_and_the_rolling_concept()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearTwo",
                "500000000",
            ),
            fact(
                &filing,
                "LongTermDebtMaturitiesRepaymentsOfPrincipalInYearTwo",
                "500000000",
            ),
        ];

        let expected_result = vec![(
            DebtMaturityConcept::DebtDueInYearTwo.element(),
            rule("us-gaap/alias/debt-due-in-year-two@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_long_term_debt_when_the_filing_also_reports_the_debt_with_finance_leases() {
        let facts = facts_of(&[
            (
                "LongTermDebtAndCapitalLeaseObligationsIncludingCurrentMaturities",
                "2150000000",
            ),
            ("LongTermDebt", "2100000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/long-term-debt-including-current-maturities@1"),
            BigDecimal::from(2_100_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(
            &facts,
            DebtMaturityConcept::LongTermDebtIncludingCurrentMaturities.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_debt_with_finance_leases_when_the_filing_reports_no_long_term_debt() {
        let facts = facts_of(&[(
            "LongTermDebtAndCapitalLeaseObligationsIncludingCurrentMaturities",
            "435206000000",
        )]);

        let expected_result = vec![(
            rule("us-gaap/alias/long-term-debt-including-current-maturities@1"),
            BigDecimal::from(435_206_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(
            &facts,
            DebtMaturityConcept::LongTermDebtIncludingCurrentMaturities.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_debt_when_the_filing_reports_only_the_principal() {
        let facts = facts_of(&[("DebtInstrumentCarryingAmount", "6950000000")]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(
            &facts,
            DebtMaturityConcept::LongTermDebtIncludingCurrentMaturities.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_long_term_debt_including_current_maturities_when_the_filing_reports_long_term_debt()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "LongTermDebt", "2100000000")];

        let expected_result = vec![(
            DebtMaturityConcept::LongTermDebtIncludingCurrentMaturities.element(),
            rule("us-gaap/alias/long-term-debt-including-current-maturities@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_comprehensive_income_part_rule_id_when_registry_with_us_gaap_resolves_a_part_alone()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "ComprehensiveIncomeNetOfTax", "900000000")];

        let expected_result = vec![(
            IncomeStatementConcept::ComprehensiveIncome.element(),
            rule("us-gaap/part/comprehensive-income@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_other_comprehensive_income_part_rule_id_when_registry_with_us_gaap_resolves_a_part_alone()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "OtherComprehensiveIncomeLossNetOfTaxPortionAttributableToParent",
            "-30000000",
        )];

        let expected_result = vec![(
            IncomeStatementConcept::OtherComprehensiveIncome.element(),
            rule("us-gaap/part/other-comprehensive-income@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_comprehensive_income_when_the_filing_reports_the_parent_part_next_to_the_noncontrolling_net_income()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "ComprehensiveIncomeNetOfTax", "900000000"),
            fact(
                &filing,
                "NetIncomeLossAttributableToNoncontrollingInterest",
                "50000000",
            ),
        ];

        // The noncontrolling net income resolves to its own concept, and no comprehensive income.
        let expected_result = vec![(
            IncomeStatementConcept::NetIncomeAttributableToNoncontrollingInterest.element(),
            rule("us-gaap/alias/net-income-attributable-to-noncontrolling-interest@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_other_comprehensive_income_when_the_filing_reports_the_parent_part_next_to_a_noncontrolling_component()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "OtherComprehensiveIncomeLossNetOfTaxPortionAttributableToParent",
                "-30000000",
            ),
            fact(
                &filing,
                "OtherComprehensiveIncomeForeignCurrencyTransactionAndTranslationAdjustmentNetOfTaxPortionAttributableToNoncontrollingInterest",
                "-2000000",
            ),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_other_comprehensive_income_when_the_filing_reports_the_parent_part_next_to_the_noncontrolling_share()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "OtherComprehensiveIncomeLossNetOfTaxPortionAttributableToParent",
                "-30000000",
            ),
            fact(
                &filing,
                "OtherComprehensiveIncomeLossNetOfTaxPortionAttributableToNoncontrollingInterest",
                "-2000000",
            ),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_comprehensive_income_when_the_filing_reports_the_parent_part_next_to_the_noncontrolling_share()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "ComprehensiveIncomeNetOfTax", "900000000"),
            fact(
                &filing,
                "ComprehensiveIncomeNetOfTaxAttributableToNoncontrollingInterest",
                "100000000",
            ),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_average_shares_concepts_in_priority_order_when_created() {
        let us_gaap = UsGaap::new();
        let averages = [
            AverageSharesConcept::WeightedAverageSharesBasic.element(),
            AverageSharesConcept::WeightedAverageSharesDiluted.element(),
        ];

        let expected_result = vec![
            vec![
                concept("us-gaap", "WeightedAverageNumberOfSharesOutstandingBasic"),
                concept(
                    "us-gaap",
                    "WeightedAverageNumberOfShareOutstandingBasicAndDiluted",
                ),
                concept(
                    "us-gaap",
                    "WeightedAverageLimitedPartnershipUnitsOutstanding",
                ),
                concept(
                    "us-gaap",
                    "WeightedAverageLimitedPartnershipAndGeneralPartnershipUnitsOutstandingBasic",
                ),
                concept(
                    "us-gaap",
                    "WeightedAverageNumberOfLimitedPartnershipAndGeneralPartnershipUnitOutstandingBasicAndDiluted",
                ),
            ],
            vec![
                concept("us-gaap", "WeightedAverageNumberOfDilutedSharesOutstanding"),
                concept(
                    "us-gaap",
                    "WeightedAverageNumberOfShareOutstandingBasicAndDiluted",
                ),
                concept(
                    "us-gaap",
                    "WeightedAverageLimitedPartnershipUnitsOutstandingDiluted",
                ),
                concept(
                    "us-gaap",
                    "WeightedAverageNumberOfLimitedPartnershipAndGeneralPartnershipUnitOutstandingBasicAndDiluted",
                ),
            ],
        ];

        let result: Vec<Vec<ConceptName>> = us_gaap
            .aliases()
            .iter()
            .filter(|aliases| averages.contains(&aliases.element))
            .map(|aliases| aliases.concepts.clone())
            .collect();

        assert_eq!(result, expected_result);
    }

    // The test writes out every income statement concept with its alias list in one place, so a list
    // that changes fails it.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn should_return_income_statement_concepts_in_priority_order_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            (
                IncomeStatementConcept::CostOfRevenue.element(),
                rule("us-gaap/alias/cost-of-revenue@1"),
                vec![concept("us-gaap", "CostOfRevenue")],
            ),
            (
                IncomeStatementConcept::GrossProfit.element(),
                rule("us-gaap/alias/gross-profit@1"),
                vec![concept("us-gaap", "GrossProfit")],
            ),
            (
                IncomeStatementConcept::SellingGeneralAdmin.element(),
                rule("us-gaap/alias/selling-general-admin@1"),
                vec![concept("us-gaap", "SellingGeneralAndAdministrativeExpense")],
            ),
            (
                IncomeStatementConcept::ResearchDevelopment.element(),
                rule("us-gaap/alias/research-development@1"),
                vec![concept("us-gaap", "ResearchAndDevelopmentExpense")],
            ),
            (
                IncomeStatementConcept::InterestExpense.element(),
                rule("us-gaap/alias/interest-expense@1"),
                vec![concept("us-gaap", "InterestExpense")],
            ),
            (
                IncomeStatementConcept::OperatingExpenses.element(),
                rule("us-gaap/alias/operating-expenses@1"),
                vec![concept("us-gaap", "OperatingExpenses")],
            ),
            (
                IncomeStatementConcept::PretaxIncome.element(),
                rule("us-gaap/alias/pretax-income@1"),
                vec![concept(
                    "us-gaap",
                    "IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest",
                )],
            ),
            (
                IncomeStatementConcept::IncomeTaxExpense.element(),
                rule("us-gaap/alias/income-tax-expense@1"),
                vec![concept("us-gaap", "IncomeTaxExpenseBenefit")],
            ),
            (
                IncomeStatementConcept::NetIncomeAttributableToParent.element(),
                rule("us-gaap/alias/net-income-attributable-to-parent@1"),
                vec![concept("us-gaap", "NetIncomeLoss")],
            ),
            (
                IncomeStatementConcept::NetIncomeAttributableToNoncontrollingInterest.element(),
                rule("us-gaap/alias/net-income-attributable-to-noncontrolling-interest@1"),
                vec![concept(
                    "us-gaap",
                    "NetIncomeLossAttributableToNoncontrollingInterest",
                )],
            ),
            (
                PerShareConcept::EarningsPerShareBasic.element(),
                rule("us-gaap/alias/earnings-per-share-basic@1"),
                vec![
                    concept("us-gaap", "EarningsPerShareBasic"),
                    concept("us-gaap", "EarningsPerShareBasicAndDiluted"),
                    concept(
                        "us-gaap",
                        "NetIncomeLossPerOutstandingLimitedPartnershipUnitBasicNetOfTax",
                    ),
                    concept(
                        "us-gaap",
                        "NetIncomeLossPerOutstandingLimitedPartnershipAndGeneralPartnershipUnitBasic",
                    ),
                    concept(
                        "us-gaap",
                        "NetIncomeLossPerOutstandingLimitedPartnershipAndGeneralPartnershipUnitBasicAndDiluted",
                    ),
                ],
            ),
            (
                PerShareConcept::EarningsPerShareDiluted.element(),
                rule("us-gaap/alias/earnings-per-share-diluted@1"),
                vec![
                    concept("us-gaap", "EarningsPerShareDiluted"),
                    concept("us-gaap", "EarningsPerShareBasicAndDiluted"),
                    concept(
                        "us-gaap",
                        "NetIncomeLossNetOfTaxPerOutstandingLimitedPartnershipUnitDiluted",
                    ),
                    concept(
                        "us-gaap",
                        "NetIncomeLossPerOutstandingLimitedPartnershipAndGeneralPartnershipUnitBasicAndDiluted",
                    ),
                ],
            ),
            (
                IncomeStatementConcept::OperatingInterestIncome.element(),
                rule("us-gaap/alias/operating-interest-income@1"),
                vec![
                    concept("us-gaap", "InterestAndDividendIncomeOperating"),
                    concept("us-gaap", "InterestIncomeOperating"),
                ],
            ),
            (
                IncomeStatementConcept::OperatingInterestExpense.element(),
                rule("us-gaap/alias/operating-interest-expense@1"),
                vec![
                    concept("us-gaap", "InterestExpenseOperating"),
                    concept("us-gaap", "InterestExpense"),
                ],
            ),
            (
                IncomeStatementConcept::NetInterestIncome.element(),
                rule("us-gaap/alias/net-interest-income@1"),
                vec![concept("us-gaap", "InterestIncomeExpenseNet")],
            ),
            (
                IncomeStatementConcept::NoninterestIncome.element(),
                rule("us-gaap/alias/noninterest-income@1"),
                vec![concept("us-gaap", "NoninterestIncome")],
            ),
            (
                IncomeStatementConcept::ProvisionForCreditLosses.element(),
                rule("us-gaap/alias/provision-for-credit-losses@1"),
                vec![concept("us-gaap", "ProvisionForLoanLeaseAndOtherLosses")],
            ),
            (
                IncomeStatementConcept::NoninterestExpense.element(),
                rule("us-gaap/alias/noninterest-expense@1"),
                vec![concept("us-gaap", "NoninterestExpense")],
            ),
            (
                IncomeStatementConcept::CompensationExpense.element(),
                rule("us-gaap/alias/compensation-expense@1"),
                vec![concept("us-gaap", "LaborAndRelatedExpense")],
            ),
            (
                IncomeStatementConcept::OccupancyExpense.element(),
                rule("us-gaap/alias/occupancy-expense@1"),
                vec![concept("us-gaap", "OccupancyNet")],
            ),
            (
                IncomeStatementConcept::PremiumsEarned.element(),
                rule("us-gaap/alias/premiums-earned@1"),
                vec![concept("us-gaap", "PremiumsEarnedNet")],
            ),
            (
                IncomeStatementConcept::NetInvestmentIncome.element(),
                rule("us-gaap/alias/net-investment-income@1"),
                vec![
                    concept("us-gaap", "NetInvestmentIncome"),
                    concept("us-gaap", "InvestmentIncomeNet"),
                ],
            ),
            (
                IncomeStatementConcept::CustomerRevenue.element(),
                rule("us-gaap/alias/customer-revenue@1"),
                vec![
                    concept(
                        "us-gaap",
                        "RevenueFromContractWithCustomerExcludingAssessedTax",
                    ),
                    concept(
                        "us-gaap",
                        "RevenueFromContractWithCustomerIncludingAssessedTax",
                    ),
                ],
            ),
            (
                IncomeStatementConcept::LeaseIncome.element(),
                rule("us-gaap/alias/lease-income@1"),
                vec![concept("us-gaap", "LeaseIncome")],
            ),
            (
                IncomeStatementConcept::BenefitsLossesAndExpenses.element(),
                rule("us-gaap/alias/benefits-losses-and-expenses@1"),
                vec![
                    concept("us-gaap", "BenefitsLossesAndExpenses"),
                    concept("us-gaap", "CostsAndExpenses"),
                ],
            ),
            (
                IncomeStatementConcept::PolicyholderBenefitsAndClaims.element(),
                rule("us-gaap/alias/policyholder-benefits-and-claims@1"),
                vec![
                    concept("us-gaap", "PolicyholderBenefitsAndClaimsIncurredNet"),
                    concept(
                        "us-gaap",
                        "LiabilityForUnpaidClaimsAndClaimsAdjustmentExpenseIncurredClaims1",
                    ),
                ],
            ),
            (
                IncomeStatementConcept::PolicyAcquisitionCostAmortization.element(),
                rule("us-gaap/alias/policy-acquisition-cost-amortization@1"),
                vec![
                    concept(
                        "us-gaap",
                        "DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1",
                    ),
                    concept(
                        "us-gaap",
                        "DeferredPolicyAcquisitionCostAmortizationExpense",
                    ),
                ],
            ),
            (
                IncomeStatementConcept::InterestCreditedToPolicyholders.element(),
                rule("us-gaap/alias/interest-credited-to-policyholders@1"),
                vec![concept(
                    "us-gaap",
                    "InterestCreditedToPolicyholdersAccountBalances",
                )],
            ),
        ];

        let result: Vec<(CanonicalElementKind, RuleId, Vec<ConceptName>)> = us_gaap
            .aliases()
            .iter()
            .filter(|aliases| INCOME_STATEMENT.contains(&aliases.element))
            .map(|aliases| {
                (
                    aliases.element,
                    aliases.rule.clone(),
                    aliases.concepts.clone(),
                )
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_parts_of_interest_expense_in_priority_order_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = Some(PartAliases {
            rule: rule("us-gaap/part/interest-expense@2"),
            parts: vec![
                concept("us-gaap", "InterestExpenseNonoperating"),
                concept("us-gaap", "InterestExpenseOperating"),
                concept("us-gaap", "InterestExpenseDebt"),
            ],
            own_other_parts: vec![
                (
                    concept("us-gaap", "InterestExpenseNonoperating"),
                    vec![
                        concept(
                            "us-gaap",
                            "InterestExpenseBeneficialInterestsIssuedByConsolidatedVariableInterestEntities",
                        ),
                        concept("us-gaap", "InterestExpenseTradingLiabilities"),
                        concept("us-gaap", "InterestExpenseTrustPreferredSecurities"),
                        concept("us-gaap", "InterestExpenseDeposits"),
                        concept("us-gaap", "InterestExpenseDemandDepositAccounts"),
                        concept("us-gaap", "InterestExpenseDomesticDeposits"),
                        concept("us-gaap", "InterestExpenseForeignDeposits"),
                        concept("us-gaap", "InterestExpenseMoneyMarketDeposits"),
                        concept(
                            "us-gaap",
                            "InterestExpenseNOWAccountsMoneyMarketAccountsAndSavingsDeposits",
                        ),
                        concept(
                            "us-gaap",
                            "InterestExpenseNegotiableOrderOfWithdrawalNOWDeposits",
                        ),
                        concept("us-gaap", "InterestExpenseOtherDomesticDeposits"),
                        concept("us-gaap", "InterestExpenseSavingsDeposits"),
                        concept("us-gaap", "InterestExpenseTimeDeposits"),
                        concept("us-gaap", "InterestExpenseTimeDeposits100000OrMore"),
                        concept("us-gaap", "InterestExpenseTimeDepositsLessThan100000"),
                    ],
                ),
                (
                    concept("us-gaap", "InterestExpenseDebt"),
                    vec![
                        concept("us-gaap", "DebtRelatedCommitmentFeesAndDebtIssuanceCosts"),
                        concept("us-gaap", "InterestExpenseCustomerDeposits"),
                        concept("us-gaap", "InterestAndDebtExpense"),
                        concept("us-gaap", "InterestExpenseCapitalSecurities"),
                        concept("us-gaap", "InterestExpenseJuniorSubordinatedDebentures"),
                        concept("us-gaap", "InterestExpenseOther"),
                        concept("us-gaap", "InterestExpenseSubordinatedNotesAndDebentures"),
                        concept(
                            "us-gaap",
                            "InterestExpenseBeneficialInterestsIssuedByConsolidatedVariableInterestEntities",
                        ),
                        concept("us-gaap", "InterestExpenseTradingLiabilities"),
                        concept("us-gaap", "InterestExpenseTrustPreferredSecurities"),
                        concept("us-gaap", "InterestExpenseDeposits"),
                        concept("us-gaap", "InterestExpenseDemandDepositAccounts"),
                        concept("us-gaap", "InterestExpenseDomesticDeposits"),
                        concept("us-gaap", "InterestExpenseForeignDeposits"),
                        concept("us-gaap", "InterestExpenseMoneyMarketDeposits"),
                        concept(
                            "us-gaap",
                            "InterestExpenseNOWAccountsMoneyMarketAccountsAndSavingsDeposits",
                        ),
                        concept(
                            "us-gaap",
                            "InterestExpenseNegotiableOrderOfWithdrawalNOWDeposits",
                        ),
                        concept("us-gaap", "InterestExpenseOtherDomesticDeposits"),
                        concept("us-gaap", "InterestExpenseSavingsDeposits"),
                        concept("us-gaap", "InterestExpenseTimeDeposits"),
                        concept("us-gaap", "InterestExpenseTimeDeposits100000OrMore"),
                        concept("us-gaap", "InterestExpenseTimeDepositsLessThan100000"),
                    ],
                ),
            ],
            other_part_totals: vec![],
            parts_checked_for_segments: vec![concept("us-gaap", "InterestExpenseDebt")],
            parts_only_proven: vec![],
            narrow_parts: vec![concept("us-gaap", "InterestExpenseDebt")],
            parts_proven_on_axis: vec![],
            parts_only_without: vec![],
            detail_axes: vec![],
            other_parts: vec![
                concept("us-gaap", "InterestExpenseNonoperating"),
                concept("us-gaap", "InterestExpenseOperating"),
            ],
        });

        let result = us_gaap
            .aliases()
            .iter()
            .find(|aliases| aliases.element == IncomeStatementConcept::InterestExpense.element())
            .and_then(|aliases| aliases.parts.clone());

        assert_eq!(result, expected_result);
    }

    // The test writes out the parts of each income statement concept, so it passes 100 lines.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn should_return_parts_of_income_statement_concepts_in_priority_order_when_created() {
        let outside = vec![
            concept("us-gaap", "IncomeLossFromDiscontinuedOperationsNetOfTax"),
            concept(
                "us-gaap",
                "IncomeLossFromDiscontinuedOperationsNetOfTaxAttributableToReportingEntity",
            ),
            concept(
                "us-gaap",
                "NetIncomeLossFromDiscontinuedOperationsAvailableToCommonShareholdersBasic",
            ),
            concept(
                "us-gaap",
                "NetIncomeLossFromDiscontinuedOperationsAvailableToCommonShareholdersDiluted",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationIncomeLossFromDiscontinuedOperationDuringPhaseOutPeriodNetOfTax",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationGainLossOnDisposalOfDiscontinuedOperationNetOfTax",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationProvisionForLossGainOnDisposalNetOfTax",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationAmountOfAdjustmentToPriorPeriodGainLossOnDisposalNetOfTax",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationIncomeLossFromDiscontinuedOperationBeforeIncomeTax",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationIncomeLossFromDiscontinuedOperationDuringPhaseOutPeriodBeforeIncomeTax",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationProvisionForLossGainOnDisposalBeforeIncomeTax",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationAmountOfAdjustmentToPriorPeriodGainLossOnDisposalBeforeIncomeTax",
            ),
            concept(
                "us-gaap",
                "IncomeLossFromDiscontinuedOperationsNetOfTaxAttributableToNoncontrollingInterest",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationIncomeLossFromDiscontinuedOperationDuringPhaseOutPeriodBeforeIncomeTaxAttributableToParent",
            ),
            concept(
                "us-gaap",
                "GainLossOnDispositionOfRealEstateDiscontinuedOperations",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationAmountOfOtherIncomeLossFromDispositionOfDiscontinuedOperationNetOfTax",
            ),
            concept(
                "us-gaap",
                "DiscontinuedOperationAmountOfOtherIncomeLossFromDispositionOfDiscontinuedOperationsBeforeIncomeTax",
            ),
            concept("us-gaap", "ExtraordinaryItemNetOfTax"),
            concept(
                "us-gaap",
                "ExtraordinaryItemGainOrLossNetOfTaxAttributableToReportingEntity",
            ),
            concept("us-gaap", "ExtraordinaryItemsGross"),
            concept(
                "us-gaap",
                "CumulativeEffectOfChangeInAccountingPrinciplePresentedOnIncomeStatementNetOfTax",
            ),
            concept(
                "us-gaap",
                "CumulativeEffectOfChangeInAccountingPrinciplePresentedOnIncomeStatementNetOfTaxAttributableToReportingEntity",
            ),
            concept(
                "us-gaap",
                "CumulativeEffectOfChangeInAccountingPrinciplePresentedOnIncomeStatementBeforeTax",
            ),
        ];
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            (
                IncomeStatementConcept::CostOfRevenue.element(),
                PartAliases {
                    rule: rule("us-gaap/part/cost-of-revenue@1"),
                    parts: vec![concept("us-gaap", "CostOfGoodsAndServicesSold")],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![
                        concept("us-gaap", "AmortizationOfMortgageServicingRightsMSRs"),
                        concept("us-gaap", "AmortizationOfValueOfBusinessAcquiredVOBA"),
                        concept(
                            "us-gaap",
                            "DeferredPolicyAcquisitionCostAmortizationExpense",
                        ),
                        concept(
                            "us-gaap",
                            "DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1",
                        ),
                        concept("us-gaap", "DeferredSalesInducementsAmortizationExpense"),
                        concept("us-gaap", "FinancingInterestExpense"),
                        concept("us-gaap", "InterestCreditedToPolicyholdersAccountBalances"),
                        concept("us-gaap", "MerchantMarineOperatingDifferentialSubsidy"),
                        concept("us-gaap", "OtherCostOfOperatingRevenue"),
                        concept("us-gaap", "PolicyholderBenefitsAndClaimsIncurredNet"),
                        concept("us-gaap", "PolicyholderDividends"),
                        concept(
                            "us-gaap",
                            "PresentValueOfFutureInsuranceProfitsAmortizationExpense1",
                        ),
                    ],
                },
            ),
            (
                IncomeStatementConcept::SellingGeneralAdmin.element(),
                PartAliases {
                    rule: rule("us-gaap/part/selling-general-admin@1"),
                    parts: vec![concept("us-gaap", "GeneralAndAdministrativeExpense")],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![
                        concept("us-gaap", "MarketingExpense"),
                        concept("us-gaap", "OtherSellingGeneralAndAdministrativeExpense"),
                        concept("us-gaap", "SellingAndMarketingExpense"),
                        concept("us-gaap", "SellingExpense"),
                    ],
                },
            ),
            (
                IncomeStatementConcept::ResearchDevelopment.element(),
                PartAliases {
                    rule: rule("us-gaap/part/research-development@1"),
                    parts: vec![concept(
                        "us-gaap",
                        "ResearchAndDevelopmentExpenseExcludingAcquiredInProcessCost",
                    )],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![
                        concept(
                            "us-gaap",
                            "ResearchAndDevelopmentAssetAcquiredOtherThanThroughBusinessCombinationWrittenOff",
                        ),
                        concept(
                            "us-gaap",
                            "ResearchAndDevelopmentExpenseSoftwareExcludingAcquiredInProcessCost",
                        ),
                    ],
                },
            ),
            (
                IncomeStatementConcept::PretaxIncome.element(),
                PartAliases {
                    rule: rule("us-gaap/part/pretax-income@2"),
                    parts: vec![
                        concept(
                            "us-gaap",
                            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
                        ),
                        concept(
                            "us-gaap",
                            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic",
                        ),
                    ],
                    own_other_parts: vec![
                        (
                            concept(
                                "us-gaap",
                                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
                            ),
                            vec![
                                concept("us-gaap", "IncomeLossFromEquityMethodInvestments"),
                                concept(
                                    "us-gaap",
                                    "IncomeLossFromAffordableHousingProjectsEquityMethodInvestments",
                                ),
                            ],
                        ),
                        (
                            concept(
                                "us-gaap",
                                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic",
                            ),
                            vec![
                                concept(
                                    "us-gaap",
                                    "IncomeLossFromContinuingOperationsBeforeIncomeTaxesForeign",
                                ),
                                concept(
                                    "us-gaap",
                                    "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
                                ),
                            ],
                        ),
                    ],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![],
                },
            ),
            (
                IncomeStatementConcept::NetIncomeAttributableToParent.element(),
                PartAliases {
                    rule: rule("us-gaap/part/net-income-attributable-to-parent@1"),
                    parts: vec![],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![
                        concept("us-gaap", "NetIncomeLossAvailableToCommonStockholdersBasic"),
                        concept("us-gaap", "NetIncomeLossAttributableToParentDiluted"),
                    ],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![],
                },
            ),
            (
                PerShareConcept::EarningsPerShareBasic.element(),
                PartAliases {
                    rule: rule("us-gaap/part/earnings-per-share-basic@1"),
                    parts: vec![
                        concept("us-gaap", "IncomeLossFromContinuingOperationsPerBasicShare"),
                        concept(
                            "us-gaap",
                            "IncomeLossFromContinuingOperationsPerBasicAndDilutedShare",
                        ),
                    ],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![
                        (
                            concept("us-gaap", "IncomeLossFromContinuingOperationsPerBasicShare"),
                            outside.clone(),
                        ),
                        (
                            concept(
                                "us-gaap",
                                "IncomeLossFromContinuingOperationsPerBasicAndDilutedShare",
                            ),
                            outside.clone(),
                        ),
                    ],
                    detail_axes: vec![],
                    other_parts: vec![
                        concept(
                            "us-gaap",
                            "IncomeLossFromDiscontinuedOperationsNetOfTaxPerBasicAndDilutedShare",
                        ),
                        concept(
                            "us-gaap",
                            "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTaxPerBasicAndDilutedShare",
                        ),
                        concept(
                            "us-gaap",
                            "DiscontinuedOperationGainLossOnDisposalOfDiscontinuedOperationNetOfTaxPerBasicAndDilutedShare",
                        ),
                        concept(
                            "us-gaap",
                            "IncomeLossFromExtraordinaryItemsNetOfTaxPerBasicAndDilutedShare",
                        ),
                        concept(
                            "us-gaap",
                            "IncomeLossFromExtraordinaryItemsNetOfTaxPerBasicShare",
                        ),
                        concept(
                            "us-gaap",
                            "CumulativeEffectOfChangeInAccountingPrincipleNetOfTaxPerBasicShare",
                        ),
                        concept(
                            "us-gaap",
                            "IncomeLossFromDiscontinuedOperationsNetOfTaxPerBasicShare",
                        ),
                        concept(
                            "us-gaap",
                            "DiscontinuedOperationGainLossOnDisposalOfDiscontinuedOperationNetOfTaxPerBasicShare",
                        ),
                        concept(
                            "us-gaap",
                            "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTaxPerBasicShare",
                        ),
                    ],
                },
            ),
            (
                PerShareConcept::EarningsPerShareDiluted.element(),
                PartAliases {
                    rule: rule("us-gaap/part/earnings-per-share-diluted@1"),
                    parts: vec![
                        concept(
                            "us-gaap",
                            "IncomeLossFromContinuingOperationsPerDilutedShare",
                        ),
                        concept(
                            "us-gaap",
                            "IncomeLossFromContinuingOperationsPerBasicAndDilutedShare",
                        ),
                    ],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![
                        (
                            concept(
                                "us-gaap",
                                "IncomeLossFromContinuingOperationsPerDilutedShare",
                            ),
                            outside.clone(),
                        ),
                        (
                            concept(
                                "us-gaap",
                                "IncomeLossFromContinuingOperationsPerBasicAndDilutedShare",
                            ),
                            outside,
                        ),
                    ],
                    detail_axes: vec![],
                    other_parts: vec![
                        concept(
                            "us-gaap",
                            "IncomeLossFromDiscontinuedOperationsNetOfTaxPerBasicAndDilutedShare",
                        ),
                        concept(
                            "us-gaap",
                            "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTaxPerBasicAndDilutedShare",
                        ),
                        concept(
                            "us-gaap",
                            "DiscontinuedOperationGainLossOnDisposalOfDiscontinuedOperationNetOfTaxPerBasicAndDilutedShare",
                        ),
                        concept(
                            "us-gaap",
                            "IncomeLossFromExtraordinaryItemsNetOfTaxPerBasicAndDilutedShare",
                        ),
                        concept(
                            "us-gaap",
                            "IncomeLossFromExtraordinaryItemsNetOfTaxPerDilutedShare",
                        ),
                        concept(
                            "us-gaap",
                            "CumulativeEffectOfChangeInAccountingPrincipleNetOfTaxPerDilutedShare",
                        ),
                        concept(
                            "us-gaap",
                            "IncomeLossFromDiscontinuedOperationsNetOfTaxPerDilutedShare",
                        ),
                        concept(
                            "us-gaap",
                            "DiscontinuedOperationGainLossOnDisposalOfDiscontinuedOperationNetOfTaxPerDilutedShare",
                        ),
                        concept(
                            "us-gaap",
                            "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTaxPerDilutedShare",
                        ),
                    ],
                },
            ),
            (
                IncomeStatementConcept::LeaseIncome.element(),
                PartAliases {
                    rule: rule("us-gaap/part/lease-income@1"),
                    parts: vec![concept("us-gaap", "OperatingLeaseLeaseIncome")],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![concept(
                        "us-gaap",
                        "OperatingLeaseLeaseIncome",
                    )],
                    parts_only_proven: vec![],
                    narrow_parts: vec![concept("us-gaap", "OperatingLeaseLeaseIncome")],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![(
                        concept("us-gaap", "OperatingLeaseLeaseIncome"),
                        vec![
                            concept("us-gaap", "NetInvestmentIncome"),
                            concept("us-gaap", "InvestmentIncomeNet"),
                        ],
                    )],
                    detail_axes: vec![],
                    other_parts: vec![
                        concept("us-gaap", "DirectFinancingLeaseLeaseIncome"),
                        concept("us-gaap", "SalesTypeLeaseLeaseIncome"),
                    ],
                },
            ),
        ];

        let result: Vec<(CanonicalElementKind, PartAliases)> = us_gaap
            .aliases()
            .iter()
            .filter(|aliases| {
                INCOME_STATEMENT.contains(&aliases.element)
                    && aliases.element != IncomeStatementConcept::InterestExpense.element()
            })
            .filter_map(|aliases| Some((aliases.element, aliases.parts.clone()?)))
            .collect();

        assert_eq!(result, expected_result);
    }

    // The test writes out every list of the statement in one place, so a list that goes missing
    // fails it.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn should_return_balance_sheet_concepts_in_priority_order_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            (
                BalanceSheetConcept::CurrentAssets.element(),
                rule("us-gaap/alias/current-assets@1"),
                vec![concept("us-gaap", "AssetsCurrent")],
            ),
            (
                BalanceSheetConcept::NonCurrentAssets.element(),
                rule("us-gaap/alias/non-current-assets@1"),
                vec![concept("us-gaap", "AssetsNoncurrent")],
            ),
            (
                BalanceSheetConcept::CashAndEquivalents.element(),
                rule("us-gaap/alias/cash-and-equivalents@1"),
                vec![concept("us-gaap", "CashAndCashEquivalentsAtCarryingValue")],
            ),
            (
                BalanceSheetConcept::ShortTermInvestments.element(),
                rule("us-gaap/alias/short-term-investments@1"),
                vec![concept("us-gaap", "ShortTermInvestments")],
            ),
            (
                BalanceSheetConcept::AccountsReceivable.element(),
                rule("us-gaap/alias/accounts-receivable@1"),
                vec![concept("us-gaap", "AccountsReceivableNetCurrent")],
            ),
            (
                BalanceSheetConcept::Inventory.element(),
                rule("us-gaap/alias/inventory@1"),
                vec![concept("us-gaap", "InventoryNet")],
            ),
            (
                BalanceSheetConcept::PropertyPlantEquipment.element(),
                rule("us-gaap/alias/property-plant-equipment@1"),
                vec![concept("us-gaap", "PropertyPlantAndEquipmentNet")],
            ),
            (
                BalanceSheetConcept::Goodwill.element(),
                rule("us-gaap/alias/goodwill@1"),
                vec![concept("us-gaap", "Goodwill")],
            ),
            (
                BalanceSheetConcept::IntangibleAssets.element(),
                rule("us-gaap/alias/intangible-assets@1"),
                vec![concept("us-gaap", "IntangibleAssetsNetExcludingGoodwill")],
            ),
            (
                BalanceSheetConcept::OperatingLeaseAssets.element(),
                rule("us-gaap/alias/operating-lease-assets@1"),
                vec![concept("us-gaap", "OperatingLeaseRightOfUseAsset")],
            ),
            (
                BalanceSheetConcept::LiabilitiesAndEquity.element(),
                rule("us-gaap/alias/liabilities-and-equity@1"),
                vec![concept("us-gaap", "LiabilitiesAndStockholdersEquity")],
            ),
            (
                BalanceSheetConcept::TemporaryEquity.element(),
                rule("us-gaap/alias/temporary-equity@1"),
                vec![concept(
                    "us-gaap",
                    "TemporaryEquityCarryingAmountIncludingPortionAttributableToNoncontrollingInterests",
                )],
            ),
            (
                BalanceSheetConcept::CurrentLiabilities.element(),
                rule("us-gaap/alias/current-liabilities@1"),
                vec![concept("us-gaap", "LiabilitiesCurrent")],
            ),
            (
                BalanceSheetConcept::NonCurrentLiabilities.element(),
                rule("us-gaap/alias/non-current-liabilities@1"),
                vec![concept("us-gaap", "LiabilitiesNoncurrent")],
            ),
            (
                BalanceSheetConcept::AccountsPayable.element(),
                rule("us-gaap/alias/accounts-payable@1"),
                vec![concept("us-gaap", "AccountsPayableCurrent")],
            ),
            (
                BalanceSheetConcept::ShortTermDebt.element(),
                rule("us-gaap/alias/short-term-debt@1"),
                vec![concept("us-gaap", "DebtCurrent")],
            ),
            (
                BalanceSheetConcept::AccruedLiabilities.element(),
                rule("us-gaap/alias/accrued-liabilities@1"),
                vec![concept("us-gaap", "AccruedLiabilitiesCurrent")],
            ),
            (
                BalanceSheetConcept::DeferredRevenue.element(),
                rule("us-gaap/alias/deferred-revenue@1"),
                vec![concept("us-gaap", "ContractWithCustomerLiabilityCurrent")],
            ),
            (
                BalanceSheetConcept::OperatingLeaseLiabilitiesCurrent.element(),
                rule("us-gaap/alias/operating-lease-liabilities-current@1"),
                vec![concept("us-gaap", "OperatingLeaseLiabilityCurrent")],
            ),
            (
                BalanceSheetConcept::LongTermDebt.element(),
                rule("us-gaap/alias/long-term-debt@1"),
                vec![concept("us-gaap", "LongTermDebtNoncurrent")],
            ),
            (
                BalanceSheetConcept::OperatingLeaseLiabilitiesNonCurrent.element(),
                rule("us-gaap/alias/operating-lease-liabilities-non-current@1"),
                vec![concept("us-gaap", "OperatingLeaseLiabilityNoncurrent")],
            ),
            (
                BalanceSheetConcept::DeferredTaxLiabilities.element(),
                rule("us-gaap/alias/deferred-tax-liabilities@1"),
                vec![concept("us-gaap", "DeferredIncomeTaxLiabilitiesNet")],
            ),
            (
                BalanceSheetConcept::EquityAttributableToParent.element(),
                rule("us-gaap/alias/equity-attributable-to-parent@1"),
                vec![concept("us-gaap", "StockholdersEquity")],
            ),
            (
                BalanceSheetConcept::NoncontrollingInterest.element(),
                rule("us-gaap/alias/noncontrolling-interest@1"),
                vec![concept("us-gaap", "MinorityInterest")],
            ),
            (
                BalanceSheetConcept::AdditionalPaidInCapital.element(),
                rule("us-gaap/alias/additional-paid-in-capital@1"),
                vec![concept("us-gaap", "AdditionalPaidInCapital")],
            ),
            (
                BalanceSheetConcept::RetainedEarnings.element(),
                rule("us-gaap/alias/retained-earnings@1"),
                vec![concept("us-gaap", "RetainedEarningsAccumulatedDeficit")],
            ),
            (
                BalanceSheetConcept::TreasuryStock.element(),
                rule("us-gaap/alias/treasury-stock@1"),
                vec![concept("us-gaap", "TreasuryStockValue")],
            ),
            (
                BalanceSheetConcept::AccumulatedOtherComprehensiveIncome.element(),
                rule("us-gaap/alias/accumulated-other-comprehensive-income@1"),
                vec![concept(
                    "us-gaap",
                    "AccumulatedOtherComprehensiveIncomeLossNetOfTax",
                )],
            ),
            (
                BalanceSheetConcept::CashAndDueFromBanks.element(),
                rule("us-gaap/alias/cash-and-due-from-banks@1"),
                vec![concept("us-gaap", "CashAndDueFromBanks")],
            ),
            (
                BalanceSheetConcept::InterestBearingDepositsInBanks.element(),
                rule("us-gaap/alias/interest-bearing-deposits-in-banks@1"),
                vec![concept("us-gaap", "InterestBearingDepositsInBanks")],
            ),
            (
                BalanceSheetConcept::AvailableForSaleSecurities.element(),
                rule("us-gaap/alias/available-for-sale-securities@1"),
                vec![
                    concept(
                        "us-gaap",
                        "DebtSecuritiesAvailableForSaleExcludingAccruedInterest",
                    ),
                    concept("us-gaap", "AvailableForSaleSecuritiesDebtSecurities"),
                ],
            ),
            (
                BalanceSheetConcept::HeldToMaturitySecurities.element(),
                rule("us-gaap/alias/held-to-maturity-securities@1"),
                vec![
                    concept(
                        "us-gaap",
                        "DebtSecuritiesHeldToMaturityExcludingAccruedInterestAfterAllowanceForCreditLoss",
                    ),
                    concept("us-gaap", "HeldToMaturitySecurities"),
                ],
            ),
            (
                BalanceSheetConcept::LoansNet.element(),
                rule("us-gaap/alias/loans-net@1"),
                vec![
                    concept(
                        "us-gaap",
                        "FinancingReceivableExcludingAccruedInterestAfterAllowanceForCreditLoss",
                    ),
                    concept("us-gaap", "LoansAndLeasesReceivableNetReportedAmount"),
                    concept("us-gaap", "NotesReceivableNet"),
                ],
            ),
            (
                BalanceSheetConcept::Deposits.element(),
                rule("us-gaap/alias/deposits@1"),
                vec![concept("us-gaap", "Deposits")],
            ),
            (
                BalanceSheetConcept::Investments.element(),
                rule("us-gaap/alias/investments@1"),
                vec![concept("us-gaap", "Investments")],
            ),
            (
                BalanceSheetConcept::PremiumsReceivable.element(),
                rule("us-gaap/alias/premiums-receivable@1"),
                vec![
                    concept("us-gaap", "PremiumsReceivableAtCarryingValue"),
                    concept("us-gaap", "PremiumsAndOtherReceivablesNet"),
                ],
            ),
            (
                BalanceSheetConcept::ReinsuranceRecoverables.element(),
                rule("us-gaap/alias/reinsurance-recoverables@1"),
                vec![
                    concept("us-gaap", "ReinsuranceRecoverables"),
                    concept("us-gaap", "ReinsuranceRecoverablesOnPaidAndUnpaidLosses"),
                ],
            ),
            (
                BalanceSheetConcept::DeferredPolicyAcquisitionCosts.element(),
                rule("us-gaap/alias/deferred-policy-acquisition-costs@1"),
                vec![concept("us-gaap", "DeferredPolicyAcquisitionCosts")],
            ),
            (
                BalanceSheetConcept::SeparateAccountAssets.element(),
                rule("us-gaap/alias/separate-account-assets@1"),
                vec![concept("us-gaap", "SeparateAccountAssets")],
            ),
            (
                BalanceSheetConcept::UnpaidClaims.element(),
                rule("us-gaap/alias/unpaid-claims@1"),
                vec![concept(
                    "us-gaap",
                    "LiabilityForClaimsAndClaimsAdjustmentExpense",
                )],
            ),
            (
                BalanceSheetConcept::FuturePolicyBenefits.element(),
                rule("us-gaap/alias/future-policy-benefits@1"),
                vec![concept("us-gaap", "LiabilityForFuturePolicyBenefits")],
            ),
            (
                BalanceSheetConcept::UnearnedPremiums.element(),
                rule("us-gaap/alias/unearned-premiums@1"),
                vec![concept("us-gaap", "UnearnedPremiums")],
            ),
            (
                BalanceSheetConcept::PolicyholderFunds.element(),
                rule("us-gaap/alias/policyholder-funds@1"),
                vec![
                    concept("us-gaap", "PolicyholderContractDeposits"),
                    concept("us-gaap", "PolicyholderFunds"),
                ],
            ),
            (
                BalanceSheetConcept::SeparateAccountLiabilities.element(),
                rule("us-gaap/alias/separate-account-liabilities@1"),
                vec![concept("us-gaap", "SeparateAccountsLiability")],
            ),
        ];

        let result: Vec<(CanonicalElementKind, RuleId, Vec<ConceptName>)> = us_gaap
            .aliases()
            .iter()
            .filter(|aliases| BALANCE_SHEET.contains(&aliases.element))
            .map(|aliases| {
                (
                    aliases.element,
                    aliases.rule.clone(),
                    aliases.concepts.clone(),
                )
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    // The test writes out every list of the statement in one place, so a list that goes missing
    // fails it.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn should_return_parts_of_balance_sheet_concepts_in_priority_order_when_created() {
        let us_gaap = UsGaap::new();

        let expected_result = vec![
            (
                BalanceSheetConcept::CashAndEquivalents.element(),
                PartAliases {
                    rule: rule("us-gaap/part/cash-and-equivalents@2"),
                    parts: vec![
                        concept("us-gaap", "CashAndDueFromBanks"),
                        concept("us-gaap", "Cash"),
                    ],
                    own_other_parts: vec![
                        (
                            concept("us-gaap", "CashAndDueFromBanks"),
                            vec![
                                concept("us-gaap", "CashCashEquivalentsAndFederalFundsSold"),
                                concept("us-gaap", "CashCashEquivalentsAndShortTermInvestments"),
                            ],
                        ),
                        (
                            concept("us-gaap", "Cash"),
                            vec![
                                concept("us-gaap", "CashAndDueFromBanks"),
                                concept("us-gaap", "DueFromBanks"),
                            ],
                        ),
                    ],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![
                        concept("us-gaap", "CashAndDueFromBanks"),
                        concept("us-gaap", "Cash"),
                    ],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![
                        concept("us-gaap", "InterestBearingDepositsInBanks"),
                        concept("us-gaap", "FederalFundsSold"),
                        concept("us-gaap", "CashEquivalentsAtCarryingValue"),
                        concept("us-gaap", "AssetBackedSecuritiesAtCarryingValue"),
                        concept("us-gaap", "CertificatesOfDepositAtCarryingValue"),
                        concept("us-gaap", "CommercialPaperAtCarryingValue"),
                        concept("us-gaap", "CreditAndDebitCardReceivablesAtCarryingValue"),
                        concept("us-gaap", "MoneyMarketFundsAtCarryingValue"),
                        concept("us-gaap", "MunicipalDebtSecuritiesAtCarryingValue"),
                        concept("us-gaap", "OtherCashEquivalentsAtCarryingValue"),
                        concept("us-gaap", "TimeDepositsAtCarryingValue"),
                        concept("us-gaap", "USGovernmentAgenciesSecuritiesAtCarryingValue"),
                        concept("us-gaap", "USGovernmentSecuritiesAtCarryingValue"),
                    ],
                },
            ),
            (
                BalanceSheetConcept::ShortTermInvestments.element(),
                PartAliases {
                    rule: rule("us-gaap/part/short-term-investments@1"),
                    parts: vec![concept("us-gaap", "MarketableSecuritiesCurrent")],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![
                        concept("us-gaap", "EquitySecuritiesFvNi"),
                        concept("us-gaap", "OtherShortTermInvestments"),
                        concept("us-gaap", "DebtSecuritiesCurrent"),
                        concept("us-gaap", "AvailableForSaleSecuritiesDebtSecuritiesCurrent"),
                        concept(
                            "us-gaap",
                            "DebtSecuritiesHeldToMaturityAllowanceForCreditLossCurrent",
                        ),
                        concept(
                            "us-gaap",
                            "DebtSecuritiesHeldToMaturityAmortizedCostAfterAllowanceForCreditLossCurrent",
                        ),
                        concept("us-gaap", "HeldToMaturitySecuritiesCurrent"),
                        concept("us-gaap", "TradingSecuritiesDebt"),
                    ],
                },
            ),
            (
                BalanceSheetConcept::IntangibleAssets.element(),
                PartAliases {
                    rule: rule("us-gaap/part/intangible-assets@1"),
                    parts: vec![concept("us-gaap", "FiniteLivedIntangibleAssetsNet")],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![
                        concept(
                            "us-gaap",
                            "IndefiniteLivedIntangibleAssetsExcludingGoodwill",
                        ),
                        concept("us-gaap", "IndefiniteLivedContractualRights"),
                        concept("us-gaap", "IndefiniteLivedFranchiseRights"),
                        concept("us-gaap", "IndefiniteLivedLicenseAgreements"),
                        concept("us-gaap", "IndefiniteLivedTradeNames"),
                        concept("us-gaap", "IndefiniteLivedTrademarks"),
                        concept("us-gaap", "OtherIndefiniteLivedIntangibleAssets"),
                    ],
                },
            ),
            (
                BalanceSheetConcept::TemporaryEquity.element(),
                PartAliases {
                    rule: rule("us-gaap/part/temporary-equity@1"),
                    parts: vec![
                        concept(
                            "us-gaap",
                            "TemporaryEquityCarryingAmountAttributableToParent",
                        ),
                        concept(
                            "us-gaap",
                            "RedeemableNoncontrollingInterestEquityCarryingAmount",
                        ),
                        concept(
                            "us-gaap",
                            "RedeemableNoncontrollingInterestEquityCommonCarryingAmount",
                        ),
                        concept(
                            "us-gaap",
                            "RedeemableNoncontrollingInterestEquityOtherCarryingAmount",
                        ),
                        concept(
                            "us-gaap",
                            "RedeemableNoncontrollingInterestEquityPreferredCarryingAmount",
                        ),
                        concept(
                            "us-gaap",
                            "RedeemableNoncontrollingInterestEquityOtherFairValue",
                        ),
                    ],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![
                        concept(
                            "us-gaap",
                            "TemporaryEquityCarryingAmountAttributableToParent",
                        ),
                        concept(
                            "us-gaap",
                            "RedeemableNoncontrollingInterestEquityCarryingAmount",
                        ),
                    ],
                },
            ),
            (
                BalanceSheetConcept::ShortTermDebt.element(),
                PartAliases {
                    rule: rule("us-gaap/part/short-term-debt@1"),
                    parts: vec![
                        concept("us-gaap", "LongTermDebtAndCapitalLeaseObligationsCurrent"),
                        concept("us-gaap", "ShortTermBorrowings"),
                    ],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![
                        concept("us-gaap", "LongTermDebtAndCapitalLeaseObligationsCurrent"),
                        concept("us-gaap", "ShortTermBorrowings"),
                    ],
                },
            ),
            (
                BalanceSheetConcept::EquityAttributableToParent.element(),
                PartAliases {
                    rule: rule("us-gaap/part/equity-attributable-to-parent@1"),
                    parts: vec![],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![],
                },
            ),
            (
                BalanceSheetConcept::AdditionalPaidInCapital.element(),
                PartAliases {
                    rule: rule("us-gaap/part/additional-paid-in-capital@1"),
                    parts: vec![concept("us-gaap", "AdditionalPaidInCapitalCommonStock")],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![concept("us-gaap", "AdditionalPaidInCapitalPreferredStock")],
                },
            ),
            (
                BalanceSheetConcept::TreasuryStock.element(),
                PartAliases {
                    rule: rule("us-gaap/part/treasury-stock@1"),
                    parts: vec![concept("us-gaap", "TreasuryStockCommonValue")],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![concept("us-gaap", "TreasuryStockPreferredValue")],
                },
            ),
            (
                BalanceSheetConcept::Deposits.element(),
                PartAliases {
                    rule: rule("us-gaap/part/deposits@1"),
                    parts: vec![concept("us-gaap", "DepositsDomestic")],
                    own_other_parts: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_parts: vec![
                        concept("us-gaap", "DepositsForeign"),
                        concept("us-gaap", "InterestBearingDepositLiabilitiesForeign"),
                        concept("us-gaap", "InterestBearingForeignDepositBrokered"),
                        concept(
                            "us-gaap",
                            "InterestBearingForeignDepositCertificatesOfDeposits",
                        ),
                        concept("us-gaap", "InterestBearingForeignDepositChecking"),
                        concept("us-gaap", "InterestBearingForeignDepositDemand"),
                        concept("us-gaap", "InterestBearingForeignDepositMoneyMarket"),
                        concept(
                            "us-gaap",
                            "InterestBearingForeignDepositNegotiableOrderOfWithdrawalNOW",
                        ),
                        concept("us-gaap", "InterestBearingForeignDepositOtherTimeDeposits"),
                        concept("us-gaap", "InterestBearingForeignDepositRetail"),
                        concept("us-gaap", "InterestBearingForeignDepositSavings"),
                        concept("us-gaap", "InterestBearingForeignDepositTimeDeposits"),
                        concept("us-gaap", "NoninterestBearingDepositLiabilitiesForeign"),
                    ],
                },
            ),
            (
                BalanceSheetConcept::FuturePolicyBenefits.element(),
                PartAliases {
                    rule: rule("us-gaap/part/future-policy-benefits@1"),
                    parts: vec![concept(
                        "us-gaap",
                        "LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense",
                    )],
                    own_other_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                    other_part_totals: vec![],
                    parts_checked_for_segments: vec![concept(
                        "us-gaap",
                        "LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense",
                    )],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    other_parts: vec![concept(
                        "us-gaap",
                        "LiabilityForClaimsAndClaimsAdjustmentExpense",
                    )],
                },
            ),
        ];

        let result: Vec<(CanonicalElementKind, PartAliases)> = us_gaap
            .aliases()
            .iter()
            .filter(|aliases| BALANCE_SHEET.contains(&aliases.element))
            .filter_map(|aliases| Some((aliases.element, aliases.parts.clone()?)))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_revenue_rule_id_when_registry_with_us_gaap_resolves_revenues() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "Revenues", "391035000000")];

        let expected_result = vec![(
            IncomeStatementConcept::Revenue.element(),
            rule("us-gaap/alias/revenue@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_operating_lease_assets_when_the_filing_reports_its_alias() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "OperatingLeaseRightOfUseAsset", "120000000")];

        let expected_result = vec![(
            BalanceSheetConcept::OperatingLeaseAssets.element(),
            rule("us-gaap/alias/operating-lease-assets@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_accrued_liabilities_when_the_filing_reports_its_alias() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "AccruedLiabilitiesCurrent", "120000000")];

        let expected_result = vec![(
            BalanceSheetConcept::AccruedLiabilities.element(),
            rule("us-gaap/alias/accrued-liabilities@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_deferred_revenue_when_the_filing_reports_its_alias() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "ContractWithCustomerLiabilityCurrent",
            "120000000",
        )];

        let expected_result = vec![(
            BalanceSheetConcept::DeferredRevenue.element(),
            rule("us-gaap/alias/deferred-revenue@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_operating_lease_liabilities_current_when_the_filing_reports_its_alias() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "OperatingLeaseLiabilityCurrent", "120000000")];

        let expected_result = vec![(
            BalanceSheetConcept::OperatingLeaseLiabilitiesCurrent.element(),
            rule("us-gaap/alias/operating-lease-liabilities-current@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_operating_lease_liabilities_non_current_when_the_filing_reports_its_alias() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "OperatingLeaseLiabilityNoncurrent",
            "120000000",
        )];

        let expected_result = vec![(
            BalanceSheetConcept::OperatingLeaseLiabilitiesNonCurrent.element(),
            rule("us-gaap/alias/operating-lease-liabilities-non-current@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_deferred_tax_liabilities_when_the_filing_reports_its_alias() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "DeferredIncomeTaxLiabilitiesNet",
            "120000000",
        )];

        let expected_result = vec![(
            BalanceSheetConcept::DeferredTaxLiabilities.element(),
            rule("us-gaap/alias/deferred-tax-liabilities@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_operating_expenses_rule_id_when_registry_with_us_gaap_resolves_operating_expenses()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "OperatingExpenses", "120000000")];

        let expected_result = vec![(
            IncomeStatementConcept::OperatingExpenses.element(),
            rule("us-gaap/alias/operating-expenses@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_pretax_income_rule_id_when_registry_with_us_gaap_resolves_its_first_concept() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest",
            "123000000",
        )];

        let expected_result = vec![(
            IncomeStatementConcept::PretaxIncome.element(),
            rule("us-gaap/alias/pretax-income@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_pretax_income_part_rule_id_when_registry_with_us_gaap_resolves_a_part_alone()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
            "123000000",
        )];

        let expected_result = vec![(
            IncomeStatementConcept::PretaxIncome.element(),
            rule("us-gaap/part/pretax-income@2"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_income_tax_expense_rule_id_when_registry_with_us_gaap_resolves_income_tax_expense_benefit()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "IncomeTaxExpenseBenefit", "29000000")];

        let expected_result = vec![(
            IncomeStatementConcept::IncomeTaxExpense.element(),
            rule("us-gaap/alias/income-tax-expense@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_net_income_attributable_to_noncontrolling_interest_rule_id_when_registry_with_us_gaap_resolves_its_first_concept()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "NetIncomeLossAttributableToNoncontrollingInterest",
            "5000000",
        )];

        let expected_result = vec![(
            IncomeStatementConcept::NetIncomeAttributableToNoncontrollingInterest.element(),
            rule("us-gaap/alias/net-income-attributable-to-noncontrolling-interest@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_net_change_in_cash_rule_id_when_registry_with_us_gaap_resolves_the_change_including_exchange_rate_effect()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseIncludingExchangeRateEffect",
            "-7000000",
        )];

        let expected_result = vec![(
            CashFlowConcept::NetChangeInCash.element(),
            rule("us-gaap/alias/net-change-in-cash@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_net_change_in_cash_part_rule_id_when_registry_with_us_gaap_resolves_a_part_alone()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseExcludingExchangeRateEffect",
            "-7000000",
        )];

        let expected_result = vec![(
            CashFlowConcept::NetChangeInCash.element(),
            rule("us-gaap/part/net-change-in-cash@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_exchange_rate_effect_rule_id_when_registry_with_us_gaap_resolves_the_effect_including_disposal_groups()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations",
            "-2000000",
        )];

        let expected_result = vec![(
            CashFlowConcept::ExchangeRateEffect.element(),
            rule("us-gaap/alias/exchange-rate-effect@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_exchange_rate_effect_part_rule_id_when_registry_with_us_gaap_resolves_a_part_alone()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
            "-2000000",
        )];

        let expected_result = vec![(
            CashFlowConcept::ExchangeRateEffect.element(),
            rule("us-gaap/part/exchange-rate-effect@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_cash_and_restricted_cash_rule_id_when_registry_with_us_gaap_resolves_the_cash_including_disposal_groups()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations",
            "388000000",
        )];

        let expected_result = vec![(
            CashFlowConcept::CashAndRestrictedCash.element(),
            rule("us-gaap/alias/cash-and-restricted-cash@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_cash_and_restricted_cash_part_rule_id_when_registry_with_us_gaap_resolves_a_part_alone()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
            "388000000",
        )];

        let expected_result = vec![(
            CashFlowConcept::CashAndRestrictedCash.element(),
            rule("us-gaap/part/cash-and-restricted-cash@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_and_restricted_cash_when_the_filing_reports_the_part_next_to_the_cash_of_disposal_groups()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                "388000000",
            ),
            fact(
                &filing,
                "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsDisposalGroupIncludingDiscontinuedOperations",
                "12000000",
            ),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_parts_of_the_cash_flow_totals_in_priority_order_when_created() {
        let us_gaap = UsGaap::new();
        let totals = [
            CashFlowConcept::OperatingCashFlow.element(),
            CashFlowConcept::InvestingCashFlow.element(),
            CashFlowConcept::FinancingCashFlow.element(),
        ];

        let expected_result = vec![
            (
                CashFlowConcept::OperatingCashFlow.element(),
                PartAliases {
                    rule: rule("us-gaap/part/operating-cash-flow@1"),
                    parts: vec![concept(
                        "us-gaap",
                        "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
                    )],
                    other_parts: vec![concept(
                        "us-gaap",
                        "CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations",
                    )],
                    own_other_parts: vec![],
                    other_part_totals: vec![concept(
                        "us-gaap",
                        "NetCashProvidedByUsedInDiscontinuedOperations",
                    )],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                },
            ),
            (
                CashFlowConcept::InvestingCashFlow.element(),
                PartAliases {
                    rule: rule("us-gaap/part/investing-cash-flow@1"),
                    parts: vec![concept(
                        "us-gaap",
                        "NetCashProvidedByUsedInInvestingActivitiesContinuingOperations",
                    )],
                    other_parts: vec![concept(
                        "us-gaap",
                        "CashProvidedByUsedInInvestingActivitiesDiscontinuedOperations",
                    )],
                    own_other_parts: vec![],
                    other_part_totals: vec![concept(
                        "us-gaap",
                        "NetCashProvidedByUsedInDiscontinuedOperations",
                    )],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                },
            ),
            (
                CashFlowConcept::FinancingCashFlow.element(),
                PartAliases {
                    rule: rule("us-gaap/part/financing-cash-flow@1"),
                    parts: vec![concept(
                        "us-gaap",
                        "NetCashProvidedByUsedInFinancingActivitiesContinuingOperations",
                    )],
                    other_parts: vec![concept(
                        "us-gaap",
                        "CashProvidedByUsedInFinancingActivitiesDiscontinuedOperations",
                    )],
                    own_other_parts: vec![],
                    other_part_totals: vec![concept(
                        "us-gaap",
                        "NetCashProvidedByUsedInDiscontinuedOperations",
                    )],
                    parts_checked_for_segments: vec![],
                    parts_only_proven: vec![],
                    narrow_parts: vec![],
                    parts_proven_on_axis: vec![],
                    parts_only_without: vec![],
                    detail_axes: vec![],
                },
            ),
        ];

        let result: Vec<(CanonicalElementKind, PartAliases)> = us_gaap
            .aliases()
            .iter()
            .filter(|aliases| totals.contains(&aliases.element))
            .filter_map(|aliases| Some((aliases.element, aliases.parts.clone()?)))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_operating_cash_flow_part_rule_id_when_the_filing_reports_no_discontinued_operations_flow()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
            "118000000",
        )];

        let expected_result = vec![(
            CashFlowConcept::OperatingCashFlow.element(),
            rule("us-gaap/part/operating-cash-flow@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_investing_cash_flow_part_rule_id_when_the_filing_reports_no_discontinued_operations_flow()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "NetCashProvidedByUsedInInvestingActivitiesContinuingOperations",
            "-46000000",
        )];

        let expected_result = vec![(
            CashFlowConcept::InvestingCashFlow.element(),
            rule("us-gaap/part/investing-cash-flow@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_financing_cash_flow_part_rule_id_when_the_filing_reports_no_discontinued_operations_flow()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "NetCashProvidedByUsedInFinancingActivitiesContinuingOperations",
            "-61000000",
        )];

        let expected_result = vec![(
            CashFlowConcept::FinancingCashFlow.element(),
            rule("us-gaap/part/financing-cash-flow@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_operating_cash_flow_part_when_the_discontinued_operations_flow_is_zero() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
                "118000000",
            ),
            fact(
                &filing,
                "CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations",
                "0",
            ),
        ];

        let expected_result = vec![(
            CashFlowConcept::OperatingCashFlow.element(),
            rule("us-gaap/part/operating-cash-flow@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_operating_cash_flow_when_the_discontinued_operations_flow_is_not_zero() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
                "118000000",
            ),
            fact(
                &filing,
                "CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations",
                "14000000",
            ),
        ];

        let expected_result = vec![];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_investing_cash_flow_when_the_discontinued_operations_flow_is_not_zero() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "NetCashProvidedByUsedInInvestingActivitiesContinuingOperations",
                "-46000000",
            ),
            fact(
                &filing,
                "CashProvidedByUsedInInvestingActivitiesDiscontinuedOperations",
                "-1000000",
            ),
        ];

        let expected_result = vec![];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_financing_cash_flow_when_the_discontinued_operations_flow_is_not_zero() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "NetCashProvidedByUsedInFinancingActivitiesContinuingOperations",
                "-61000000",
            ),
            fact(
                &filing,
                "CashProvidedByUsedInFinancingActivitiesDiscontinuedOperations",
                "2000000",
            ),
        ];

        let expected_result = vec![];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_operating_cash_flow_when_the_filing_reports_discontinued_operations_only_as_one_line()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
                "118000000",
            ),
            fact(
                &filing,
                "NetCashProvidedByUsedInDiscontinuedOperations",
                "13000000",
            ),
        ];

        let expected_result = vec![];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_financing_cash_flow_part_when_the_filing_reports_the_one_line_total_next_to_a_financing_flow_of_zero()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "NetCashProvidedByUsedInFinancingActivitiesContinuingOperations",
                "115400000",
            ),
            fact(
                &filing,
                "NetCashProvidedByUsedInDiscontinuedOperations",
                "13100000",
            ),
            fact(
                &filing,
                "CashProvidedByUsedInFinancingActivitiesDiscontinuedOperations",
                "0",
            ),
        ];

        let expected_result = vec![(
            CashFlowConcept::FinancingCashFlow.element(),
            rule("us-gaap/part/financing-cash-flow@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_net_income_attributable_to_parent_and_the_net_income_part_when_registry_with_us_gaap_resolves_net_income_loss()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "NetIncomeLoss", "94000000")];

        let expected_result = vec![
            (
                IncomeStatementConcept::NetIncome.element(),
                rule("us-gaap/part/net-income@1"),
                Some(Confidence::Synonym),
            ),
            (
                IncomeStatementConcept::NetIncomeAttributableToParent.element(),
                rule("us-gaap/alias/net-income-attributable-to-parent@1"),
                Some(Confidence::Exact),
            ),
        ];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_net_change_in_cash_when_the_filing_reports_the_change_excluding_exchange_rate_effect_next_to_the_effect()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseExcludingExchangeRateEffect",
                "-7000000",
            ),
            fact(
                &filing,
                "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                "-2000000",
            ),
        ];

        // The effect resolves to its own concept by its part rule, and no net change in cash.
        let expected_result = vec![(
            CashFlowConcept::ExchangeRateEffect.element(),
            rule("us-gaap/part/exchange-rate-effect@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_filing_reports_the_part_next_to_affordable_housing_income()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
                "100000000",
            ),
            fact(
                &filing,
                "IncomeLossFromAffordableHousingProjectsEquityMethodInvestments",
                "8000000",
            ),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_exchange_rate_effect_when_the_filing_reports_the_part_next_to_the_disposal_group_effect()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                "-2000000",
            ),
            fact(
                &filing,
                "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsDisposalGroupIncludingDiscontinuedOperations",
                "-100000",
            ),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_revenue_part_rule_id_when_registry_with_us_gaap_resolves_a_part_alone()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "391035000000",
        )];

        let expected_result = vec![
            (
                IncomeStatementConcept::Revenue.element(),
                rule("us-gaap/part/revenue@2"),
                Some(Confidence::Synonym),
            ),
            (
                IncomeStatementConcept::CustomerRevenue.element(),
                rule("us-gaap/alias/customer-revenue@1"),
                Some(Confidence::Exact),
            ),
        ];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_revenue_part_rule_id_when_the_filing_reports_only_sales_revenue_of_goods()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000000001-14-000001", date(2014, 2, 27));
        let facts = vec![fact(&filing, "SalesRevenueGoodsNet", "46854000000")];

        let expected_result = vec![(
            IncomeStatementConcept::Revenue.element(),
            rule("us-gaap/part/revenue@2"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_revenue_part_rule_id_when_the_filing_reports_only_sales_revenue_of_services()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000000001-14-000001", date(2014, 2, 27));
        let facts = vec![fact(&filing, "SalesRevenueServicesNet", "1250000000")];

        let expected_result = vec![(
            IncomeStatementConcept::Revenue.element(),
            rule("us-gaap/part/revenue@2"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_revenue_when_the_filing_reports_sales_revenue_of_goods_and_services_without_a_total()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000000001-14-000001", date(2014, 2, 27));
        let facts = vec![
            fact(&filing, "SalesRevenueGoodsNet", "830000000"),
            fact(&filing, "SalesRevenueServicesNet", "1250000000"),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_contract_revenue_as_revenue_when_the_filing_reports_contract_revenue_next_to_sales_revenue_of_goods()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000000001-19-000001", date(2019, 2, 21));
        let facts = vec![
            fact(
                &filing,
                "RevenueFromContractWithCustomerExcludingAssessedTax",
                "100000000",
            ),
            fact(&filing, "SalesRevenueGoodsNet", "60000000"),
        ];

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(100_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Synonym,
        }];

        let result = concept_values(&facts, &registry, IncomeStatementConcept::Revenue.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_revenue_when_a_lessor_reports_contract_revenue_next_to_lease_income() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "RevenueFromContractWithCustomerExcludingAssessedTax",
                "40000000",
            ),
            fact(&filing, "OperatingLeaseLeaseIncome", "960000000"),
        ];

        let expected_result = vec![
            (
                IncomeStatementConcept::CustomerRevenue.element(),
                rule("us-gaap/alias/customer-revenue@1"),
                Some(Confidence::Exact),
            ),
            (
                IncomeStatementConcept::LeaseIncome.element(),
                rule("us-gaap/narrow-part/lease-income@1"),
                Some(Confidence::Synonym),
            ),
        ];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_short_term_investments_when_a_concept_below_an_other_part_is_reported() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "MarketableSecuritiesCurrent", "300000000"),
            fact(
                &filing,
                "AvailableForSaleSecuritiesDebtSecuritiesCurrent",
                "700000000",
            ),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_members_of_equity_but_no_equity_when_the_filing_reports_stockholders_equity_next_to_minority_interest()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "StockholdersEquity", "56950000000"),
            fact(&filing, "MinorityInterest", "1000000000"),
        ];

        let expected_result = vec![
            (
                BalanceSheetConcept::EquityAttributableToParent.element(),
                rule("us-gaap/alias/equity-attributable-to-parent@1"),
                Some(Confidence::Exact),
            ),
            (
                BalanceSheetConcept::NoncontrollingInterest.element(),
                rule("us-gaap/alias/noncontrolling-interest@1"),
                Some(Confidence::Exact),
            ),
        ];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_liabilities_and_equity_rule_id_when_registry_with_us_gaap_resolves_liabilities_and_stockholders_equity()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "LiabilitiesAndStockholdersEquity",
            "7216000000",
        )];

        let expected_result = vec![(
            BalanceSheetConcept::LiabilitiesAndEquity.element(),
            rule("us-gaap/alias/liabilities-and-equity@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_temporary_equity_rule_id_when_registry_with_us_gaap_resolves_temporary_equity_carrying_amount_including_portion_attributable_to_noncontrolling_interests()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "TemporaryEquityCarryingAmountIncludingPortionAttributableToNoncontrollingInterests",
            "311000000",
        )];

        let expected_result = vec![(
            BalanceSheetConcept::TemporaryEquity.element(),
            rule("us-gaap/alias/temporary-equity@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_accounts_payable_rule_id_when_registry_with_us_gaap_resolves_accounts_payable_current()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "AccountsPayableCurrent", "210000000")];

        let expected_result = vec![(
            BalanceSheetConcept::AccountsPayable.element(),
            rule("us-gaap/alias/accounts-payable@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_short_term_debt_rule_id_when_registry_with_us_gaap_resolves_debt_current() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "DebtCurrent", "45000000")];

        let expected_result = vec![(
            BalanceSheetConcept::ShortTermDebt.element(),
            rule("us-gaap/alias/short-term-debt@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_equity_by_the_part_rule_and_equity_attributable_to_parent_by_the_alias_when_registry_with_us_gaap_resolves_stockholders_equity()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "StockholdersEquity", "56950000000")];

        let expected_result = vec![
            (
                BalanceSheetConcept::Equity.element(),
                rule("us-gaap/part/equity@1"),
                Some(Confidence::Synonym),
            ),
            (
                BalanceSheetConcept::EquityAttributableToParent.element(),
                rule("us-gaap/alias/equity-attributable-to-parent@1"),
                Some(Confidence::Exact),
            ),
        ];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_noncontrolling_interest_rule_id_when_registry_with_us_gaap_resolves_minority_interest()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "MinorityInterest", "1000000000")];

        let expected_result = vec![(
            BalanceSheetConcept::NoncontrollingInterest.element(),
            rule("us-gaap/alias/noncontrolling-interest@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_additional_paid_in_capital_rule_id_when_registry_with_us_gaap_resolves_additional_paid_in_capital()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "AdditionalPaidInCapital", "19000000")];

        let expected_result = vec![(
            BalanceSheetConcept::AdditionalPaidInCapital.element(),
            rule("us-gaap/alias/additional-paid-in-capital@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_treasury_stock_rule_id_when_registry_with_us_gaap_resolves_treasury_stock_value()
    {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "TreasuryStockValue", "854000000")];

        let expected_result = vec![(
            BalanceSheetConcept::TreasuryStock.element(),
            rule("us-gaap/alias/treasury-stock@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_accumulated_other_comprehensive_income_rule_id_when_registry_with_us_gaap_resolves_accumulated_other_comprehensive_income_loss_net_of_tax()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "AccumulatedOtherComprehensiveIncomeLossNetOfTax",
            "6000000",
        )];

        let expected_result = vec![(
            BalanceSheetConcept::AccumulatedOtherComprehensiveIncome.element(),
            rule("us-gaap/alias/accumulated-other-comprehensive-income@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_temporary_equity_part_rule_id_when_the_filing_reports_only_the_redeemable_noncontrolling_interest()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "RedeemableNoncontrollingInterestEquityCarryingAmount",
            "311000000",
        )];

        let expected_result = vec![(
            BalanceSheetConcept::TemporaryEquity.element(),
            rule("us-gaap/part/temporary-equity@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_short_term_debt_from_the_us_gaap_lists_when_the_filing_reports_both_parts_of_debt_current()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "LongTermDebtAndCapitalLeaseObligationsCurrent",
                "45000000",
            ),
            fact(&filing, "ShortTermBorrowings", "756000000"),
        ];

        let expected_result = Vec::<(CanonicalElementKind, RuleId, Option<Confidence>)>::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    // A known gap: `LongTermDebtCurrent` sits below a part, so it blocks nothing, and the value
    // leaves out the current maturities.
    #[test]
    fn should_give_short_term_borrowings_alone_when_the_filing_reports_long_term_debt_current_next_to_short_term_borrowings()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "LongTermDebtCurrent", "45000000"),
            fact(&filing, "ShortTermBorrowings", "756000000"),
        ];

        let expected_result = vec![(
            BalanceSheetConcept::ShortTermDebt.element(),
            rule("us-gaap/part/short-term-debt@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_temporary_equity_when_the_filing_reports_both_parts_of_temporary_equity() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "TemporaryEquityCarryingAmountAttributableToParent",
                "448000000",
            ),
            fact(
                &filing,
                "RedeemableNoncontrollingInterestEquityCarryingAmount",
                "311000000",
            ),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_temporary_equity_part_rule_id_when_the_filing_reports_only_the_common_redeemable_noncontrolling_interest()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "RedeemableNoncontrollingInterestEquityCommonCarryingAmount",
            "156000000",
        )];

        let expected_result = vec![(
            BalanceSheetConcept::TemporaryEquity.element(),
            rule("us-gaap/part/temporary-equity@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_temporary_equity_part_rule_id_when_the_filing_reports_only_the_other_redeemable_noncontrolling_interest()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "RedeemableNoncontrollingInterestEquityOtherCarryingAmount",
            "180000000",
        )];

        let expected_result = vec![(
            BalanceSheetConcept::TemporaryEquity.element(),
            rule("us-gaap/part/temporary-equity@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_temporary_equity_part_rule_id_when_the_filing_reports_only_the_preferred_redeemable_noncontrolling_interest()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "RedeemableNoncontrollingInterestEquityPreferredCarryingAmount",
            "50000000",
        )];

        let expected_result = vec![(
            BalanceSheetConcept::TemporaryEquity.element(),
            rule("us-gaap/part/temporary-equity@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_temporary_equity_part_rule_id_when_the_filing_reports_only_the_fair_value_of_the_other_redeemable_noncontrolling_interest()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "RedeemableNoncontrollingInterestEquityOtherFairValue",
            "967500000",
        )];

        let expected_result = vec![(
            BalanceSheetConcept::TemporaryEquity.element(),
            rule("us-gaap/part/temporary-equity@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_redeemable_noncontrolling_interest_when_the_filing_reports_it_next_to_the_common_part()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "RedeemableNoncontrollingInterestEquityCarryingAmount",
                "311000000",
            ),
            fact(
                &filing,
                "RedeemableNoncontrollingInterestEquityCommonCarryingAmount",
                "156000000",
            ),
        ];

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(311_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Synonym,
        }];

        let result = temporary_equity_values(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_carrying_amount_when_the_filing_reports_it_next_to_the_fair_value_of_the_redeemable_noncontrolling_interest()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "RedeemableNoncontrollingInterestEquityCarryingAmount",
                "311000000",
            ),
            fact(
                &filing,
                "RedeemableNoncontrollingInterestEquityOtherFairValue",
                "967500000",
            ),
        ];

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(311_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Synonym,
        }];

        let result = temporary_equity_values(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_carrying_amount_when_the_filing_reports_it_as_zero_next_to_the_fair_value_of_the_redeemable_noncontrolling_interest()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "RedeemableNoncontrollingInterestEquityCarryingAmount",
                "0",
            ),
            fact(
                &filing,
                "RedeemableNoncontrollingInterestEquityOtherFairValue",
                "967500000",
            ),
        ];

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(0),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Synonym,
        }];

        let result = temporary_equity_values(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_temporary_equity_when_the_filing_reports_both_parts_of_temporary_equity_next_to_the_fair_value()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "TemporaryEquityCarryingAmountAttributableToParent",
                "448000000",
            ),
            fact(
                &filing,
                "RedeemableNoncontrollingInterestEquityCarryingAmount",
                "311000000",
            ),
            fact(
                &filing,
                "RedeemableNoncontrollingInterestEquityOtherFairValue",
                "967500000",
            ),
        ];

        let expected_result: Vec<CandidateValue> = Vec::new();

        let result = temporary_equity_values(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    // A known gap: a part after the first two is no other part, so it blocks nothing, and the value
    // leaves out the redeemable noncontrolling interest.
    #[test]
    fn should_give_the_parent_part_alone_when_the_filing_reports_it_next_to_the_fair_value_of_the_redeemable_noncontrolling_interest()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "TemporaryEquityCarryingAmountAttributableToParent",
                "448000000",
            ),
            fact(
                &filing,
                "RedeemableNoncontrollingInterestEquityOtherFairValue",
                "967500000",
            ),
        ];

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(448_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Synonym,
        }];

        let result = temporary_equity_values(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    // A known gap: the parts below the redeemable noncontrolling interest block nothing, so the
    // first counts alone.
    #[test]
    fn should_give_the_common_part_alone_when_the_filing_reports_it_next_to_the_preferred_part() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "RedeemableNoncontrollingInterestEquityCommonCarryingAmount",
                "100000000",
            ),
            fact(
                &filing,
                "RedeemableNoncontrollingInterestEquityPreferredCarryingAmount",
                "50000000",
            ),
        ];

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(100_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Synonym,
        }];

        let result = temporary_equity_values(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_an_exact_shares_outstanding_when_the_filing_reports_common_stock_shares_outstanding()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut shares = fact(&filing, "CommonStockSharesOutstanding", "14840390000");
        shares.unit = Some(
            Unit::from_str("shares")
                .expect("Given a hardcoded unit with one measure, the parse should always succeed"),
        );
        let facts = vec![shares];

        let expected_result = vec![(
            ShareCountConcept::SharesOutstanding.element(),
            rule("us-gaap/alias/shares-outstanding@1"),
            Some(Confidence::Exact),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_shares_outstanding_when_the_filing_reports_only_the_shares_issued() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut issued = fact(&filing, "CommonStockSharesIssued", "15116786000");
        issued.unit = Some(
            Unit::from_str("shares")
                .expect("Given a hardcoded unit with one measure, the parse should always succeed"),
        );
        let facts = vec![issued];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> =
            resolve(&facts, &registry)
                .into_iter()
                .filter(|(element, _, _)| {
                    *element == ShareCountConcept::SharesOutstanding.element()
                })
                .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_both_eps_concepts_when_the_filing_reports_only_eps_basic_and_diluted() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-15-000123", date(2015, 11, 1));
        let facts = vec![fact(&filing, "EarningsPerShareBasicAndDiluted", "1.25")];

        let expected_result = vec![
            (
                PerShareConcept::EarningsPerShareBasic.element(),
                rule("us-gaap/alias/earnings-per-share-basic@1"),
                Some(Confidence::Synonym),
            ),
            (
                PerShareConcept::EarningsPerShareDiluted.element(),
                rule("us-gaap/alias/earnings-per-share-diluted@1"),
                Some(Confidence::Synonym),
            ),
        ];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_both_average_share_concepts_when_the_filing_reports_only_one_value_for_both() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut average = fact(
            &filing,
            "WeightedAverageNumberOfShareOutstandingBasicAndDiluted",
            "4747000000",
        );
        average.unit = Some(
            Unit::from_str("shares")
                .expect("Given a hardcoded unit with one measure, the parse should always succeed"),
        );
        let facts = vec![average];

        let expected_result = vec![
            (
                AverageSharesConcept::WeightedAverageSharesBasic.element(),
                rule("us-gaap/alias/weighted-average-shares-basic@1"),
                Some(Confidence::Synonym),
            ),
            (
                AverageSharesConcept::WeightedAverageSharesDiluted.element(),
                rule("us-gaap/alias/weighted-average-shares-diluted@1"),
                Some(Confidence::Synonym),
            ),
        ];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_first_eps_concept_in_the_conflict_when_eps_basic_and_diluted_has_a_conflict()
    {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-15-000123", date(2015, 11, 1));
        let mut eps = fact(&filing, "EarningsPerShareBasicAndDiluted", "1.25");
        eps.decimals = Some(Decimals::Finite(2));
        let mut other_eps = fact(&filing, "EarningsPerShareBasicAndDiluted", "1.30");
        other_eps.decimals = Some(Decimals::Finite(2));
        other_eps.copy_rank = 1;
        let facts = vec![eps.clone(), other_eps];

        let expected_result = vec![Finding::Conflict {
            entity: apple(),
            key: eps.key(),
            ranks: vec![1],
            standard_concept: Some(PerShareConcept::EarningsPerShareBasic.element()),
        }];

        let result = resolve_aliases(&more_precise(&facts), &registry).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_selling_general_admin_when_the_filing_reports_g_and_a_next_to_selling_and_marketing()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "GeneralAndAdministrativeExpense", "100000000"),
            fact(&filing, "SellingAndMarketingExpense", "80000000"),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_selling_general_admin_when_the_filing_reports_g_and_a_next_to_a_marketing_line()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "GeneralAndAdministrativeExpense", "100000000"),
            fact(&filing, "MarketingExpense", "80000000"),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_interest_expense_when_a_bank_concept_below_the_operating_part_is_reported() {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "InterestExpenseNonoperating", "40000000"),
            fact(&filing, "InterestExpenseDeposits", "300000000"),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_depreciation_amortization_when_the_filing_reports_depreciation_next_to_oil_and_gas_depletion()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "Depreciation", "100000000"),
            fact(&filing, "DepletionOfOilAndGasProperties", "400000000"),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_synonym_with_depreciation_amortization_part_rule_id_when_the_filing_reports_depreciation_next_to_financing_cost_amortization()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "Depreciation", "100000000"),
            fact(
                &filing,
                "AmortizationOfFinancingCostsAndDiscounts",
                "5000000",
            ),
        ];

        let expected_result = vec![(
            CashFlowConcept::DepreciationAmortization.element(),
            rule("us-gaap/part/depreciation-amortization@1"),
            Some(Confidence::Synonym),
        )];

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_depreciation_amortization_when_the_filing_reports_depreciation_next_to_lease_amortization()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "Depreciation", "100000000"),
            fact(
                &filing,
                "FinanceLeaseRightOfUseAssetAmortization",
                "20000000",
            ),
        ];

        let expected_result: Vec<(CanonicalElementKind, RuleId, Option<Confidence>)> = Vec::new();

        let result = resolve(&facts, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_exact_equity_with_noncontrolling_interest_when_registry_with_us_gaap_resolves_both_equity_tags()
     {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "StockholdersEquity", "56950000000"),
            fact(
                &filing,
                "StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest",
                "57950000000",
            ),
        ];

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(57_950_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Exact,
        }];

        let result: Vec<CandidateValue> = resolve_aliases(&more_precise(&facts), &registry)
            .candidates
            .into_iter()
            .filter(|candidate| candidate.concept == BalanceSheetConcept::Equity.element())
            .map(|candidate| candidate.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_reference_data_when_concept_is_assets() {
        let us_gaap = UsGaap::new();
        let assets = concept("us-gaap", "Assets");

        let expected_result = Some(ElementReference {
            concept: concept("us-gaap", "Assets"),
            release: release_id(),
            label: "Assets".to_string(),
            data_type: "xbrli:monetaryItemType".to_string(),
            balance: Some(Balance::Debit),
            period_type: PeriodType::Instant,
        });

        let result = us_gaap.element(&assets).cloned();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_reference_data_when_concept_is_deprecated_in_release() {
        let us_gaap = UsGaap::new();
        let deprecated = concept(
            "us-gaap",
            "AccountingForCertainLoansAndDebtSecuritiesAcquiredInTransferDisclosureTextBlock",
        );

        let expected_result = Some(ElementReference {
            concept: concept(
                "us-gaap",
                "AccountingForCertainLoansAndDebtSecuritiesAcquiredInTransferDisclosureTextBlock",
            ),
            release: release_id(),
            label: "Accounting for Certain Loans and Debt Securities Acquired in Transfer \
                    Disclosure [Text Block] (Deprecated 2025)"
                .to_string(),
            data_type: "dtr-types:textBlockItemType".to_string(),
            balance: None,
            period_type: PeriodType::Duration,
        });

        let result = us_gaap.element(&deprecated).cloned();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_reference_data_when_concept_was_removed_before_release() {
        let us_gaap = UsGaap::new();
        let removed = concept("us-gaap", "SalesRevenueNet");

        let expected_result = None;

        let result = us_gaap.element(&removed);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_6628_rows_for_the_removed_elements() {
        let us_gaap = UsGaap::new();

        let expected_result = 6_628;

        let result = us_gaap.removed_elements().len();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_data_of_release_2020_when_removed_concept_is_sales_revenue_net() {
        let us_gaap = UsGaap::new();
        let removed = concept("us-gaap", "SalesRevenueNet");

        let expected_result =
            Some(RemovedElement {
                reference: ElementReference {
                    concept: concept("us-gaap", "SalesRevenueNet"),
                    release: TaxonomyReleaseId::new("us-gaap/2020").expect(
                        "Given a valid hardcoded release ID, the creation should always succeed",
                    ),
                    label: "Revenue, Net (Deprecated 2018-01-31)".to_string(),
                    data_type: "xbrli:monetaryItemType".to_string(),
                    balance: Some(Balance::Credit),
                    period_type: PeriodType::Duration,
                },
                deprecated_in: Some(TaxonomyReleaseId::new("us-gaap/2018").expect(
                    "Given a valid hardcoded release ID, the creation should always succeed",
                )),
            });

        let result = us_gaap.removed_element(&removed).cloned();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_removed_elements_sorted_by_name_without_repeats_for_the_binary_search() {
        let names: Vec<&str> = removed::REMOVED_ELEMENTS
            .iter()
            .map(|row| row.name)
            .collect();

        let expected_result = true;

        let result = names.windows(2).all(|pair| pair[0] < pair[1]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_removed_element_when_release_defines_the_concept() {
        let us_gaap = UsGaap::new();
        let defined = concept("us-gaap", "Revenues");

        let expected_result = None;

        let result = us_gaap.removed_element(&defined);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_reference_data_when_concept_is_srt() {
        let us_gaap = UsGaap::new();
        let net_in_force = concept("srt", "LifeInsuranceInForceNet");

        let expected_result = Some(ElementReference {
            concept: concept("srt", "LifeInsuranceInForceNet"),
            release: release_id(),
            label: "SEC Schedule, 12-17, Insurance Companies, Reinsurance, Life Insurance in \
                    Force, Net"
                .to_string(),
            data_type: "xbrli:monetaryItemType".to_string(),
            balance: Some(Balance::Credit),
            period_type: PeriodType::Instant,
        });

        let result = us_gaap.element(&net_in_force).cloned();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_reference_data_when_concept_is_dei() {
        let us_gaap = UsGaap::new();
        let trading_symbol = concept("dei", "TradingSymbol");

        let expected_result = Some(ElementReference {
            concept: concept("dei", "TradingSymbol"),
            release: release_id(),
            label: "Trading Symbol".to_string(),
            data_type: "dei:tradingSymbolItemType".to_string(),
            balance: None,
            period_type: PeriodType::Duration,
        });

        let result = us_gaap.element(&trading_symbol).cloned();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_reference_data_when_name_exists_only_in_another_family() {
        let us_gaap = UsGaap::new();
        let srt_concept = concept("srt", "Assets");

        let expected_result = None;

        let result = us_gaap.element(&srt_concept);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_every_concept_of_the_three_schemas_when_listing_elements() {
        let us_gaap = UsGaap::new();

        let expected_result = 18_006;

        let result = us_gaap.elements().len();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_arc_with_negative_weight_when_child_is_subtracted() {
        let us_gaap = UsGaap::new();
        let role = "http://fasb.org/us-gaap/role/statement/StatementOfFinancialPositionClassifiedFirstAlternative";
        let parent = concept("srt", "LifeInsuranceInForceNet");
        let child = concept("srt", "LifeInsuranceInForceCeded");

        let expected_result = Some(&CalculationArc {
            role: "http://fasb.org/us-gaap/role/statement/StatementOfFinancialPositionClassifiedFirstAlternative".to_string(),
            parent: concept("srt", "LifeInsuranceInForceNet"),
            child: concept("srt", "LifeInsuranceInForceCeded"),
            weight: BigDecimal::from_str("-1.0")
                .expect("Given a hardcoded decimal, the parse should always succeed"),
        });

        let result = us_gaap
            .calculation_tree()
            .arcs
            .iter()
            .find(|arc| arc.role == role && arc.parent == parent && arc.child == child);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_every_listed_element_when_looking_up_its_concept() {
        let us_gaap = UsGaap::new();

        // The list has 18,006 elements, too many to write out, so the test compares it with a
        // lookup of each concept.
        let expected_result: Vec<Option<&ElementReference>> =
            us_gaap.elements().iter().map(Some).collect();

        let result: Vec<Option<&ElementReference>> = us_gaap
            .elements()
            .iter()
            .map(|element| us_gaap.element(&element.concept))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_reference_data_for_every_concept_of_calculation_tree() {
        let us_gaap = UsGaap::new();

        let expected_result: Vec<&ConceptName> = Vec::new();

        let result: Vec<&ConceptName> = us_gaap
            .calculation_tree()
            .arcs
            .iter()
            .flat_map(|arc| [&arc.parent, &arc.child])
            .filter(|concept| us_gaap.element(concept).is_none())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_operating_interest_expense_when_a_bank_also_reports_the_interest_on_deposits()
     {
        let facts = facts_of(&[
            ("InterestExpenseOperating", "97898000000"),
            ("InterestExpenseDeposits", "45112000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/part/interest-expense@2"),
            BigDecimal::from(97_898_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::InterestExpense.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_interest_expense_when_the_filing_reports_operating_next_to_nonoperating_interest()
     {
        let facts = facts_of(&[
            ("InterestExpenseOperating", "500000000"),
            ("InterestExpenseNonoperating", "40000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, IncomeStatementConcept::InterestExpense.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_operating_interest_expense_when_the_filing_also_reports_interest_on_debt() {
        let facts = facts_of(&[
            ("InterestExpenseOperating", "500000000"),
            ("InterestExpenseDebt", "300000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/part/interest-expense@2"),
            BigDecimal::from(500_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::InterestExpense.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_interest_expense_on_debt_when_the_filing_reports_no_other_interest() {
        let facts = facts_of(&[("InterestExpenseDebt", "278000000")]);

        let expected_result = vec![(
            rule("us-gaap/narrow-part/interest-expense@2"),
            BigDecimal::from(278_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::InterestExpense.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_nonoperating_interest_when_the_filing_also_reports_interest_on_debt() {
        let facts = facts_of(&[
            ("InterestExpenseNonoperating", "1000000000"),
            ("InterestExpenseDebt", "700000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/part/interest-expense@2"),
            BigDecimal::from(1_000_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::InterestExpense.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_segment_interest_expense_when_the_interest_on_debt_is_less_than_the_total() {
        let mut facts = facts_of(&[
            ("InterestExpense", "1000000000"),
            ("InterestExpenseDebt", "700000000"),
            ("InterestExpenseDebt", "300000000"),
        ]);
        facts[2].context.dimensions = Dimensions::new([("BusinessSegments", "Cloud")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");

        let expected_result = vec![(
            rule("us-gaap/alias/interest-expense@1"),
            BigDecimal::from(1_000_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::InterestExpense.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_interest_expense_when_an_insurer_reports_interest_on_debt_next_to_interest_on_subordinated_notes()
     {
        let facts = facts_of(&[
            ("InterestExpenseDebt", "724000000"),
            ("InterestExpenseSubordinatedNotesAndDebentures", "312000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, IncomeStatementConcept::InterestExpense.element());

        assert_eq!(result, expected_result);
    }

    /// Returns the cost of the treasury shares without dimensions, and with `axis_and_member`.
    fn treasury_cost(value: &str, axis_and_member: (&str, &str)) -> Vec<AsIsFact> {
        let cost = ("TreasuryStockValueAcquiredCostMethod", value);
        let mut facts = facts_of(&[cost, cost]);
        facts[1].context.dimensions = Dimensions::new([axis_and_member])
            .expect("Given one hardcoded axis and member, the creation should always succeed");
        facts
    }

    /// The values of Enterprise Products Partners for 2025, 0001061219-26-000006.
    #[test]
    fn should_give_the_diluted_earnings_per_share_when_a_partnership_reports_income_per_unit() {
        let facts = facts_of(&[(
            "NetIncomeLossNetOfTaxPerOutstandingLimitedPartnershipUnitDiluted",
            "2.66",
        )]);

        let expected_result = vec![(
            rule("us-gaap/alias/earnings-per-share-diluted@1"),
            BigDecimal::new(266.into(), 2),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, PerShareConcept::EarningsPerShareDiluted.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_basic_average_shares_when_a_partnership_reports_its_average_units() {
        let mut facts = facts_of(&[(
            "WeightedAverageLimitedPartnershipUnitsOutstanding",
            "2170000000",
        )]);
        facts[0].unit = Some(
            Unit::from_str("shares")
                .expect("Given a hardcoded unit with one measure, the parse should always succeed"),
        );

        let expected_result = vec![(
            rule("us-gaap/alias/weighted-average-shares-basic@1"),
            BigDecimal::from(2_170_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(
            &facts,
            AverageSharesConcept::WeightedAverageSharesBasic.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_diluted_average_shares_when_a_partnership_reports_its_diluted_average_units()
    {
        let mut facts = facts_of(&[(
            "WeightedAverageLimitedPartnershipUnitsOutstandingDiluted",
            "2191000000",
        )]);
        facts[0].unit = Some(
            Unit::from_str("shares")
                .expect("Given a hardcoded unit with one measure, the parse should always succeed"),
        );

        let expected_result = vec![(
            rule("us-gaap/alias/weighted-average-shares-diluted@1"),
            BigDecimal::from(2_191_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(
            &facts,
            AverageSharesConcept::WeightedAverageSharesDiluted.element(),
        );

        assert_eq!(result, expected_result);
    }

    /// The values of Energy Transfer for 2025, 0001276187-26-000013.
    #[test]
    fn should_give_the_basic_earnings_per_share_when_a_partnership_reports_income_per_unit() {
        let facts = facts_of(&[(
            "NetIncomeLossPerOutstandingLimitedPartnershipUnitBasicNetOfTax",
            "1.22",
        )]);

        let expected_result = vec![(
            rule("us-gaap/alias/earnings-per-share-basic@1"),
            BigDecimal::new(122.into(), 2),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, PerShareConcept::EarningsPerShareBasic.element());

        assert_eq!(result, expected_result);
    }

    /// The values of Cheniere Energy Partners for 2025, 0001383650-26-000005.
    #[test]
    fn should_give_the_diluted_earnings_per_share_when_one_value_per_unit_is_basic_and_diluted() {
        let facts = facts_of(&[(
            "NetIncomeLossPerOutstandingLimitedPartnershipAndGeneralPartnershipUnitBasicAndDiluted",
            "5.17",
        )]);

        let expected_result = vec![(
            rule("us-gaap/alias/earnings-per-share-diluted@1"),
            BigDecimal::new(517.into(), 2),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, PerShareConcept::EarningsPerShareDiluted.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_earnings_per_share_when_the_filing_also_reports_income_per_unit() {
        let facts = facts_of(&[
            ("EarningsPerShareDiluted", "1.50"),
            (
                "NetIncomeLossNetOfTaxPerOutstandingLimitedPartnershipUnitDiluted",
                "1.40",
            ),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/earnings-per-share-diluted@1"),
            BigDecimal::new(150.into(), 2),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, PerShareConcept::EarningsPerShareDiluted.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_earnings_per_share_when_the_income_is_per_unit_of_the_general_partner() {
        let facts = facts_of(&[(
            "NetIncomeLossPerOutstandingGeneralPartnershipUnitNetOfTax",
            "1.40",
        )]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, PerShareConcept::EarningsPerShareBasic.element());

        assert_eq!(result, expected_result);
    }

    /// The values of Monster Beverage for 2025.
    #[test]
    fn should_give_the_earnings_per_share_when_the_filing_names_them_those_of_continuing_operations()
     {
        let facts = facts_of(&[("IncomeLossFromContinuingOperationsPerDilutedShare", "1.94")]);

        let expected_result = vec![(
            rule("us-gaap/part/earnings-per-share-diluted@1"),
            BigDecimal::new(194.into(), 2),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, PerShareConcept::EarningsPerShareDiluted.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_earnings_per_share_when_the_filing_reports_a_share_of_discontinued_operations()
     {
        let facts = facts_of(&[
            ("IncomeLossFromContinuingOperationsPerDilutedShare", "1.94"),
            (
                "IncomeLossFromDiscontinuedOperationsNetOfTaxPerDilutedShare",
                "-0.40",
            ),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, PerShareConcept::EarningsPerShareDiluted.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_earnings_per_share_when_the_filing_reports_an_income_of_discontinued_operations()
     {
        let facts = facts_of(&[
            ("IncomeLossFromContinuingOperationsPerBasicShare", "1.94"),
            ("IncomeLossFromDiscontinuedOperationsNetOfTax", "-5000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, PerShareConcept::EarningsPerShareBasic.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_earnings_per_share_when_the_filing_reports_only_the_loss_of_a_disposal() {
        let facts = facts_of(&[
            ("IncomeLossFromContinuingOperationsPerDilutedShare", "1.94"),
            (
                "DiscontinuedOperationGainLossOnDisposalOfDiscontinuedOperationNetOfTax",
                "-5000000",
            ),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, PerShareConcept::EarningsPerShareDiluted.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_earnings_per_share_when_another_year_has_a_discontinued_income_of_zero() {
        let mut facts = facts_of(&[("IncomeLossFromContinuingOperationsPerDilutedShare", "1.94")]);
        let outside = facts_of(&[("IncomeLossFromDiscontinuedOperationsNetOfTax", "0")]);
        facts.extend(over(date(2022, 10, 1), date(2023, 9, 30), outside));

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, PerShareConcept::EarningsPerShareDiluted.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_earnings_per_share_when_the_filing_reports_an_extraordinary_item() {
        let facts = facts_of(&[
            ("IncomeLossFromContinuingOperationsPerDilutedShare", "1.94"),
            (
                "IncomeLossFromExtraordinaryItemsNetOfTaxPerDilutedShare",
                "0.30",
            ),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, PerShareConcept::EarningsPerShareDiluted.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_earnings_per_share_when_the_filing_also_reports_those_of_continuing_operations()
     {
        let facts = facts_of(&[
            ("EarningsPerShareDiluted", "3.81"),
            ("IncomeLossFromContinuingOperationsPerDilutedShare", "5.55"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/earnings-per-share-diluted@1"),
            BigDecimal::new(381.into(), 2),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, PerShareConcept::EarningsPerShareDiluted.element());

        assert_eq!(result, expected_result);
    }

    /// The values of Fiserv for 2025. Its cash flow statement has only an element of its own.
    #[test]
    fn should_give_the_treasury_cost_as_share_repurchases_when_the_filing_reports_no_cash_paid() {
        let facts = treasury_cost("5601000000", ("EquityComponents", "TreasuryStockCommon"));

        let expected_result = vec![(
            rule("us-gaap/narrow-part/share-repurchases@3"),
            BigDecimal::from(5_601_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    /// The values of Fiserv for 2017.
    #[test]
    fn should_give_the_cash_paid_when_the_filing_also_reports_the_treasury_cost() {
        let mut facts = treasury_cost("1171000000", ("EquityComponents", "TreasuryStock"));
        facts.extend(facts_of(&[(
            "PaymentsForRepurchaseOfCommonStock",
            "1223000000",
        )]));

        let expected_result = vec![(
            rule("us-gaap/part/share-repurchases@3"),
            BigDecimal::from(1_223_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_share_repurchases_when_only_a_member_holds_the_cash_paid() {
        let mut facts = treasury_cost("900000000", ("EquityComponents", "TreasuryStock"));
        let mut cash = facts_of(&[("PaymentsForRepurchaseOfCommonStock", "900000000")]);
        cash[0].context.dimensions = Dimensions::new([("ClassOfStock", "CommonClassA")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");
        facts.extend(cash);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    /// Returns `facts` with the period from `start` to `end`.
    fn over(start: Date, end: Date, mut facts: Vec<AsIsFact>) -> Vec<AsIsFact> {
        let duration = Duration::from_dates(start, end)
            .expect("Given an end after the start, the creation should always succeed");
        for fact in &mut facts {
            fact.context.period = Period::Duration(duration);
        }
        facts
    }

    /// Returns the treasury cost of the second quarter of 2024, as a line of the statement of equity.
    fn second_quarter_cost(value: &str) -> Vec<AsIsFact> {
        let cost = treasury_cost(value, ("EquityComponents", "TreasuryStock"));
        over(date(2024, 4, 1), date(2024, 6, 30), cost)
    }

    /// A 10-Q of the third quarter. Its statement of equity also holds the second quarter alone, and its
    /// cash flow statement holds only the nine months.
    #[test]
    fn should_give_only_the_year_to_date_cash_when_the_treasury_cost_covers_an_earlier_quarter() {
        let mut facts = second_quarter_cost("630000000");
        let cash = facts_of(&[("PaymentsForRepurchaseOfEquity", "1500000000")]);
        facts.extend(over(date(2024, 1, 1), date(2024, 9, 30), cash));

        let expected_result = vec![(
            rule("us-gaap/alias/share-repurchases@1"),
            BigDecimal::from(1_500_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_only_the_zero_cash_when_the_treasury_cost_covers_a_shorter_period() {
        let mut facts = second_quarter_cost("3000000");
        let cash = facts_of(&[("PaymentsForRepurchaseOfCommonStock", "0")]);
        facts.extend(over(date(2024, 1, 1), date(2024, 6, 30), cash));

        let expected_result = vec![(
            rule("us-gaap/part/share-repurchases@3"),
            BigDecimal::from(0),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_share_repurchases_when_another_element_covers_a_longer_period_than_the_treasury_cost()
     {
        let mut facts = second_quarter_cost("1000000");
        let repurchased = facts_of(&[("StockRepurchasedDuringPeriodValue", "38000000")]);
        facts.extend(over(date(2024, 1, 1), date(2024, 6, 30), repurchased));

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_share_repurchases_when_two_axes_hold_the_member_of_the_treasury_cost() {
        let mut facts = treasury_cost("900000000", ("EquityComponents", "TreasuryStock"));
        facts[1].context.dimensions = Dimensions::new([
            ("EquityComponents", "TreasuryStock"),
            ("ShareRepurchaseProgram", "Program2025"),
        ])
        .expect("Given two hardcoded axes and members, the creation should always succeed");

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    /// The value of Southern Copper for 2025. Its statement of equity does not hold it.
    #[test]
    fn should_give_no_share_repurchases_when_only_a_note_holds_the_treasury_cost() {
        let facts = facts_of(&[("TreasuryStockValueAcquiredCostMethod", "2900000000")]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_share_repurchases_when_the_treasury_cost_has_a_member_of_another_axis() {
        let facts = treasury_cost("2900000000", ("ShareRepurchaseProgram", "Program2008"));

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_share_repurchases_when_the_component_holds_another_treasury_cost() {
        let mut facts = treasury_cost("2900000000", ("EquityComponents", "TreasuryStock"));
        facts[1].value = FactValue::Numeric(BigDecimal::from(100_000_000));

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_share_repurchases_when_the_treasury_cost_is_below_zero() {
        let facts = treasury_cost("-3300000", ("EquityComponents", "TreasuryStock"));

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    /// The values of Viant for 2025. The treasury cost holds only the shares withheld for taxes.
    #[test]
    fn should_give_no_share_repurchases_when_another_element_holds_the_repurchased_shares() {
        let mut facts = treasury_cost("3232000", ("EquityComponents", "TreasuryStockCommon"));
        facts.extend(facts_of(&[(
            "StockRepurchasedDuringPeriodValue",
            "37945000",
        )]));

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    /// Returns `amounts` with one member of one axis.
    fn on_member(axis_and_member: (&str, &str), amounts: &[(&str, &str)]) -> Vec<AsIsFact> {
        let mut facts = facts_of(amounts);
        for fact in &mut facts {
            fact.context.dimensions = Dimensions::new([axis_and_member])
                .expect("Given one hardcoded axis and member, the creation should always succeed");
        }
        facts
    }

    /// Returns the shares that Fiserv bought from one shareholder on one day, on `axis`.
    fn related_party_purchase(axis: &str) -> Vec<AsIsFact> {
        let purchase = on_member(
            (axis, "NewOmahaHoldings"),
            &[("StockRepurchasedAndRetiredDuringPeriodValue", "588000000")],
        );
        over(date(2021, 5, 3), date(2021, 5, 3), purchase)
    }

    /// The values of Fiserv for 2021, from the 10-K `0000798354-22-000004`.
    #[test]
    fn should_give_the_treasury_cost_when_another_element_has_only_a_related_party_transaction() {
        let mut facts = treasury_cost("2565000000", ("EquityComponents", "TreasuryStock"));
        facts.extend(related_party_purchase("RelatedPartyTransaction"));

        let expected_result = vec![(
            rule("us-gaap/narrow-part/share-repurchases@3"),
            BigDecimal::from(2_565_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_treasury_cost_when_another_element_has_only_a_related_party() {
        let mut facts = treasury_cost("2565000000", ("EquityComponents", "TreasuryStock"));
        facts.extend(related_party_purchase(
            "RelatedPartyTransactionsByRelatedParty",
        ));

        let expected_result = vec![(
            rule("us-gaap/narrow-part/share-repurchases@3"),
            BigDecimal::from(2_565_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_treasury_cost_when_the_cash_paid_has_only_a_related_party() {
        let mut facts = treasury_cost("16382000", ("EquityComponents", "TreasuryStockCommon"));
        facts.extend(on_member(
            ("RelatedPartyTransactionsByRelatedParty", "RelatedParty"),
            &[("PaymentsForRepurchaseOfCommonStock", "5000000")],
        ));

        let expected_result = vec![(
            rule("us-gaap/narrow-part/share-repurchases@3"),
            BigDecimal::from(16_382_000),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    /// Titan International splits the cost this way in the 10-K `0000899751-26-000007`. The cost without
    /// dimensions leaves out the purchase from the related party.
    #[test]
    fn should_give_no_share_repurchases_when_the_treasury_cost_also_has_a_related_party() {
        let mut facts = treasury_cost("16382000", ("EquityComponents", "TreasuryStockCommon"));
        facts.extend(on_member(
            ("RelatedPartyTransactionsByRelatedParty", "RelatedParty"),
            &[
                ("TreasuryStockValueAcquiredCostMethod", "5000000"),
                ("PaymentsForRepurchaseOfCommonStock", "5000000"),
            ],
        ));

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_share_repurchases_when_a_related_party_purchase_is_above_the_treasury_cost() {
        let mut facts = treasury_cost("3000000", ("EquityComponents", "TreasuryStockCommon"));
        facts.extend(on_member(
            ("RelatedPartyTransactionsByRelatedParty", "RelatedParty"),
            &[("StockRepurchasedDuringPeriodValue", "38000000")],
        ));

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_share_repurchases_when_another_element_has_a_nonrelated_party() {
        let mut facts = treasury_cost("16382000", ("EquityComponents", "TreasuryStockCommon"));
        facts.extend(on_member(
            ("RelatedPartyTransactionsByRelatedParty", "NonrelatedParty"),
            &[("PaymentsForRepurchaseOfCommonStock", "5000000")],
        ));

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_share_repurchases_when_a_nonrelated_party_also_has_a_transaction() {
        let mut facts = treasury_cost("16382000", ("EquityComponents", "TreasuryStockCommon"));
        let mut purchase = facts_of(&[("PaymentsForRepurchaseOfCommonStock", "5000000")]);
        purchase[0].context.dimensions = Dimensions::new([
            ("RelatedPartyTransaction", "SharePurchase"),
            ("RelatedPartyTransactionsByRelatedParty", "NonrelatedParty"),
        ])
        .expect("Given two hardcoded axes and members, the creation should always succeed");
        facts.extend(purchase);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_share_repurchases_when_a_nonrelated_party_is_on_the_deprecated_axis() {
        let mut facts = treasury_cost("16382000", ("EquityComponents", "TreasuryStockCommon"));
        let mut purchase = facts_of(&[("PaymentsForRepurchaseOfCommonStock", "5000000")]);
        purchase[0].context.dimensions = Dimensions::new([
            ("RelatedPartyTransaction", "SharePurchase"),
            ("RelatedAndNonrelatedPartyStatus", "NonrelatedParty"),
        ])
        .expect("Given two hardcoded axes and members, the creation should always succeed");
        facts.extend(purchase);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    /// Fiserv gets no value for 2019 this way from the 10-K `0000798354-22-000004`.
    #[test]
    fn should_give_no_share_repurchases_when_a_related_party_purchase_of_another_year_is_above_the_cost()
     {
        let cost = treasury_cost("393000000", ("EquityComponents", "TreasuryStock"));
        let mut facts = over(date(2019, 1, 1), date(2019, 12, 31), cost);
        facts.extend(related_party_purchase("RelatedPartyTransaction"));

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_share_repurchases_when_another_element_also_has_a_value_without_the_related_party()
     {
        let mut facts = treasury_cost("2565000000", ("EquityComponents", "TreasuryStock"));
        facts.extend(related_party_purchase("RelatedPartyTransaction"));
        facts.extend(facts_of(&[(
            "StockRepurchasedAndRetiredDuringPeriodValue",
            "588000000",
        )]));

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_segment_share_repurchases_when_the_treasury_cost_has_a_segment_value() {
        let mut facts = treasury_cost("5601000000", ("EquityComponents", "TreasuryStockCommon"));
        facts.extend(treasury_cost("400000000", ("BusinessSegments", "Merchant")).split_off(1));

        let expected_result = vec![(
            rule("us-gaap/narrow-part/share-repurchases@3"),
            BigDecimal::from(5_601_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, CashFlowConcept::ShareRepurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_ordinary_dividends_when_the_filing_also_reports_the_dividends_below_them() {
        let facts = facts_of(&[
            ("PaymentsOfOrdinaryDividends", "9563000000"),
            ("PaymentsOfDividendsCommonStock", "8200000000"),
            (
                "PaymentsOfDividendsPreferredStockAndPreferenceStock",
                "1363000000",
            ),
        ]);

        let expected_result = vec![(
            rule("us-gaap/narrow-part/dividends-paid@2"),
            BigDecimal::from(9_563_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, CashFlowConcept::DividendsPaid.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_dividends_paid_when_the_filing_reports_ordinary_dividends_next_to_a_capital_distribution()
     {
        let facts = facts_of(&[
            ("PaymentsOfOrdinaryDividends", "900000000"),
            ("PaymentsOfDividendsCommonStock", "800000000"),
            (
                "PaymentsOfDividendsPreferredStockAndPreferenceStock",
                "100000000",
            ),
            ("PaymentsOfCapitalDistribution", "50000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::DividendsPaid.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_sum_of_common_and_preferred_dividends_when_the_filing_reports_no_total() {
        let facts = facts_of(&[
            ("PaymentsOfDividendsCommonStock", "1509000000"),
            (
                "PaymentsOfDividendsPreferredStockAndPreferenceStock",
                "194000000",
            ),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/dividends-paid@1"),
            BigDecimal::from(1_703_000_000_i64),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::DividendsPaid.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_dividends_paid_when_the_filing_also_reports_dividends_to_the_minority_interest()
     {
        let facts = facts_of(&[
            ("PaymentsOfDividendsCommonStock", "1509000000"),
            (
                "PaymentsOfDividendsPreferredStockAndPreferenceStock",
                "194000000",
            ),
            ("PaymentsOfDividendsMinorityInterest", "30000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::DividendsPaid.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_sum_of_every_line_as_investment_purchases_when_the_filing_reports_no_total()
    {
        // Each line has its own power of two, so a line that the sum leaves out changes the result.
        let facts = facts_of(&[
            ("PaymentsToAcquireAvailableForSaleSecuritiesDebt", "1"),
            ("PaymentsToAcquireHeldToMaturitySecurities", "2"),
            ("PaymentsToAcquireMarketableSecurities", "4"),
            ("PaymentsToAcquireShortTermInvestments", "8"),
            ("PaymentsToAcquireEquitySecuritiesFvNi", "16"),
            ("PaymentsToAcquireOtherInvestments", "32"),
            ("PaymentsToAcquireMortgageNotesReceivable", "64"),
            ("PaymentsToAcquireEquityMethodInvestments", "128"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/investment-purchases@1"),
            BigDecimal::from(255),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::InvestmentPurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_sum_of_the_other_lines_as_investment_proceeds_when_the_filing_reports_no_upper_line()
     {
        // Each line has its own power of two, so a line that the sum leaves out changes the result.
        let facts = facts_of(&[
            ("ProceedsFromSaleOfAvailableForSaleSecuritiesDebt", "1"),
            (
                "ProceedsFromMaturitiesPrepaymentsAndCallsOfAvailableForSaleSecurities",
                "2",
            ),
            (
                "ProceedsFromMaturitiesPrepaymentsAndCallsOfHeldToMaturitySecurities",
                "4",
            ),
            ("ProceedsFromSaleAndMaturityOfMarketableSecurities", "8"),
            (
                "ProceedsFromSaleMaturityAndCollectionOfShorttermInvestments",
                "16",
            ),
            ("ProceedsFromSaleOfEquitySecuritiesFvNi", "32"),
            (
                "ProceedsFromSaleAndCollectionOfMortgageNotesReceivable",
                "64",
            ),
            ("ProceedsFromSaleAndMaturityOfOtherInvestments", "128"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/investment-proceeds@1"),
            BigDecimal::from(255),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::InvestmentProceeds.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_software_and_leave_out_the_intangible_assets_for_snowflake_2024() {
        let facts = facts_of(&[
            ("PaymentsToAcquirePropertyPlantAndEquipment", "35086000"),
            ("PaymentsToAcquireIntangibleAssets", "28744000"),
            ("PaymentsToDevelopSoftware", "34133000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/capital-expenditures@1"),
            BigDecimal::from(69_219_000),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_sum_of_every_line_as_capital_expenditures_when_the_filing_reports_no_total()
    {
        // Each line has its own power of two, so a line that the sum leaves out changes the result.
        // Another test covers `PaymentsForSoftware`, because it replaces two of these lines.
        let facts = facts_of(&[
            ("PaymentsToAcquirePropertyPlantAndEquipment", "1"),
            ("PaymentsToAcquireEquipmentOnLease", "2"),
            ("PaymentsToDevelopSoftware", "4"),
            ("PaymentsToAcquireSoftware", "8"),
            ("PaymentsToAcquireMineralRights", "16"),
            ("PaymentsToAcquireOtherProductiveAssets", "32"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/capital-expenditures@1"),
            BigDecimal::from(63),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_segment_capital_expenditures_when_only_the_company_reports_software() {
        let mut facts = facts_of(&[
            ("PaymentsToAcquirePropertyPlantAndEquipment", "100"),
            ("PaymentsToDevelopSoftware", "5"),
            ("PaymentsToAcquirePropertyPlantAndEquipment", "60"),
        ]);
        facts[2].context.dimensions = Dimensions::new([("BusinessSegments", "Cloud")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");

        let expected_result = vec![BigDecimal::from(105), BigDecimal::from(60)];

        let result: Vec<BigDecimal> =
            reported_values(&facts, CashFlowConcept::CapitalExpenditures.element())
                .into_iter()
                .map(|(_, value, _)| value)
                .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_software_once_in_the_capital_expenditures_when_the_filing_also_reports_its_parts()
     {
        let facts = facts_of(&[
            ("PaymentsToAcquirePropertyPlantAndEquipment", "1"),
            ("PaymentsForSoftware", "2"),
            ("PaymentsToDevelopSoftware", "4"),
            ("PaymentsToAcquireSoftware", "8"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/capital-expenditures@1"),
            BigDecimal::from(3),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    /// Synopsys reports the purchase of a business as intangible assets.
    #[test]
    fn should_leave_out_the_intangible_assets_from_the_capital_expenditures_for_synopsys_2025() {
        let facts = facts_of(&[
            ("PaymentsToAcquirePropertyPlantAndEquipment", "169454000"),
            ("PaymentsToAcquireIntangibleAssets", "16681257000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/capital-expenditures@1"),
            BigDecimal::from(169_454_000),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_crypto_assets_from_the_capital_expenditures_when_the_filing_reports_them()
     {
        let facts = facts_of(&[
            ("PaymentsToAcquirePropertyPlantAndEquipment", "1"),
            ("PaymentForAcquisitionCryptoAsset", "2"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/capital-expenditures@1"),
            BigDecimal::from(1),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_filed_total_as_capital_expenditures_when_the_filing_also_reports_the_lines()
    {
        let facts = facts_of(&[
            ("PaymentsToAcquireProductiveAssets", "10"),
            ("PaymentsToAcquirePropertyPlantAndEquipment", "7"),
            ("PaymentsToAcquireIntangibleAssets", "3"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/capital-expenditures@1"),
            BigDecimal::from(10),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    /// Corning reports its whole property and equipment as capital improvements. The amount is the one
    /// of its 10-K for the fiscal year 2025, 0000024741-26-000124.
    #[test]
    fn should_give_the_capital_improvements_as_capital_expenditures_for_corning_2025() {
        let facts = facts_of(&[("PaymentsForCapitalImprovements", "1282000000")]);

        let expected_result = vec![(
            rule("us-gaap/parts-total/capital-expenditures@1"),
            BigDecimal::from(1_282_000_000),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_sum_of_every_part_as_capital_expenditures_when_the_filing_reports_no_property_and_equipment()
     {
        // Each line has its own power of two, so a line that the sum leaves out changes the result.
        // `PaymentsForSoftware` replaces two of these lines, so another test covers it.
        let facts = facts_of(&[
            ("PaymentsToAcquireOtherPropertyPlantAndEquipment", "1"),
            ("PaymentsToAcquireMachineryAndEquipment", "2"),
            ("PaymentsForCapitalImprovements", "4"),
            ("PaymentsToAcquireFurnitureAndFixtures", "8"),
            ("PaymentsForConstructionInProcess", "16"),
            ("PaymentsToDevelopSoftware", "32"),
            ("PaymentsToAcquireSoftware", "64"),
            ("PaymentsToAcquireEquipmentOnLease", "128"),
            ("PaymentsToAcquireMineralRights", "256"),
            ("PaymentsToAcquireOtherProductiveAssets", "512"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/parts-total/capital-expenditures@1"),
            BigDecimal::from(1023),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_capital_expenditures_for_each_needed_part_alone() {
        let parts = [
            "PaymentsToAcquireOtherPropertyPlantAndEquipment",
            "PaymentsToAcquireMachineryAndEquipment",
            "PaymentsForCapitalImprovements",
            "PaymentsToAcquireFurnitureAndFixtures",
            "PaymentsForConstructionInProcess",
        ];

        let expected_result = vec![BigDecimal::from(7); parts.len()];

        let result: Vec<BigDecimal> = parts
            .iter()
            .flat_map(|part| {
                reported_values(
                    &facts_of(&[(part, "7")]),
                    CashFlowConcept::CapitalExpenditures.element(),
                )
            })
            .map(|(_, value, _)| value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_software_once_when_the_filing_reports_a_part_of_property_and_equipment() {
        let facts = facts_of(&[
            ("PaymentsToAcquireMachineryAndEquipment", "1"),
            ("PaymentsForSoftware", "2"),
            ("PaymentsToDevelopSoftware", "4"),
            ("PaymentsToAcquireSoftware", "8"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/parts-total/capital-expenditures@1"),
            BigDecimal::from(3),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_parts_when_the_filing_also_reports_property_and_equipment() {
        let facts = facts_of(&[
            ("PaymentsToAcquirePropertyPlantAndEquipment", "10"),
            ("PaymentsToAcquireMachineryAndEquipment", "7"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/capital-expenditures@1"),
            BigDecimal::from(10),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    /// Returns the facts of a 10-Q of the second quarter. Its cash flow statement gives `line` for six
    /// months, and a note gives a part of the property and equipment for the quarter.
    fn year_to_date_and_part_of_the_quarter(line: &str) -> Vec<AsIsFact> {
        let part = facts_of(&[("PaymentsForCapitalImprovements", "5")]);
        let year_to_date = facts_of(&[(line, "100")]);
        let mut facts = over(date(2024, 4, 1), date(2024, 6, 30), part);
        facts.extend(over(date(2024, 1, 1), date(2024, 6, 30), year_to_date));
        facts
    }

    #[test]
    fn should_give_only_the_year_to_date_capital_expenditures_when_a_part_covers_only_the_quarter()
    {
        let facts =
            year_to_date_and_part_of_the_quarter("PaymentsToAcquirePropertyPlantAndEquipment");

        let expected_result = vec![(
            rule("us-gaap/total/capital-expenditures@1"),
            BigDecimal::from(100),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_only_the_filed_total_of_the_year_to_date_when_a_part_covers_only_the_quarter() {
        let facts = year_to_date_and_part_of_the_quarter("PaymentsToAcquireProductiveAssets");

        let expected_result = vec![(
            rule("us-gaap/alias/capital-expenditures@1"),
            BigDecimal::from(100),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    /// The segment note of many filers reports the total for each segment.
    #[test]
    fn should_give_the_parts_total_when_only_a_segment_reports_the_total() {
        let mut facts = facts_of(&[
            ("PaymentsForCapitalImprovements", "100"),
            ("PaymentsToAcquireProductiveAssets", "60"),
        ]);
        facts[1].context.dimensions = Dimensions::new([("BusinessSegments", "Glass")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");

        let expected_result = vec![BigDecimal::from(100), BigDecimal::from(60)];

        let result: Vec<BigDecimal> =
            reported_values(&facts, CashFlowConcept::CapitalExpenditures.element())
                .into_iter()
                .map(|(_, value, _)| value)
                .collect();

        assert_eq!(result, expected_result);
    }

    /// Returns a part of 100 and `value` under the element `name` of the filer.
    fn part_and_own_element(name: &str, value: &str) -> Vec<AsIsFact> {
        let mut facts = facts_of(&[
            ("PaymentsToAcquireOtherPropertyPlantAndEquipment", "100"),
            (name, value),
        ]);
        let family = NamespaceFamily::new("sec:0000320193-24-000123")
            .expect("Given a hardcoded filing ID, the creation should always succeed");
        facts[1].concept = ConceptName::new(family, name)
            .expect("Given a local name without a colon, the creation should always succeed");
        facts
    }

    /// Each name contains only one of the words.
    #[test]
    fn should_give_no_parts_total_when_the_filer_has_an_own_element_for_another_purchase() {
        let names = [
            "PaymentForCapitalExpendituresOilAndNaturalGasProperties",
            "PaymentsToAcquireEquipmentOnOperatingLeases",
            "PaymentsToAcquireFixedAssets",
            "PaymentsForLeaseholdImprovements",
            "PaymentsToAcquireInvestmentProperty",
            "SatelliteProcurementWorkInProcess",
            "PaymentsForServicesAgreements",
            "PaymentsToAcquireSoftwareAndTechnology",
            "PaymentsToAcquireToolsDiesAndMolds",
        ];

        let expected_result: Vec<&str> = vec![];

        let result: Vec<&str> = names
            .into_iter()
            .filter(|name| {
                let facts = part_and_own_element(name, "71");
                !reported_values(&facts, CashFlowConcept::CapitalExpenditures.element()).is_empty()
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_parts_total_when_the_own_element_covers_only_the_year_to_date() {
        let mut part = part_and_own_element("PaymentsToAcquirePropertyAndEquipment", "100");
        let own = part.split_off(1);
        let mut facts = over(date(2024, 4, 1), date(2024, 6, 30), part);
        facts.extend(over(date(2024, 1, 1), date(2024, 6, 30), own));

        let expected_result = vec![];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_parts_total_when_the_own_element_of_a_purchase_is_zero() {
        let facts = part_and_own_element("PaymentsToAcquireToolsDiesAndMolds", "0");

        let expected_result = vec![(
            rule("us-gaap/parts-total/capital-expenditures@1"),
            BigDecimal::from(100),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_parts_total_when_the_own_element_is_a_balance() {
        let mut facts = part_and_own_element("SoftwareProcurementCommitment", "30");
        facts[1].context.period = Period::Instant {
            end: facts[0].context.period.end(),
        };

        let expected_result = vec![(
            rule("us-gaap/parts-total/capital-expenditures@1"),
            BigDecimal::from(100),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_parts_total_when_the_own_element_has_another_unit() {
        let mut facts = part_and_own_element("PaymentsForPropertyPercentage", "30");
        facts[1].unit = Some(
            Unit::from_str("pure")
                .expect("Given a hardcoded unit, the creation should always succeed"),
        );

        let expected_result = vec![(
            rule("us-gaap/parts-total/capital-expenditures@1"),
            BigDecimal::from(100),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_parts_total_when_the_own_element_covers_the_same_short_period() {
        let part_and_own = part_and_own_element("PaymentsToAcquirePropertyAndEquipment", "71");
        let facts = over(date(2024, 6, 1), date(2024, 6, 30), part_and_own);

        let expected_result = vec![];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_parts_total_when_a_segment_has_an_own_element_in_the_same_period() {
        let mut facts = part_and_own_element("PaymentsToAcquireToolsDiesAndMolds", "71");
        facts[1].context.dimensions = Dimensions::new([("BusinessSegments", "Glass")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");

        let expected_result = vec![];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_parts_total_when_a_segment_has_an_own_element_in_a_prior_year() {
        let mut part = part_and_own_element("PaymentsToAcquireToolsDiesAndMolds", "71");
        let mut own = part.split_off(1);
        own[0].context.dimensions = Dimensions::new([("BusinessSegments", "Glass")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");
        let mut facts = over(date(2024, 1, 1), date(2024, 12, 31), part);
        facts.extend(over(date(2023, 1, 1), date(2023, 12, 31), own));

        let expected_result = vec![(
            rule("us-gaap/parts-total/capital-expenditures@1"),
            BigDecimal::from(100),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_parts_total_when_the_own_element_is_not_a_payment() {
        let facts = part_and_own_element("PropertyAndEquipmentPurchasedInAccountsPayable", "12");

        let expected_result = vec![(
            rule("us-gaap/parts-total/capital-expenditures@1"),
            BigDecimal::from(100),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    /// The filer uses its own element in the cash flow statement, and a note gives one part.
    #[test]
    fn should_give_no_company_value_when_a_segment_reports_more_than_the_parts_total() {
        let mut facts = facts_of(&[
            ("PaymentsToAcquireMachineryAndEquipment", "20"),
            ("PaymentsToAcquirePropertyPlantAndEquipment", "500"),
        ]);
        facts[1].context.dimensions = Dimensions::new([("BusinessSegments", "Glass")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");

        let expected_result = vec![BigDecimal::from(500)];

        let result: Vec<BigDecimal> =
            reported_values(&facts, CashFlowConcept::CapitalExpenditures.element())
                .into_iter()
                .map(|(_, value, _)| value)
                .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_capital_expenditures_when_a_line_outside_the_sum_is_next_to_a_part() {
        let lines = [
            "PaymentsForProceedsFromProductiveAssets",
            "PaymentsForDelayedTaxExemptExchange",
            "PaymentsForFlightEquipment",
            "PaymentsToAcquireOilAndGasPropertyAndEquipment",
            "PaymentsToAcquireOilAndGasProperty",
            "PaymentsToExploreAndDevelopOilAndGasProperties",
            "PaymentsToAcquireMiningAssets",
            "PaymentsToAcquireTimberlands",
            "PaymentsToAcquireWaterAndWasteWaterSystems",
            "PaymentsToAcquireAndDevelopRealEstate",
            "PaymentsToDevelopRealEstateAssets",
            "PaymentsToAcquireRealEstate",
            "PaymentsForDepositsOnRealEstateAcquisitions",
            "PaymentsToAcquireBuildings",
            "PaymentsToAcquireCommercialRealEstate",
            "PaymentsToAcquireHeldForSaleRealEstate",
            "PaymentsToAcquireLand",
            "PaymentsToAcquireLandHeldForUse",
            "PaymentsToAcquireOtherRealEstate",
            "PaymentsToAcquireResidentialRealEstate",
            "PaymentsToAcquireRealEstateHeldForInvestment",
            "PaymentsForProceedsFromRealEstateHeldforinvestment",
            "PaymentsToAcquireRealEstateAndRealEstateJointVentures",
        ];

        let expected_result: Vec<&str> = Vec::new();

        let result: Vec<&str> = lines
            .into_iter()
            .filter(|line| {
                let facts = facts_of(&[
                    ("PaymentsToAcquireOtherPropertyPlantAndEquipment", "1"),
                    (line, "2"),
                ]);
                !reported_values(&facts, CashFlowConcept::CapitalExpenditures.element()).is_empty()
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_capital_expenditures_when_the_filing_reports_only_software() {
        let facts = facts_of(&[("PaymentsToDevelopSoftware", "4")]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_capital_expenditures_when_the_filing_reports_a_delayed_tax_exempt_exchange() {
        let facts = facts_of(&[
            ("PaymentsToAcquirePropertyPlantAndEquipment", "1"),
            ("PaymentsForDelayedTaxExemptExchange", "2"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::CapitalExpenditures.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_fourth_quarter_when_only_the_year_reports_software() {
        let year = facts_of(&[
            ("PaymentsToAcquirePropertyPlantAndEquipment", "100"),
            ("PaymentsToDevelopSoftware", "5"),
        ]);
        let nine_months = facts_of(&[("PaymentsToAcquirePropertyPlantAndEquipment", "70")]);
        let mut facts = over(date(2023, 1, 1), date(2023, 12, 31), year);
        facts.extend(over(date(2023, 1, 1), date(2023, 9, 30), nine_months));
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let candidates = resolve_aliases(&more_precise(&facts), &registry).candidates;

        let expected_result = vec![BigDecimal::from(35)];

        let result: Vec<BigDecimal> = derive_q4(&newest_filing(&candidates), &candidates)
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_sum_of_every_line_as_debt_issued_when_the_filing_reports_no_total() {
        // Each line has its own power of two, so a line that the sum leaves out changes the result.
        let facts = facts_of(&[
            ("ProceedsFromIssuanceOfDebt", "1"),
            ("ProceedsFromIssuanceOfLongTermDebt", "2"),
            ("ProceedsFromLinesOfCredit", "4"),
            ("ProceedsFromLongTermLinesOfCredit", "8"),
            ("ProceedsFromIssuanceOfUnsecuredDebt", "16"),
            ("ProceedsFromIssuanceOfSecuredDebt", "32"),
            ("ProceedsFromIssuanceOfSeniorLongTermDebt", "64"),
            ("ProceedsFromIssuanceOfSubordinatedLongTermDebt", "128"),
            ("ProceedsFromNotesPayable", "256"),
            ("ProceedsFromFederalHomeLoanBankBorrowings", "512"),
            ("ProceedsFromShortTermDebt", "1024"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/debt-issued@1"),
            BigDecimal::from(2047),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::DebtIssued.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_sum_of_every_line_as_debt_repaid_when_the_filing_reports_no_total() {
        // Each line has its own power of two, so a line that the sum leaves out changes the result.
        let facts = facts_of(&[
            ("RepaymentsOfDebt", "1"),
            ("RepaymentsOfLongTermDebt", "2"),
            ("RepaymentsOfLinesOfCredit", "4"),
            ("RepaymentsOfLongTermLinesOfCredit", "8"),
            ("RepaymentsOfUnsecuredDebt", "16"),
            ("RepaymentsOfSecuredDebt", "32"),
            ("RepaymentsOfSeniorDebt", "64"),
            ("RepaymentsOfConvertibleDebt", "128"),
            ("RepaymentsOfSubordinatedDebt", "256"),
            ("RepaymentsOfNotesPayable", "512"),
            ("RepaymentsOfFederalHomeLoanBankBorrowings", "1024"),
            ("RepaymentsOfShortTermDebt", "2048"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/debt-repaid@1"),
            BigDecimal::from(4095),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::DebtRepaid.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_filed_total_as_investment_purchases_when_the_filing_also_reports_lines_of_the_sum()
     {
        let facts = facts_of(&[
            ("PaymentsToAcquireInvestments", "1000"),
            ("PaymentsToAcquireAvailableForSaleSecuritiesDebt", "700"),
            ("PaymentsToAcquireOtherInvestments", "400"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/investment-purchases@1"),
            BigDecimal::from(1000),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, CashFlowConcept::InvestmentPurchases.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_two_parts_of_investment_proceeds_when_the_filing_reports_the_upper_line()
     {
        let facts = facts_of(&[
            (
                "ProceedsFromSaleAndMaturityOfAvailableForSaleSecurities",
                "900",
            ),
            ("ProceedsFromSaleOfAvailableForSaleSecuritiesDebt", "300"),
            (
                "ProceedsFromMaturitiesPrepaymentsAndCallsOfAvailableForSaleSecurities",
                "600",
            ),
            ("ProceedsFromSaleAndMaturityOfOtherInvestments", "50"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/investment-proceeds@1"),
            BigDecimal::from(950),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::InvestmentProceeds.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_both_debt_change_and_debt_repaid_when_the_filing_reports_a_net_and_a_gross_flow()
    {
        let facts = facts_of(&[
            ("ProceedsFromRepaymentsOfShortTermDebt", "-200"),
            ("RepaymentsOfLongTermDebt", "500"),
        ]);

        let expected_result = (
            vec![(
                rule("us-gaap/alias/debt-change@1"),
                BigDecimal::from(-200),
                Confidence::Synonym,
            )],
            vec![(
                rule("us-gaap/total/debt-repaid@1"),
                BigDecimal::from(500),
                Confidence::Computed,
            )],
        );

        let result = (
            reported_values(&facts, CashFlowConcept::DebtChange.element()),
            reported_values(&facts, CashFlowConcept::DebtRepaid.element()),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_filed_total_as_investment_proceeds_when_the_filing_also_reports_lines_of_the_sum()
     {
        let facts = facts_of(&[
            (
                "ProceedsFromSaleMaturityAndCollectionsOfInvestments",
                "1000",
            ),
            ("ProceedsFromSaleOfAvailableForSaleSecuritiesDebt", "700"),
            ("ProceedsFromSaleAndMaturityOfOtherInvestments", "400"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/investment-proceeds@1"),
            BigDecimal::from(1000),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, CashFlowConcept::InvestmentProceeds.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_equity_total_as_stock_issued_when_the_filing_also_reports_the_common_stock()
    {
        let facts = facts_of(&[
            ("ProceedsFromIssuanceOfCommonStock", "100"),
            ("ProceedsFromIssuanceOrSaleOfEquity", "600"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/stock-issued@1"),
            BigDecimal::from(600),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, CashFlowConcept::StockIssued.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_cash_and_due_from_banks_when_the_filing_also_reports_the_two_lines_below_it() {
        let facts = facts_of(&[
            ("CashAndDueFromBanks", "120000000"),
            ("Cash", "20000000"),
            ("DueFromBanks", "100000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/narrow-part/cash-and-equivalents@2"),
            BigDecimal::from(120_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::CashAndEquivalents.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_and_equivalents_when_the_filing_reports_cash_and_due_from_banks_next_to_a_cash_equivalent()
     {
        let facts = facts_of(&[
            ("CashAndDueFromBanks", "120000000"),
            ("MoneyMarketFundsAtCarryingValue", "30000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, BalanceSheetConcept::CashAndEquivalents.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_and_equivalents_when_the_filing_reports_cash_and_due_from_banks_next_to_federal_funds_sold()
     {
        let facts = facts_of(&[
            ("CashAndDueFromBanks", "120000000"),
            ("FederalFundsSold", "30000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, BalanceSheetConcept::CashAndEquivalents.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_sum_of_cash_and_deposits_in_banks_when_a_bank_reports_no_total() {
        let facts = facts_of(&[
            ("CashAndDueFromBanks", "28595000000"),
            ("InterestBearingDepositsInBanks", "203250000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/cash-and-equivalents@1"),
            BigDecimal::from(231_845_000_000_i64),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::CashAndEquivalents.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_sum_of_cash_and_deposits_in_banks_when_a_bank_reports_a_wider_total() {
        let facts = facts_of(&[
            ("CashAndDueFromBanks", "28595000000"),
            ("InterestBearingDepositsInBanks", "203250000000"),
            ("CashCashEquivalentsAndFederalFundsSold", "240000000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/cash-and-equivalents@1"),
            BigDecimal::from(231_845_000_000_i64),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::CashAndEquivalents.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_and_equivalents_when_a_bank_reports_cash_and_deposits_in_banks_next_to_a_cash_equivalent()
     {
        let facts = facts_of(&[
            ("CashAndDueFromBanks", "120000000"),
            ("InterestBearingDepositsInBanks", "400000000"),
            ("MoneyMarketFundsAtCarryingValue", "30000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, BalanceSheetConcept::CashAndEquivalents.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_and_equivalents_when_the_filing_reports_cash_and_due_from_banks_next_to_cash_with_short_term_investments()
     {
        let facts = facts_of(&[
            ("CashAndDueFromBanks", "120000000"),
            ("CashCashEquivalentsAndShortTermInvestments", "400000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, BalanceSheetConcept::CashAndEquivalents.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_and_equivalents_when_the_filing_reports_cash_and_due_from_banks_next_to_cash_with_federal_funds_sold()
     {
        let facts = facts_of(&[
            ("CashAndDueFromBanks", "120000000"),
            ("CashCashEquivalentsAndFederalFundsSold", "400000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, BalanceSheetConcept::CashAndEquivalents.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_and_equivalents_when_the_filing_reports_cash_next_to_federal_funds_sold()
    {
        let facts = facts_of(&[("Cash", "60000000"), ("FederalFundsSold", "7000000")]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, BalanceSheetConcept::CashAndEquivalents.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_and_equivalents_when_a_bank_reports_cash_and_deposits_in_banks_next_to_federal_funds_sold()
     {
        let facts = facts_of(&[
            ("CashAndDueFromBanks", "120000000"),
            ("InterestBearingDepositsInBanks", "400000000"),
            ("FederalFundsSold", "30000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, BalanceSheetConcept::CashAndEquivalents.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_dividends_paid_when_the_filing_reports_the_two_dividend_lines_next_to_a_capital_distribution()
     {
        let facts = facts_of(&[
            ("PaymentsOfDividendsCommonStock", "1509000000"),
            (
                "PaymentsOfDividendsPreferredStockAndPreferenceStock",
                "194000000",
            ),
            ("PaymentsOfCapitalDistribution", "50000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::DividendsPaid.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_sum_of_dividends_when_the_filing_reports_ordinary_dividends_only_for_a_subsidiary()
     {
        let mut facts = facts_of(&[
            ("PaymentsOfDividendsCommonStock", "1509000000"),
            (
                "PaymentsOfDividendsPreferredStockAndPreferenceStock",
                "194000000",
            ),
            ("PaymentsOfOrdinaryDividends", "900000000"),
        ]);
        facts[2].context.dimensions = Dimensions::new([("LegalEntity", "Subsidiary")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");

        let expected_result = vec![(
            rule("us-gaap/total/dividends-paid@1"),
            BigDecimal::from(1_703_000_000_i64),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, CashFlowConcept::DividendsPaid.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_common_dividends_when_the_filing_reports_ordinary_dividends_only_for_a_subsidiary()
     {
        let mut facts = facts_of(&[
            ("PaymentsOfDividendsCommonStock", "1166000000"),
            ("PaymentsOfOrdinaryDividends", "1134000000"),
        ]);
        facts[1].context.dimensions = Dimensions::new([("LegalEntity", "Subsidiary")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");

        let expected_result = vec![(
            rule("us-gaap/narrow-part/dividends-paid@2"),
            BigDecimal::from(1_166_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, CashFlowConcept::DividendsPaid.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_intangible_assets_when_the_filing_reports_the_subtotal_with_software() {
        let facts = facts_of(&[
            ("FiniteLivedIntangibleAssetsNet", "1300000000"),
            (
                "IndefiniteLivedIntangibleAssetsExcludingGoodwill",
                "500000000",
            ),
            (
                "IntangibleAssetFiniteLivedAndCapitalizedCostSoftwareToBeSoldLeasedOrMarketedAfterAccumulatedAmortization",
                "2000000000",
            ),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, BalanceSheetConcept::IntangibleAssets.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_sum_of_intangible_assets_when_the_filing_also_reports_capitalized_software()
    {
        let facts = facts_of(&[
            ("FiniteLivedIntangibleAssetsNet", "1300000000"),
            (
                "IndefiniteLivedIntangibleAssetsExcludingGoodwill",
                "500000000",
            ),
            ("CapitalizedComputerSoftwareNet", "200000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/intangible-assets@1"),
            BigDecimal::from(1_800_000_000_i64),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::IntangibleAssets.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_sum_of_finite_and_indefinite_lived_intangible_assets_when_the_filing_reports_no_total()
     {
        let facts = facts_of(&[
            ("FiniteLivedIntangibleAssetsNet", "1300000000"),
            (
                "IndefiniteLivedIntangibleAssetsExcludingGoodwill",
                "500000000",
            ),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/intangible-assets@1"),
            BigDecimal::from(1_800_000_000_i64),
            Confidence::Computed,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::IntangibleAssets.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_premiums_earned_for_the_2025_income_statement_of_progressive() {
        let facts = facts_of(&[("PremiumsEarnedNet", "81661000000")]);

        let expected_result = vec![(
            rule("us-gaap/alias/premiums-earned@1"),
            BigDecimal::from(81_661_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::PremiumsEarned.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_net_investment_income_for_the_2025_income_statement_of_progressive() {
        let facts = facts_of(&[
            ("NetInvestmentIncome", "3549000000"),
            ("InvestmentIncomeNet", "4276000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/net-investment-income@1"),
            BigDecimal::from(3_549_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(
            &facts,
            IncomeStatementConcept::NetInvestmentIncome.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_customer_revenue_for_the_2025_income_statement_of_berkshire_hathaway() {
        let facts = facts_of(&[
            ("Revenues", "371444000000"),
            (
                "RevenueFromContractWithCustomerExcludingAssessedTax",
                "247244000000",
            ),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/customer-revenue@1"),
            BigDecimal::from(247_244_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::CustomerRevenue.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_lease_income_for_the_2025_income_statement_of_berkshire_hathaway() {
        let facts = facts_of(&[
            ("OperatingLeaseLeaseIncome", "10034000000"),
            ("OperatingLeaseVariableLeaseIncome", "3123000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/narrow-part/lease-income@1"),
            BigDecimal::from(10_034_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::LeaseIncome.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_lease_income_when_the_insurer_reports_a_net_investment_income() {
        let facts = facts_of(&[
            ("OperatingLeaseLeaseIncome", "358000000"),
            ("NetInvestmentIncome", "22559000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, IncomeStatementConcept::LeaseIncome.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_total_lease_income_when_the_filing_also_reports_a_net_investment_income() {
        let facts = facts_of(&[
            ("LeaseIncome", "231871000"),
            ("NetInvestmentIncome", "970427000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/lease-income@1"),
            BigDecimal::from(231_871_000),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::LeaseIncome.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_segment_lease_income_when_the_operating_leases_are_less_than_the_total() {
        let mut facts = facts_of(&[
            ("LeaseIncome", "1000000000"),
            ("OperatingLeaseLeaseIncome", "700000000"),
            ("OperatingLeaseLeaseIncome", "300000000"),
        ]);
        facts[2].context.dimensions = Dimensions::new([("BusinessSegments", "Cloud")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");

        let expected_result = vec![(
            rule("us-gaap/alias/lease-income@1"),
            BigDecimal::from(1_000_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::LeaseIncome.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_lease_income_when_the_filing_reports_two_kinds_of_lease() {
        let facts = facts_of(&[
            ("OperatingLeaseLeaseIncome", "80000000"),
            ("SalesTypeLeaseLeaseIncome", "20000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, IncomeStatementConcept::LeaseIncome.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_benefits_and_claims_for_the_2025_income_statement_of_progressive() {
        let facts = facts_of(&[
            ("PolicyholderBenefitsAndClaimsIncurredNet", "53959000000"),
            (
                "LiabilityForUnpaidClaimsAndClaimsAdjustmentExpenseIncurredClaims1",
                "53959000000",
            ),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/policyholder-benefits-and-claims@1"),
            BigDecimal::from(53_959_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(
            &facts,
            IncomeStatementConcept::PolicyholderBenefitsAndClaims.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_acquisition_cost_amortization_for_the_2025_income_statement_of_voya_retirement()
     {
        let facts = facts_of(&[(
            "DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1",
            "102000000",
        )]);

        let expected_result = vec![(
            rule("us-gaap/alias/policy-acquisition-cost-amortization@1"),
            BigDecimal::from(102_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(
            &facts,
            IncomeStatementConcept::PolicyAcquisitionCostAmortization.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_amount_of_the_first_alias_when_metlife_reports_two_amortizations_for_2023() {
        let facts = facts_of(&[
            (
                "DeferredPolicyAcquisitionCostAmortizationExpense",
                "-1791000000",
            ),
            (
                "DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1",
                "1952000000",
            ),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/policy-acquisition-cost-amortization@1"),
            BigDecimal::from(1_952_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(
            &facts,
            IncomeStatementConcept::PolicyAcquisitionCostAmortization.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_acquisition_cost_amortization_when_the_filing_reports_only_the_second_alias()
    {
        let facts = facts_of(&[(
            "DeferredPolicyAcquisitionCostAmortizationExpense",
            "1000000",
        )]);

        let expected_result = vec![(
            rule("us-gaap/alias/policy-acquisition-cost-amortization@1"),
            BigDecimal::from(1_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(
            &facts,
            IncomeStatementConcept::PolicyAcquisitionCostAmortization.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_depreciation_and_amortization_when_an_insurer_also_amortizes_its_acquisition_costs()
     {
        let facts = facts_of(&[
            ("Depreciation", "20000000"),
            (
                "DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1",
                "102000000",
            ),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, CashFlowConcept::DepreciationAmortization.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cost_of_revenue_when_an_insurer_also_amortizes_its_acquisition_costs() {
        let facts = facts_of(&[
            ("CostOfGoodsAndServicesSold", "20000000"),
            (
                "DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1",
                "102000000",
            ),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, IncomeStatementConcept::CostOfRevenue.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_incurred_claims_when_the_filing_reports_only_the_roll_forward_of_the_liability()
     {
        let facts = facts_of(&[(
            "LiabilityForUnpaidClaimsAndClaimsAdjustmentExpenseIncurredClaims1",
            "53959000000",
        )]);

        let expected_result = vec![(
            rule("us-gaap/alias/policyholder-benefits-and-claims@1"),
            BigDecimal::from(53_959_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(
            &facts,
            IncomeStatementConcept::PolicyholderBenefitsAndClaims.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_benefits_losses_and_expenses_for_the_2025_income_statement_of_progressive() {
        let facts = facts_of(&[("BenefitsLossesAndExpenses", "73448000000")]);

        let expected_result = vec![(
            rule("us-gaap/alias/benefits-losses-and-expenses@1"),
            BigDecimal::from(73_448_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(
            &facts,
            IncomeStatementConcept::BenefitsLossesAndExpenses.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_benefits_losses_and_expenses_when_the_filing_reports_only_operating_expenses()
    {
        let facts = facts_of(&[("OperatingExpenses", "900000000")]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(
            &facts,
            IncomeStatementConcept::BenefitsLossesAndExpenses.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_reinsurance_recoverables_on_losses_when_the_filing_reports_no_total() {
        let facts = facts_of(&[
            ("ReinsuranceRecoverablesOnPaidAndUnpaidLosses", "4083000000"),
            ("PrepaidReinsurancePremiums", "197000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/reinsurance-recoverables@1"),
            BigDecimal::from(4_083_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(
            &facts,
            BalanceSheetConcept::ReinsuranceRecoverables.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_premiums_and_other_receivables_when_the_filing_reports_no_premiums_receivable()
     {
        let facts = facts_of(&[("PremiumsAndOtherReceivablesNet", "700000000")]);

        let expected_result = vec![(
            rule("us-gaap/alias/premiums-receivable@1"),
            BigDecimal::from(700_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::PremiumsReceivable.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_combined_benefits_and_claims_when_the_filing_reports_no_unpaid_claims() {
        let facts = facts_of(&[(
            "LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense",
            "900000000",
        )]);

        let expected_result = vec![(
            rule("us-gaap/part/future-policy-benefits@1"),
            BigDecimal::from(900_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::FuturePolicyBenefits.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_future_policy_benefits_when_the_filing_reports_the_combined_line_next_to_unpaid_claims()
     {
        let facts = facts_of(&[
            (
                "LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense",
                "900000000",
            ),
            ("LiabilityForClaimsAndClaimsAdjustmentExpense", "300000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, BalanceSheetConcept::FuturePolicyBenefits.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_future_policy_benefits_when_the_filing_also_reports_the_combined_line() {
        let facts = facts_of(&[
            ("LiabilityForFuturePolicyBenefits", "600000000"),
            (
                "LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense",
                "900000000",
            ),
            ("LiabilityForClaimsAndClaimsAdjustmentExpense", "300000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/future-policy-benefits@1"),
            BigDecimal::from(600_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::FuturePolicyBenefits.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_future_policy_benefits_when_only_a_segment_reports_the_unpaid_claims() {
        let mut facts = facts_of(&[
            (
                "LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense",
                "900000000",
            ),
            ("LiabilityForClaimsAndClaimsAdjustmentExpense", "300000000"),
        ]);
        facts[1].context.dimensions = Dimensions::new([("BusinessSegments", "Life")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, BalanceSheetConcept::FuturePolicyBenefits.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_segment_future_policy_benefits_when_the_combined_line_is_more_than_the_benefits()
     {
        let mut facts = facts_of(&[
            ("LiabilityForFuturePolicyBenefits", "600000000"),
            (
                "LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense",
                "900000000",
            ),
            (
                "LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense",
                "800000000",
            ),
        ]);
        facts[2].context.dimensions = Dimensions::new([("BusinessSegments", "Life")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");

        let expected_result = vec![(
            rule("us-gaap/alias/future-policy-benefits@1"),
            BigDecimal::from(600_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::FuturePolicyBenefits.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_wider_policyholder_funds_when_the_filing_reports_no_contract_deposits() {
        let facts = facts_of(&[("PolicyholderFunds", "500000000")]);

        let expected_result = vec![(
            rule("us-gaap/alias/policyholder-funds@1"),
            BigDecimal::from(500_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::PolicyholderFunds.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_unpaid_claims_for_the_2025_balance_sheet_of_progressive() {
        let facts = facts_of(&[
            (
                "LiabilityForClaimsAndClaimsAdjustmentExpense",
                "43310000000",
            ),
            ("UnearnedPremiums", "25219000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/unpaid-claims@1"),
            BigDecimal::from(43_310_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::UnpaidClaims.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_loans_net_of_the_allowance_for_the_2025_balance_sheet_of_jpmorgan_chase() {
        let facts = facts_of(&[(
            "FinancingReceivableExcludingAccruedInterestAfterAllowanceForCreditLoss",
            "1467664000000",
        )]);

        let expected_result = vec![(
            rule("us-gaap/alias/loans-net@1"),
            BigDecimal::from(1_467_664_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::LoansNet.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_total_deposits_for_the_2025_balance_sheet_of_jpmorgan_chase() {
        let facts = facts_of(&[
            ("Deposits", "2559320000000"),
            ("DepositsDomestic", "2036071000000"),
            ("DepositsForeign", "523249000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/deposits@1"),
            BigDecimal::from(2_559_320_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::Deposits.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_domestic_deposits_when_the_filing_reports_no_foreign_deposits() {
        let facts = facts_of(&[("DepositsDomestic", "900000000")]);

        let expected_result = vec![(
            rule("us-gaap/part/deposits@1"),
            BigDecimal::from(900_000_000_i64),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::Deposits.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_deposits_when_the_filing_reports_domestic_next_to_foreign_deposits() {
        let facts = facts_of(&[
            ("DepositsDomestic", "900000000"),
            ("DepositsForeign", "100000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, BalanceSheetConcept::Deposits.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_deposits_when_the_filing_reports_domestic_next_to_a_line_of_foreign_deposits()
    {
        let facts = facts_of(&[
            ("DepositsDomestic", "700000000"),
            ("InterestBearingDepositLiabilitiesForeign", "80000000"),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, BalanceSheetConcept::Deposits.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_cash_and_due_from_banks_its_own_value_when_it_is_also_a_line_of_cash_and_equivalents()
     {
        let facts = facts_of(&[
            ("CashAndDueFromBanks", "21742000000"),
            ("InterestBearingDepositsInBanks", "321596000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/cash-and-due-from-banks@1"),
            BigDecimal::from(21_742_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, BalanceSheetConcept::CashAndDueFromBanks.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_net_interest_income_for_the_2025_income_statement_of_jpmorgan_chase() {
        let facts = facts_of(&[
            ("InterestIncomeExpenseNet", "95443000000"),
            (
                "InterestIncomeExpenseAfterProvisionForLoanLoss",
                "81231000000",
            ),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/net-interest-income@1"),
            BigDecimal::from(95_443_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::NetInterestIncome.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_noninterest_income_for_the_2025_income_statement_of_jpmorgan_chase() {
        let facts = facts_of(&[("NoninterestIncome", "87004000000")]);

        let expected_result = vec![(
            rule("us-gaap/alias/noninterest-income@1"),
            BigDecimal::from(87_004_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::NoninterestIncome.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_noninterest_expense_for_the_2025_income_statement_of_jpmorgan_chase() {
        let facts = facts_of(&[("NoninterestExpense", "95640000000")]);

        let expected_result = vec![(
            rule("us-gaap/alias/noninterest-expense@1"),
            BigDecimal::from(95_640_000_000_i64),
            Confidence::Exact,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::NoninterestExpense.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_provision_for_credit_losses_for_the_2025_income_statement_of_jpmorgan_chase()
    {
        let facts = facts_of(&[
            ("InterestIncomeExpenseNet", "95443000000"),
            (
                "InterestIncomeExpenseAfterProvisionForLoanLoss",
                "81231000000",
            ),
            ("ProvisionForLoanLeaseAndOtherLosses", "14212000000"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/provision-for-credit-losses@1"),
            BigDecimal::from(14_212_000_000_i64),
            Confidence::Computed,
        )];

        let result = reported_values(
            &facts,
            IncomeStatementConcept::ProvisionForCreditLosses.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_difference_as_the_provision_when_the_filed_element_holds_another_amount() {
        let facts = facts_of(&[
            ("InterestIncomeExpenseNet", "1000"),
            ("InterestIncomeExpenseAfterProvisionForLoanLoss", "900"),
            ("ProvisionForLoanLeaseAndOtherLosses", "130"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/provision-for-credit-losses@1"),
            BigDecimal::from(100),
            Confidence::Computed,
        )];

        let result = reported_values(
            &facts,
            IncomeStatementConcept::ProvisionForCreditLosses.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_filed_provision_when_net_interest_income_after_the_provision_has_no_value() {
        let facts = facts_of(&[
            ("InterestIncomeExpenseNet", "1000"),
            ("ProvisionForLoanLeaseAndOtherLosses", "130"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/alias/provision-for-credit-losses@1"),
            BigDecimal::from(130),
            Confidence::Exact,
        )];

        let result = reported_values(
            &facts,
            IncomeStatementConcept::ProvisionForCreditLosses.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_negative_provision_when_the_bank_releases_its_allowance() {
        let facts = facts_of(&[
            ("InterestIncomeExpenseNet", "3914000000"),
            (
                "InterestIncomeExpenseAfterProvisionForLoanLoss",
                "4438000000",
            ),
        ]);

        let expected_result = vec![(
            rule("us-gaap/total/provision-for-credit-losses@1"),
            BigDecimal::from(-524_000_000),
            Confidence::Computed,
        )];

        let result = reported_values(
            &facts,
            IncomeStatementConcept::ProvisionForCreditLosses.element(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_domestic_pretax_income_when_the_filing_reports_no_foreign_pretax_income() {
        let facts = facts_of(&[(
            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic",
            "238914000",
        )]);

        let expected_result = vec![(
            rule("us-gaap/part/pretax-income@2"),
            BigDecimal::from(238_914_000),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::PretaxIncome.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_domestic_pretax_income_when_the_filing_also_reports_equity_method_income() {
        let facts = facts_of(&[
            (
                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic",
                "500",
            ),
            ("IncomeLossFromEquityMethodInvestments", "20"),
        ]);

        let expected_result = vec![(
            rule("us-gaap/part/pretax-income@2"),
            BigDecimal::from(500),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::PretaxIncome.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_filing_reports_domestic_next_to_foreign_pretax_income()
    {
        let facts = facts_of(&[
            (
                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic",
                "500",
            ),
            (
                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesForeign",
                "100",
            ),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, IncomeStatementConcept::PretaxIncome.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_equity_method_income_blocks_the_wider_part_next_to_the_domestic_part()
     {
        let facts = facts_of(&[
            (
                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
                "500",
            ),
            ("IncomeLossFromEquityMethodInvestments", "20"),
            (
                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic",
                "500",
            ),
        ]);

        let expected_result: Vec<(RuleId, BigDecimal, Confidence)> = Vec::new();

        let result = reported_values(&facts, IncomeStatementConcept::PretaxIncome.element());

        assert_eq!(result, expected_result);
    }

    // The own other parts count without the tree, so a new release can add a concept that the list
    // lacks.
    #[test]
    fn should_list_each_concept_below_equity_method_income_for_the_wider_part_of_pretax_income() {
        let us_gaap = UsGaap::new();
        let equity_method_income = concept("us-gaap", "IncomeLossFromEquityMethodInvestments");
        let wider_part = concept(
            "us-gaap",
            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
        );
        let own_other_parts: Vec<ConceptName> = us_gaap
            .aliases()
            .iter()
            .filter(|aliases| aliases.element == IncomeStatementConcept::PretaxIncome.element())
            .filter_map(|aliases| aliases.parts.as_ref())
            .flat_map(|parts| parts.own_other_parts.iter())
            .filter(|(part, _)| *part == wider_part)
            .flat_map(|(_, others)| others.clone())
            .collect();

        let expected_result: Vec<ConceptName> = Vec::new();

        let result: Vec<ConceptName> = us_gaap
            .calculation_tree()
            .below(&equity_method_income)
            .into_iter()
            .filter(|child| !own_other_parts.contains(child))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_wider_part_of_pretax_income_when_the_filing_also_reports_its_split_by_country()
     {
        let facts = facts_of(&[
            (
                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
                "600",
            ),
            (
                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic",
                "500",
            ),
            (
                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesForeign",
                "100",
            ),
        ]);

        let expected_result = vec![(
            rule("us-gaap/part/pretax-income@2"),
            BigDecimal::from(600),
            Confidence::Synonym,
        )];

        let result = reported_values(&facts, IncomeStatementConcept::PretaxIncome.element());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_part_of_interest_expense_when_it_is_also_the_operating_interest_expense() {
        let facts = facts_of(&[("InterestExpenseOperating", "97898000000")]);

        let expected_result = (
            vec![(
                rule("us-gaap/part/interest-expense@2"),
                BigDecimal::from(97_898_000_000_i64),
                Confidence::Synonym,
            )],
            vec![(
                rule("us-gaap/alias/operating-interest-expense@1"),
                BigDecimal::from(97_898_000_000_i64),
                Confidence::Exact,
            )],
        );

        let result = (
            reported_values(&facts, IncomeStatementConcept::InterestExpense.element()),
            reported_values(
                &facts,
                IncomeStatementConcept::OperatingInterestExpense.element(),
            ),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_each_concept_below_the_blocking_line_trees_for_a_line_total_definition() {
        let definition = mappings::LineTotalDefinition::new(
            CashFlowConcept::DividendsPaid.element(),
            &["PaymentsOfDividendsCommonStock"],
            "us-gaap/total/dividends-paid@1",
        )
        .with_blocking_lines(&["PaymentsOfCapitalDistribution"], &["CashAndDueFromBanks"]);
        let tree = UsGaap::new().calculation_tree().clone();

        let expected_result = LineTotal {
            rule: rule("us-gaap/total/dividends-paid@1"),
            lines: vec![concept("us-gaap", "PaymentsOfDividendsCommonStock")],
            subtracted_lines: vec![],
            needed_lines: NeededLines::Each,
            replaced_parts: vec![],
            blocking_lines: vec![
                concept("us-gaap", "PaymentsOfCapitalDistribution"),
                concept("us-gaap", "CashAndDueFromBanks"),
                concept("us-gaap", "Cash"),
                concept("us-gaap", "CashFDICInsuredAmount"),
                concept("us-gaap", "CashHeldInForeignCurrency"),
                concept("us-gaap", "CashNotHeldInForeignCurrency"),
                concept("us-gaap", "CashUninsuredAmount"),
                concept("us-gaap", "DueFromBanks"),
            ],
            only_without: vec![],
            own_payment_words: vec![],
            order: LineTotalOrder::AfterParts,
        };

        let result = line_total(&definition, &tree);

        assert_eq!(result, expected_result);
    }

    fn sorts(names: &[&str]) -> Vec<LineSort> {
        names
            .iter()
            .map(|name| mappings::CAPITAL_EXPENDITURES_WORDS.sort(name, true))
            .collect()
    }

    #[test]
    fn should_count_the_line_when_its_name_is_a_purchase_of_property_or_software() {
        let names = [
            "PaymentsToAcquirePropertyPlantAndEquipment",
            "PaymentsToExploreAndDevelopOilAndGasProperties",
            "PaymentsToAcquireRealEstateHeldForInvestment",
            "PaymentsForNuclearFuel",
            "PaymentsToAcquirePropertyPlantAndEquipmentAndIntangibleAssets",
            "ProceedsFromPaymentsForRealEstateAcquisitions",
            "ProceedsPaymentsFromCapitalExpenditures",
            "ProceedsUsedInPurchaseOfVendingMachines",
            "InvestmentsInHotels",
            "PurchaseOfRailcars",
            "PurchaseOfRollingStock",
            "PrepaymentsMadeOnFlightEquipment",
            "ConstructionExpendituresExcludingEquityAllowanceForFundsUsedDuringConstruction",
            "PaymentstoAcquireProductiveAssetsincludingdiscontinuedoperations",
        ];

        let expected_result = vec![LineSort::Counted; 14];

        let result = sorts(&names);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_line_when_its_name_is_a_purchase_of_power_plants_or_energy_systems() {
        let names = [
            "IndependentPowerInvestments",
            "PaymentsForCostOfEnergySystemsToBeLeased",
            "CostsOfSolarEnergySystemsLeased",
            "PaymentsToAcquireSolarPowerSystems",
            "PaymentsToAcquireBatteryEnergyStorage",
        ];

        let expected_result = vec![LineSort::Counted; 5];

        let result = sorts(&names);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_line_when_its_name_is_a_payment_for_mine_development() {
        let names = [
            // Materion, 0001104657-26-000011.
            "PaymentsForMineDevelopment",
            "MineDevelopment",
            "AcquisitionOfMineDevelopmentCosts",
        ];

        let expected_result = vec![LineSort::Counted; 3];

        let result = sorts(&names);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_a_counted_payment_for_the_names_of_purchases_and_additions() {
        let names = [
            "PaymentsToAcquirePropertyPlantAndEquipment",
            "AdditionsToPropertyPlantAndEquipment",
            "PropertyPlantAndEquipmentAdditions",
            "CapitalizedComputerSoftwareAdditions",
            "CashPaidForEquipment",
            "DepositsOnEquipment",
        ];

        let expected_result = vec![true; 6];

        let result: Vec<bool> = names
            .iter()
            .map(|name| mappings::CAPITAL_EXPENDITURES_WORDS.names_a_counted_payment(name))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_a_sale_of_power_plants_names_no_proceeds() {
        let name = "SaleOfIndependentPowerInvestments";

        let expected_result = LineSort::Unclear;

        let result = mappings::CAPITAL_EXPENDITURES_WORDS.sort(name, false);

        assert_eq!(result, expected_result);
    }

    /// Returns the sort of a payment for productive assets with each label.
    fn sorts_of_productive_assets(labels: &[&str]) -> Vec<LineSort> {
        labels
            .iter()
            .map(|label| {
                mappings::CAPITAL_EXPENDITURES_WORDS.sort_labeled(
                    "PaymentsToAcquireProductiveAssets",
                    std::iter::once(*label),
                    true,
                )
            })
            .collect()
    }

    #[test]
    fn should_not_count_productive_assets_when_the_label_names_another_purchase() {
        let labels = [
            "Purchases of cable systems, net",
            "Acquisition of VectivBio Holding AG, net of cash acquired",
            "Acquisition of Acme Drilling, net of cash acquired",
            "Purchases of restaurant businesses",
            "Cash paid for asset acquisitions",
            "Net cash paid in merger",
            "Contingent consideration related to Fumapharm AG acquisition",
            "Acquisitions of Generation Facilities",
            "Purchase of digital assets",
            "Purchase of intangible assets",
            "Acquisition of intellectual property",
            "Assets acquired",
            "Payments, net of cash acquired",
            "Contingent consideration paid",
            "Purchase of crypto assets",
            "Purchase of licenses",
            "Purchase of patents",
        ];

        let expected_result = vec![LineSort::NotCounted; 17];

        let result = sorts_of_productive_assets(&labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_productive_assets_when_the_label_names_no_other_purchase() {
        let labels = [
            "Capital expenditures",
            "Capital expenditures - Business operations",
            "Net capital additions - property and equipment",
            "Acquisition of rental properties and other assets",
            "Acquisition of Software and Long-lived Assets",
            "Additions to rental fleet, excluding acquisitions",
            "Payments to acquire fixed and intangible assets",
            "Capital spending",
            "Capitalized preacquisition costs",
            "Payments to Acquire Productive Assets",
            "Payments to acquire data centers",
            "Acquisition of productive assets",
            "Acquisition of PP&E",
            "Acquisition of long-lived assets",
            "Purchase of tangible and intangible assets",
            "Purchase of intangible and tangible assets",
            "Purchase of capital and intangible assets",
            // Ascent Solar, 0001193125-26-451929.
            "Total consideration for asset purchase",
        ];

        let expected_result = vec![LineSort::Counted; 18];

        let result = sorts_of_productive_assets(&labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_the_line_when_its_name_is_certainly_something_else() {
        let names = [
            "PaymentsToAcquireBusinessesNetOfCashAcquired",
            "PaymentsToAcquireIntangibleAssets",
            "PaymentsForProceedsFromOtherInvestments",
            "PaymentsToAcquireRestrictedInvestments",
        ];

        let expected_result = vec![LineSort::NotCounted; 4];

        let result = sorts(&names);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_line_unclear_when_its_name_can_hide_a_purchase() {
        let names = [
            "PaymentsForProceedsFromOtherInvestingActivities",
            "PaymentsToAcquireAssetsInvestingActivities",
            "ExpendituresForLongLivedAssets",
            "DisposalAcquisitionOfFixedAssets",
            "AcquisitionOfShips",
            "InvestmentInShips",
            "RepaymentsOfAdvancesForConstruction",
            "RepaymentsOfCustomerAdvancesForConstruction",
            "InvestmentsInUnconsolidatedRealEstateEntities",
            "InvestmentsInHotelsEquityMethod",
            "PurchaseOfBreedingStock",
            "PurchaseOfLivestock",
            "InvestmentsInRealEstateFunds",
            "PreferredEquityInvestmentsInRealEstate",
            "InvestmentInRealEstateInvestmentTrust",
            "PaymentsForOtherDeposits",
            "DepositsForLongTermAssets",
            "PurchaseOfAssetsFromRelatedParty",
            "PurchasesOfAssetsFromRelatedParty",
        ];

        let expected_result = vec![LineSort::Unclear; 19];

        let result = sorts(&names);

        assert_eq!(result, expected_result);
    }

    /// Sorts pairs of an unclear name and its label.
    fn sorts_of_unclear_lines(lines: &[(&str, &str)]) -> Vec<LineSort> {
        lines
            .iter()
            .map(|(name, label)| {
                mappings::CAPITAL_EXPENDITURES_WORDS.sort_unclear(
                    name,
                    std::iter::once(*label),
                    true,
                )
            })
            .collect()
    }

    /// The first four lines are from the filings 0001567094-26-000006, 0001193125-26-098616, 0000910073-26-000025, and
    /// 0001193125-26-332750. The other lines are made up.
    #[test]
    fn should_count_an_unclear_line_when_the_filer_says_it_is_property() {
        let lines = [
            (
                "ExpendituresForPropertyPlantAndEquipmentNetOfAssetsUnderLeaseOrSoldWithBuyBack",
                "Expenditures for property, plant and equipment and intangible assets excluding assets under operating leases",
            ),
            (
                "PaymentsToAcquirePropertyPlantAndEquipmentExcludesAccruedAmount",
                "Additions to property, plant and equipment",
            ),
            (
                "ProceedsFromSalePaymentsToAcquirePropertyPlantAndEquipment",
                "Purchases of premises and equipment, net",
            ),
            (
                "PaymentsToAcquireAssetsInvestingActivities",
                "Purchases of property and equipment",
            ),
            ("OtherCashPayments", "Campus renovation"),
            ("OtherCashPayments", "Purchases of computer equipment"),
            ("OtherCashPayments", "Purchase of tangible fixed assets"),
            (
                "OtherCashPayments",
                "Purchase of tangible and intangible assets",
            ),
        ];

        let expected_result = vec![LineSort::Counted; 8];

        let result = sorts_of_unclear_lines(&lines);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_an_unclear_line_when_only_its_name_says_what_it_leaves_out() {
        let names = [
            "ExpendituresForPropertyPlantAndEquipmentNetOfAssetsUnderLeaseOrSoldWithBuyBack",
            "PaymentsToAcquirePropertyPlantAndEquipmentExcludesAccruedAmount",
            "PurchaseOfEquipmentExcludingAmountsInAccountsPayable",
        ];

        let expected_result = vec![LineSort::Counted; 3];

        let result: Vec<LineSort> = names
            .iter()
            .map(|name| {
                mappings::CAPITAL_EXPENDITURES_WORDS.sort_unclear(name, std::iter::empty(), true)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_an_unclear_line_when_the_filer_says_it_is_something_else() {
        let lines = [
            (
                "PaymentOfOriginationsAndFundingsOfRealEstateLoanInvestments",
                "Originations and fundings of real estate loan investments",
            ),
            (
                "PaymentsToAcquireAssetsInvestingActivities",
                "Investment of cash in Trust Account",
            ),
            (
                "PaymentOfUpfrontFeeInvestingActivities",
                "Payment of upfront fee related to license agreements",
            ),
        ];

        let expected_result = vec![LineSort::NotCounted; 3];

        let result = sorts_of_unclear_lines(&lines);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_an_unclear_line_unclear_when_its_label_can_hide_a_purchase() {
        let lines = [
            (
                "PurchaseOfAssetsFromRelatedParty",
                "Purchase of assets from related party",
            ),
            ("InvestmentInShips", "Investments in ships"),
            (
                "PaymentsToAcquireAssetsInvestingActivities",
                "Purchase of assets, net of cash acquired",
            ),
            ("PaymentsForMiners", "Purchase of cryptocurrency miners"),
            (
                "PaymentsToAcquireAssetsInvestingActivities",
                "Purchase of servers and licenses",
            ),
            (
                "PaymentsToAcquireAssetsInvestingActivities",
                "Purchase of tangible assets and intangible assets",
            ),
            (
                "PaymentsForProceedsFromOtherInvestingActivities",
                "Other investing activities",
            ),
            (
                "OtherCashPayments",
                "Purchase of productive assets and licenses",
            ),
            (
                "PaymentOfOriginationsAndFundingsOfRealEstateLoanInvestments",
                "Acquisitions of real estate and originations of real estate loans",
            ),
            (
                "PurchaseOfBusinessesNetOfPropertySold",
                "Purchase of businesses and property",
            ),
        ];

        let expected_result = vec![LineSort::Unclear; 10];

        let result = sorts_of_unclear_lines(&lines);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_an_unclear_line_unclear_when_its_name_has_a_productive_asset_and_no_label_exists()
     {
        let name = "PurchaseOfBusinessesAndProductiveAssets";

        let expected_result = LineSort::Unclear;

        let result =
            mappings::CAPITAL_EXPENDITURES_WORDS.sort_unclear(name, std::iter::empty(), true);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_an_unclear_line_unclear_when_only_its_first_label_names_a_purchase() {
        let lines = [
            ("PaymentsForMiners", "Purchase of miners and licenses"),
            (
                "PaymentsForProceedsFromOtherInvestingActivities",
                "Purchase of licenses and other equipment",
            ),
        ];

        let expected_result = [LineSort::Unclear, LineSort::Unclear];

        let result = lines.map(|(name, first_label)| {
            let labels = [first_label, "Purchase of licenses, net"];
            mappings::CAPITAL_EXPENDITURES_WORDS.sort_unclear(name, labels.into_iter(), true)
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_every_word_of_the_line_sort_in_lowercase() {
        let words = &mappings::CAPITAL_EXPENDITURES_WORDS;

        let expected_result: Vec<&str> = Vec::new();

        let result: Vec<&str> = [
            words.ignored,
            words.left_out_starts,
            words.other_sections,
            words.cash_in_starts,
            words.net_starts,
            words.counted,
            words.not_counted,
            words.unclear,
            words.known,
            words.general,
            words.other_purchases,
            words.counted_labels,
            words.counted_unclear_labels,
            words.other_labels,
            words.unclear_labels,
            words.vague_labels,
            words.possible_purchases,
            words.own_total_labels,
            words.beside_own_total,
        ]
        .concat()
        .into_iter()
        .filter(|word| word.to_lowercase() != **word)
        .collect();

        assert_eq!(result, expected_result);
    }
}
