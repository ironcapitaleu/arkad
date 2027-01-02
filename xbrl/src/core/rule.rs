//! # Rule
//!
//! Provides [`RuleId`], the ID of the rule that produced a standardized value.

use std::fmt;
use std::str::FromStr;

use super::invalid_value::{InvalidValue, InvalidValueReason, require_token};

/// The ID of a rule in the form `<owner>/<kind>/<name>@<version>`, for example
/// `us-gaap/alias/revenue@1` or `core/dedup/newest-filing@1`.
///
/// The version goes up when the rule itself changes. A new taxonomy release does not change it.
///
/// # Examples
///
/// ```
/// use std::str::FromStr;
///
/// use xbrl::core::rule::RuleId;
///
/// let text = "us-gaap/alias/revenue@1";
///
/// let expected_result = 1;
///
/// let rule = RuleId::from_str(text).expect("Given a hardcoded rule ID in the documented form, the parse should always succeed");
/// let result = rule.version();
///
/// assert_eq!(result, expected_result);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub struct RuleId {
    text: String,
    version: u32,
}

impl RuleId {
    /// The type name that [`InvalidValue`] names when an input breaks a rule.
    const TYPE_NAME: &'static str = "RuleId";

    /// The character between the path and the version, as in `revenue@1`.
    pub const VERSION_SEPARATOR: char = '@';

    /// The character between the owner, the kind, and the name.
    pub const PATH_SEPARATOR: char = '/';

    /// The number of parts of the path: owner, kind, and name.
    pub const PATH_PARTS: usize = 3;

    /// The kind of a rule that picks a concept of an alias list, as in `us-gaap/alias/revenue@1`.
    pub const ALIAS_KIND: &'static str = "alias";

    /// The kind of a rule that picks a narrow part, as in
    /// `us-gaap/narrow-part/interest-expense@2`.
    pub const NARROW_PART_KIND: &'static str = "narrow-part";

    /// The kind of a rule that picks a part that the calculation linkbase of the filer proves to be the whole,
    /// as in `us-gaap/proven-part/revenue@2` and `us-gaap/proven-part/operating-cash-flow@1`. Its value counts as
    /// a filed total.
    pub const PROVEN_PART_KIND: &'static str = "proven-part";

    /// The kind of a rule that puts a proven part in place of a filed total that holds another figure, as in
    /// `us-gaap/replaced-total/net-income-attributable-to-parent@1`. Its value counts as a filed total.
    pub const REPLACED_TOTAL_KIND: &'static str = "replaced-total";

    /// The kind of a rule that takes a line of the balance sheet with another element, as in
    /// `us-gaap/balance-line/cash-and-equivalents@3`. A value with a scope gives way to a filed total. The value has no
    /// scope if the filing shows that the line leaves the extra amount out. A line next to the amount of the entities apart has no
    /// scope if neither its name nor the filing has an extra amount. An extra amount of only these entities does not count.
    pub const BALANCE_LINE_KIND: &'static str = "balance-line";

    /// The kind of a rule that takes a line of the balance sheet less the extra amount that the line holds, as in
    /// `us-gaap/net-balance-line/cash-and-equivalents@1`. Its value counts as a filed total.
    pub const NET_BALANCE_LINE_KIND: &'static str = "net-balance-line";

    /// The kind of a rule that takes the amount of one group of entities of the filer, as in
    /// `us-gaap/entity-split/cash-and-equivalents@2`. A value with a scope gives way to a filed total.
    pub const ENTITY_SPLIT_KIND: &'static str = "entity-split";

    /// The kind of a rule that takes the closing balance of the cash flow statement, if lines of the balance sheet add up to
    /// it, as in `us-gaap/closing-balance/cash-and-equivalents@1`. Its value counts as a filed total.
    pub const CLOSING_BALANCE_KIND: &'static str = "closing-balance";

    /// The kind of a rule that adds the amounts of all groups of entities of the filer, as in
    /// `us-gaap/entity-sum/cash-and-equivalents@1`. A value with a scope gives way to a filed total.
    pub const ENTITY_SUM_KIND: &'static str = "entity-sum";

    /// The kind of a rule that places a line next to a balance, if the balance leaves the line out, as in
    /// `us-gaap/outside-line/deposits-outside-cash@1`. Its value counts as a filed total.
    pub const OUTSIDE_LINE_KIND: &'static str = "outside-line";

