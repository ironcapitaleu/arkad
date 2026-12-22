//! # Template
//!
//! Provides the industry [`Template`] of a filing: which required concepts, roll-up groups, and
//! checks fit its statements.

use super::elements::CanonicalElementKind;
use super::elements::roll_up::{Group, Weight};
use super::elements::statement;
use super::taxonomy::named_variants;

named_variants! {
    /// The industry whose statement layout a filing follows.
    ///
    /// The template says which rules of the standardized layer fit the filing. It never changes
    /// which standard concepts the filing resolves.
    #[non_exhaustive]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum Template {
        /// A company that sells goods or services, and each company that no other template fits.
        Industrial => "industrial",
        /// A company that funds itself with deposits.
        Bank => "bank",
        /// A company that carries insurance risk.
        Insurer => "insurer",
        /// A company that trades securities for its customers and for itself.
        BrokerDealer => "broker_dealer",
        /// A company that owns real estate as an investment.
        RealEstate => "real_estate",
    }
    all: "Every template, in the order of the variants.",
    as_str: "Returns the name of the template in snake case, such as `broker_dealer`.",
}

impl Template {
    /// Returns the concepts that a filing of the template must fill, next to the required concepts
    /// of every filing. No template has one.
    #[must_use]
    pub const fn required_concepts(self) -> &'static [CanonicalElementKind] {
        &[]
    }

    /// Returns the roll-up groups of the template: those of [`statement::groups`], then its own. No
    /// template has a group of its own.
    pub fn groups(self) -> impl Iterator<Item = &'static Group> {
        statement::groups()
    }

    /// Returns the checks between standard concepts that hold only for the template. No template has
    /// one.
    #[must_use]
    pub const fn checks(self) -> &'static [TemplateCheck] {
        &[]
    }
}

/// A signed sum of standard concepts that equals another concept, or is at most that concept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TemplateCheck {
    name: &'static str,
    terms: &'static [(CanonicalElementKind, Weight)],
    relation: Relation,
    whole: CanonicalElementKind,
}

impl TemplateCheck {
    /// Creates a [`TemplateCheck`] that compares the sum of `terms` with `whole`.
    #[must_use]
    pub const fn new(
        name: &'static str,
        terms: &'static [(CanonicalElementKind, Weight)],
        relation: Relation,
        whole: CanonicalElementKind,
    ) -> Self {
        Self {
            name,
            terms,
            relation,
            whole,
        }
    }

    /// Returns the name of the check in kebab case, for example `bank-pretax-income`.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Returns the concepts of the sum, each with its sign.
    #[must_use]
    pub const fn terms(&self) -> &'static [(CanonicalElementKind, Weight)] {
        self.terms
    }

    /// Returns how the sum relates to the whole.
    #[must_use]
    pub const fn relation(&self) -> Relation {
        self.relation
    }

    /// Returns the concept that the sum is compared with.
    #[must_use]
    pub const fn whole(&self) -> CanonicalElementKind {
        self.whole
    }
}

/// How the sum of a [`TemplateCheck`] relates to its whole.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Relation {
    /// The sum equals the whole.
    Equal,
    /// The sum is at most the whole.
    AtMost,
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::elements::BalanceSheetConcept;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_template() {
        implements_auto_traits::<Template>();
    }

    #[test]
    const fn should_implement_auto_traits_for_template_check() {
        implements_auto_traits::<TemplateCheck>();
    }

    #[test]
    fn should_return_the_snake_case_name_for_every_template() {
        let templates = Template::ALL;

        let expected_result = [
            "industrial",
            "bank",
            "insurer",
            "broker_dealer",
            "real_estate",
        ];

        let result = templates.map(Template::as_str);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_its_parts_when_template_check_is_created() {
        const TERMS: &[(CanonicalElementKind, Weight)] =
            &[(BalanceSheetConcept::Liabilities.element(), Weight::Plus)];
        let whole = BalanceSheetConcept::Assets.element();
        let check = TemplateCheck::new("liabilities-in-assets", TERMS, Relation::AtMost, whole);

        let expected_result = ("liabilities-in-assets", TERMS, Relation::AtMost, whole);

        let result = (check.name(), check.terms(), check.relation(), check.whole());

        assert_eq!(result, expected_result);
    }
}
