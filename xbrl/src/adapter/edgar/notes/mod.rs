//! # Notes Parser
//!
//! Maps the rows of one filing of the SEC Financial Statement and Notes data set into
//! [`AsIsFact`] values, one [`Filing`], and the [`MemberLabel`] values of its members.
//!
//! The transform opens the Notes ZIP, splits its tables by `adsh`, and hands this parser the rows of
//! one filing as [`NotesFiling`]. The parser reads no file. Its rules make a Notes row equal to the
//! fact that the instance document of the filing reports.
//!
//! ## Modules
//!
//! - [`row`]: The row types of the Notes tables, and the map of each column into a core type.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::str::FromStr;

use bigdecimal::BigDecimal;

use self::row::{CalRow, DimRow, LineLabelRow, MemberTagRow, NumRow, SubRow, TagRow, TxtRow};
use crate::adapter::edgar::as_is::{
    Candidate, NumberedCopies, number_copies, undeclared_families, unsplit_namespace,
};
use crate::core::concept::{ConceptName, NamespaceFamily};
use crate::core::fact::{
    AsIsFact, Context, Decimals, Dimensions, FactValue, FilingSource, MemberFamilies,
    TaxonomyVersion,
};
use crate::core::filing::Filing;
use crate::core::finding::Finding;
use crate::core::invalid_value::{InvalidValue, InvalidValueReason};
use crate::core::line_labels::LineLabels;
use crate::core::member_label::{LabelRole, MemberLabel, member_name};
use crate::core::period::Period;
use crate::core::taxonomy::reference::CalculationArc;
use crate::core::taxonomy::registry::Registry;
use crate::core::unit::Unit;
use crate::error::parsing::ParseErrorKind;

pub mod row;

/// The rows of one filing of a Notes file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotesFiling {
    /// The `sub` row of the filing.
    pub sub: SubRow,
    /// The `num` rows of the filing.
    pub num: Vec<NumRow>,
    /// The `txt` rows of the filing.
    pub txt: Vec<TxtRow>,
    /// The `dim` rows that the `num` and `txt` rows name through `dimh`. The row of `0x00000000`,
    /// which has no pairs, is one of them.
    pub dim: Vec<DimRow>,
    /// The `tag` rows that the `num` rows name through `tag` and `version`.
    pub tag: Vec<TagRow>,
    /// The `tag` rows of the members that the `dim` rows name, at most one per member.
    pub members: Vec<MemberTagRow>,
    /// The `cal` rows of each group with a US GAAP total of the investing cash flow, the operating income, the pretax
    /// income, the net income available to common shareholders, another net income that starts from the net income of all owners, or the total of the liabilities and the equity as a parent, or with a total of the operating cash flow, the income tax, or cash with restricted cash as a child. The rows also hold each group in
    /// which a line of `AssetsCurrent` or `Assets` has `Cash` in its name. The rows are in the order of `grp` and `arc`. Empty if the filing has no such group, as in an IFRS filing.
    pub cal: Vec<CalRow>,
    /// The `pre` rows of the cash flow statement, the income statement, the statement of comprehensive income, and the balance sheet whose tag is a total or a line in [`NotesFiling::cal`].
    pub line_labels: Vec<LineLabelRow>,
}

/// The as-is facts, the filing, and the findings of one Notes filing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotesFacts {
    /// One fact per `num` row, then one per `txt` row, in the order of the rows, without the rows
    /// that repeat a fact.
    pub facts: Vec<AsIsFact>,
    /// The filing, from the `sub` row.
    pub filing: Filing,
    /// One finding per row the parser dropped, then one per undeclared family.
    pub findings: Vec<Finding>,
    /// The label of each member of [`NotesFiling::members`], in the role [`LabelRole::Label`], in
    /// the order of the rows.
    pub member_labels: Vec<MemberLabel>,
    /// One arc per row of [`NotesFiling::cal`], in the order of the rows. The role is the number of the
    /// group. Empty if one of the rows breaks a rule of a core type, because a sum without one of its lines can
    /// hide a payment.
    pub filed_sums: Vec<CalculationArc>,
    /// The labels of [`NotesFiling::line_labels`]. A row that breaks a rule of a core type gives none.
    pub line_labels: LineLabels,
    /// The `num` and `txt` rows the parser read.
    pub rows_in: u64,
    /// The rows that repeat a fact of an earlier row, and that give no fact and no finding.
    pub duplicate_rows: u64,
}

