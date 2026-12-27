//! # Calculation File
//!
//! Reads the [`CalculationArc`] values of the calculation file `cal.xml` of one SEC filing.
//!
//! A calculation file holds calculation links. Each link has locators that point to elements, and
//! arcs that join the locator of a total to the locator of one of its parts. A filing without a
//! `_cal.xml` can hold the links in its schema file, so the parser reads the links at any depth of
//! the text. It reads no file.

use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use bigdecimal::BigDecimal;
use roxmltree::{Document, Node};

use crate::adapter::edgar::instance::LINK_NAMESPACE;
use crate::adapter::edgar::linkbase::{name, split_href, split_id, xlink};
use crate::core::concept::{ConceptName, NamespaceFamily};
use crate::core::filing::FilingId;
use crate::core::taxonomy::reference::CalculationArc;
use crate::error::parsing::ParseErrorKind;

/// The name of a calculation link.
const CALCULATION_LINK: &str = "calculationLink";

/// The name of an arc from a total to one of its parts.
const CALCULATION_ARC: &str = "calculationArc";

/// The name of the attribute that says if an arc counts or cancels another one.
const USE: &str = "use";

/// The value of [`USE`] of an arc that cancels another one.
const PROHIBITED: &str = "prohibited";

/// The name of the attribute that holds the place of an arc among the arcs of its parent.
const ORDER: &str = "order";

/// The value of [`ORDER`] of an arc without the attribute.
const DEFAULT_ORDER: &str = "1";

/// The name of the attribute that holds the weight of an arc.
const WEIGHT: &str = "weight";

/// The text that an absolute `href` holds, as in `https://xbrl.fasb.org/us-gaap/2026/elts/...`.
const SCHEME_SEPARATOR: &str = "://";

/// Returns the arcs of the calculation file `text` of the filing `filing`.
///
/// - The role of an arc is the role of its link.
/// - An element of a schema file with a relative `href` is an extension of the filer. Its family is
///   the filing ID, as [`instance::parse`](crate::adapter::edgar::instance::parse) gives it. The
///   family of any other element is the prefix of its ID, for example `us-gaap`. If no plug-in
///   declares that family, its facts hold the full URI as family, so the two do not match.
/// - The arcs stand in the order of their `order` attribute, also across links, because two links can have one role.
///   Arcs with the same `order` stand in document order.
///   [`add_proven_parts`](crate::core::proven_part::add_proven_parts) reads this order.
/// - An arc that repeats an earlier arc in role, parent, child, and weight counts once.
///
/// The arcs are complete, or the parse fails. A sum that misses a line can look as if the filer
/// reports no such line. A text without a calculation link gives no arc and no error.
///
/// # Errors
///
/// Returns [`ParseErrorKind::InvalidCalculationFile`] if the text is not well-formed XML, or if a
/// link, a locator, or an arc breaks one of these rules:
///
/// - A link has a role.
/// - An arc names a label that a locator of its link has, at both ends.
/// - A locator has a label and an `href`. If an arc names the locator, the `href` points to an
///   element ID with a prefix and a local name.
/// - An arc has a weight that is a decimal number. Its `order`, if it has one, is a decimal number.
/// - No arc has the `use` value `prohibited`. Such an arc cancels another one.
pub fn parse(text: &str, filing: &FilingId) -> Result<Vec<CalculationArc>, ParseErrorKind> {
    let invalid = |reason: String| ParseErrorKind::InvalidCalculationFile {
        filing: filing.clone(),
        reason,
    };
    let document = Document::parse(text).map_err(|error| invalid(error.to_string()))?;
    let links = document
        .descendants()
        .filter(|node| node.has_tag_name((LINK_NAMESPACE, CALCULATION_LINK)));
    let mut arcs = Vec::new();
    for link in links {
        arcs.extend(link_arcs(link, filing).map_err(invalid)?);
    }
    arcs.sort_by(|(left, _), (right, _)| left.cmp(right));
    let mut seen = HashSet::new();
    Ok(arcs
        .into_iter()
        .map(|(_, arc)| arc)
        .filter(|arc| seen.insert(arc.clone()))
        .collect())
}

