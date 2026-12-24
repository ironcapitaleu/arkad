//! # Current Facts
//!
//! Provides [`current_filings_and_candidates()`], which keeps one unit per filing of the `filings`
//! and `candidates` rows that a read takes. [`kept_units()`] returns the rank of the unit it keeps
//! per filing, and [`UnitPreference`] is the rank. [`current_templates()`] keeps one
//! `filing_templates` row per filing and dimensions.
//!
//! A filing can sit in an instance unit and a Notes unit, and in a monthly and a quarterly Notes
//! unit. The rule keeps the rows of the instance unit, else of the quarterly Notes unit, else of
//! the monthly Notes unit. If the kept instance filing has no `accepted` time, it takes the time of
//! the Notes `filings` row of the filing, of the quarterly unit first.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use jiff::Timestamp;
use xbrl::core::candidate::Candidate;
use xbrl::core::fact::Dimensions;
use xbrl::core::filing::{Filing, FilingId};
use xbrl::core::template::TemplateAssignment;

use crate::datasets::{CandidateRow, FilingRow, FilingTemplateRow, SourceKind};
use crate::shared::notes_period::NotesPeriod;

/// The rank of a unit for the filings it holds. A lower rank wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitPreference {
    /// A unit of the source instance.
    Instance,
    /// A unit of a quarterly Notes file, such as `2024q1`.
    QuarterlyNotes,
    /// A unit of a monthly Notes file, such as `2024_01`.
    MonthlyNotes,
}

impl UnitPreference {
    /// Returns the rank of a unit of `source` with the unit key.
    ///
    /// A Notes unit whose key is no valid Notes period ranks as monthly, last.
    #[must_use]
    pub fn of(source: SourceKind, unit_key: &str) -> Self {
        match source {
            SourceKind::Instance => Self::Instance,
            SourceKind::Notes
                if NotesPeriod::new(unit_key).is_ok_and(|period| !period.is_monthly()) =>
            {
                Self::QuarterlyNotes
            }
            SourceKind::Notes => Self::MonthlyNotes,
        }
    }
}

/// Returns the filings and the candidates of one unit per filing, by the rule of the module.
///
/// `filings` and `candidates` hold the rows of each current unit with the rank of the unit. The
/// caller drops the units that are not current (step 1 of the rule). If two units of one rank hold
/// a filing, the result keeps both. The unit of a filing is the unit of the lowest rank that holds
/// a row of the filing in either dataset. The result keeps the order of the input.
#[must_use]
pub fn current_filings_and_candidates(
    filings: Vec<(UnitPreference, Vec<FilingRow>)>,
    candidates: Vec<(UnitPreference, Vec<CandidateRow>)>,
) -> (Vec<Filing>, Vec<Candidate>) {
    let kept_unit = kept_units(&filings, &candidates);
    let mut notes_accepted: BTreeMap<FilingId, (UnitPreference, Timestamp)> = BTreeMap::new();
    for (preference, rows) in &filings {
        for row in rows {
            if let (UnitPreference::QuarterlyNotes | UnitPreference::MonthlyNotes, Some(accepted)) =
                (preference, row.filing.accepted)
            {
                notes_accepted
                    .entry(row.filing.id.clone())
                    .and_modify(|known| *known = (*known).min((*preference, accepted)))
                    .or_insert((*preference, accepted));
            }
        }
    }
    // Step 2 of the rule copies `accepted` only onto an instance filing and its candidates.
    let accepted = |filing: &FilingId, preference: UnitPreference| {
        (preference == UnitPreference::Instance)
            .then(|| notes_accepted.get(filing).map(|(_, time)| *time))
            .flatten()
    };
    let is_kept =
        |filing: &FilingId, preference: UnitPreference| kept_unit.get(filing) == Some(&preference);

    let mut current_filings = Vec::new();
    for (preference, rows) in filings {
        for FilingRow { mut filing, .. } in rows {
            if is_kept(&filing.id, preference) {
                filing.accepted = filing.accepted.or_else(|| accepted(&filing.id, preference));
                current_filings.push(filing);
            }
        }
    }
    let mut current_candidates = Vec::new();
    for (preference, rows) in candidates {
        for CandidateRow { mut candidate, .. } in rows {
            if is_kept(&candidate.source.filing, preference) {
                candidate.source.accepted = candidate
                    .source
                    .accepted
                    .or_else(|| accepted(&candidate.source.filing, preference));
                current_candidates.push(candidate);
            }
        }
    }
    (current_filings, current_candidates)
}

