//! # Period Template
//!
//! Provides [`PeriodTemplates`], which gives the industry template of each period of an entity.
//! The template decides the groups, the checks, and the required concepts of a period.

use std::collections::BTreeMap;

use jiff::civil::Date;

use super::dedup::filing_order;
use super::elements::statement::balance_sheet::BalanceSheetGroup;
use super::elements::{CanonicalElementKind, Group, GroupName, statement};
use super::fact::FilingSource;
use super::filing::{EntityId, Filing, FilingId};
use super::period::is_near;
use super::template::{TemplateAssignment, TemplateCheck};

/// The closed groups that hold only for a classified balance sheet.
///
/// An unclassified balance sheet reports no current subtotal. If its filing still reports a
/// noncurrent one, the rest of the parent is not the current part.
const CLASSIFIED_GROUPS: [GroupName; 2] = [
    BalanceSheetGroup::Assets.name(),
    BalanceSheetGroup::Liabilities.name(),
];

/// The industry template of each period of an entity.
///
/// The template of a period comes from the filings of the entity whose period of report lies within
/// 7 days of the end of the period. The newest of them with a template counts, in the order of
/// `core/dedup/newest-filing@1`. Its `classified` flag counts with it.
///
/// The [`Default`] value gives no period a template.
#[derive(Debug, Clone, Default)]
pub struct PeriodTemplates<'a> {
    /// The filings with a template and a period of report, the oldest first.
    by_entity: BTreeMap<&'a EntityId, Vec<(Date, &'a TemplateAssignment)>>,
    by_filing: BTreeMap<&'a FilingId, &'a TemplateAssignment>,
}

impl<'a> PeriodTemplates<'a> {
    /// Creates the [`PeriodTemplates`] of `filings` from their `assignments`.
    ///
    /// `assignments` holds at most one assignment without dimensions per filing.
    ///
    /// An assignment with dimensions belongs to a segment member, and one whose filing is not in
    /// `filings` has no period. Neither one counts.
    #[must_use]
    pub fn new(filings: &'a [Filing], assignments: &'a [TemplateAssignment]) -> Self {
        let by_filing: BTreeMap<&FilingId, &TemplateAssignment> = assignments
            .iter()
            .filter(|assignment| assignment.dimensions.is_empty())
            .map(|assignment| (&assignment.filing, assignment))
            .collect();
        let mut dated: Vec<(FilingSource, &EntityId, Date, &TemplateAssignment)> = filings
            .iter()
            .filter_map(|filing| {
                let source = FilingSource {
                    filing: filing.id.clone(),
                    filed: filing.filed,
                    accepted: filing.accepted,
                };
                let assignment = *by_filing.get(&filing.id)?;
                Some((source, &filing.entity, filing.period_of_report?, assignment))
            })
            .collect();
        dated.sort_by(|(left, ..), (right, ..)| filing_order(left, right));
        let mut by_entity: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (_, entity, period_of_report, assignment) in dated {
            by_entity
                .entry(entity)
                .or_default()
                .push((period_of_report, assignment));
        }
        Self {
            by_entity,
            by_filing,
        }
    }

    /// Returns the required concepts that the template of `filing` adds, or none if the filing has
    /// no template.
    pub(super) fn required_of(&self, filing: &FilingId) -> &'static [CanonicalElementKind] {
        self.by_filing
            .get(filing)
            .map_or(&[], |assignment| assignment.template.required_concepts())
    }

    /// Returns the groups that hold for the periods of `entity` that end on `end`: those of the
    /// template, or [`statement::groups`] if the period has no template.
    ///
    /// If the balance sheet of the filing is not classified, the groups leave out `assets` and
    /// `liabilities`.
    pub(super) fn groups_at(&self, entity: &EntityId, end: Date) -> Vec<&'static Group> {
        self.at(entity, end).map_or_else(
            || statement::groups().collect(),
            |assignment| {
                assignment
                    .template
                    .groups()
                    .filter(|group| {
                        assignment.classified || !CLASSIFIED_GROUPS.contains(&group.name)
                    })
                    .collect()
            },
        )
    }

    /// Returns the template checks that hold for the periods of `entity` that end on `end`, or none
    /// if the period has no template.
    pub(super) fn checks_at(&self, entity: &EntityId, end: Date) -> &'static [TemplateCheck] {
        self.at(entity, end)
            .map_or(&[], |assignment| assignment.template.checks())
    }

    fn at(&self, entity: &EntityId, end: Date) -> Option<&'a TemplateAssignment> {
        self.by_entity
            .get(entity)?
            .iter()
            .rev()
            .find(|(period_of_report, _)| is_near(*period_of_report, end))
            .map(|(_, assignment)| *assignment)
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::fact::Dimensions;
    use crate::core::template::Template;
    use crate::tests::fixtures::sample_fact::{apple, date, filing};
    use crate::tests::fixtures::sample_template::{QUARTER_END, assignment};

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_period_templates() {
        implements_auto_traits::<PeriodTemplates<'_>>();
    }

    /// Returns the 10-Q for [`QUARTER_END`].
    fn quarterly_report() -> Filing {
        filing("10-Q", QUARTER_END, "1231")
    }

    /// Returns `true` for `bank-revenue`, `assets`, and `liabilities` if `groups` holds the group.
    fn has_groups(groups: &[&Group]) -> [bool; 3] {
        ["bank-revenue", "assets", "liabilities"]
            .map(|name| groups.iter().any(|group| group.name.as_str() == name))
    }

    #[test]
    fn should_give_the_template_only_when_the_period_ends_within_7_days_of_the_period_of_report() {
        let filings = [quarterly_report()];
        let assignments = [assignment(&filings[0], Template::Bank, true)];
        let templates = PeriodTemplates::new(&filings, &assignments);
        let ends = [
            date(2026, 9, 22),
            date(2026, 9, 23),
            date(2026, 10, 7),
            date(2026, 10, 8),
        ];

        let expected_result = [false, true, true, false];

        let result = ends.map(|end| has_groups(&templates.groups_at(&apple(), end))[0]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_template_of_the_newest_filing_when_two_filings_report_the_period() {
        let mut amendment = filing("10-Q/A", QUARTER_END, "1231");
        amendment.filed = date(2026, 12, 1);
        let filings = [amendment, quarterly_report()];
        let assignments = [
            assignment(&filings[0], Template::Bank, false),
            assignment(&filings[1], Template::Industrial, true),
        ];
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = [true, false, false];

        let result = has_groups(&templates.groups_at(&apple(), QUARTER_END));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_template_of_the_older_filing_when_the_newest_has_none() {
        let mut amendment = filing("10-Q/A", QUARTER_END, "1231");
        amendment.filed = date(2026, 12, 1);
        let filings = [quarterly_report(), amendment];
        let assignments = [assignment(&filings[0], Template::Bank, true)];
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = [true, true, true];

        let result = has_groups(&templates.groups_at(&apple(), QUARTER_END));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_groups_of_every_company_when_only_a_segment_member_has_a_template() {
        let filings = [quarterly_report()];
        let mut member = assignment(&filings[0], Template::Bank, false);
        member.dimensions = Dimensions::new([("BusinessSegments", "Cloud")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");
        let assignments = [member];
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = [false, true, true];

        let result = has_groups(&templates.groups_at(&apple(), QUARTER_END));

        assert_eq!(result, expected_result);
    }
}
