//! # Template
//!
//! Provides the industry [`Template`] of a filing, and [`assign_template`], which picks it from
//! the as-is facts of the filing.
//!
//! The rules come from [`TemplateRules`] of a plug-in, so this module names no concept of a
//! taxonomy.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use bigdecimal::{BigDecimal, RoundingMode, Zero};
use jiff::civil::Date;

use super::concept::ConceptName;
use super::dedup::Copies;
use super::elements::roll_up::{Group, Weight};
use super::elements::statement;
use super::elements::{BalanceSheetConcept, CanonicalElementKind, IncomeStatementConcept};
use super::fact::{AsIsFact, Dimensions, FactKey, FactValue};
use super::filing::{EntityId, Filing, FilingId, IndustryCode};
use super::period::{Period, is_near};
use super::release::TaxonomyRelease;
use super::rule::RuleId;
use super::taxonomy::named_variants;
use super::taxonomy::registry::Registry;
use super::taxonomy::template::{Measure, TemplateCondition, TemplateRules, TemplateTest};
use super::unit::Unit;

/// The reason of a rule that reads no fact and no industry code.
const NO_RULE_MATCHED: &str = "No rule matched";

/// The factor between a share and its percentage.
const PERCENT: u16 = 100;

/// The concepts that a bank must fill, next to those of every filing.
const BANK_REQUIRED: &[CanonicalElementKind] = &[
    IncomeStatementConcept::NetInterestIncome.element(),
    IncomeStatementConcept::NoninterestIncome.element(),
    IncomeStatementConcept::NoninterestExpense.element(),
    BalanceSheetConcept::Deposits.element(),
];

/// The concepts that an insurer must fill, next to those of every filing.
const INSURER_REQUIRED: &[CanonicalElementKind] = &[
    IncomeStatementConcept::PremiumsEarned.element(),
    IncomeStatementConcept::BenefitsLossesAndExpenses.element(),
];

/// The concepts that an insurer shows on no row, because `Investments` holds them.
const INSURER_WITHOUT_ROW: &[CanonicalElementKind] =
    &[BalanceSheetConcept::ShortTermInvestments.element()];

/// The checks of an insurer: its claims are at most its total costs.
const INSURER_CHECKS: &[TemplateCheck] = &[TemplateCheck::new(
    "insurer-claims",
    &[(
        IncomeStatementConcept::PolicyholderBenefitsAndClaims.element(),
        Weight::Plus,
    )],
    Relation::AtMost,
    IncomeStatementConcept::BenefitsLossesAndExpenses.element(),
)];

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
    /// of every filing. Only a bank and an insurer have some.
    #[must_use]
    pub const fn required_concepts(self) -> &'static [CanonicalElementKind] {
        match self {
            Self::Bank => BANK_REQUIRED,
            Self::Insurer => INSURER_REQUIRED,
            Self::Industrial | Self::BrokerDealer | Self::RealEstate => &[],
        }
    }

    /// Returns the roll-up groups of the template: those of [`statement::groups`], then its own.
    /// Only a bank and an insurer have groups of their own.
    pub fn groups(self) -> impl Iterator<Item = &'static Group> {
        statement::groups().chain(self.own_groups())
    }

    /// Returns the roll-up groups that only the template has.
    pub(super) fn own_groups(self) -> impl Iterator<Item = &'static Group> {
        let bank = (self == Self::Bank).then(statement::bank_groups);
        let insurer = (self == Self::Insurer).then(statement::insurer_groups);
        bank.into_iter()
            .flatten()
            .chain(insurer.into_iter().flatten())
    }

    /// Returns the concepts that the layout of the template leaves out by name.
    ///
    /// Such a concept is no row and no term of an other line, but it still resolves. Only an
    /// insurer has one. The subtotals that a step of the template replaces are not in the list.
    #[must_use]
    pub const fn concepts_without_row(self) -> &'static [CanonicalElementKind] {
        match self {
            Self::Insurer => INSURER_WITHOUT_ROW,
            Self::Industrial | Self::Bank | Self::BrokerDealer | Self::RealEstate => &[],
        }
    }

    /// Returns the checks between standard concepts that hold only for the template. Only an
    /// insurer has one. The identities of a bank are closed groups, so their checks come from
    /// [`Template::groups`].
    #[must_use]
    pub const fn checks(self) -> &'static [TemplateCheck] {
        match self {
            Self::Insurer => INSURER_CHECKS,
            Self::Industrial | Self::Bank | Self::BrokerDealer | Self::RealEstate => &[],
        }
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

    /// Returns the name of the check in kebab case, for example `insurer-claims`.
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