/// Parses the rows of one Notes filing into as-is facts, one filing, and findings.
///
/// - The registry splits the `version` of each row into a family and a taxonomy version. A `version` equal to
///   the accession number marks an extension: its family and version are the filing ID. Any other
///   `version` keeps its fact with the full `version` as family and version, and gives one
///   [`Finding::UndeclaredFamily`].
/// - A `num` or `txt` row that breaks a rule of a core type gives a [`Finding::UnmappedRow`] and no fact.
/// - If a `cal` row breaks a rule of a core type, the filing has no filed sums. This gives no finding.
/// - Rows equal in value, `decimals`, and every key field are one fact. `copy_rank` numbers the
///   other rows of one key in `iprx` order, then in the order of the rows.
///
/// # Errors
///
/// Returns [`ParseErrorKind::InvalidSubmissionRow`] if the `sub` row breaks a rule of a core type.
pub fn parse(rows: &NotesFiling, registry: &Registry<'_>) -> Result<NotesFacts, ParseErrorKind> {
    let filing = rows
        .sub
        .filing()
        .map_err(|source| ParseErrorKind::InvalidSubmissionRow {
            adsh: rows.sub.adsh.clone(),
            source,
        })?;
    let parser = Parser {
        filing: &filing,
        adsh: &rows.sub.adsh,
        registry,
        dims: rows
            .dim
            .iter()
            .map(|dim| (dim.dimh.as_str(), dim))
            .collect(),
        per_share: rows
            .tag
            .iter()
            .filter(|tag| tag.is_per_share())
            .map(|tag| (tag.tag.as_str(), tag.version.as_str()))
            .collect(),
        member_families: HashMap::new(),
    };
    let parser = Parser {
        member_families: member_families(&rows.members, &parser),
        ..parser
    };
    let mut findings = Vec::new();
    let mut candidates = Vec::new();
    let mut rows_in = 0;
    let fact_rows = rows
        .num
        .iter()
        .map(|row| row as &dyn FactRow)
        .chain(rows.txt.iter().map(|row| row as &dyn FactRow));
    for row in fact_rows {
        rows_in += 1;
        match parser.candidate(row) {
            Ok(candidate) => candidates.push(candidate),
            Err(reason) => findings.push(parser.unmapped(row, reason)),
        }
    }
    let NumberedCopies {
        facts,
        overflow,
        duplicate_rows,
    } = number_copies(candidates);
    findings.extend(
        overflow
            .into_iter()
            .map(|(row, reason)| parser.unmapped(row, reason)),
    );
    findings.extend(undeclared_families(&filing.id, registry, &facts));
    let filed_sums = rows
        .cal
        .iter()
        .map(|row| parser.arc(row))
        .collect::<Result<_, _>>()
        .unwrap_or_default();
    let line_labels = rows
        .line_labels
        .iter()
        .filter_map(|row| {
            Some((
                parser.element(&row.tag, &row.version).ok()?,
                row.plabel.clone(),
            ))
        })
        .collect();
    Ok(NotesFacts {
        facts,
        filing,
        findings,
        member_labels: member_labels(&rows.members),
        filed_sums,
        line_labels,
        rows_in,
        duplicate_rows,
    })
}

/// Returns the label of each member row, in the role [`LabelRole::Label`]. A row whose tag is not a
/// member or whose `tlabel` is empty gives no label.
fn member_labels(members: &[MemberTagRow]) -> Vec<MemberLabel> {
    members
        .iter()
        .filter_map(|row| MemberLabel::of_element(&row.tag, LabelRole::Label, &row.tlabel))
        .collect()
}

/// Returns the namespace family of each member row, under the member name that the `dim` rows
/// hold: the tag without its suffix `Member` or `Domain`, as [`member_name`] gives it. A tag
/// without such a suffix gives no family. A row of the filing gives the filing ID. A row whose
/// `version` the registry does not split keeps its full `version`.
fn member_families(
    members: &[MemberTagRow],
    parser: &Parser<'_>,
) -> HashMap<String, NamespaceFamily> {
    members
        .iter()
        .filter_map(|row| {
            let member = member_name(&row.tag)?;
            let (family, _) = parser.family(&row.version, row.is_custom()).ok()?;
            Some((member.to_owned(), family))
        })
        .collect()
}

