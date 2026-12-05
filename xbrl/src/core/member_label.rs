//! # Member Label
//!
//! Provides [`MemberLabel`], the label that a filing gives one member of an axis, and its
//! [`LabelRole`].
//!
//! A member keeps the name that the dimensions of a fact hold: the local name without the suffix
//! `Member` or `Domain`, as in `AmericasSegment`. So a reader joins a label to the dimensions of a
//! fact by the name alone.

use std::fmt;
use std::str::FromStr;

use super::invalid_value::{InvalidValue, InvalidValueReason};

/// The suffixes of an explicit member that the SEC drops. The first that matches is dropped.
pub const MEMBER_SUFFIXES: [&str; 2] = ["Member", "Domain"];

/// Returns the member name of the element `element`: the local name without the first suffix of
/// [`MEMBER_SUFFIXES`] that matches. Returns `None` if no suffix matches, or if the element is only
/// the suffix.
///
/// # Examples
///
/// ```
/// use xbrl::core::member_label::member_name;
///
/// let element = "ProductDomain";
///
/// let expected_result = Some("Product");
///
/// let result = member_name(element);
///
/// assert_eq!(result, expected_result);
/// ```
#[must_use]
pub fn member_name(element: &str) -> Option<&str> {
    MEMBER_SUFFIXES
        .iter()
        .find_map(|suffix| element.strip_suffix(suffix))
        .filter(|member| !member.is_empty())
}

/// The role of a label: which of the labels of one element it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LabelRole {
    /// The standard label, role `http://www.xbrl.org/2003/role/label`.
    Label,
    /// The short label, role `http://www.xbrl.org/2003/role/terseLabel`.
    TerseLabel,
}

impl LabelRole {
    /// Every role, in declaration order.
    pub const ALL: [Self; 2] = [Self::Label, Self::TerseLabel];

    /// Returns the last segment of the role URI: `label` or `terseLabel`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Label => "label",
            Self::TerseLabel => "terseLabel",
        }
    }
}

impl fmt::Display for LabelRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LabelRole {
    type Err = InvalidValue;

    /// Parses the name that [`LabelRole`] displays, for example `terseLabel`.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidValue`] with [`InvalidValueReason::NoMatchingName`] if no role has the
    /// input as its name.
    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|role| role.as_str() == input)
            .ok_or_else(|| {
                InvalidValue::new(
                    "LabelRole",
                    InvalidValueReason::NoMatchingName("label role"),
                    input,
                )
            })
    }
}

/// The label that one filing gives one member of an axis, in one role.
///
/// # Examples
///
/// ```
/// use xbrl::core::member_label::{LabelRole, MemberLabel};
///
/// let element = "AmericasSegmentMember";
///
/// let expected_result = Some(MemberLabel {
///     member: "AmericasSegment".to_owned(),
///     role: LabelRole::Label,
///     text: "Americas".to_owned(),
/// });
///
/// let result = MemberLabel::of_element(element, LabelRole::Label, " Americas ");
///
/// assert_eq!(result, expected_result);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemberLabel {
    /// The member, as the dimensions of a fact name it, for example `AmericasSegment`.
    pub member: String,
    /// The role of the label.
    pub role: LabelRole,
    /// The text of the label, for example `Americas`.
    pub text: String,
}

impl MemberLabel {
    /// Returns the label of the element `element` in the role `role`, or `None` if the element is
    /// not a member or the text holds only whitespace.
    ///
    /// The element is the local name, without a prefix. A member is an element that
    /// [`member_name`] gives a name. The label keeps that name, and the text without leading and
    /// trailing whitespace.
    #[must_use]
    pub fn of_element(element: &str, role: LabelRole, text: &str) -> Option<Self> {
        let member = member_name(element)?;
        let text = text.trim();
        (!text.is_empty()).then(|| Self {
            member: member.to_owned(),
            role,
            text: text.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_member_label() {
        implements_auto_traits::<MemberLabel>();
    }

    #[test]
    fn should_give_no_label_when_the_element_is_not_a_member() {
        let element = "BusinessSegmentsAxis";

        let expected_result = None;

        let result = MemberLabel::of_element(element, LabelRole::Label, "Segments");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_name_without_domain_when_the_element_ends_in_domain() {
        let element = "ProductOrServiceDomain";

        let expected_result = Some(MemberLabel {
            member: "ProductOrService".to_owned(),
            role: LabelRole::Label,
            text: "Product and Service".to_owned(),
        });

        let result = MemberLabel::of_element(element, LabelRole::Label, "Product and Service");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_label_when_the_element_is_only_the_suffix() {
        let element = "Member";

        let expected_result = None;

        let result = MemberLabel::of_element(element, LabelRole::Label, "Member");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_label_when_the_text_holds_only_whitespace() {
        let text = " \n\t";

        let expected_result = None;

        let result = MemberLabel::of_element("EuropeSegmentMember", LabelRole::TerseLabel, text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_parse_each_role_back_when_the_input_is_its_name() {
        let names = ["label", "terseLabel"];

        let expected_result = vec![Ok(LabelRole::Label), Ok(LabelRole::TerseLabel)];

        let result: Vec<Result<LabelRole, InvalidValue>> =
            names.into_iter().map(LabelRole::from_str).collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_no_role_has_the_input_as_its_name() {
        let input = "verboseLabel";

        let expected_result = Err(InvalidValue::new(
            "LabelRole",
            InvalidValueReason::NoMatchingName("label role"),
            "verboseLabel",
        ));

        let result = LabelRole::from_str(input);

        assert_eq!(result, expected_result);
    }
}