/// The industry template of one filing, with the rule that chose it and what the rule read.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TemplateAssignment {
    /// The filing.
    pub filing: FilingId,
    /// The entity of the filing.
    pub entity: EntityId,
    /// The axis and member pairs. Empty for the consolidated company.
    pub dimensions: Dimensions,
    /// The template.
    pub template: Template,
    /// `true` if the balance sheet splits its assets or its liabilities into current and
    /// noncurrent parts.
    pub classified: bool,
    /// The rule that matched, for example `us-gaap/template/deposits@1`.
    pub rule: RuleId,
    /// The release of the plug-in that holds the rule.
    pub release: TaxonomyRelease,
    /// What the rule read, for example `Deposits 58.9% of Liabilities`.
    pub reason: String,
    /// The value key of each value that the reason names, or of total assets if it names none.
    /// Never empty.
    pub inputs: Vec<FactKey>,
}

/// Assigns the industry template to the consolidated company of one filing.
///
/// `copies` holds the as-is facts of `filing` after
/// [`more_precise`](super::dedup::more_precise). The function runs the rules of the first plug-in
/// of `registry` whose total assets the filing reports within 7 days of its period of report. The
/// first rule with a condition that holds gives the template.
///
/// The rules read only numeric values without dimensions of the entity of the filing:
///
/// - The end of the total assets nearest to the period of report is the balance sheet date. If two
///   ends are equally near, the later one counts.
/// - The unit of that value is the currency. If total assets have several units on that date, the
///   first in text order counts. The rules read no value in another unit.
/// - Both amounts of a [`TemplateTest::Share`] are instants at the balance sheet date, or they cover
///   the longest duration that ends there and has both values.
/// - A value key with a conflict gives no amount, but it counts as reported.
///
/// If a value is missing, its condition is false. The function derives no value.
///
/// Returns `None` if the filing has no period of report, if it reports no such total assets, or if
/// no rule matches.
#[must_use]
pub fn assign_template(
    copies: &Copies<'_>,
    filing: &Filing,
    registry: &Registry<'_>,
) -> Option<TemplateAssignment> {
    let period_of_report = filing.period_of_report?;
    let entries = consolidated_entries(copies, &filing.entity);
    let (rules, balance_sheet) = registry.routed_template_rules().find_map(|rules| {
        let assets = total_assets(&entries, rules, period_of_report)?;
        Some((
            rules,
            BalanceSheet::new(&entries, assets, filing.company.industry.as_ref()),
        ))
    })?;
    let (rule, evidence) = rules.template_rules().iter().find_map(|rule| {
        let evidence = rule
            .any_of()
            .iter()
            .find_map(|condition| balance_sheet.evidence(condition))?;
        Some((rule, evidence))
    })?;
    Some(TemplateAssignment {
        filing: filing.id.clone(),
        entity: filing.entity.clone(),
        dimensions: Dimensions::default(),
        template: rule.template(),
        classified: rules
            .classified_concepts()
            .iter()
            .any(|concept| balance_sheet.reported(concept).is_some()),
        rule: rule.rule().clone(),
        release: rules.release().clone(),
        reason: evidence.reason,
        inputs: evidence.inputs,
    })
}

/// The ranks of one value key. It has more than one rank only if they conflict.
struct Entry<'a> {
    ranks: Vec<&'a AsIsFact>,
}