/// Returns the arcs of one calculation link, each with the number of its `order` attribute, or the rule that the link
/// breaks.
fn link_arcs(
    link: Node<'_, '_>,
    filing: &FilingId,
) -> Result<Vec<(BigDecimal, CalculationArc)>, String> {
    let role = xlink(link, name::ROLE).ok_or("a calculation link has no role")?;
    let elements = elements(link)?;
    let concepts = |arc: Node<'_, '_>, end: &str| {
        let label = xlink(arc, end).ok_or_else(|| format!("an arc has no '{end}'"))?;
        elements
            .get(label)
            .ok_or_else(|| format!("no locator has the label '{label}'"))?
            .iter()
            .map(|href| concept(href, filing))
            .collect::<Result<Vec<ConceptName>, String>>()
    };
    let mut arcs = Vec::new();
    for arc in link
        .children()
        .filter(|node| node.has_tag_name((LINK_NAMESPACE, CALCULATION_ARC)))
    {
        if arc.attribute(USE) == Some(PROHIBITED) {
            return Err("an arc is prohibited".to_owned());
        }
        let weight = arc.attribute(WEIGHT).ok_or("an arc has no weight")?;
        let weight = BigDecimal::from_str(weight)
            .map_err(|_| format!("the weight '{weight}' is not a number"))?;
        let order = arc.attribute(ORDER).unwrap_or(DEFAULT_ORDER);
        let order = BigDecimal::from_str(order)
            .map_err(|_| format!("the order '{order}' is not a number"))?;
        let children = concepts(arc, name::TO)?;
        for parent in concepts(arc, name::FROM)? {
            arcs.extend(children.iter().map(|child| {
                let arc = CalculationArc {
                    role: role.to_owned(),
                    parent: parent.clone(),
                    child: child.clone(),
                    weight: weight.clone(),
                };
                (order.clone(), arc)
            }));
        }
    }
    Ok(arcs)
}

/// Returns the `href` values of the locators of a link by their label, or the rule that a locator
/// breaks.
fn elements<'a>(link: Node<'a, '_>) -> Result<HashMap<&'a str, Vec<&'a str>>, String> {
    let mut elements: HashMap<&str, Vec<&str>> = HashMap::new();
    for locator in link
        .children()
        .filter(|node| node.has_tag_name((LINK_NAMESPACE, name::LOC)))
    {
        let label = xlink(locator, name::LABEL).ok_or("a locator has no label")?;
        let href = xlink(locator, name::HREF).ok_or("a locator has no href")?;
        elements.entry(label).or_default().push(href);
    }
    Ok(elements)
}