/// Returns the rank of the unit that [`current_filings_and_candidates()`] keeps for each filing:
/// the lowest rank of a unit that holds a row of the filing in either dataset.
///
/// A reader of another dataset of the same units, such as the `Conflict` rows of `findings`, keeps
/// the rows of a filing from the unit of this rank.
#[must_use]
pub fn kept_units(
    filings: &[(UnitPreference, Vec<FilingRow>)],
    candidates: &[(UnitPreference, Vec<CandidateRow>)],
) -> BTreeMap<FilingId, UnitPreference> {
    let mut kept: BTreeMap<FilingId, UnitPreference> = BTreeMap::new();
    let mut keep = |filing: &FilingId, preference: UnitPreference| {
        kept.entry(filing.clone())
            .and_modify(|rank| *rank = (*rank).min(preference))
            .or_insert(preference);
    };
    for (preference, rows) in filings {
        for row in rows {
            keep(&row.filing.id, *preference);
        }
    }
    for (preference, rows) in candidates {
        for row in rows {
            keep(&row.candidate.source.filing, *preference);
        }
    }
    kept
}

/// Returns one template assignment per filing and dimensions, sorted by them.
///
/// `templates` holds the `filing_templates` rows of each current unit with the rank of the unit. The
/// row of the unit with the lowest rank wins. If two units of one rank hold a row, the first one
/// wins.
///
/// The rule reads no other dataset. So if the unit that [`kept_units()`] keeps for a filing has no
/// row, a row of another unit counts: both units hold the facts of the same filing.
#[must_use]
pub fn current_templates(
    templates: Vec<(UnitPreference, Vec<FilingTemplateRow>)>,
) -> Vec<TemplateAssignment> {
    let mut kept: BTreeMap<(FilingId, Dimensions), (UnitPreference, TemplateAssignment)> =
        BTreeMap::new();
    for (preference, rows) in templates {
        for FilingTemplateRow { assignment, .. } in rows {
            let key = (assignment.filing.clone(), assignment.dimensions.clone());
            match kept.entry(key) {
                Entry::Vacant(entry) => {
                    entry.insert((preference, assignment));
                }
                Entry::Occupied(mut entry) if preference < entry.get().0 => {
                    entry.insert((preference, assignment));
                }
                Entry::Occupied(_) => {}
            }
        }
    }
    kept.into_values()
        .map(|(_, assignment)| assignment)
        .collect()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use xbrl::core::fact::FilingSource;
    use xbrl::core::template::Template;
    use xbrl::tests::fixtures::sample_fact::builders::{candidate, filing, source};
    use xbrl::tests::fixtures::sample_template::assignment;

    use super::*;
    use crate::datasets::implementations::provenance::sample_provenance;
    use crate::datasets::implementations::run_columns::sample_run_columns;

    const ACCESSION: &str = "0000320193-24-000123";

    const OTHER_ACCESSION: &str = "0000320193-24-000999";

    fn accepted_at() -> Timestamp {
        Timestamp::from_second(1_730_000_000)
            .expect("Given a hardcoded time in range, the timestamp should always build")
    }

    fn later_accepted_at() -> Timestamp {
        Timestamp::from_second(1_730_086_400)
            .expect("Given a hardcoded time in range, the timestamp should always build")
    }

    fn latest_accepted_at() -> Timestamp {
        Timestamp::from_second(1_730_172_800)
            .expect("Given a hardcoded time in range, the timestamp should always build")
    }

    /// Returns the `filings` row of the filing [`ACCESSION`], with the accepted time.
    fn filing_row(accepted: Option<Timestamp>) -> FilingRow {
        FilingRow {
            filing: Filing {
                id: source(ACCESSION, date(2024, 11, 1)).filing,
                accepted,
                ..filing("10-K", date(2024, 9, 28), "0928")
            },
            sic_source: None,
            provenance: sample_provenance(),
        }
    }

    /// Returns the `candidates` row of revenue = `value` of the filing [`ACCESSION`].
    fn candidate_row(value: &str) -> CandidateRow {
        CandidateRow {
            candidate: candidate(&source(ACCESSION, date(2024, 11, 1)), value),
            entity_bucket: 7,
            run: sample_run_columns(),
        }
    }

    /// Returns the `filing_templates` row of the filing [`ACCESSION`], with the template.
    fn template_row(template: Template) -> FilingTemplateRow {
        FilingTemplateRow {
            assignment: assignment(&filing_row(None).filing, template, false),
            run: sample_run_columns(),
        }
    }

    #[test]
    fn should_keep_the_template_of_the_instance_unit_when_a_notes_unit_has_one() {
        let templates = vec![
            (
                UnitPreference::QuarterlyNotes,
                vec![template_row(Template::Industrial)],
            ),
            (UnitPreference::Instance, vec![template_row(Template::Bank)]),
        ];

        let expected_result = vec![template_row(Template::Bank).assignment];

        let result = current_templates(templates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_template_of_the_instance_unit_when_a_notes_unit_comes_later() {
        let templates = vec![
            (UnitPreference::Instance, vec![template_row(Template::Bank)]),
            (
                UnitPreference::QuarterlyNotes,
                vec![template_row(Template::Industrial)],
            ),
        ];

        let expected_result = vec![template_row(Template::Bank).assignment];

        let result = current_templates(templates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_template_of_the_notes_unit_when_the_instance_unit_has_none() {
        let templates = vec![
            (
                UnitPreference::QuarterlyNotes,
                vec![template_row(Template::Bank)],
            ),
            (UnitPreference::Instance, Vec::new()),
        ];

        let expected_result = vec![template_row(Template::Bank).assignment];

        let result = current_templates(templates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_first_template_when_two_units_of_one_rank_have_one() {
        let templates = vec![
            (
                UnitPreference::MonthlyNotes,
                vec![template_row(Template::Bank)],
            ),
            (
                UnitPreference::MonthlyNotes,
                vec![template_row(Template::Insurer)],
            ),
        ];

        let expected_result = vec![template_row(Template::Bank).assignment];

        let result = current_templates(templates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_template_of_a_member_next_to_that_of_the_company() {
        let company = template_row(Template::Insurer);
        let mut member = template_row(Template::Industrial);
        member.assignment.dimensions = Dimensions::new([("ProductOrService", "Railroad")])
            .expect("Given a hardcoded axis and member, the creation should always succeed");
        let templates = vec![(
            UnitPreference::Instance,
            vec![company.clone(), member.clone()],
        )];

        let expected_result = vec![company.assignment, member.assignment];

        let result = current_templates(templates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_rank_a_notes_unit_by_its_period() {
        let quarterly_key = "2024q4";
        let monthly_key = "2024_11";

        let expected_result = (UnitPreference::QuarterlyNotes, UnitPreference::MonthlyNotes);

        let result = (
            UnitPreference::of(SourceKind::Notes, quarterly_key),
            UnitPreference::of(SourceKind::Notes, monthly_key),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_notes_candidates_of_a_filing_when_another_filing_has_an_instance_unit() {
        let other = CandidateRow {
            candidate: candidate(&source(OTHER_ACCESSION, date(2024, 11, 1)), "3"),
            ..candidate_row("3")
        };
        let candidates = vec![
            (UnitPreference::MonthlyNotes, vec![other]),
            (UnitPreference::Instance, vec![candidate_row("2")]),
        ];

        let expected_result = vec![
            candidate(&source(OTHER_ACCESSION, date(2024, 11, 1)), "3"),
            candidate(&source(ACCESSION, date(2024, 11, 1)), "2"),
        ];

        let result = current_filings_and_candidates(Vec::new(), candidates).1;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_rank_the_filing_by_its_candidates_when_its_filings_row_is_in_notes() {
        let filings = vec![(UnitPreference::QuarterlyNotes, vec![filing_row(None)])];
        let candidates = vec![
            (UnitPreference::QuarterlyNotes, vec![candidate_row("1")]),
            (UnitPreference::Instance, vec![candidate_row("2")]),
        ];

        let expected_result = vec![candidate(&source(ACCESSION, date(2024, 11, 1)), "2")];

        let result = current_filings_and_candidates(filings, candidates).1;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_copy_the_accepted_time_of_the_quarterly_notes_row_when_monthly_rows_have_one() {
        let filings = vec![
            (
                UnitPreference::MonthlyNotes,
                vec![filing_row(Some(accepted_at()))],
            ),
            (
                UnitPreference::QuarterlyNotes,
                vec![filing_row(Some(later_accepted_at()))],
            ),
            (
                UnitPreference::MonthlyNotes,
                vec![filing_row(Some(latest_accepted_at()))],
            ),
            (UnitPreference::Instance, vec![filing_row(None)]),
        ];
        let candidates = Vec::new();

        let expected_result = vec![filing_row(Some(later_accepted_at())).filing];

        let result = current_filings_and_candidates(filings, candidates).0;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_lowest_rank_of_both_datasets() {
        let filings = vec![(UnitPreference::QuarterlyNotes, vec![filing_row(None)])];
        let candidates = vec![(UnitPreference::Instance, vec![candidate_row("2")])];

        let expected_result = BTreeMap::from([(
            source(ACCESSION, date(2024, 11, 1)).filing,
            UnitPreference::Instance,
        )]);

        let result = kept_units(&filings, &candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_copy_no_accepted_time_to_a_kept_notes_filing() {
        let filings = vec![
            (
                UnitPreference::MonthlyNotes,
                vec![filing_row(Some(accepted_at()))],
            ),
            (UnitPreference::QuarterlyNotes, vec![filing_row(None)]),
        ];
        let candidates = Vec::new();

        let expected_result = vec![filing_row(None).filing];

        let result = current_filings_and_candidates(filings, candidates).0;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_candidates_of_the_instance_unit_when_a_notes_unit_holds_the_filing() {
        let filings = Vec::new();
        let candidates = vec![
            (UnitPreference::MonthlyNotes, vec![candidate_row("1")]),
            (UnitPreference::Instance, vec![candidate_row("2")]),
        ];

        let expected_result = vec![candidate(&source(ACCESSION, date(2024, 11, 1)), "2")];

        let result = current_filings_and_candidates(filings, candidates).1;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_candidates_of_the_quarterly_unit_when_two_notes_units_hold_the_filing() {
        let filings = Vec::new();
        let candidates = vec![
            (UnitPreference::MonthlyNotes, vec![candidate_row("1")]),
            (UnitPreference::QuarterlyNotes, vec![candidate_row("2")]),
        ];

        let expected_result = vec![candidate(&source(ACCESSION, date(2024, 11, 1)), "2")];

        let result = current_filings_and_candidates(filings, candidates).1;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_copy_the_accepted_time_of_notes_to_the_instance_filing() {
        let filings = vec![
            (
                UnitPreference::QuarterlyNotes,
                vec![filing_row(Some(accepted_at()))],
            ),
            (UnitPreference::Instance, vec![filing_row(None)]),
        ];
        let candidates = Vec::new();

        let expected_result = vec![filing_row(Some(accepted_at())).filing];

        let result = current_filings_and_candidates(filings, candidates).0;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_copy_the_accepted_time_of_notes_to_the_instance_candidates() {
        let filings = vec![(
            UnitPreference::QuarterlyNotes,
            vec![filing_row(Some(accepted_at()))],
        )];
        let candidates = vec![(UnitPreference::Instance, vec![candidate_row("2")])];

        let expected_result = vec![candidate(
            &FilingSource {
                accepted: Some(accepted_at()),
                ..source(ACCESSION, date(2024, 11, 1))
            },
            "2",
        )];

        let result = current_filings_and_candidates(filings, candidates).1;

        assert_eq!(result, expected_result);
    }
}