impl<'a> Entry<'a> {
    fn concept(&self) -> &'a ConceptName {
        &self.ranks[0].concept
    }

    fn period(&self) -> Period {
        self.ranks[0].context.period
    }

    fn unit(&self) -> Option<&'a Unit> {
        self.ranks[0].unit.as_ref()
    }

    /// Returns the amount, or `None` if the ranks conflict.
    const fn amount(&self) -> Option<&'a BigDecimal> {
        match self.ranks.as_slice() {
            [fact] => numeric(fact),
            _ => None,
        }
    }

    /// Returns the value key of each rank, sorted.
    fn keys(&self) -> Vec<FactKey> {
        let mut keys: Vec<FactKey> = self.ranks.iter().map(|rank| rank.key()).collect();
        keys.sort();
        keys
    }
}

const fn numeric(fact: &AsIsFact) -> Option<&BigDecimal> {
    match &fact.value {
        FactValue::Numeric(value) => Some(value),
        FactValue::Text(_) | FactValue::Nil => None,
    }
}

/// Returns the entries of `entity` without dimensions that hold a number.
fn consolidated_entries<'a>(copies: &Copies<'a>, entity: &EntityId) -> Vec<Entry<'a>> {
    copies
        .facts()
        .iter()
        .map(std::slice::from_ref)
        .chain(copies.conflicts().iter().map(Vec::as_slice))
        .filter(|ranks| {
            let context = &ranks[0].context;
            context.dimensions.is_empty()
                && context.entity == *entity
                && ranks.iter().any(|rank| numeric(rank).is_some())
        })
        .map(|ranks| Entry {
            ranks: ranks.to_vec(),
        })
        .collect()
}

/// Returns the total assets that set the balance sheet date and the currency, by the order that
/// [`assign_template`] documents.
fn total_assets<'e, 'a>(
    entries: &'e [Entry<'a>],
    rules: &dyn TemplateRules,
    period_of_report: Date,
) -> Option<&'e Entry<'a>> {
    entries
        .iter()
        .filter(|entry| {
            entry.concept() == rules.total_assets()
                && matches!(entry.period(), Period::Instant { .. })
                && is_near(entry.period().end(), period_of_report)
        })
        .min_by_key(|entry| {
            let end = entry.period().end();
            let distance = (end - period_of_report).get_days().abs();
            (distance, Reverse(end), entry.unit().map(Unit::to_string))
        })
}

/// What a condition that holds has read.
struct Evidence {
    reason: String,
    inputs: Vec<FactKey>,
}

/// The values that the rules read: those in the unit of the total assets.
struct BalanceSheet<'e, 'a> {
    assets: &'e Entry<'a>,
    entries: BTreeMap<(&'a ConceptName, Period), &'e Entry<'a>>,
    industry: Option<&'e IndustryCode>,
}

impl<'e, 'a> BalanceSheet<'e, 'a> {
    fn new(
        entries: &'e [Entry<'a>],
        assets: &'e Entry<'a>,
        industry: Option<&'e IndustryCode>,
    ) -> Self {
        Self {
            assets,
            entries: entries
                .iter()
                .filter(|entry| entry.unit() == assets.unit())
                .map(|entry| ((entry.concept(), entry.period()), entry))
                .collect(),
            industry,
        }
    }

    /// Returns what `condition` read, or `None` if it does not hold.
    fn evidence(&self, condition: &TemplateCondition) -> Option<Evidence> {
        let code = match condition.industry() {
            Some(codes) => Some(self.industry.filter(|code| codes.contains(code))?),
            None => None,
        };
        let (read, inputs) = match condition.test() {
            TemplateTest::Always => (None, self.assets.keys()),
            TemplateTest::Reported(concept) => (
                Some(format!("{} reported", concept.local_name())),
                self.reported(concept)?.keys(),
            ),
            TemplateTest::Share {
                part,
                whole,
                min_percent,
                max_percent,
            } => {
                let share = self.share(part, whole)?;
                if !share.is_within(*min_percent, *max_percent) {
                    return None;
                }
                let percent = share.percent();
                let read = format!("{} {percent}% of {}", part.name(), whole.local_name());
                (Some(read), share.inputs)
            }
        };
        let reason = match (read, code) {
            (Some(read), Some(code)) => format!("{read}, {code}"),
            (Some(read), None) => read,
            (None, Some(code)) => code.to_string(),
            (None, None) => NO_RULE_MATCHED.to_owned(),
        };
        Some(Evidence { reason, inputs })
    }

