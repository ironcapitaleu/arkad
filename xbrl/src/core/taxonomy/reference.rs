//! # Reference Data
//!
//! Provides the tables a plug-in hands to the core: [`ConceptAliases`], [`PartAliases`],
//! [`LineTotal`], [`ExtensionAlias`], [`CalculationTree`], and [`ElementReference`].
//!
//! The types are records. A plug-in fills them from static data compiled into the binary, so every
//! field is public.

use std::collections::BTreeSet;
use std::fmt;

use bigdecimal::BigDecimal;

use crate::core::concept::ConceptName;
use crate::core::elements::CanonicalElementKind;
use crate::core::filing::EntityId;
use crate::core::release::TaxonomyReleaseId;
use crate::core::rule::RuleId;
use crate::core::scope::Scope;

/// The taxonomy concepts of one standard concept, in priority order, with the ID of the alias rule.
///
/// The first concept that a filing reports wins. A list spans releases, so it bridges renamed
/// concepts, for example `SalesRevenueNet` and `Revenues`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct ConceptAliases {
    /// The standard concept.
    pub element: CanonicalElementKind,
    /// The ID of the alias rule, for example `us-gaap/alias/revenue@1`.
    pub rule: RuleId,
    /// The taxonomy concepts in priority order. Empty if no concept equals the whole standard
    /// concept. Then only the parts and the line total give a value.
    pub concepts: Vec<ConceptName>,
    /// The parts that stand for the whole standard concept when no concept of the list resolves.
    pub parts: Option<PartAliases>,
    /// The lines whose sum stands for the standard concept. [`LineTotal::order`] says whether the sum
    /// comes before the list or after the parts.
    pub line_total: Option<LineTotal>,
    /// The parts whose sum stands for the standard concept if [`ConceptAliases::line_total`] gives no
    /// candidate. The kind of its rule is [`RuleId::PARTS_TOTAL_KIND`], and [`LineTotal::order`] has no
    /// effect.
    pub parts_total: Option<LineTotal>,
    /// The scope of each concept of the list or of the parts that covers less or more than the
    /// standard concept. A concept that is not here covers the full scope.
    pub scopes: Vec<(ConceptName, Scope)>,
    /// The extension concepts of single companies that stand for the standard concept.
    pub extensions: Vec<ExtensionAlias>,
}

/// An extension concept of one company that stands for a standard concept.
///
/// A company defines an extension concept in its own filing, so the name has no meaning for another
/// company. The entry counts only in the filings of `entity`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct ExtensionAlias {
    /// The company that defines the concept.
    pub entity: EntityId,
    /// The local name of the concept. Its family is the ID of the filing, so it differs per filing.
    pub local_name: String,
    /// The ID of the rule, for example `us-gaap/extension/net-investment-income@1`.
    pub rule: RuleId,
}

impl ConceptAliases {
    /// Returns the scope of `concept`, or `None` if it covers the full scope of the standard
    /// concept.
    #[must_use]
    pub fn scope_of(&self, concept: &ConceptName) -> Option<Scope> {
        self.scopes
            .iter()
            .find(|(scoped, _)| scoped == concept)
            .map(|(_, scope)| *scope)
    }
}

