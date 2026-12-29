//! # Label File
//!
//! Reads the [`MemberLabel`] and [`LineLabels`] values of the label file `lab.xml` of one SEC filing. A
//! filer without a label file can hold its label links in its schema, so the parser reads the links at any depth.
//!
//! A label file holds label links. Each link has locators that point to elements, label
//! resources, and label arcs from a locator to a label. The parser follows each arc, and keeps the
//! labels of members in the roles of [`LabelRole`], and the labels of the totals and lines of the filed sums and of
//! [`LABELED_ELEMENTS`] in every role but the documentation. It keeps only the language [`LABEL_LANGUAGE`]. It reads no file.

use std::collections::{BTreeMap, HashMap, HashSet};

use roxmltree::{Document, Node};

use crate::adapter::edgar::calculations::concept;
use crate::adapter::edgar::instance::LINK_NAMESPACE;
use crate::adapter::edgar::linkbase::{name, split_href, split_id, xlink};
use crate::core::concept::ConceptName;
use crate::core::filing::FilingId;
use crate::core::line_labels::LineLabels;
use crate::core::member_label::{LabelRole, MemberLabel};
use crate::core::taxonomy::reference::CalculationArc;
use crate::error::parsing::ParseErrorKind;

/// The language of the labels that the parser keeps. The EDGAR Filer Manual requires it on every
/// label of a filing.
pub const LABEL_LANGUAGE: &str = "en-US";

/// The namespace of the `xml:lang` attribute.
const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";

/// The role URI of each role that the parser keeps.
const ROLES: [(&str, LabelRole); 2] = [
    ("http://www.xbrl.org/2003/role/label", LabelRole::Label),
    (
        "http://www.xbrl.org/2003/role/terseLabel",
        LabelRole::TerseLabel,
    ),
];

/// The elements whose labels the parser keeps, also if no filed sum has them.
/// Their labels say if one amount is the basic and the diluted one.
pub const LABELED_ELEMENTS: [&str; 5] = [
    "EarningsPerShareBasic",
    "EarningsPerShareDiluted",
    "NetIncomeLossPerOutstandingLimitedPartnershipUnitBasicNetOfTax",
    "NetIncomeLossPerOutstandingLimitedPartnershipAndGeneralPartnershipUnitBasic",
    "NetIncomeLossNetOfTaxPerOutstandingLimitedPartnershipUnitDiluted",
];

/// The end of the URI of the role that explains an element. Its text is no label of a line.
const DOCUMENTATION_ROLE: &str = "/documentation";

/// The name of a label link.
const LABEL_LINK: &str = "labelLink";

/// The name of an arc from a locator to a label.
const LABEL_ARC: &str = "labelArc";

/// The name of the `xml:lang` attribute.
const LANG: &str = "lang";

/// The labels of one label file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilingLabels {
    /// The labels of the members, sorted by member, then by role.
    pub members: Vec<MemberLabel>,
    /// The labels of the totals and lines of the filed sums, and of [`LABELED_ELEMENTS`].
    pub lines: LineLabels,
}