    /// Returns the entry of `concept` at the balance sheet date.
    fn reported(&self, concept: &ConceptName) -> Option<&'e Entry<'a>> {
        self.entries.get(&(concept, self.assets.period())).copied()
    }

    /// Returns both amounts for the first period of [`BalanceSheet::periods`] that has both, or
    /// `None` if there is none or if the whole is not positive.
    fn share(&self, part: &Measure, whole: &ConceptName) -> Option<Share> {
        let (parts, (whole, whole_amount)) = self
            .periods(whole)
            .into_iter()
            .find_map(|period| Some((self.parts(part, period)?, self.value(whole, period)?)))?;
        if *whole_amount <= BigDecimal::zero() {
            return None;
        }
        Some(Share {
            part: parts.iter().map(|(_, amount)| *amount).sum(),
            whole: whole_amount.clone(),
            inputs: parts
                .iter()
                .map(|(entry, _)| *entry)
                .chain([whole])
                .flat_map(Entry::keys)
                .collect(),
        })
    }

    /// Returns the instant at the balance sheet date, then each duration of `concept` that ends
    /// there, the longest first.
    fn periods(&self, concept: &ConceptName) -> Vec<Period> {
        let balance_sheet_instant = self.assets.period();
        let mut durations: Vec<Period> = self
            .entries
            .keys()
            .filter(|(reported, period)| {
                *reported == concept
                    && matches!(period, Period::Duration(_))
                    && period.end() == balance_sheet_instant.end()
            })
            .map(|(_, period)| *period)
            .collect();
        durations.sort_by_key(Period::start);
        std::iter::once(balance_sheet_instant)
            .chain(durations)
            .collect()
    }

    /// Returns the values of the first sum of `measure` that gives a value for `period`.
    fn parts(&self, measure: &Measure, period: Period) -> Option<Vec<Value<'e, 'a>>> {
        measure.sums().iter().find_map(|sum| {
            let mut parts = sum
                .required()
                .iter()
                .map(|concept| self.value(concept, period))
                .collect::<Option<Vec<_>>>()?;
            parts.extend(sum.optional().iter().filter_map(|concepts| {
                concepts
                    .iter()
                    .find_map(|concept| self.value(concept, period))
            }));
            (!parts.is_empty()).then_some(parts)
        })
    }

    fn value(&self, concept: &ConceptName, period: Period) -> Option<Value<'e, 'a>> {
        let entry = *self.entries.get(&(concept, period))?;
        Some((entry, entry.amount()?))
    }
}