struct Parser<'a> {
    filing: &'a Filing,
    adsh: &'a str,
    registry: &'a Registry<'a>,
    dims: HashMap<&'a str, &'a DimRow>,
    per_share: HashSet<(&'a str, &'a str)>,
    member_families: HashMap<String, NamespaceFamily>,
}

impl Parser<'_> {
    fn candidate<'r>(
        &self,
        row: &'r dyn FactRow,
    ) -> Result<Candidate<u32, &'r dyn FactRow>, InvalidValue> {
        let (concept, taxonomy_version) = self.concept(row)?;
        let per_share = self.per_share.contains(&(row.tag(), row.version()));
        let (unit, value, decimals) = row.content(per_share)?;
        let dimensions = row.dimensions(&self.dims)?;
        let member_families =
            MemberFamilies::new(dimensions.iter().filter_map(|(axis, member)| {
                self.member_families
                    .get(member)
                    .map(|family| (axis, family.clone()))
            }));
        let fact = AsIsFact {
            source: FilingSource {
                filing: self.filing.id.clone(),
                filed: self.filing.filed,
                accepted: self.filing.accepted,
            },
            context: Context {
                entity: self.filing.entity.clone(),
                period: row.period()?,
                dimensions,
                member_families,
            },
            concept,
            taxonomy_version: Some(taxonomy_version),
            unit,
            value,
            decimals,
            copy_rank: 0,
            footnotes: row.footnotes(),
        };
        Ok(Candidate {
            order: row.copy_index()?,
            row,
            fact,
        })
    }

    fn concept(&self, row: &dyn FactRow) -> Result<(ConceptName, TaxonomyVersion), InvalidValue> {
        let (family, version) = self.family(row.version(), row.version() == self.adsh)?;
        Ok((ConceptName::new(family, row.tag())?, version))
    }

    /// Splits a Notes `version` into a family and a taxonomy version. An extension gives the
    /// filing ID as both.
    fn family(
        &self,
        version: &str,
        is_extension: bool,
    ) -> Result<(NamespaceFamily, TaxonomyVersion), InvalidValue> {
        match self.registry.split_notes_version(version) {
            Some(split) if !is_extension => Ok(split),
            _ => unsplit_namespace(version, is_extension, &self.filing.id),
        }
    }

    /// Returns the concept of a tag of the `cal` or the `pre` table.
    fn element(&self, tag: &str, version: &str) -> Result<ConceptName, InvalidValue> {
        let (family, _) = self.family(version, version == self.adsh)?;
        ConceptName::new(family, tag)
    }

    /// Returns the arc of one `cal` row.
    fn arc(&self, row: &CalRow) -> Result<CalculationArc, InvalidValue> {
        Ok(CalculationArc {
            role: row.grp.clone(),
            parent: self.element(&row.ptag, &row.pversion)?,
            child: self.element(&row.ctag, &row.cversion)?,
            weight: BigDecimal::from_str(&row.negative).map_err(|_| {
                InvalidValue::new(
                    "CalculationArc",
                    InvalidValueReason::NotANumber,
                    &row.negative,
                )
            })?,
        })
    }

    fn unmapped(&self, row: &dyn FactRow, reason: InvalidValue) -> Finding {
        Finding::UnmappedRow {
            filing: self.filing.id.clone(),
            row: row.to_string(),
            reason,
        }
    }
}

/// A `num` or `txt` row. Both tables share the key columns of a fact. The content differs.
trait FactRow: fmt::Display {
    fn tag(&self) -> &str;
    fn version(&self) -> &str;
    fn period(&self) -> Result<Period, InvalidValue>;
    fn dimensions(&self, dims: &HashMap<&str, &DimRow>) -> Result<Dimensions, InvalidValue>;
    fn copy_index(&self) -> Result<u32, InvalidValue>;
    fn footnotes(&self) -> Vec<String>;
    /// Returns the unit, the value, and the precision.
    fn content(&self, per_share: bool) -> Result<Content, InvalidValue>;
}

/// The unit, the value, and the precision of a fact.
type Content = (Option<Unit>, FactValue, Option<Decimals>);