    /// The kind of a rule that takes the amount per share of one class of shares, as in
    /// `us-gaap/share-class/earnings-per-share-diluted@2`. Its value has a scope, so it gives way to a filed total.
    pub const SHARE_CLASS_KIND: &'static str = "share-class";

    /// The kind of a rule that takes one filed amount for two concepts, because the label of the filer names both, as in
    /// `us-gaap/shared-amount/earnings-per-share-diluted@1`. Its value counts as a filed total.
    pub const SHARED_AMOUNT_KIND: &'static str = "shared-amount";

    /// The kind of a rule that reverses the sign of a filed amount, because other lines of the filing contradict it, as in
    /// `us-gaap/reversed-sign/pretax-income@1`. Its value counts as a filed total.
    pub const REVERSED_SIGN_KIND: &'static str = "reversed-sign";

    /// The kind of a rule that divides an amount per share by 100, because the filer reports it in cents, as in
    /// `us-gaap/cents/earnings-per-share-basic@1`. Its value counts as a filed total.
    pub const CENTS_KIND: &'static str = "cents";

    /// The kind of a rule that adds the lines of a total, as in `us-gaap/total/revenue@1`.
    pub const LINE_TOTAL_KIND: &'static str = "total";

    /// The kind of a rule that adds the parts of a line of a total that the filing does not report, as in
    /// `us-gaap/parts-total/capital-expenditures@1`.
    pub const PARTS_TOTAL_KIND: &'static str = "parts-total";

    /// The kind of a rule that adds the lines of the calculation linkbase of the filer, as in
    /// `us-gaap/filed-sum/capital-expenditures@1`.
    pub const FILED_SUM_KIND: &'static str = "filed-sum";

    /// The kind of a rule that gives zero, because a complete statement has no such line, as in
    /// `us-gaap/none-reported/capital-expenditures@1`.
    pub const NONE_REPORTED_KIND: &'static str = "none-reported";

    /// The kind of a rule that adds the amounts of the continuing and the discontinued operations, because the filing proves
    /// that they are the parts of a total, as in `us-gaap/proven-sum/operating-cash-flow@1`.
    pub const PROVEN_SUM_KIND: &'static str = "proven-sum";

    /// The start of the kind of a rule whose value the calculation linkbase of the filer confirms, as in
    /// `us-gaap/confirmed-alias/capital-expenditures@1`. The rest of the kind names the rule that gave the value.
    pub const CONFIRMED_KIND_START: &'static str = "confirmed-";

    /// Returns the kind of the rule, for example `alias` for `us-gaap/alias/revenue@1`.
    #[must_use]
    pub fn kind(&self) -> &str {
        self.text
            .split(Self::PATH_SEPARATOR)
            .nth(1)
            .unwrap_or_default()
    }

    /// Returns the rule for a value of this rule that the calculation linkbase of the filer confirms. Its kind
    /// starts with [`RuleId::CONFIRMED_KIND_START`].
    #[must_use]
    pub fn confirmed(&self) -> Self {
        self.with_kind(&format!("{}{}", Self::CONFIRMED_KIND_START, self.kind()))
    }

    /// Returns the rule of the same owner, name, and version with another kind.
    pub(crate) fn with_kind(&self, kind: &str) -> Self {
        let mut parts: Vec<&str> = self.text.split(Self::PATH_SEPARATOR).collect();
        parts[1] = kind;
        Self {
            text: parts.join("/"),
            version: self.version,
        }
    }

    /// Returns the version of the rule.
    #[must_use]
    pub const fn version(&self) -> u32 {
        self.version
    }

    /// Returns the text of the ID.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl FromStr for RuleId {
    type Err = InvalidValue;