/// Returns the concept that a locator `href` points to, or the rule that the `href` breaks.
pub(super) fn concept(href: &str, filing: &FilingId) -> Result<ConceptName, String> {
    let (schema, prefix, name) = split_href(href)
        .and_then(|(schema, id)| split_id(id).map(|(prefix, name)| (schema, prefix, name)))
        .filter(|(_, prefix, name)| !prefix.is_empty() && !name.is_empty())
        .ok_or_else(|| format!("the locator '{href}' names no element"))?;
    let family = if schema.contains(SCHEME_SEPARATOR) {
        prefix.to_owned()
    } else {
        filing.to_string()
    };
    NamespaceFamily::new(family)
        .and_then(|family| ConceptName::new(family, name))
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const ROLE: &str = "http://www.apple.com/role/CASHFLOWS";
    const US_GAAP: &str = "https://xbrl.fasb.org/us-gaap/2026/elts/us-gaap-2026.xsd#us-gaap_";
    const EXTENSION: &str = "aapl-20250927.xsd#aapl_";
    const FILING: &str = "sec:0000320193-25-000079";

    fn filing() -> FilingId {
        FilingId::from_str(FILING)
            .expect("Given a hardcoded filing ID, the creation should always succeed")
    }

    fn concept_name(family: &str, name: &str) -> ConceptName {
        let family = NamespaceFamily::new(family)
            .expect("Given a hardcoded family, the creation should always succeed");
        ConceptName::new(family, name)
            .expect("Given a hardcoded name, the creation should always succeed")
    }

    /// Returns the calculation link with the role [`ROLE`] that holds `body`.
    fn link(body: &str) -> String {
        format!(
            r#"<link:calculationLink xmlns:link="http://www.xbrl.org/2003/linkbase" xmlns:xlink="http://www.w3.org/1999/xlink" xlink:type="extended" xlink:role="{ROLE}">{body}</link:calculationLink>"#
        )
    }

    fn locator(label: &str, href: &str) -> String {
        format!(r#"<link:loc xlink:type="locator" xlink:href="{href}" xlink:label="{label}"/>"#)
    }

    fn arc(from: &str, to: &str, weight: &str) -> String {
        format!(
            r#"<link:calculationArc order="1" weight="{weight}" xlink:arcrole="http://www.xbrl.org/2003/arcrole/summation-item" xlink:from="{from}" xlink:to="{to}" xlink:type="arc"/>"#
        )
    }

    /// Returns the locators of an investing total with the label `total` and of the element `part`
    /// with the label `part`.
    fn locators(part: &str) -> String {
        locator(
            "total",
            &format!("{US_GAAP}NetCashProvidedByUsedInInvestingActivities"),
        ) + &locator("part", part)
    }

    /// Returns the arc from the investing total to `child` with the weight -1.
    fn investing_arc(child: ConceptName) -> CalculationArc {
        CalculationArc {
            role: ROLE.to_owned(),
            parent: concept_name("us-gaap", "NetCashProvidedByUsedInInvestingActivities"),
            child,
            weight: BigDecimal::from(-1),
        }
    }

    fn invalid(reason: &str) -> Result<Vec<CalculationArc>, ParseErrorKind> {
        Err(ParseErrorKind::InvalidCalculationFile {
            filing: filing(),
            reason: reason.to_owned(),
        })
    }

    #[test]
    fn should_give_the_prefix_as_family_when_the_locator_names_a_standard_element() {
        let part = format!("{US_GAAP}PaymentsToAcquirePropertyPlantAndEquipment");
        let text = link(&(locators(&part) + &arc("total", "part", "-1.0")));

        let expected_result = Ok(vec![investing_arc(concept_name(
            "us-gaap",
            "PaymentsToAcquirePropertyPlantAndEquipment",
        ))]);

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_filing_id_as_family_when_the_locator_names_an_extension() {
        let part = format!("{EXTENSION}PaymentsForStores");
        let text = link(&(locators(&part) + &arc("total", "part", "-1.0")));

        let expected_result = Ok(vec![investing_arc(concept_name(
            FILING,
            "PaymentsForStores",
        ))]);

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_link_when_the_schema_file_holds_it() {
        let link = link(&(locators("#aapl_PaymentsForStores") + &arc("total", "part", "-1.0")));
        let text = format!(
            r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:annotation><xs:appinfo>{link}</xs:appinfo></xs:annotation></xs:schema>"#
        );

        let expected_result = Ok(vec![investing_arc(concept_name(
            FILING,
            "PaymentsForStores",
        ))]);

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_one_arc_when_the_link_repeats_the_arc() {
        let part = format!("{EXTENSION}PaymentsForStores");
        let text = link(
            &(locators(&part) + &arc("total", "part", "-1.0") + &arc("total", "part", "-1.0")),
        );

        let expected_result = Ok(vec![investing_arc(concept_name(
            FILING,
            "PaymentsForStores",
        ))]);

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_arcs_by_their_order_when_the_document_order_differs() {
        let part = format!("{EXTENSION}PaymentsForStores");
        let other = format!("{EXTENSION}PaymentsForShips");
        let last = arc("total", "part", "-1.0").replace("order=\"1\"", "order=\"10\"");
        let first = arc("total", "other", "-1.0").replace("order=\"1\"", "order=\"9\"");
        let text = link(&(locators(&part) + &locator("other", &other) + &last + &first));

        let expected_result = Ok(vec![
            investing_arc(concept_name(FILING, "PaymentsForShips")),
            investing_arc(concept_name(FILING, "PaymentsForStores")),
        ]);

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_arcs_by_their_order_when_two_links_have_one_role() {
        let part = format!("{EXTENSION}PaymentsForStores");
        let other = format!("{EXTENSION}PaymentsForShips");
        let last = arc("total", "part", "-1.0").replace("order=\"1\"", "order=\"2\"");
        let first = arc("total", "other", "-1.0");
        let links = link(&(locators(&part) + &last))
            + &link(&(locators(&part) + &locator("other", &other) + &first));
        let text = format!("<linkbase>{links}</linkbase>");

        let expected_result = Ok(vec![
            investing_arc(concept_name(FILING, "PaymentsForShips")),
            investing_arc(concept_name(FILING, "PaymentsForStores")),
        ]);

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_order_is_not_a_number() {
        let part = format!("{EXTENSION}PaymentsForStores");
        let text = link(
            &(locators(&part)
                + &arc("total", "part", "-1.0").replace("order=\"1\"", "order=\"first\"")),
        );

        let expected_result = invalid("the order 'first' is not a number");

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_arc_when_the_schema_file_holds_no_link() {
        let text = r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"/>"#;

        let expected_result = Ok(Vec::new());

        let result = parse(text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_text_is_not_xml() {
        let text = "<link:linkbase";

        let expected_result = invalid("the document does not have a root node");

        let result = parse(text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_no_locator_has_the_label_of_the_child() {
        let part = format!("{EXTENSION}PaymentsForStores");
        let text = link(&(locators(&part) + &arc("total", "other", "-1.0")));

        let expected_result = invalid("no locator has the label 'other'");

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_locator_names_only_a_file() {
        let text = link(&(locators("aapl_20250927.xsd") + &arc("total", "part", "-1.0")));

        let expected_result = invalid("the locator 'aapl_20250927.xsd' names no element");

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_weight_is_not_a_number() {
        let part = format!("{EXTENSION}PaymentsForStores");
        let text = link(&(locators(&part) + &arc("total", "part", "minus one")));

        let expected_result = invalid("the weight 'minus one' is not a number");

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_element_id_has_no_prefix() {
        let text = link(&(locators("aapl-20250927.xsd#_Stores") + &arc("total", "part", "-1.0")));

        let expected_result = invalid("the locator 'aapl-20250927.xsd#_Stores' names no element");

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_link_has_no_role() {
        let text = link("").replace(&format!(r#" xlink:role="{ROLE}""#), "");

        let expected_result = invalid("a calculation link has no role");

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_locator_has_no_href() {
        let text = link(r#"<link:loc xlink:type="locator" xlink:label="part"/>"#);

        let expected_result = invalid("a locator has no href");

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_locator_has_no_label() {
        let text = link(&locator("part", EXTENSION).replace(r#" xlink:label="part""#, ""));

        let expected_result = invalid("a locator has no label");

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_arc_has_no_weight() {
        let part = format!("{EXTENSION}PaymentsForStores");
        let text = link(
            &(locators(&part) + &arc("total", "part", "-1.0").replace(r#" weight="-1.0""#, "")),
        );

        let expected_result = invalid("an arc has no weight");

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_arc_has_no_child() {
        let part = format!("{EXTENSION}PaymentsForStores");
        let text = link(
            &(locators(&part) + &arc("total", "part", "-1.0").replace(r#" xlink:to="part""#, "")),
        );

        let expected_result = invalid("an arc has no 'to'");

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_arc_is_prohibited() {
        let part = format!("{EXTENSION}PaymentsForStores");
        let text = link(
            &(locators(&part)
                + &arc("total", "part", "-1.0").replace(" order", r#" use="prohibited" order"#)),
        );

        let expected_result = invalid("an arc is prohibited");

        let result = parse(&text, &filing());

        assert_eq!(result, expected_result);
    }
}