/// An entry without a conflict, with its amount.
type Value<'e, 'a> = (&'e Entry<'a>, &'a BigDecimal);

/// A part and its positive whole, with the value keys of both.
struct Share {
    part: BigDecimal,
    whole: BigDecimal,
    inputs: Vec<FactKey>,
}

impl Share {
    /// Returns `true` if the exact share lies within the limits, both inclusive.
    fn is_within(&self, min_percent: u16, max_percent: Option<u16>) -> bool {
        let part = &self.part * BigDecimal::from(PERCENT);
        let limit = |percent: u16| &self.whole * BigDecimal::from(percent);
        part >= limit(min_percent) && max_percent.is_none_or(|percent| part <= limit(percent))
    }

    /// Returns the share in percent with one digit after the point, rounded half to even.
    fn percent(&self) -> String {
        (&self.part * BigDecimal::from(PERCENT) / &self.whole)
            .with_scale_round(1, RoundingMode::HalfEven)
            .to_plain_string()
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::concept::NamespaceFamily;
    use crate::core::dedup::more_precise;
    use crate::core::period::Duration;
    use crate::core::taxonomy::Taxonomy;
    use crate::tests::fixtures::sample_fact::{date, filing};
    use crate::tests::fixtures::sample_taxonomy::{FakeTaxonomy, declaration, plugin};
    use crate::tests::fixtures::sample_template::{
        QUARTER_END, US_GAAP, instant, over, since, us_gaap_registry,
    };

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    fn should_leave_only_the_short_term_investments_of_an_insurer_without_a_row_for_every_template()
    {
        let templates = Template::ALL;

        let expected_result = vec![(
            Template::Insurer,
            BalanceSheetConcept::ShortTermInvestments.element(),
        )];

        let result: Vec<_> = templates
            .iter()
            .flat_map(|template| {
                template
                    .concepts_without_row()
                    .iter()
                    .map(|concept| (*template, *concept))
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    const fn should_implement_auto_traits_for_template() {
        implements_auto_traits::<Template>();
    }

    #[test]
    const fn should_implement_auto_traits_for_template_check() {
        implements_auto_traits::<TemplateCheck>();
    }

    #[test]
    const fn should_implement_auto_traits_for_template_assignment() {
        implements_auto_traits::<TemplateAssignment>();
    }

    /// Returns `name` = `value` in USD on `end`.
    fn on(end: Date, name: &str, value: &str) -> AsIsFact {
        over(Period::Instant { end }, name, value)
    }

    /// Returns two ranks of `name` on [`QUARTER_END`] that conflict.
    fn conflict(name: &str) -> [AsIsFact; 2] {
        let mut second = instant(name, "900000000");
        second.copy_rank = 1;
        [instant(name, "500000000"), second]
    }

    /// Returns the 10-Q for [`QUARTER_END`] of a company without an industry code.
    fn quarterly_report() -> Filing {
        filing("10-Q", QUARTER_END, "1231")
    }

    /// Returns the concept and the copy rank of each input of `assignment`.
    fn input_names(assignment: &TemplateAssignment) -> Vec<(&str, u16)> {
        assignment
            .inputs
            .iter()
            .map(|key| (key.concept.local_name(), key.copy_rank))
            .collect()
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

    #[test]
    fn should_name_the_filing_the_rule_and_the_inputs_when_a_rule_matches() {
        let report = quarterly_report();
        let deposits = instant("Deposits", "600");
        let liabilities = instant("Liabilities", "900");
        let facts = [
            instant("Assets", "1000"),
            liabilities.clone(),
            deposits.clone(),
        ];
        let copies = more_precise(&facts);
        let registry = us_gaap_registry();

        let expected_result = Some(TemplateAssignment {
            filing: report.id.clone(),
            entity: report.entity.clone(),
            dimensions: Dimensions::default(),
            template: Template::Bank,
            classified: false,
            rule: RuleId::from_str("us-gaap/template/deposits@1").expect(
                "Given a hardcoded rule ID in the documented form, the parse should always succeed",
            ),
            release: US_GAAP.release().clone(),
            reason: "Deposits 66.7% of Liabilities".to_owned(),
            inputs: vec![deposits.key(), liabilities.key()],
        });

        let result = assign_template(&copies, &report, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_round_the_percentage_half_to_even_when_a_share_matches() {
        let filings = ["500500", "501500"].map(|deposits| {
            [
                instant("Assets", "1000000"),
                instant("Liabilities", "1000000"),
                instant("Deposits", deposits),
            ]
        });
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = [
            Some("Deposits 50.0% of Liabilities".to_owned()),
            Some("Deposits 50.2% of Liabilities".to_owned()),
        ];

        let result = filings.map(|facts| {
            assign_template(&more_precise(&facts), &report, &registry)
                .map(|assignment| assignment.reason)
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_total_assets_as_input_when_no_rule_matches() {
        let facts = [instant("Assets", "1000"), instant("Liabilities", "900")];
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = Some(vec![("Assets", 0)]);

        let assignment = assign_template(&copies, &report, &registry);
        let result = assignment.as_ref().map(input_names);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_template_when_the_filing_reports_no_total_assets() {
        let facts = [instant("AssetsCurrent", "1000")];
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = None;

        let result = assign_template(&copies, &report, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_template_when_the_filing_has_no_period_of_report() {
        let mut report = quarterly_report();
        report.period_of_report = None;
        let facts = [instant("Assets", "1000")];
        let copies = more_precise(&facts);
        let registry = us_gaap_registry();

        let expected_result = None;

        let result = assign_template(&copies, &report, &registry);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_template_only_when_total_assets_lie_within_7_days() {
        let filings = [date(2026, 9, 22), date(2026, 9, 23), date(2026, 10, 7)]
            .map(|end| [on(end, "Assets", "1000")]);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = [
            None,
            Some("No rule matched".to_owned()),
            Some("No rule matched".to_owned()),
        ];

        let result = filings.map(|facts| {
            assign_template(&more_precise(&facts), &report, &registry)
                .map(|assignment| assignment.reason)
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_later_balance_sheet_when_two_are_equally_near() {
        let facts = [
            on(date(2026, 9, 28), "Assets", "1000"),
            on(date(2026, 9, 28), "AssetsCurrent", "10"),
            on(date(2026, 10, 2), "Assets", "1000"),
        ];
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = Some("No rule matched".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_nearest_balance_sheet_when_a_later_one_is_farther() {
        let facts = [
            on(date(2026, 9, 28), "Assets", "1000"),
            on(date(2026, 9, 28), "AssetsCurrent", "10"),
            on(date(2026, 10, 3), "Assets", "1000"),
        ];
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = Some("AssetsCurrent reported".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_only_the_first_unit_in_text_order_when_total_assets_have_two() {
        let mut euro_assets = instant("Assets", "1000");
        euro_assets.unit = Some(
            Unit::from_str("EUR")
                .expect("Given a hardcoded unit with one measure, the parse should always succeed"),
        );
        let facts = [
            instant("Assets", "1000"),
            euro_assets,
            instant("AssetsCurrent", "10"),
        ];
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = Some("No rule matched".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_read_a_value_when_it_has_dimensions() {
        let mut segment_assets = instant("AssetsCurrent", "10");
        segment_assets.context.dimensions = Dimensions::new([("BusinessSegments", "Cloud")])
            .expect("Given one hardcoded pair, the creation should always succeed");
        let facts = [instant("Assets", "1000"), segment_assets];
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = Some("No rule matched".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_read_a_value_when_another_entity_reports_it() {
        let mut other = instant("AssetsCurrent", "10");
        other.context.entity = EntityId::new("cik", "0000000002")
            .expect("Given a hardcoded scheme and ID, the creation should always succeed");
        let facts = [instant("Assets", "1000"), other];
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = Some("No rule matched".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_a_value_as_reported_when_it_is_nil() {
        let mut current = instant("AssetsCurrent", "10");
        current.value = FactValue::Nil;
        let facts = [instant("Assets", "1000"), current];
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = Some("No rule matched".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_be_classified_when_only_current_liabilities_are_reported() {
        let facts = [
            instant("Assets", "1000"),
            instant("LiabilitiesCurrent", "10"),
        ];
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = Some((true, "No rule matched".to_owned()));

        let result = assign_template(&copies, &report, &registry)
            .map(|assignment| (assignment.classified, assignment.reason));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_each_rank_when_the_reported_concept_has_a_conflict() {
        let mut facts = vec![instant("Assets", "1000000000")];
        facts.extend(conflict("AssetsCurrent"));
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = Some(vec![("AssetsCurrent", 0), ("AssetsCurrent", 1)]);

        let assignment = assign_template(&copies, &report, &registry);
        let result = assignment.as_ref().map(input_names);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_match_a_share_when_its_part_has_a_conflict() {
        let mut facts = vec![
            instant("Assets", "1000000000"),
            instant("Liabilities", "1000000000"),
        ];
        facts.extend(conflict("Deposits"));
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = Some("No rule matched".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_still_set_date_and_currency_when_total_assets_have_a_conflict() {
        let mut facts = conflict("Assets").to_vec();
        facts.push(instant("RealEstateInvestments", "500000000"));
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = Some(vec![("Assets", 0), ("Assets", 1)]);

        let assignment = assign_template(&copies, &report, &registry);
        let result = assignment.as_ref().map(input_names);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_match_a_share_when_the_whole_is_missing_zero_or_negative() {
        // The share of the premiums has no upper limit, so only the check of the whole rejects it.
        let filings = [None, Some("0"), Some("-1000")].map(|revenues| {
            let mut facts = vec![
                instant("Assets", "1000"),
                since(7, "PremiumsEarnedNet", "500"),
            ];
            facts.extend(revenues.map(|value| since(7, "Revenues", value)));
            facts
        });
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = [
            Some("No rule matched".to_owned()),
            Some("No rule matched".to_owned()),
            Some("No rule matched".to_owned()),
        ];

        let result = filings.map(|facts| {
            assign_template(&more_precise(&facts), &report, &registry)
                .map(|assignment| assignment.reason)
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_current_duration_when_the_filing_also_reports_the_prior_year() {
        let prior_year = Period::Duration(
            Duration::from_dates(date(2025, 1, 1), date(2025, 9, 30))
                .expect("Given an end after the start, the creation should always succeed"),
        );
        let facts = [
            instant("Assets", "1000"),
            over(prior_year, "PremiumsEarnedNet", "900"),
            over(prior_year, "Revenues", "1000"),
            since(1, "PremiumsEarnedNet", "600"),
            since(1, "Revenues", "1000"),
        ];
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = Some("PremiumsEarnedNet 60.0% of Revenues".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_longest_duration_when_both_values_have_two() {
        let facts = [
            instant("Assets", "1000"),
            since(1, "PremiumsEarnedNet", "600"),
            since(1, "Revenues", "1000"),
            since(7, "PremiumsEarnedNet", "270"),
            since(7, "Revenues", "300"),
        ];
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = Some("PremiumsEarnedNet 60.0% of Revenues".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_longest_common_duration_when_a_longer_one_lacks_a_value() {
        let facts = [
            instant("Assets", "1000"),
            since(1, "Revenues", "1000"),
            since(7, "PremiumsEarnedNet", "270"),
            since(7, "Revenues", "300"),
        ];
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let registry = us_gaap_registry();

        let expected_result = Some("PremiumsEarnedNet 90.0% of Revenues".to_owned());

        let result =
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_match_an_industry_condition_when_the_scheme_differs_or_the_code_is_missing() {
        let naics = IndustryCode::new("naics", "6331")
            .expect("Given a hardcoded scheme and code, the creation should always succeed");
        let reports = [None, Some(naics)].map(|industry| {
            let mut report = quarterly_report();
            report.company.industry = industry;
            report
        });
        let facts = [instant("Assets", "1000")];
        let copies = more_precise(&facts);
        let registry = us_gaap_registry();

        let expected_result = [
            Some("No rule matched".to_owned()),
            Some("No rule matched".to_owned()),
        ];

        let result = reports.map(|report| {
            assign_template(&copies, &report, &registry).map(|assignment| assignment.reason)
        });

        assert_eq!(result, expected_result);
    }

    /// Returns a plug-in that resolves the family `ifrs-full`.
    fn ifrs_plugin() -> FakeTaxonomy {
        plugin(
            "ifrs-full/2026",
            vec![declaration(
                "ifrs-full",
                "https://xbrl.ifrs.org/taxonomy/{release}/ifrs-full",
                true,
            )],
        )
    }

    /// Returns a registry of `first` and `second` in this order, both with template rules.
    ///
    /// It attaches the rules of `second` first, so a test shows that the order of the plug-ins
    /// counts, not the order of the calls.
    fn registry_of<'a>(first: &'a FakeTaxonomy, second: &'a dyn TemplateRules) -> Registry<'a> {
        Registry::new(vec![first, second])
            .expect("Given one resolver per family, the registry should always start")
            .with_template_rules(second)
            .and_then(|registry| registry.with_template_rules(first))
            .expect("Given the rules of both plug-ins, the registry should always take them")
    }

    /// Returns `ifrs-full:Assets` in USD on [`QUARTER_END`].
    fn ifrs_assets() -> AsIsFact {
        let mut assets = instant("Assets", "1000");
        assets.concept = NamespaceFamily::new("ifrs-full")
            .and_then(|family| ConceptName::new(family, "Assets"))
            .expect("Given a hardcoded family and name, the creation should always succeed");
        assets
    }

    #[test]
    fn should_run_the_rules_of_the_second_plugin_when_only_it_resolves_the_total_assets() {
        let facts = [instant("Assets", "1000")];
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let ifrs = ifrs_plugin();
        let registry = registry_of(&ifrs, &*US_GAAP);

        let expected_result = Some("us-gaap/template/default@1".to_owned());

        let result = assign_template(&copies, &report, &registry)
            .map(|assignment| assignment.rule.to_string());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_run_the_rules_of_the_first_plugin_when_both_resolve_total_assets() {
        let facts = [instant("Assets", "1000"), ifrs_assets()];
        let copies = more_precise(&facts);
        let report = quarterly_report();
        let ifrs = ifrs_plugin();
        let registry = registry_of(&ifrs, &*US_GAAP);

        let expected_result = Some("fake/template/default@1".to_owned());

        let result = assign_template(&copies, &report, &registry)
            .map(|assignment| assignment.rule.to_string());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_skip_the_rules_of_a_plugin_when_it_only_declares_the_family_of_its_total_assets() {
        let pattern = "http://fasb.org/us-gaap/{release}";
        let declaring = plugin("us-gaap/2025", vec![declaration("us-gaap", pattern, false)]);
        let resolving = plugin("us-gaap/2026", vec![declaration("us-gaap", pattern, true)]);
        let registry = registry_of(&declaring, &resolving);
        let facts = [instant("Assets", "1000")];
        let copies = more_precise(&facts);
        let report = quarterly_report();

        let expected_result = Some("us-gaap/2026".to_owned());

        let result = assign_template(&copies, &report, &registry)
            .map(|assignment| assignment.release.id.to_string());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_template_when_no_plugin_has_template_rules() {
        let registry = Registry::new(vec![&*US_GAAP])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let facts = [instant("Assets", "1000")];
        let copies = more_precise(&facts);
        let report = quarterly_report();

        let expected_result = None;

        let result = assign_template(&copies, &report, &registry);

        assert_eq!(result, expected_result);
    }

    /// Returns the name of each group of `groups` that not every company has, and whether it is
    /// closed.
    fn own_groups(groups: impl Iterator<Item = &'static Group>) -> Vec<(&'static str, bool)> {
        groups
            .skip(statement::groups().count())
            .map(|group| (group.name.as_str(), group.closed))
            .collect()
    }

    #[test]
    fn should_add_three_closed_and_six_open_groups_for_the_bank() {
        let template = Template::Bank;

        let expected_result = vec![
            ("bank-cash", false),
            ("bank-assets", false),
            ("bank-liabilities", false),
            ("net-interest-income", true),
            ("bank-revenue", true),
            ("bank-pretax-income", true),
            ("noninterest-expense", false),
            ("bank-investing-cash-flow", false),
            ("bank-financing-cash-flow", false),
        ];

        let result = own_groups(template.groups());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_only_open_groups_for_the_insurer() {
        let template = Template::Insurer;

        let expected_result = vec![
            ("insurer-assets", false),
            ("insurer-liabilities", false),
            ("insurer-revenue", false),
            ("insurer-pretax-income", false),
            ("benefits-losses-and-expenses", false),
            ("insurer-financing-cash-flow", false),
        ];

        let result = own_groups(template.groups());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_no_group_no_required_concept_and_no_check_for_the_other_templates() {
        let templates = [
            Template::Industrial,
            Template::BrokerDealer,
            Template::RealEstate,
        ];

        let expected_result = [(0, 0, 0), (0, 0, 0), (0, 0, 0)];

        let result = templates.map(|template| {
            (
                own_groups(template.groups()).len(),
                template.required_concepts().len(),
                template.checks().len(),
            )
        });

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_required_concepts_for_the_bank_and_the_insurer() {
        let templates = [Template::Bank, Template::Insurer];

        let expected_result = [
            vec![
                IncomeStatementConcept::NetInterestIncome.element(),
                IncomeStatementConcept::NoninterestIncome.element(),
                IncomeStatementConcept::NoninterestExpense.element(),
                BalanceSheetConcept::Deposits.element(),
            ],
            vec![
                IncomeStatementConcept::PremiumsEarned.element(),
                IncomeStatementConcept::BenefitsLossesAndExpenses.element(),
            ],
        ];

        let result = templates.map(|template| template.required_concepts().to_vec());

        assert_eq!(result, expected_result);
    }
}