/// Returns the labels of the members and of the totals and lines of `sums` in `text`, the label file or
/// the schema of the filing `filing`.
///
/// The parser keeps the label of a member if its arc starts at a locator of a member, its role is one of
/// [`LabelRole`], and its `xml:lang` is [`LABEL_LANGUAGE`] in any letter case, as BCP 47 tags
/// are. A member is an element that [`member_name`](crate::core::member_label::member_name) gives
/// a name. If two labels share a member and a role, the label of the first arc counts, with the
/// links in document order and the arcs of a link in document order.
///
/// A total or a line of `sums`, and each of [`LABELED_ELEMENTS`], keeps its label in each role but the documentation. The label file does not say which role the
/// statement shows.
///
/// # Errors
///
/// Returns [`ParseErrorKind::InvalidLabelXml`] if the text is not well-formed XML.
pub fn parse(
    text: &str,
    filing: &FilingId,
    sums: &[CalculationArc],
) -> Result<FilingLabels, ParseErrorKind> {
    let document = Document::parse(text).map_err(|error| ParseErrorKind::InvalidLabelXml {
        filing: filing.clone(),
        reason: error.to_string(),
    })?;
    let elements_of_sums: HashSet<&ConceptName> = sums
        .iter()
        .flat_map(|arc| [&arc.parent, &arc.child])
        .collect();
    let mut members = BTreeMap::new();
    let mut line_labels = Vec::new();
    let links = document
        .descendants()
        .filter(|node| node.has_tag_name((LINK_NAMESPACE, LABEL_LINK)));
    for link in links {
        for (href, role_uri, text) in link_labels(link) {
            if let Some(label) = member_label(href, role_uri, text) {
                members
                    .entry((label.member.clone(), label.role))
                    .or_insert(label);
            }
            if !role_uri.ends_with(DOCUMENTATION_ROLE)
                && let Ok(line) = concept(href, filing)
                && (elements_of_sums.contains(&line)
                    || LABELED_ELEMENTS.contains(&line.local_name()))
            {
                line_labels.push((line, text.to_owned()));
            }
        }
    }
    Ok(FilingLabels {
        members: members.into_values().collect(),
        lines: line_labels.into_iter().collect(),
    })
}

/// Returns the label of the member that `href` points to, or `None` if it is no member or the parser does not keep the
/// role.
fn member_label(href: &str, role_uri: &str, text: &str) -> Option<MemberLabel> {
    let (_, role) = ROLES.iter().find(|(uri, _)| *uri == role_uri)?;
    MemberLabel::of_element(local_name(href), *role, text)
}

/// Returns the `href` of the element, the role, and the text of each label that the arcs of one label link give, in the
/// order of the arcs.
fn link_labels<'a>(link: Node<'a, '_>) -> Vec<(&'a str, &'a str, &'a str)> {
    let mut elements: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut resources: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
    for child in link.children().filter(Node::is_element) {
        let Some(label) = xlink(child, name::LABEL) else {
            continue;
        };
        if child.has_tag_name((LINK_NAMESPACE, name::LOC)) {
            if let Some(element) = xlink(child, name::HREF) {
                elements.entry(label).or_default().push(element);
            }
        } else if child.has_tag_name((LINK_NAMESPACE, name::LABEL))
            && let Some(resource) = resource(child)
        {
            resources.entry(label).or_default().push(resource);
        }
    }
    let arcs = link
        .children()
        .filter(|node| node.has_tag_name((LINK_NAMESPACE, LABEL_ARC)));
    let mut labels = Vec::new();
    for arc in arcs {
        let (Some(from), Some(to)) = (xlink(arc, name::FROM), xlink(arc, name::TO)) else {
            continue;
        };
        let (Some(elements), Some(resources)) = (elements.get(from), resources.get(to)) else {
            continue;
        };
        for element in elements {
            labels.extend(
                resources
                    .iter()
                    .map(|&(role_uri, text)| (*element, role_uri, text)),
            );
        }
    }
    labels
}

/// Returns the role and the text of a label resource, or `None` if it has no role or the parser does not keep its
/// language.
fn resource<'a>(node: Node<'a, '_>) -> Option<(&'a str, &'a str)> {
    let role_uri = xlink(node, name::ROLE)?;
    node.attribute((XML_NAMESPACE, LANG))
        .is_some_and(|lang| lang.eq_ignore_ascii_case(LABEL_LANGUAGE))
        .then(|| (role_uri, node.text().unwrap_or_default()))
}