impl FactRow for NumRow {
    fn tag(&self) -> &str {
        &self.tag
    }

    fn version(&self) -> &str {
        &self.version
    }

    fn period(&self) -> Result<Period, InvalidValue> {
        self.period()
    }

    fn dimensions(&self, dims: &HashMap<&str, &DimRow>) -> Result<Dimensions, InvalidValue> {
        self.dimensions(dims)
    }

    fn copy_index(&self) -> Result<u32, InvalidValue> {
        self.copy_index()
    }

    fn footnotes(&self) -> Vec<String> {
        self.footnotes()
    }

    fn content(&self, per_share: bool) -> Result<Content, InvalidValue> {
        Ok((Some(self.unit(per_share)?), self.value()?, self.decimals()?))
    }
}

impl FactRow for TxtRow {
    fn tag(&self) -> &str {
        &self.tag
    }

    fn version(&self) -> &str {
        &self.version
    }

    fn period(&self) -> Result<Period, InvalidValue> {
        self.period()
    }

    fn dimensions(&self, dims: &HashMap<&str, &DimRow>) -> Result<Dimensions, InvalidValue> {
        self.dimensions(dims)
    }

    fn copy_index(&self) -> Result<u32, InvalidValue> {
        self.copy_index()
    }

    fn footnotes(&self) -> Vec<String> {
        self.footnotes()
    }