    /// Parses a [`RuleId`] from its text form.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidValue`] if the text holds whitespace, lacks `@`, does not hold exactly two `/`, has
    /// an empty part, or has a version that is not plain digits without a leading zero.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        require_token(Self::TYPE_NAME, text)?;
        let invalid = |reason| InvalidValue::new(Self::TYPE_NAME, reason, text);
        let (path, version) = text.rsplit_once(Self::VERSION_SEPARATOR).ok_or_else(|| {
            invalid(InvalidValueReason::MissingSeparator(
                Self::VERSION_SEPARATOR,
            ))
        })?;
        let parts: Vec<&str> = path.split(Self::PATH_SEPARATOR).collect();
        if parts.len() < Self::PATH_PARTS {
            return Err(invalid(InvalidValueReason::MissingSeparator(
                Self::PATH_SEPARATOR,
            )));
        }
        if parts.len() > Self::PATH_PARTS {
            return Err(invalid(InvalidValueReason::ContainsSeparator(
                Self::PATH_SEPARATOR,
            )));
        }
        if parts.iter().any(|part| part.is_empty()) {
            return Err(invalid(InvalidValueReason::Empty));
        }
        // Only plain digits without a leading zero, so one version has one spelling.
        let is_plain = !version.is_empty()
            && version.bytes().all(|byte| byte.is_ascii_digit())
            && !(version.len() > 1 && version.starts_with('0'));
        if !is_plain {
            return Err(invalid(InvalidValueReason::NotANumber));
        }
        let version = version
            .parse()
            .map_err(|_| invalid(InvalidValueReason::OutOfRange))?;
        Ok(Self {
            text: text.to_string(),
            version,
        })
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.text)
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_rule_id() {
        implements_auto_traits::<RuleId>();
    }

    #[test]
    fn should_return_the_kind_for_an_alias_rule() {
        let rule = RuleId::from_str("us-gaap/alias/revenue@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        );

        let expected_result = "alias";

        let result = rule.kind();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_first_rule_in_the_kind_when_a_rule_is_confirmed() {
        let rule = RuleId::from_str("us-gaap/total/capital-expenditures@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        );

        let expected_result = "us-gaap/confirmed-total/capital-expenditures@1";

        let result = rule.confirmed();

        assert_eq!(result.as_str(), expected_result);
    }

    #[test]
    fn should_change_only_the_kind_when_a_rule_gets_another_kind() {
        let rule = RuleId::from_str("us-gaap/part/interest-expense@2").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        );

        let expected_result = RuleId::from_str("us-gaap/narrow-part/interest-expense@2");

        let result = Ok(rule.with_kind(RuleId::NARROW_PART_KIND));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_text_when_rule_id_is_displayed() {
        let text = "core/dedup/newest-filing@1";

        let expected_result = "core/dedup/newest-filing@1";

        let result = RuleId::from_str(text)
            .expect(
                "Given a hardcoded rule ID in the documented form, the parse should always succeed",
            )
            .to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_text_when_version_is_missing() {
        let text = "us-gaap/alias/revenue";

        let expected_result = Err(InvalidValue::new(
            "RuleId",
            InvalidValueReason::MissingSeparator('@'),
            "us-gaap/alias/revenue",
        ));

        let result = RuleId::from_str(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_text_when_kind_is_missing() {
        let text = "us-gaap/revenue@1";

        let expected_result = Err(InvalidValue::new(
            "RuleId",
            InvalidValueReason::MissingSeparator('/'),
            "us-gaap/revenue@1",
        ));

        let result = RuleId::from_str(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_text_when_path_has_four_parts() {
        let text = "a/b/c/d@1";

        let expected_result = Err(InvalidValue::new(
            "RuleId",
            InvalidValueReason::ContainsSeparator('/'),
            "a/b/c/d@1",
        ));

        let result = RuleId::from_str(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_text_when_version_has_a_leading_zero() {
        let text = "us-gaap/alias/revenue@01";

        let expected_result = Err(InvalidValue::new(
            "RuleId",
            InvalidValueReason::NotANumber,
            "us-gaap/alias/revenue@01",
        ));

        let result = RuleId::from_str(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_text_when_version_has_a_plus_sign() {
        let text = "us-gaap/alias/revenue@+1";

        let expected_result = Err(InvalidValue::new(
            "RuleId",
            InvalidValueReason::NotANumber,
            "us-gaap/alias/revenue@+1",
        ));

        let result = RuleId::from_str(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_text_when_version_exceeds_thirty_two_bits() {
        let text = "us-gaap/alias/revenue@4294967296";

        let expected_result = Err(InvalidValue::new(
            "RuleId",
            InvalidValueReason::OutOfRange,
            "us-gaap/alias/revenue@4294967296",
        ));

        let result = RuleId::from_str(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_text_when_version_is_not_a_number() {
        let text = "us-gaap/alias/revenue@one";

        let expected_result = Err(InvalidValue::new(
            "RuleId",
            InvalidValueReason::NotANumber,
            "us-gaap/alias/revenue@one",
        ));

        let result = RuleId::from_str(text);

        assert_eq!(result, expected_result);
    }
}
