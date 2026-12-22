//! # Template Rules
//!
//! Provides the [`TemplateRules`] trait, which a plug-in implements next to [`Taxonomy`] to tell
//! the industry of a filing from its facts.
//!
//! The rules are data. The core runs them, so it names no concept and no industry code of a
//! taxonomy.

use std::ops::RangeInclusive;

use super::Taxonomy;
use crate::core::concept::ConceptName;
use crate::core::filing::IndustryCode;
use crate::core::rule::RuleId;
use crate::core::template::Template;

/// The rules that assign an industry template to a filing.
///
/// A plug-in that cannot tell the industry of a filing does not implement this trait. The last rule
/// has a condition with the test [`TemplateTest::Always`] and no industry codes, so each filing
/// with total assets gets a template. No two rules share a [`RuleId`].
///
/// # Required Traits
///
/// - [`Taxonomy`]: a template carries the release of its plug-in, and the registry routes by the
///   families of the plug-in.
pub trait TemplateRules: Taxonomy {
    /// Returns the rules in the order in which they run. The first match wins.
    fn template_rules(&self) -> &[TemplateRule];

    /// Returns the concept of total assets. Its value sets the balance sheet date and the currency.
    fn total_assets(&self) -> &ConceptName;

    /// Returns the concepts that only a classified balance sheet reports.
    fn classified_concepts(&self) -> &[ConceptName];
}

/// One rule: the template that a filing gets if one of the conditions holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TemplateRule {
    rule: RuleId,
    template: Template,
    any_of: Vec<TemplateCondition>,
}

impl TemplateRule {
    /// Creates a [`TemplateRule`] that matches if one condition of `any_of` holds.
    #[must_use]
    pub const fn new(rule: RuleId, template: Template, any_of: Vec<TemplateCondition>) -> Self {
        Self {
            rule,
            template,
            any_of,
        }
    }

    /// Returns the ID of the rule, for example `us-gaap/template/deposits@1`.
    #[must_use]
    pub const fn rule(&self) -> &RuleId {
        &self.rule
    }

    /// Returns the template that the rule assigns.
    #[must_use]
    pub const fn template(&self) -> Template {
        self.template
    }

    /// Returns the conditions in the order in which they run.
    #[must_use]
    pub fn any_of(&self) -> &[TemplateCondition] {
        &self.any_of
    }
}

/// A test on the facts of a filing, with or without a limit on its industry code.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TemplateCondition {
    test: TemplateTest,
    industry: Option<IndustryCodes>,
}

impl TemplateCondition {
    /// Creates a [`TemplateCondition`] that holds if `test` holds, for every industry code.
    #[must_use]
    pub const fn new(test: TemplateTest) -> Self {
        Self {
            test,
            industry: None,
        }
    }

    /// Creates a [`TemplateCondition`] that holds if `test` holds and the industry code of the
    /// filing is in `industry`.
    #[must_use]
    pub const fn with_industry(test: TemplateTest, industry: IndustryCodes) -> Self {
        Self {
            test,
            industry: Some(industry),
        }
    }

    /// Returns the test on the facts.
    #[must_use]
    pub const fn test(&self) -> &TemplateTest {
        &self.test
    }

    /// Returns the industry codes that the condition needs, or `None` if it holds for each code.
    #[must_use]
    pub const fn industry(&self) -> Option<IndustryCodes> {
        self.industry
    }
}

/// What a condition checks on the facts of a filing.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TemplateTest {
    /// Holds for every filing.
    Always,
    /// Holds if the filing reports the concept at the balance sheet date.
    Reported(ConceptName),
    /// Holds if an amount is a given share of another one. Both limits are inclusive.
    Share {
        /// The amount to compare.
        part: Measure,
        /// The concept that is 100%.
        whole: ConceptName,
        /// The lowest share in percent.
        min_percent: u16,
        /// The highest share in percent, or `None` for no upper limit.
        max_percent: Option<u16>,
    },
}

/// Ranges of industry codes of one scheme, such as `sic` 6200 to 6299 without 6221.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IndustryCodes {
    scheme: &'static str,
    ranges: &'static [RangeInclusive<u16>],
    except: &'static [u16],
}

impl IndustryCodes {
    /// Creates [`IndustryCodes`] from the scheme, the ranges, and the codes that a range holds but
    /// the set does not.
    #[must_use]
    pub const fn new(
        scheme: &'static str,
        ranges: &'static [RangeInclusive<u16>],
        except: &'static [u16],
    ) -> Self {
        Self {
            scheme,
            ranges,
            except,
        }
    }

    /// Returns `true` if `industry` has the scheme of the set and its code is in the set.
    ///
    /// A code that is not a whole number from 0 to 65535 is in no set.
    ///
    /// # Examples
    ///
    /// ```
    /// use xbrl::core::filing::IndustryCode;
    /// use xbrl::core::taxonomy::template::IndustryCodes;
    ///
    /// let brokers = IndustryCodes::new(IndustryCode::SIC_SCHEME, &[6200..=6299], &[6221]);
    /// let commodity_broker = IndustryCode::new(IndustryCode::SIC_SCHEME, "6221")
    ///     .expect("Given a hardcoded scheme and code, the creation should always succeed");
    ///
    /// let expected_result = false;
    ///
    /// let result = brokers.contains(&commodity_broker);
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn contains(&self, industry: &IndustryCode) -> bool {
        industry.scheme() == self.scheme
            && industry.code().parse().is_ok_and(|code: u16| {
                self.ranges.iter().any(|range| range.contains(&code))
                    && !self.except.contains(&code)
            })
    }
}