/// The parts of a standard concept that stand for the whole if a filing reports no other part.
///
/// A part is a taxonomy concept whose value is one share of the standard concept, for example
/// `StockholdersEquity` for the equity with the noncontrolling interest. If a filing reports the
/// part and none of its other parts in one period, the part equals the whole. The other parts of a
/// part are the concepts that [`PartAliases::other_parts_of`] lists. An other part counts in any
/// dimension of the period, and only with a value other than zero.
///
/// A part can also be one line for the standard concept and its other part, for example the future
/// policy benefits with the unpaid claims. Then a value of the part can be higher than the standard
/// concept.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct PartAliases {
    /// The ID of the part rule, for example `us-gaap/part/equity@1`.
    pub rule: RuleId,
    /// The parts in priority order.
    pub parts: Vec<ConceptName>,
    /// The other parts of the standard concept. If a filing reports one of them in the period, no
    /// part stands for the whole. A part never blocks itself.
    pub other_parts: Vec<ConceptName>,
    /// The other parts of one part only, next to [`PartAliases::other_parts`]. Each entry names the
    /// part and its own other parts.
    pub own_other_parts: Vec<(ConceptName, Vec<ConceptName>)>,
    /// The totals of other parts. A filer can report such a total in place of its other parts. A
    /// total blocks the part only if the filing reports none of the other parts of the part, as
    /// [`PartAliases::other_parts_of`] lists them, in the period, with any value, zero included.
    pub other_part_totals: Vec<ConceptName>,
    /// The parts that give a segment value only if the filing shows that the part is the whole:
    /// the filing reports the part without dimensions in the same span, within 0.5% of the value
    /// of the standard concept without dimensions.
    pub parts_checked_for_segments: Vec<ConceptName>,
    /// The parts that count only with a proof on an axis. Each entry names the part and the axis, as
    /// written in the dimensions of a fact. Such a part must be above zero, and the filing must
    /// report the same value for one member of the axis in the same span. It gives no segment value.
    /// For example, the cost of the treasury shares must also be a line of the statement of equity,
    /// because a note can hold a cumulative cost.
    pub parts_proven_on_axis: Vec<(ConceptName, String)>,
    /// The parts that count only if the filing does not report some concepts at all. Each entry names
    /// the part and those concepts. A value of such a concept stops the part in every period of the
    /// filing, with any length and value, zero included. It also counts in any dimensions, except a
    /// detail of [`PartAliases::detail_axes`]. For example, a 10-Q can report
    /// the cash paid for buybacks only for the year to date, and the cost of the shares also for the
    /// quarter. The cost of the quarter then replaces no missing cash value. A nil value does not count.
    pub parts_only_without: Vec<(ConceptName, Vec<ConceptName>)>,
    /// The axes whose members hold only a detail of the company. A fact on such an axis stops no part of
    /// [`PartAliases::parts_only_without`]. For example, the shares that a company bought from one related
    /// party say nothing about its other buybacks. The fact still stops the part if one of these holds:
    ///
    /// - It has one of [`DetailAxis::whole_members`] on any axis.
    /// - Its amount is above the value of the part.
    /// - The part also has a fact on such an axis, so its value without dimensions can leave out a member.
    pub detail_axes: Vec<DetailAxis>,
    /// The parts that do not replace a higher filed total of an older filing.
    /// [`newest_filing`](crate::core::dedup::newest_filing) gives the rule. Such a part is an
    /// element that filers also report next to the total, for example `InterestExpenseDebt`. A part
    /// that a filer uses as the new name of the total is not in the list, for example
    /// `InterestExpenseNonoperating`.
    pub narrow_parts: Vec<ConceptName>,
}

/// An axis whose members hold only a detail of the company, for [`PartAliases::detail_axes`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct DetailAxis {
    /// The axis, as written in the dimensions of a fact.
    pub axis: String,
    /// The members that are no detail, on this axis and on any other. For example, `NonrelatedParty` holds
    /// the ordinary buybacks.
    pub whole_members: Vec<String>,
}

impl PartAliases {
    /// Returns the ID of the rule that picks `part`: [`PartAliases::rule`], or the same rule with
    /// the kind [`RuleId::NARROW_PART_KIND`] for one of [`PartAliases::narrow_parts`].
    #[must_use]
    pub fn rule_of(&self, part: &ConceptName) -> RuleId {
        if self.narrow_parts.contains(part) {
            self.rule.with_kind(RuleId::NARROW_PART_KIND)
        } else {
            self.rule.clone()
        }
    }

    /// Returns the other parts of `part`: each concept of [`PartAliases::other_parts`], then the
    /// own other parts of `part`. The list leaves out `part` itself.
    pub fn other_parts_of<'a>(
        &'a self,
        part: &'a ConceptName,
    ) -> impl Iterator<Item = &'a ConceptName> {
        let own = self
            .own_other_parts
            .iter()
            .filter(move |(owner, _)| owner == part)
            .flat_map(|(_, others)| others);
        self.other_parts
            .iter()
            .chain(own)
            .filter(move |other| *other != part)
    }
}

