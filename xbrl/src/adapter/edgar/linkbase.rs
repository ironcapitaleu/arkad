//! # Linkbase
//!
//! What the parsers of the label file and of the calculation file of one SEC filing share: how a
//! locator names an element, and how to read an `XLink` attribute.

use roxmltree::Node;

use crate::adapter::edgar::instance::XLINK_NAMESPACE;

/// The element and attribute names of both files.
pub mod name {
    pub const LOC: &str = "loc";
    pub const LABEL: &str = "label";
    pub const HREF: &str = "href";
    pub const ROLE: &str = "role";
    pub const FROM: &str = "from";
    pub const TO: &str = "to";
}

/// The character before the element ID in the `href` of a locator, as in `#aapl_EuropeMember`.
const FRAGMENT_SEPARATOR: char = '#';

/// The character between the prefix and the local name in an element ID, as in
/// `us-gaap_OperatingSegmentsMember`.
const ID_SEPARATOR: char = '_';

/// Returns the `XLink` attribute `name` of the node.
pub fn xlink<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attribute((XLINK_NAMESPACE, name))
}

/// Splits a locator `href` into the schema file and the element ID after `#`. An `href` without
/// `#` gives an empty schema file.
pub fn split_href(href: &str) -> (&str, &str) {
    href.split_once(FRAGMENT_SEPARATOR).unwrap_or(("", href))
}

/// Splits an element ID into the prefix before the first `_` and the local name after it, or
/// returns `None` if the ID has no `_`.
pub fn split_id(id: &str) -> Option<(&str, &str)> {
    id.split_once(ID_SEPARATOR)
}