/// A named amount of a filing, which the filing can report under several concepts.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Measure {
    name: &'static str,
    sums: Vec<Sum>,
}

impl Measure {
    /// Creates a [`Measure`] whose amount is the first sum of `sums` that gives a value.
    #[must_use]
    pub const fn new(name: &'static str, sums: Vec<Sum>) -> Self {
        Self { name, sums }
    }

    /// Returns the name of the amount, for example `PolicyLiabilities`.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Returns the sums in priority order.
    #[must_use]
    pub fn sums(&self) -> &[Sum] {
        &self.sums
    }
}

/// One way to compute the amount of a [`Measure`].
///
/// The sum gives a value if each required concept has a value, and at least one concept of the sum
/// has one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Sum {
    required: Vec<ConceptName>,
    optional: Vec<Vec<ConceptName>>,
}

impl Sum {
    /// Creates a [`Sum`] of every concept of `required` and, per list of `optional`, the first
    /// concept with a value.
    #[must_use]
    pub const fn new(required: Vec<ConceptName>, optional: Vec<Vec<ConceptName>>) -> Self {
        Self { required, optional }
    }

    /// Returns the concepts that must all have a value.
    #[must_use]
    pub fn required(&self) -> &[ConceptName] {
        &self.required
    }

    /// Returns the lists that each add their first concept with a value.
    #[must_use]
    pub fn optional(&self) -> &[Vec<ConceptName>] {
        &self.optional
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::concept::NamespaceFamily;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_template_rule() {
        implements_auto_traits::<TemplateRule>();
    }

    #[test]
    const fn should_implement_auto_traits_for_industry_codes() {
        implements_auto_traits::<IndustryCodes>();
    }

    const BROKERS: IndustryCodes = IndustryCodes::new(
        IndustryCode::SIC_SCHEME,
        &[RangeInclusive::new(6200, 6299)],
        &[6221],
    );

    fn industry(scheme: &str, code: &str) -> IndustryCode {
        IndustryCode::new(scheme, code)
            .expect("Given a hardcoded scheme and code, the creation should always succeed")
    }

    fn concept(name: &str) -> ConceptName {
        let family = NamespaceFamily::new("us-gaap").expect(
            "Given a hardcoded family without whitespace, the creation should always succeed",
        );
        ConceptName::new(family, name).expect(
            "Given a hardcoded local name without a colon, the creation should always succeed",
        )
    }

    #[test]
    fn should_hold_only_the_codes_of_the_range_without_the_exception_for_industry_codes() {
        let codes = ["6199", "6200", "6221", "6299", "6300"]
            .map(|code| industry(IndustryCode::SIC_SCHEME, code));

        let expected_result = [false, true, false, true, false];

        let result = codes.map(|code| BROKERS.contains(&code));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_hold_a_code_when_the_scheme_differs() {
        let code = industry("naics", "6211");

        let expected_result = false;

        let result = BROKERS.contains(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_hold_a_code_when_it_is_not_a_number() {
        let code = industry(IndustryCode::SIC_SCHEME, "62xx");

        let expected_result = false;

        let result = BROKERS.contains(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_test_and_the_codes_when_condition_has_an_industry() {
        let condition = TemplateCondition::with_industry(TemplateTest::Always, BROKERS);

        let expected_result = (&TemplateTest::Always, Some(BROKERS));

        let result = (condition.test(), condition.industry());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_codes_when_condition_has_no_industry() {
        let condition = TemplateCondition::new(TemplateTest::Always);

        let expected_result = (&TemplateTest::Always, None);

        let result = (condition.test(), condition.industry());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_values_of_the_constructor_for_template_rule() {
        let id = RuleId::from_str("us-gaap/template/deposits@1")
            .expect("Given a hardcoded rule ID with a version, the creation should always succeed");
        let conditions = vec![TemplateCondition::new(TemplateTest::Always)];
        let rule = TemplateRule::new(id.clone(), Template::Bank, conditions.clone());

        let expected_result = (&id, Template::Bank, conditions.as_slice());

        let result = (rule.rule(), rule.template(), rule.any_of());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_values_of_the_constructor_for_measure() {
        let sums = vec![Sum::new(vec![concept("Deposits")], Vec::new())];
        let measure = Measure::new("Deposits", sums.clone());

        let expected_result = ("Deposits", sums.as_slice());

        let result = (measure.name(), measure.sums());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_values_of_the_constructor_for_sum() {
        let required = vec![concept("Deposits")];
        let optional = vec![vec![concept("Borrowings")]];
        let sum = Sum::new(required.clone(), optional.clone());

        let expected_result = (required.as_slice(), optional.as_slice());

        let result = (sum.required(), sum.optional());

        assert_eq!(result, expected_result);
    }
}