/// The lines that a filing reports in place of the total of one standard concept.
///
/// The sum of the lines stands for the standard concept, for example `InterestIncomeExpenseNet`
/// plus `NoninterestIncome` for the net revenue of a bank. The lines count in one period, unit, and
/// set of dimensions. If the filing reports a blocking line, the sum is not the whole.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct LineTotal {
    /// The ID of the line total rule, for example `us-gaap/total/revenue@1`.
    pub rule: RuleId,
    /// The lines that the sum adds, each with the weight 1.
    pub lines: Vec<ConceptName>,
    /// The lines that the sum subtracts, each with the weight -1.
    pub subtracted_lines: Vec<ConceptName>,
    /// The lines that must have a value.
    pub needed_lines: NeededLines,
    /// The replaced parts. Each entry names an upper line and its parts. An upper line is a line
    /// whose value already holds its parts. If a filing reports the upper line with a value other
    /// than zero, the sum leaves out the parts. With [`NeededLines::Each`], the upper line must have a
    /// value, so its parts count only next to an upper line of zero.
    pub replaced_parts: Vec<(ConceptName, Vec<ConceptName>)>,
    /// The blocking lines of the standard concept. If a filing reports one of them in the period, the
    /// sum does not stand for the whole.
    pub blocking_lines: Vec<ConceptName>,
    /// The concepts that stop the sum if the filing reports one of them without dimensions in any period,
    /// with any length and value, zero included. For example, a 10-Q can report property and equipment only for
    /// the year to date, and a part of it in a note for the quarter. The part is then not the whole.
    /// A value of a segment stops the sum only if it is above the sum in the same period.
    pub only_without: Vec<ConceptName>,
    /// The words that mark another purchase under an element of the filer. The name of such an element starts
    /// with `Payment` or contains `Procurement`, and contains one of the words. If the filing reports it with
    /// a length, the unit of the sum, and a value other than zero in any period, the sum does not stand for
    /// the whole. A value of a segment counts only for its own period.
    pub own_payment_words: Vec<&'static str>,
    /// The place of the sum in the order of the resolution.
    pub order: LineTotalOrder,
}

impl LineTotal {
    /// Returns each line that the sum adds, then each line that it subtracts.
    pub fn added_and_subtracted_lines(&self) -> impl Iterator<Item = &ConceptName> {
        self.lines.iter().chain(&self.subtracted_lines)
    }
}

impl ConceptAliases {
    /// Returns the line total, then the parts total.
    pub fn totals(&self) -> impl Iterator<Item = &LineTotal> {
        self.line_total.iter().chain(&self.parts_total)
    }
}

/// The lines of a [`LineTotal`] that must have a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub enum NeededLines {
    /// Each added and each subtracted line, without the replaced parts.
    Each,
    /// At least one added line. The sum leaves out each line without a value.
    AtLeastOne,
    /// The first added line. The sum leaves out each other line without a value.
    First,
    /// At least one of the first added lines, as many as the number says. The sum leaves out each line
    /// without a value.
    OneOfTheFirst(usize),
}

/// The place of a [`LineTotal`] in the order of the resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub enum LineTotalOrder {
    /// The sum wins over the alias list and the parts.
    BeforeAliases,
    /// The sum counts only if no concept of the alias list and no part resolves.
    AfterParts,
}

/// The rule that finds the lines of one standard concept in the calculation linkbase of the filer.
///
/// [`add_filed_sums`](crate::core::filed_sum::add_filed_sums) applies it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct FiledSumRule {
    /// The standard concept.
    pub element: CanonicalElementKind,
    /// The ID of the rule that adds the counted lines, of the kind [`RuleId::FILED_SUM_KIND`].
    pub sum_rule: RuleId,
    /// The ID of the rule for a statement with no counted line, of the kind
    /// [`RuleId::NONE_REPORTED_KIND`].
    pub none_rule: RuleId,
    /// The totals of the section that holds the lines, for example the investing cash flow.
    pub section_totals: Vec<ConceptName>,
    /// The concepts that mark the sum of the whole statement: a parent with one of them as a child.
    pub statement_marks: Vec<ConceptName>,
    /// The words that sort the lines.
    pub words: LineWords,
}

