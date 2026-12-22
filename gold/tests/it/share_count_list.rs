//! # Share Count List
//!
//! Compares the list of share counts in `gold/sql/refresh_mirror.sql` with `ShareCountConcept` of
//! the crate `xbrl`. The test needs no service.

use pretty_assertions::assert_eq;
use xbrl::core::elements::{Concept, ShareCountConcept, ShareKind, ShareMeasure};

const REFRESH_MIRROR: &str = include_str!("../../sql/refresh_mirror.sql");

/// The text before the first entry of the list in the script.
const LIST_START: &str =
    "share_concepts ARRAY<STRUCT<concept STRING, kind STRING, measure STRING>> DEFAULT [";

/// Returns the entries of the list in the script, one per line, without the final comma.
fn listed_entries() -> Vec<&'static str> {
    let (_, after_start) = REFRESH_MIRROR
        .split_once(LIST_START)
        .expect("Given the script declares the list, its start should always be in the text");
    let (list, _) = after_start
        .split_once("];")
        .expect("Given the script is valid SQL, a bracket should always close the list");
    list.lines()
        .map(|line| line.trim().trim_end_matches(','))
        .filter(|line| !line.is_empty())
        .collect()
}

/// Returns the entry that the script must hold for the concept.
fn entry(concept: ShareCountConcept) -> String {
    let kind = concept.kind().map_or_else(
        || "NULL".to_owned(),
        |kind| format!("'{}'", kind_name(kind)),
    );
    let measure = measure_name(concept.measure());
    format!("('{}', {kind}, '{measure}')", concept.name())
}

fn kind_name(kind: ShareKind) -> &'static str {
    match kind {
        ShareKind::Common => "common",
        ShareKind::Preferred => "preferred",
        ShareKind::Redeemable => "redeemable",
        ShareKind::Treasury => "treasury",
        other => panic!("Gold has no name for the kind {other:?}"),
    }
}

fn measure_name(measure: ShareMeasure) -> &'static str {
    match measure {
        ShareMeasure::Outstanding => "outstanding",
        ShareMeasure::Issued => "issued",
        ShareMeasure::Authorized => "authorized",
        ShareMeasure::Held => "held",
        ShareMeasure::BoughtIntoTreasury => "bought_into_treasury",
        ShareMeasure::BoughtBack => "bought_back",
        ShareMeasure::BoughtAndRetired => "bought_and_retired",
        other => panic!("Gold has no name for the measure {other:?}"),
    }
}

#[test]
fn should_list_every_share_count_concept_for_refresh_mirror() {
    let concepts = ShareCountConcept::ALL;

    let expected_result: Vec<String> = concepts.iter().copied().map(entry).collect();

    let result = listed_entries();

    assert_eq!(result, expected_result);
}