    /// A text fact has no unit and no precision.
    fn content(&self, _per_share: bool) -> Result<Content, InvalidValue> {
        Ok((None, self.value(), None))
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::concept::NamespaceFamily;
    use crate::core::fact::FactValue;
    use crate::core::filing::FilingId;
    use crate::core::invalid_value::InvalidValueReason;
    use crate::tests::fixtures::sample_taxonomy::{FakeTaxonomy, declaration, plugin};

    const ADSH: &str = "0000000001-26-000001";

    fn us_gaap() -> FakeTaxonomy {
        plugin(
            "us-gaap/2026",
            vec![declaration(
                "us-gaap",
                "http://fasb.org/us-gaap/{release}",
                true,
            )],
        )
    }

    fn num_row(tag: &str, version: &str, iprx: &str, value: &str) -> NumRow {
        NumRow {
            tag: tag.to_owned(),
            version: version.to_owned(),
            ddate: "20260930".to_owned(),
            qtrs: "1".to_owned(),
            uom: "USD".to_owned(),
            dimh: "0x00000000".to_owned(),
            iprx: iprx.to_owned(),
            value: value.to_owned(),
            durp: "0.0".to_owned(),
            datp: "0.0".to_owned(),
            dcml: "-6".to_owned(),
            ..NumRow::default()
        }
    }

    fn notes_filing(num: Vec<NumRow>) -> NotesFiling {
        NotesFiling {
            sub: SubRow {
                adsh: ADSH.to_owned(),
                cik: "1".to_owned(),
                form: "10-Q".to_owned(),
                filed: "20261029".to_owned(),
                ..SubRow::default()
            },
            num,
            txt: vec![],
            dim: vec![DimRow {
                dimh: "0x00000000".to_owned(),
                segments: String::new(),
                segt: "0".to_owned(),
            }],
            tag: vec![TagRow {
                tag: "EarningsPerShareBasic".to_owned(),
                version: "us-gaap/2026".to_owned(),
                datatype: "perShare".to_owned(),
            }],
            members: vec![],
            cal: vec![],
            line_labels: vec![],
        }
    }

    fn cal_row(child: (&str, &str), weight: &str) -> CalRow {
        CalRow {
            grp: "4".to_owned(),
            arc: "1".to_owned(),
            negative: weight.to_owned(),
            ptag: "NetCashProvidedByUsedInInvestingActivities".to_owned(),
            pversion: "us-gaap/2026".to_owned(),
            ctag: child.0.to_owned(),
            cversion: child.1.to_owned(),
        }
    }

    fn filing_id() -> FilingId {
        FilingId::new("sec", ADSH)
            .expect("Given a hardcoded source and ID, the creation should always succeed")
    }

    fn family(text: &str) -> NamespaceFamily {
        NamespaceFamily::new(text).expect(
            "Given a hardcoded family without whitespace, the creation should always succeed",
        )
    }

    fn registry(plugin: &FakeTaxonomy) -> Registry<'_> {
        Registry::new(vec![plugin])
            .expect("Given one plug-in with one family, the creation should always succeed")
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_notes_filing() {
        implements_auto_traits::<NotesFiling>();
    }

    #[test]
    const fn should_implement_auto_traits_for_notes_facts() {
        implements_auto_traits::<NotesFacts>();
    }

    #[test]
    fn should_give_one_arc_with_the_family_of_the_filing_when_the_child_is_an_extension() {
        let rows = NotesFiling {
            cal: vec![cal_row(("PurchaseOfShips", ADSH), "-1")],
            ..notes_filing(vec![])
        };
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = vec![CalculationArc {
            role: "4".to_owned(),
            parent: ConceptName::new(
                family("us-gaap"),
                "NetCashProvidedByUsedInInvestingActivities",
            )
            .expect("Given a hardcoded local name, the creation should always succeed"),
            child: ConceptName::new(family(&filing_id().to_string()), "PurchaseOfShips")
                .expect("Given a hardcoded local name, the creation should always succeed"),
            weight: BigDecimal::from(-1),
        }];

        let result = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .filed_sums;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_label_of_the_line_when_the_child_is_an_extension() {
        let rows = NotesFiling {
            line_labels: vec![LineLabelRow {
                tag: "PurchaseOfShips".to_owned(),
                version: ADSH.to_owned(),
                plabel: "Ships".to_owned(),
            }],
            ..notes_filing(vec![])
        };
        let plugin = us_gaap();
        let registry = registry(&plugin);
        let line = ConceptName::new(family(&filing_id().to_string()), "PurchaseOfShips")
            .expect("Given a hardcoded local name, the creation should always succeed");

        let expected_result = LineLabels::from_iter([(line, "Ships".to_owned())]);

        let result = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .line_labels;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_arc_when_the_weight_of_one_row_is_no_number() {
        let rows = NotesFiling {
            cal: vec![
                cal_row(("PaymentsToAcquireInvestments", "us-gaap/2026"), "-1"),
                cal_row(("PurchaseOfShips", ADSH), "x"),
            ],
            ..notes_filing(vec![])
        };
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = Vec::new();

        let result = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .filed_sums;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_number_copies_in_iprx_order_when_one_key_has_two_values() {
        let num = vec![
            num_row("Revenues", "us-gaap/2026", "1", "200.0000"),
            num_row("Revenues", "us-gaap/2026", "0", "100.0000"),
        ];
        let rows = notes_filing(num);
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = vec![1, 0];

        let result: Vec<u16> = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .facts
            .iter()
            .map(|fact| fact.copy_rank)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_one_fact_when_two_rows_are_equal_in_value_and_decimals() {
        let num = vec![
            num_row("Revenues", "us-gaap/2026", "0", "100.0000"),
            num_row("Revenues", "us-gaap/2026", "1", "100.0000"),
        ];
        let rows = notes_filing(num);
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = 1;

        let result = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .facts
            .len();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_one_duplicate_row_when_two_rows_are_equal_in_value_and_decimals() {
        let num = vec![
            num_row("Revenues", "us-gaap/2026", "0", "100.0000"),
            num_row("Revenues", "us-gaap/2026", "1", "100.0000"),
        ];
        let rows = notes_filing(num);
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = 1;

        let result = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .duplicate_rows;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_every_num_row_as_a_row_in_when_two_rows_repeat_a_fact() {
        let num = vec![
            num_row("Revenues", "us-gaap/2026", "0", "100.0000"),
            num_row("Revenues", "us-gaap/2026", "1", "100.0000"),
        ];
        let rows = notes_filing(num);
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = 2;

        let result = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .rows_in;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_a_nil_fact_when_the_value_is_empty() {
        let num = vec![NumRow {
            dcml: "-32768".to_owned(),
            ..num_row("CommitmentsAndContingencies", "us-gaap/2026", "0", "")
        }];
        let rows = notes_filing(num);
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = vec![(FactValue::Nil, None)];

        let result: Vec<_> = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.decimals))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_restore_shares_when_the_tag_row_names_a_per_share_tag() {
        let num = vec![num_row(
            "EarningsPerShareBasic",
            "us-gaap/2026",
            "0",
            "1.9500",
        )];
        let rows = notes_filing(num);
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = vec!["USD/shares".to_owned()];

        let result: Vec<String> = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .facts
            .iter()
            .filter_map(|fact| fact.unit.as_ref().map(ToString::to_string))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_one_label_per_member_row_when_the_filing_has_member_rows() {
        let members = vec![
            MemberTagRow {
                tag: "AmericasSegmentMember".to_owned(),
                version: ADSH.to_owned(),
                custom: "1".to_owned(),
                tlabel: "Americas".to_owned(),
            },
            MemberTagRow {
                tag: "OperatingSegmentsMember".to_owned(),
                version: "us-gaap/2026".to_owned(),
                custom: "0".to_owned(),
                tlabel: "Operating Segments".to_owned(),
            },
            MemberTagRow {
                tag: "EuropeSegmentMember".to_owned(),
                version: ADSH.to_owned(),
                custom: "1".to_owned(),
                tlabel: String::new(),
            },
        ];
        let rows = NotesFiling {
            members,
            ..notes_filing(vec![])
        };
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = vec![
            MemberLabel {
                member: "AmericasSegment".to_owned(),
                role: LabelRole::Label,
                text: "Americas".to_owned(),
            },
            MemberLabel {
                member: "OperatingSegments".to_owned(),
                role: LabelRole::Label,
                text: "Operating Segments".to_owned(),
            },
        ];

        let result = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .member_labels;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_each_member_its_family_when_the_filing_has_member_rows() {
        let num = vec![
            NumRow {
                dimh: "0x0000000a".to_owned(),
                ..num_row("CommonStockSharesOutstanding", "us-gaap/2026", "0", "100")
            },
            NumRow {
                dimh: "0x0000000b".to_owned(),
                ..num_row("CommonStockSharesOutstanding", "us-gaap/2026", "0", "100")
            },
            NumRow {
                dimh: "0x0000000c".to_owned(),
                ..num_row("CommonStockSharesOutstanding", "us-gaap/2026", "0", "200")
            },
        ];
        let dim = vec![
            DimRow {
                dimh: "0x0000000a".to_owned(),
                segments: "ClassOfStock=CapitalClassC;".to_owned(),
                segt: "0".to_owned(),
            },
            DimRow {
                dimh: "0x0000000b".to_owned(),
                segments: "ClassOfStock=CommonClassC;".to_owned(),
                segt: "0".to_owned(),
            },
            DimRow {
                dimh: "0x0000000c".to_owned(),
                segments: "ClassOfStock=UnlistedClass;".to_owned(),
                segt: "0".to_owned(),
            },
        ];
        let members = vec![
            MemberTagRow {
                tag: "CapitalClassCMember".to_owned(),
                version: ADSH.to_owned(),
                custom: "1".to_owned(),
                tlabel: "Capital Class C".to_owned(),
            },
            MemberTagRow {
                tag: "CommonClassCMember".to_owned(),
                version: "us-gaap/2026".to_owned(),
                custom: "0".to_owned(),
                tlabel: "Common Class C".to_owned(),
            },
        ];
        let rows = NotesFiling {
            dim,
            members,
            ..notes_filing(num)
        };
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = vec![
            Some(filing_id().to_string()),
            Some("us-gaap".to_owned()),
            None,
        ];

        let result: Vec<Option<String>> = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .facts
            .iter()
            .map(|fact| {
                fact.context
                    .member_families
                    .get("ClassOfStock")
                    .map(ToString::to_string)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_split_the_version_when_the_registry_declares_the_family() {
        let num = vec![num_row("Revenues", "us-gaap/2026", "0", "100.0000")];
        let rows = notes_filing(num);
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = vec![(
            "us-gaap:Revenues".to_owned(),
            Some("us-gaap/2026".to_owned()),
        )];

        let result: Vec<(String, Option<String>)> = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .facts
            .iter()
            .map(|fact| {
                let version = fact.taxonomy_version.as_ref().map(ToString::to_string);
                (fact.concept.to_string(), version)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_use_the_filing_id_as_family_and_version_when_the_version_is_the_accession_number() {
        let num = vec![num_row("CovenantRatio", ADSH, "0", "3.5000")];
        let rows = notes_filing(num);
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = vec![(
            "sec:0000000001-26-000001:CovenantRatio".to_owned(),
            Some("sec:0000000001-26-000001".to_owned()),
        )];

        let result: Vec<(String, Option<String>)> = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .facts
            .iter()
            .map(|fact| {
                let version = fact.taxonomy_version.as_ref().map(ToString::to_string);
                (fact.concept.to_string(), version)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_facts_and_give_one_finding_when_a_family_is_undeclared() {
        let num = vec![
            num_row("Exposure", "xyz/2027", "0", "1.0000"),
            num_row("Limit", "xyz/2027", "0", "2.0000"),
        ];
        let rows = notes_filing(num);
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = (
            2,
            vec![Finding::UndeclaredFamily {
                filing: filing_id(),
                family: family("xyz/2027"),
            }],
        );

        let notes_facts = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed");
        let result = (notes_facts.facts.len(), notes_facts.findings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_drop_the_row_and_give_a_finding_when_ddate_is_not_a_date() {
        let num = vec![NumRow {
            ddate: "2026-09-30".to_owned(),
            ..num_row("Revenues", "us-gaap/2026", "0", "100.0000")
        }];
        let rows = notes_filing(num);
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = (
            0,
            vec![Finding::UnmappedRow {
                filing: filing_id(),
                row: "num.tsv Revenues us-gaap/2026 2026-09-30 1 USD 0x00000000 0".to_owned(),
                reason: InvalidValue::new(
                    "NumRow",
                    InvalidValueReason::NotADate("%Y%m%d"),
                    "2026-09-30",
                ),
            }],
        );

        let notes_facts = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed");
        let result = (notes_facts.facts.len(), notes_facts.findings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_text_fact_with_no_unit_and_no_decimals_when_a_txt_row_is_mapped() {
        let txt = TxtRow {
            tag: "DocumentType".to_owned(),
            version: "dei/2026".to_owned(),
            ddate: "20260930".to_owned(),
            qtrs: "1".to_owned(),
            dimh: "0x00000000".to_owned(),
            iprx: "0".to_owned(),
            value: "10-Q".to_owned(),
            srclen: "4".to_owned(),
            durp: "0.0".to_owned(),
            datp: "0.0".to_owned(),
            ..TxtRow::default()
        };
        let rows = NotesFiling {
            txt: vec![txt],
            ..notes_filing(vec![])
        };
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = vec![(None, FactValue::Text("10-Q".to_owned()), None)];

        let result: Vec<_> = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .facts
            .into_iter()
            .map(|fact| (fact.unit, fact.value, fact.decimals))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_txt_table_in_the_finding_when_a_txt_row_has_no_dim_row() {
        let txt = TxtRow {
            tag: "DocumentType".to_owned(),
            version: "dei/2026".to_owned(),
            ddate: "20260930".to_owned(),
            qtrs: "1".to_owned(),
            dimh: "0xff".to_owned(),
            iprx: "0".to_owned(),
            durp: "0.0".to_owned(),
            datp: "0.0".to_owned(),
            ..TxtRow::default()
        };
        let rows = NotesFiling {
            txt: vec![txt],
            ..notes_filing(vec![])
        };
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = vec![Finding::UnmappedRow {
            filing: filing_id(),
            row: "txt.tsv DocumentType dei/2026 20260930 1 0xff 0".to_owned(),
            reason: InvalidValue::new(
                "TxtRow",
                InvalidValueReason::NoMatchingRow("dim.tsv"),
                "0xff",
            ),
        }];

        let result = parse(&rows, &registry)
            .expect("Given a valid sub row, the parse should always succeed")
            .findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_the_filing_when_the_sub_row_has_no_valid_cik() {
        let mut rows = notes_filing(vec![]);
        rows.sub.cik = "CIK1".to_owned();
        let plugin = us_gaap();
        let registry = registry(&plugin);

        let expected_result = "[InvalidSubmissionRow] Invalid sub row of the Notes filing '0000000001-26-000001', Caused by: [InvalidValue] Invalid 'SubRow', Reason: 'The value is not a number', Input: 'CIK1'";

        let result = parse(&rows, &registry)
            .expect_err("Given a CIK with letters, the parse should always fail")
            .to_string();

        assert_eq!(result, expected_result);
    }
}