/// The words that sort a line of a filed sum by the name of its element.
///
/// Every word is in lowercase and matches any part of the name in lowercase. So the words sort the elements
/// of the taxonomy and the elements of the filer alike.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct LineWords {
    /// The words that the sort removes from the name first, because they name the section.
    pub ignored: &'static [&'static str],
    /// The words of a line of another section of the statement.
    pub other_sections: &'static [&'static str],
    /// The first words of a line that is always cash in.
    pub cash_in_starts: &'static [&'static str],
    /// The first words of a net line. It begins with a word of `cash_in_starts`, but can be cash out.
    pub net_starts: &'static [&'static str],
    /// The words of a counted line.
    pub counted: &'static [&'static str],
    /// The words that make a line with a counted word unclear.
    pub not_counted: &'static [&'static str],
    /// The words that make any other line unclear.
    pub unclear: &'static [&'static str],
    /// The words of a line that is certainly not counted.
    pub known: &'static [&'static str],
}

/// What the name of a line says about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub enum LineSort {
    /// The line counts for the standard concept.
    Counted,
    /// The line is certainly something else.
    NotCounted,
    /// The name does not say if the line counts, for example "other".
    Unclear,
}

impl LineWords {
    /// Returns `true` if `name`, the local name of an element, is a line of another section of the statement.
    #[must_use]
    pub fn is_other_section(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        self.other_sections.iter().any(|word| name.contains(word))
    }

    /// Returns what `name`, the local name of an element, says about its line. A name with no word of the
    /// lists is unclear.
    #[must_use]
    pub fn sort(&self, name: &str) -> LineSort {
        let mut name = name.to_lowercase();
        for word in self.ignored {
            name = name.replace(word, "");
        }
        let holds = |words: &[&str]| words.iter().any(|word| name.contains(word));
        let starts = |words: &[&str]| words.iter().any(|word| name.starts_with(word));
        if starts(self.cash_in_starts) && !starts(self.net_starts) {
            LineSort::NotCounted
        } else if holds(self.counted) {
            if holds(self.not_counted) {
                LineSort::Unclear
            } else {
                LineSort::Counted
            }
        } else if !holds(self.unclear) && holds(self.known) {
            LineSort::NotCounted
        } else {
            LineSort::Unclear
        }
    }
}

/// One arc of a calculation linkbase: within one role, the parent sums its children, each times its
/// weight.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct CalculationArc {
    /// The role of the calculation link that holds the arc, for example
    /// `http://fasb.org/us-gaap/role/statement/StatementOfIncome`.
    pub role: String,
    /// The total.
    pub parent: ConceptName,
    /// One part of the total.
    pub child: ConceptName,
    /// The weight of the child, usually `1` or `-1`.
    pub weight: BigDecimal,
}

/// The arcs of the calculation linkbases of one release, in all their roles.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize)]
pub struct CalculationTree {
    /// Every arc of the tree.
    pub arcs: Vec<CalculationArc>,
}

impl CalculationTree {
    /// Returns each concept below `root`, in every role, in name order.
    #[must_use]
    pub fn below(&self, root: &ConceptName) -> BTreeSet<ConceptName> {
        let mut found = BTreeSet::new();
        let mut open = vec![root];
        while let Some(parent) = open.pop() {
            for arc in self.arcs.iter().filter(|arc| &arc.parent == parent) {
                if arc.child != *root && found.insert(arc.child.clone()) {
                    open.push(&arc.child);
                }
            }
        }
        found
    }
}

/// The balance type of a monetary element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub enum Balance {
    /// A debit balance, for example an asset or an expense.
    Debit,
    /// A credit balance, for example a liability or a revenue.
    Credit,
}

/// The period type of an element or a value: a point in time or a span of time.
///
/// The taxonomy declares it for each element. A [`Period`](crate::core::period::Period) and a
/// [`StatementKind`](crate::core::statement::StatementKind) each give theirs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub enum PeriodType {
    /// A point in time.
    Instant,
    /// A span of time.
    Duration,
}

impl fmt::Display for PeriodType {
    /// Writes the value of `periodType` in the XBRL specification: `instant` or `duration`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Instant => "instant",
            Self::Duration => "duration",
        })
    }
}

