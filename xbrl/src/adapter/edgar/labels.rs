//! # Label File
//!
//! Reads the [`MemberLabel`] values of the label file `lab.xml` of one SEC filing.
//!
//! A label file holds label links. Each link has locators that point to elements, label
//! resources, and label arcs from a locator to a label. The parser follows each arc, and keeps the
//! labels of members in the roles of [`LabelRole`] and in the language [`LABEL_LANGUAGE`]. It
//! reads no file.

use std::collections::{BTreeMap, HashMap};

use roxmltree::{Document, Node};

use crate::adapter::edgar::instance::{LINK_NAMESPACE, XLINK_NAMESPACE};
use crate::core::filing::FilingId;
use crate::core::member_label::{LabelRole, MemberLabel};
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

/// The element and attribute names this module reads.
mod name {
    pub const LABEL_LINK: &str = "labelLink";
    pub const LOC: &str = "loc";
    pub const LABEL: &str = "label";
    pub const LABEL_ARC: &str = "labelArc";
    pub const HREF: &str = "href";
    pub const ROLE: &str = "role";
    pub const FROM: &str = "from";
    pub const TO: &str = "to";
    pub const LANG: &str = "lang";
}

/// The character before the element ID in the `href` of a locator, as in `#aapl_EuropeMember`.
const FRAGMENT_SEPARATOR: char = '#';

/// The character between the prefix and the local name in an element ID, as in
/// `us-gaap_OperatingSegmentsMember`.
const ID_SEPARATOR: char = '_';

/// Returns the labels of the members of the label file `text` of the filing `filing`, sorted by
/// member, then by role.
///
/// The parser keeps a label if its arc starts at a locator of a member, its role is one of
/// [`LabelRole`], and its `xml:lang` is [`LABEL_LANGUAGE`] in any letter case, as BCP 47 tags
/// are. A member is an element that [`member_name`](crate::core::member_label::member_name) gives
/// a name. If two labels share a member and a role, the label of the first arc counts, with the
/// links in document order and the arcs of a link in document order.
///
/// # Errors
///
/// Returns [`ParseErrorKind::InvalidLabelXml`] if the text is not well-formed XML.
pub fn parse(text: &str, filing: &FilingId) -> Result<Vec<MemberLabel>, ParseErrorKind> {
    let document = Document::parse(text).map_err(|error| ParseErrorKind::InvalidLabelXml {
        filing: filing.clone(),
        reason: error.to_string(),
    })?;
    let mut labels = BTreeMap::new();
    let links = document
        .descendants()
        .filter(|node| node.has_tag_name((LINK_NAMESPACE, name::LABEL_LINK)));
    for link in links {
        for label in link_labels(link) {
            labels
                .entry((label.member.clone(), label.role))
                .or_insert(label);
        }
    }
    Ok(labels.into_values().collect())
}

/// Returns the member labels that the arcs of one label link give, in the order of the arcs.
fn link_labels(link: Node<'_, '_>) -> Vec<MemberLabel> {
    let mut elements: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut resources: HashMap<&str, Vec<(LabelRole, &str)>> = HashMap::new();
    for child in link.children().filter(Node::is_element) {
        let Some(label) = xlink(child, name::LABEL) else {
            continue;
        };
        if child.has_tag_name((LINK_NAMESPACE, name::LOC)) {
            if let Some(element) = xlink(child, name::HREF).map(local_name) {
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
        .filter(|node| node.has_tag_name((LINK_NAMESPACE, name::LABEL_ARC)));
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
                    .filter_map(|&(role, text)| MemberLabel::of_element(element, role, text)),
            );
        }
    }
    labels
}

/// Returns the role and the text of a label resource, or `None` if the parser does not keep its
/// role or its language.
fn resource<'a>(node: Node<'a, '_>) -> Option<(LabelRole, &'a str)> {
    let role_uri = xlink(node, name::ROLE)?;
    let (_, role) = ROLES.iter().find(|(uri, _)| *uri == role_uri)?;
    node.attribute((XML_NAMESPACE, name::LANG))
        .is_some_and(|lang| lang.eq_ignore_ascii_case(LABEL_LANGUAGE))
        .then(|| (*role, node.text().unwrap_or_default()))
}

/// Returns the `XLink` attribute `name` of the node.
fn xlink<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attribute((XLINK_NAMESPACE, name))
}

/// Returns the local name of the element that a locator `href` points to: the ID after `#`,
/// without the prefix before the first `_`.
fn local_name(href: &str) -> &str {
    let id = href
        .split_once(FRAGMENT_SEPARATOR)
        .map_or(href, |(_, id)| id);
    id.split_once(ID_SEPARATOR).map_or(id, |(_, name)| name)
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;
    use std::str::FromStr;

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
        parse(text, &filing()).expect("Given a well-formed label file, the parse should succeed")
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

        let result = parse(text, &filing());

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