/// Returns the local name of the element that a locator `href` points to: the ID after `#`,
/// without the prefix before the first `_`.
fn local_name(href: &str) -> &str {
    let id = split_href(href).map_or(href, |(_, id)| id);
    split_id(id).map_or(id, |(_, name)| name)
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;
    use std::str::FromStr;

    use bigdecimal::BigDecimal;
    use pretty_assertions::assert_eq;

    use super::*;

    /// Returns the label file of a filing with one label link that holds `body`.
    fn label_file(body: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<link:linkbase xmlns:link="http://www.xbrl.org/2003/linkbase" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:xml="http://www.w3.org/XML/1998/namespace">
  <link:labelLink xlink:type="extended" xlink:role="http://www.xbrl.org/2003/role/link">
{body}
  </link:labelLink>
</link:linkbase>"#
        )
    }

    /// Returns a locator, an arc, and one label resource per role and language of `labels`.
    fn member(element: &str, labels: &[(&str, &str, &str)]) -> String {
        let resources = labels.iter().fold(String::new(), |mut resources, (role, lang, text)| {
            write!(
                resources,
                r#"<link:label xlink:type="resource" xlink:label="lab_{element}" xlink:role="http://www.xbrl.org/2003/role/{role}" xml:lang="{lang}">{text}</link:label>"#
            )
            .expect("Given a String, a write should never fail");
            resources
        });
        format!(
            r#"<link:loc xlink:type="locator" xlink:href="aapl-20250927.xsd#aapl_{element}" xlink:label="loc_{element}"/>
<link:labelArc xlink:type="arc" xlink:arcrole="http://www.xbrl.org/2003/arcrole/concept-label" xlink:from="loc_{element}" xlink:to="lab_{element}"/>{resources}"#
        )
    }

    fn filing() -> FilingId {
        FilingId::from_str("sec:0000320193-25-000079")
            .expect("Given a hardcoded filing ID, the creation should always succeed")
    }

    fn parsed(text: &str) -> Vec<MemberLabel> {
        parse(text, &filing(), &[])
            .expect("Given a well-formed label file, the parse should succeed")
            .members
    }

    fn label(member: &str, role: LabelRole, text: &str) -> MemberLabel {
        MemberLabel {
            member: member.to_owned(),
            role,
            text: text.to_owned(),
        }
    }

    #[test]
    fn should_give_both_roles_when_the_member_has_a_label_and_a_terse_label() {
        let text = label_file(&member(
            "AmericasSegmentMember",
            &[
                ("terseLabel", "en-US", "Americas"),
                ("label", "en-US", "Americas [Member]"),
            ],
        ));

        let expected_result = vec![
            label("AmericasSegment", LabelRole::Label, "Americas [Member]"),
            label("AmericasSegment", LabelRole::TerseLabel, "Americas"),
        ];

        let result = parsed(&text);

        assert_eq!(result, expected_result);
    }

    /// Returns the labels of `PurchaseOfShips` in `text`, if a filed sum has the line `child`.
    fn line_labels(text: &str, child: &str) -> Vec<String> {
        labels_of(text, "PurchaseOfShips", child)
    }

    /// Returns the labels of `element` in `text`, if the sum `InvestingCashFlow` has the line `child`.
    fn labels_of(text: &str, element: &str, child: &str) -> Vec<String> {
        let line = |name| {
            concept(&format!("aapl-20250927.xsd#aapl_{name}"), &filing())
                .expect("Given a hardcoded locator, the creation should always succeed")
        };
        let sums = [CalculationArc {
            role: "cash".to_owned(),
            parent: line("InvestingCashFlow"),
            child: line(child),
            weight: BigDecimal::from(-1),
        }];
        parse(text, &filing(), &sums)
            .expect("Given a well-formed label file, the parse should succeed")
            .lines
            .of(&line(element))
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn should_give_each_label_but_the_documentation_when_the_element_is_a_line_of_a_sum() {
        let text = label_file(&member(
            "PurchaseOfShips",
            &[
                ("label", "en-US", "Purchase of Ships"),
                ("negatedTerseLabel", "en-US", "Ships"),
                ("documentation", "en-US", "The payment for an acquisition."),
            ],
        ));

        let expected_result = vec!["Purchase of Ships", "Ships"];

        let result = line_labels(&text, "PurchaseOfShips");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_label_when_the_element_is_only_a_total_of_a_sum() {
        let text = label_file(&member(
            "InvestingCashFlow",
            &[("label", "en-US", "Investing Cash Flow")],
        ));

        let expected_result = vec!["Investing Cash Flow"];

        let result = labels_of(&text, "InvestingCashFlow", "PurchaseOfShips");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_label_when_the_element_is_an_amount_per_share_outside_the_sums() {
        let text = label_file(&member(
            "EarningsPerShareBasic",
            &[("label", "en-US", "Basic and diluted")],
        ));

        let expected_result = vec!["Basic and diluted"];

        let result = labels_of(&text, "EarningsPerShareBasic", "PurchaseOfShips");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_line_label_when_the_element_is_no_line_of_a_sum() {
        let text = label_file(&member(
            "PurchaseOfShips",
            &[("label", "en-US", "Purchase of Ships")],
        ));

        let expected_result: Vec<String> = Vec::new();

        let result = line_labels(&text, "PurchaseOfTrucks");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_only_the_label_when_the_member_has_no_terse_label() {
        let text = label_file(&member(
            "EuropeSegmentMember",
            &[
                ("label", "en-US", "Europe"),
                ("documentation", "en-US", "The segment Europe."),
            ],
        ));

        let expected_result = vec![label("EuropeSegment", LabelRole::Label, "Europe")];

        let result = parsed(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_drop_the_label_when_its_language_is_not_en_us() {
        let text = label_file(&member(
            "GreaterChinaSegmentMember",
            &[
                ("label", "de", "Großchina"),
                ("terseLabel", "en-US", "Greater China"),
            ],
        ));

        let expected_result = vec![label(
            "GreaterChinaSegment",
            LabelRole::TerseLabel,
            "Greater China",
        )];

        let result = parsed(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_label_when_its_language_is_en_us_in_lower_case() {
        let text = label_file(&member(
            "JapanSegmentMember",
            &[("label", "en-us", "Japan [Member]")],
        ));

        let expected_result = vec![label("JapanSegment", LabelRole::Label, "Japan [Member]")];

        let result = parsed(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_label_when_the_element_ends_in_domain() {
        let text = label_file(&member(
            "ProductOrServiceDomain",
            &[("label", "en-US", "Product and Service [Domain]")],
        ));

        let expected_result = vec![label(
            "ProductOrService",
            LabelRole::Label,
            "Product and Service [Domain]",
        )];

        let result = parsed(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_label_when_the_element_is_not_a_member() {
        let text = label_file(&member(
            "NetSalesByCategoryTable",
            &[("label", "en-US", "Net Sales by Category [Table]")],
        ));

        let expected_result: Vec<MemberLabel> = Vec::new();

        let result = parsed(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_first_label_when_two_links_label_one_member_in_one_role() {
        let first = label_file(&member(
            "JapanSegmentMember",
            &[("label", "en-US", "Japan")],
        ));
        let second = member("JapanSegmentMember", &[("label", "en-US", "Japan, second")]);
        let text = first.replace(
            "</link:linkbase>",
            &format!(
                r#"<link:labelLink xlink:type="extended" xlink:role="http://www.xbrl.org/2003/role/link">{second}</link:labelLink></link:linkbase>"#
            ),
        );

        let expected_result = vec![label("JapanSegment", LabelRole::Label, "Japan")];

        let result = parsed(&text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_label_xml_when_the_text_is_not_xml() {
        let text = "<link:linkbase";

        let expected_result = Err(ParseErrorKind::InvalidLabelXml {
            filing: filing(),
            reason: "the document does not have a root node".to_owned(),
        });

        let result = parse(text, &filing(), &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_local_name_after_the_prefix_when_the_href_names_a_standard_element() {
        let href = "https://xbrl.fasb.org/us-gaap/2025/elts/us-gaap-2025.xsd#us-gaap_OperatingSegmentsMember";

        let expected_result = "OperatingSegmentsMember";

        let result = local_name(href);

        assert_eq!(result, expected_result);
    }
}
