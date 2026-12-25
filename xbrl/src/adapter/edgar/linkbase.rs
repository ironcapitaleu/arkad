//! # Linkbase
//!
//! Reads the `XLink` attributes of a linkbase, and splits the `href` of a locator.

use roxmltree::Node;

use crate::adapter::edgar::instance::XLINK_NAMESPACE;

/// The element and attribute names of a linkbase.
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

/// Splits a locator `href` into the schema file and the element ID after `#`, or returns `None` if
/// the `href` has no `#`.
pub fn split_href(href: &str) -> Option<(&str, &str)> {
    href.split_once(FRAGMENT_SEPARATOR)
}

/// Splits an element ID into the prefix before the first `_` and the local name after it, or
/// returns `None` if the ID has no `_`.
pub fn split_id(id: &str) -> Option<(&str, &str)> {
    id.split_once(ID_SEPARATOR)
}