/// The reference data of one element of a release, or of a retired element.
///
/// The record names the release it comes from, because a retired element takes its data from the
/// last release that defined it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct ElementReference {
    /// The element.
    pub concept: ConceptName,
    /// The release the data comes from.
    pub release: TaxonomyReleaseId,
    /// The English standard label.
    pub label: String,
    /// The data type, for example `xbrli:monetaryItemType`.
    pub data_type: String,
    /// The balance type. `None` for an element that is not monetary.
    pub balance: Option<Balance>,
    /// The period type.
    pub period_type: PeriodType,
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::concept::NamespaceFamily;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    fn should_write_the_xbrl_name_when_displaying_a_period_type() {
        let period_types = [PeriodType::Instant, PeriodType::Duration];

        let expected_result = vec!["instant".to_string(), "duration".to_string()];

        let result: Vec<String> = period_types.iter().map(ToString::to_string).collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_the_other_parts_then_the_own_other_parts_without_the_part_for_one_part() {
        let concept = |name: &str| {
            ConceptName::new(
                NamespaceFamily::new("us-gaap").expect(
                    "Given a hardcoded family without whitespace, the creation should always succeed",
                ),
                name,
            )
            .expect("Given a hardcoded local name without a colon, the creation should always succeed")
        };
        let parts = PartAliases {
            rule: RuleId::from_str("us-gaap/part/revenue@1")
                .expect("Given a hardcoded rule ID, the parse should always succeed"),
            parts: vec![
                concept("SalesRevenueGoodsNet"),
                concept("SalesRevenueServicesNet"),
            ],
            other_parts: vec![concept("SalesRevenueGoodsNet"), concept("FeeIncome")],
            own_other_parts: vec![
                (
                    concept("SalesRevenueGoodsNet"),
                    vec![concept("OtherSalesRevenueNet")],
                ),
                (
                    concept("SalesRevenueServicesNet"),
                    vec![concept("InterestIncome")],
                ),
            ],
            other_part_totals: vec![],
            parts_checked_for_segments: vec![],
            narrow_parts: vec![],
            parts_proven_on_axis: vec![],
            parts_only_without: vec![],
            detail_axes: vec![],
        };
        let part = concept("SalesRevenueGoodsNet");

        let expected_result = vec![concept("FeeIncome"), concept("OtherSalesRevenueNet")];

        let result: Vec<ConceptName> = parts.other_parts_of(&part).cloned().collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    const fn should_implement_auto_traits_for_concept_aliases() {
        implements_auto_traits::<ConceptAliases>();
    }

    #[test]
    const fn should_implement_auto_traits_for_line_total() {
        implements_auto_traits::<LineTotal>();
    }

    #[test]
    const fn should_implement_auto_traits_for_extension_alias() {
        implements_auto_traits::<ExtensionAlias>();
    }

    #[test]
    const fn should_implement_auto_traits_for_detail_axis() {
        implements_auto_traits::<DetailAxis>();
    }

    #[test]
    const fn should_implement_auto_traits_for_needed_lines() {
        implements_auto_traits::<NeededLines>();
    }

    #[test]
    const fn should_implement_auto_traits_for_line_total_order() {
        implements_auto_traits::<LineTotalOrder>();
    }

    #[test]
    const fn should_implement_auto_traits_for_calculation_tree() {
        implements_auto_traits::<CalculationTree>();
    }

    #[test]
    const fn should_implement_auto_traits_for_element_reference() {
        implements_auto_traits::<ElementReference>();
    }

    #[test]
    fn should_give_each_concept_of_every_role_once_when_an_arc_leads_back_to_the_root() {
        let concept = |name: &str| {
            NamespaceFamily::new("us-gaap")
                .and_then(|family| ConceptName::new(family, name))
                .expect("Given a hardcoded concept, the creation should always succeed")
        };
        let arc = |role: &str, parent: &str, child: &str| CalculationArc {
            role: role.to_owned(),
            parent: concept(parent),
            child: concept(child),
            weight: BigDecimal::from(1),
        };
        let tree = CalculationTree {
            arcs: vec![
                arc("first", "Assets", "AssetsCurrent"),
                arc("first", "AssetsCurrent", "Cash"),
                arc("second", "Assets", "Goodwill"),
                arc("second", "Goodwill", "Assets"),
                arc("second", "Liabilities", "Deposits"),
            ],
        };
        let root = concept("Assets");

        let expected_result = BTreeSet::from([
            concept("AssetsCurrent"),
            concept("Cash"),
            concept("Goodwill"),
        ]);

        let result = tree.below(&root);

        assert_eq!(result, expected_result);
    }
}
