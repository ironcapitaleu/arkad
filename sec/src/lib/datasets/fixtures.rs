//! # Fixtures
//!
//! Provides the filing, entity, value keys, standardized fact, and rows that the tests of the
//! series row types and the compare share.

use std::str::FromStr;

use bigdecimal::BigDecimal;
use jiff::Timestamp;
use jiff::civil::date;
use xbrl::core::concept::{ConceptName, NamespaceFamily};
use xbrl::core::confidence::Confidence;
use xbrl::core::elements::IncomeStatementConcept;
use xbrl::core::fact::{Dimensions, FactKey, TaxonomyVersion};
use xbrl::core::filing::{EntityId, FilingId};
use xbrl::core::period::{Duration, Period};
use xbrl::core::release::{Sha256, TaxonomyRelease, TaxonomyReleaseId};
use xbrl::core::rule::RuleId;
use xbrl::core::standardized::StandardizedFact;
use xbrl::core::unit::Unit;

use crate::datasets::implementations::run_columns::sample_run_columns;
use crate::datasets::{FactChange, FindingKind, FindingRow, FindingStep, StandardizedFactRow};

/// The `expect` message of a value that a test builds from hardcoded valid parts.
pub const PARSE: &str = "Given hardcoded valid parts, the creation should always succeed";

/// Returns the entity `0000320193` of the scheme of the SEC.
pub fn entity() -> EntityId {
    EntityId::new("http://www.sec.gov/CIK", "0000320193").expect(PARSE)
}

/// Returns the filing with the accession number `accession`, for example `0000320193-26-000001`.
pub fn filing(accession: &str) -> FilingId {
    FilingId::from_str(&format!("sec:{accession}")).expect(PARSE)
}

/// Returns a value key of `us-gaap:Revenues`, with every field set.
pub fn full_key() -> FactKey {
    FactKey {
        filing: filing("0000320193-26-000001"),
        concept: ConceptName::new(NamespaceFamily::new("us-gaap").expect(PARSE), "Revenues")
            .expect(PARSE),
        taxonomy_version: Some(TaxonomyVersion::new("us-gaap/2026").expect(PARSE)),
        period_end: date(2026, 9, 26),
        quarters: 4,
        unit: Some(Unit::from_str("USD").expect(PARSE)),
        dimensions: Dimensions::new([("StatementBusinessSegmentsAxis", "IPhoneMember")])
            .expect(PARSE),
        copy_rank: 0,
    }
}

/// Returns a value key with every nullable field empty and the copy rank 1.
pub fn sparse_key() -> FactKey {
    FactKey {
        taxonomy_version: None,
        unit: None,
        dimensions: Dimensions::default(),
        copy_rank: 1,
        ..full_key()
    }
}

/// Returns a standardized fact of revenue for the fiscal year that ends on 2026-09-26.
pub fn revenue_fact(value: &str) -> StandardizedFact {
    StandardizedFact {
        entity: entity(),
        concept: IncomeStatementConcept::Revenue.element(),
        period: Period::Duration(
            Duration::from_dates(date(2025, 9, 28), date(2026, 9, 26)).expect(PARSE),
        ),
        unit: Unit::from_str("USD").expect(PARSE),
        dimensions: Dimensions::default(),
        value: BigDecimal::from_str(value)
            .expect("Given a hardcoded decimal text, the parse should always succeed"),
        confidence: Confidence::Exact,
        rule: RuleId::from_str("us-gaap/alias/revenue@1").expect(PARSE),
        release: TaxonomyRelease {
            id: TaxonomyReleaseId::new("us-gaap/2026").expect(PARSE),
            checksum: Sha256::from_str(
                "a92083bfe2d99f604c258a3a192602c4e8c8292d08f51cd3d34db30b80353b3c",
            )
            .expect(PARSE),
        },
        inputs: vec![full_key()],
        restated: false,
        scope: None,
    }
}

/// Returns a row of the fact with the change, the start time of its run, and sample run columns.
pub fn fact_row(
    fact: StandardizedFact,
    change: FactChange,
    computed_at: Timestamp,
) -> StandardizedFactRow {
    StandardizedFactRow {
        fact,
        change,
        computed_at,
        run: sample_run_columns(),
    }
}

/// Returns a finding about [`entity()`] with no optional column set, and sample run columns.
pub fn finding_row(kind: FindingKind, step: FindingStep) -> FindingRow {
    FindingRow {
        kind,
        entity: entity(),
        concepts: Vec::new(),
        periods: Vec::new(),
        unit: None,
        dimensions: Dimensions::default(),
        subject: None,
        reason: None,
        filing: None,
        confirmed_by: None,
        confidence: None,
        step,
        run: sample_run_columns(),
    }
}
