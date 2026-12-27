//! # Builders
//!
//! Provides helpers that build a [`FilingSource`], an [`EntityId`], an [`AsIsFact`], a [`Candidate`], and a [`Filing`] with fixed
//! defaults. A test changes the public fields it needs.

use std::str::FromStr;

use bigdecimal::BigDecimal;
use jiff::civil::Date;
use jiff::{Span, Timestamp};

use crate::core::candidate::{Candidate, CandidateValue};
use crate::core::concept::{ConceptName, NamespaceFamily};
use crate::core::confidence::Confidence;
use crate::core::elements::IncomeStatementConcept;
use crate::core::fact::{
    AsIsFact, Context, Decimals, Dimensions, FactValue, FilingSource, MemberFamilies,
    TaxonomyVersion,
};
use crate::core::filing::{CompanyAttributes, EntityId, Filing, FilingId};
use crate::core::fiscal_year_end::FiscalYearEnd;
use crate::core::form::Form;
use crate::core::period::{Duration, Period};
use crate::core::release::{Sha256, TaxonomyRelease, TaxonomyReleaseId};
use crate::core::rule::RuleId;
use crate::core::standardized::StandardizedFact;
use crate::core::taxonomy::reference::ConceptAliases;
use crate::core::unit::Unit;
use crate::tests::fixtures::sample_taxonomy::{FakeTaxonomy, declaration, plugin_with_aliases};

/// The release of the fake US GAAP plug-in.
const RELEASE: &str = "us-gaap/2026";

/// The family of every fact the builders make.
const FAMILY: &str = "us-gaap";

/// Returns the date `year`-`month`-`day`.
///
/// # Panics
///
/// Panics if the date does not exist.
#[must_use]
pub const fn date(year: i16, month: i8, day: i8) -> Date {
    jiff::civil::date(year, month, day)
}

/// Returns the source of the SEC filing `accession`, filed on `filed`, with no acceptance time.
///
/// # Panics
///
/// Panics if `accession` is not a filing ID.
#[must_use]
pub fn source(accession: &str, filed: Date) -> FilingSource {
    FilingSource {
        filing: FilingId::new("sec", accession)
            .expect("Given a hardcoded source and ID, the creation should always succeed"),
        filed,
        accepted: None::<Timestamp>,
    }
}

fn concept(local_name: &str) -> ConceptName {
    let family = NamespaceFamily::new(FAMILY)
        .expect("Given a hardcoded family without whitespace, the creation should always succeed");
    ConceptName::new(family, local_name)
        .expect("Given a hardcoded local name without a colon, the creation should always succeed")
}

fn number(text: &str) -> BigDecimal {
    BigDecimal::from_str(text)
        .expect("Given a hardcoded decimal text, the parse should always succeed")
}

/// Returns the entity ID of Apple, CIK `0000320193` under the scheme `cik`. The builders
/// [`fact`], [`candidate`], [`standardized`], and [`filing`] use it.
///
/// # Panics
///
/// Panics if the hardcoded scheme or ID is empty or holds whitespace. Neither one does.
#[must_use]
pub fn apple() -> EntityId {
    EntityId::new("cik", "0000320193")
        .expect("Given a hardcoded scheme and ID, the creation should always succeed")
}

fn usd() -> Unit {
    Unit::from_str("USD")
        .expect("Given a hardcoded unit with one measure, the parse should always succeed")
}

fn fiscal_year_2024() -> Period {
    Period::Duration(
        Duration::from_dates(date(2023, 10, 1), date(2024, 9, 28))
            .expect("Given an end after the start, the creation should always succeed"),
    )
}

fn release() -> TaxonomyRelease {
    TaxonomyRelease {
        id: TaxonomyReleaseId::new(RELEASE)
            .expect("Given a hardcoded release ID with a year, the creation should always succeed"),
        checksum: Sha256::new([0; 32]),
    }
}

/// Returns the as-is fact `us-gaap:<local_name>` = `value` of Apple in USD, for the fiscal year
/// that ends on 2024-09-28, at `decimals` -6 and copy rank 0.
///
/// # Panics
///
/// Panics if `local_name` is not a local name or `value` is not a decimal.
#[must_use]
pub fn fact(source: &FilingSource, local_name: &str, value: &str) -> AsIsFact {
    AsIsFact {
        source: source.clone(),
        context: Context {
            entity: apple(),
            period: fiscal_year_2024(),
            dimensions: Dimensions::default(),
            member_families: MemberFamilies::default(),
        },
        concept: concept(local_name),
        taxonomy_version: Some(
            TaxonomyVersion::new(RELEASE)
                .expect("Given a hardcoded version, the creation should always succeed"),
        ),
        unit: Some(usd()),
        value: FactValue::Numeric(number(value)),
        decimals: Some(Decimals::Finite(-6)),
        copy_rank: 0,
        footnotes: Vec::new(),
    }
}

/// Returns a candidate for revenue = `value` of Apple in USD from `source`, for the fiscal year
/// that ends on 2024-09-28, at `decimals` -6 and confidence [`Confidence::Exact`].
///
/// # Panics
///
/// Panics if `value` is not a decimal.
#[must_use]
pub fn candidate(source: &FilingSource, value: &str) -> Candidate {
    let input = fact(source, "Revenues", value);
    Candidate {
        source: source.clone(),
        entity: apple(),
        concept: IncomeStatementConcept::Revenue.element(),
        period: fiscal_year_2024(),
        unit: usd(),
        dimensions: Dimensions::default(),
        value: CandidateValue::Reported {
            value: number(value),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Exact,
        },
        rule: RuleId::from_str("us-gaap/alias/revenue@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        ),
        release: release(),
        inputs: vec![input.key()],
        scope: None,
    }
}

/// Returns the alias list of revenue: `Revenues`, then `SalesRevenueNet`, then
/// `RevenueFromContractWithCustomerExcludingAssessedTax`.
///
/// # Panics
///
/// Panics if a hardcoded concept or rule ID breaks its rule.
#[must_use]
pub fn revenue_aliases() -> ConceptAliases {
    ConceptAliases {
        element: IncomeStatementConcept::Revenue.element(),
        rule: RuleId::from_str("us-gaap/alias/revenue@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        ),
        concepts: vec![
            concept("Revenues"),
            concept("SalesRevenueNet"),
            concept("RevenueFromContractWithCustomerExcludingAssessedTax"),
        ],
        is_zero_replaced: false,
        parts: None,
        line_total: None,
        parts_total: None,
        scopes: Vec::new(),
        extensions: Vec::new(),
    }
}

/// Returns a fake US GAAP plug-in of the release `us-gaap/2026` that resolves `us-gaap` with the
/// alias list of revenue.
#[must_use]
pub fn us_gaap_plugin() -> FakeTaxonomy {
    plugin_with_aliases(
        RELEASE,
        vec![declaration(
            FAMILY,
            "http://fasb.org/us-gaap/{release}",
            true,
        )],
        vec![revenue_aliases()],
    )
}

/// Returns the standardized revenue = `value` of Apple in USD for `period`, at confidence
/// [`Confidence::Exact`], from one as-is fact of the filing `0000320193-24-000123`.
///
/// # Panics
///
/// Panics if `value` is not a decimal.
#[must_use]
pub fn standardized(period: Period, value: &str) -> StandardizedFact {
    let filing = source("0000320193-24-000123", date(2024, 11, 1));
    let mut input = fact(&filing, "Revenues", value);
    input.context.period = period;
    StandardizedFact {
        entity: apple(),
        concept: IncomeStatementConcept::Revenue.element(),
        period,
        unit: usd(),
        dimensions: Dimensions::default(),
        value: number(value),
        confidence: Confidence::Exact,
        rule: RuleId::from_str("us-gaap/alias/revenue@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        ),
        release: release(),
        inputs: vec![input.key()],
        restated: false,
        scope: None,
    }
}

/// Returns `facts`, each with the dimensions `BusinessSegments` = `Cloud`.
///
/// # Panics
///
/// Panics if the hardcoded axis or member is not a valid name.
#[must_use]
pub fn in_cloud_segment(facts: Vec<StandardizedFact>) -> Vec<StandardizedFact> {
    let cloud = Dimensions::new([("BusinessSegments", "Cloud")])
        .expect("Given one hardcoded axis and member, the creation should always succeed");
    facts
        .into_iter()
        .map(|fact| StandardizedFact {
            dimensions: cloud.clone(),
            ..fact
        })
        .collect()
}

/// Returns the filing of Apple of `form` for the period that ends on `period_of_report`, filed 30
/// days later, under the fiscal year end `fiscal_year_end`, for example `0930`.
///
/// # Panics
///
/// Panics if `form` is empty, or if the filing date lies outside the range of a date.
#[must_use]
pub fn filing(form: &str, period_of_report: Date, fiscal_year_end: &str) -> Filing {
    let form =
        Form::new(form).expect("Given a hardcoded form type, the creation should always succeed");
    Filing {
        id: FilingId::new("sec", format!("{period_of_report}-{form}")).expect(
            "Given a date and a form without whitespace, the creation should always succeed",
        ),
        entity: apple(),
        is_amendment: form.is_amendment(),
        form,
        filed: period_of_report + Span::new().days(30),
        accepted: None,
        period_of_report: Some(period_of_report),
        fiscal_year: None,
        fiscal_period: None,
        company: CompanyAttributes {
            fiscal_year_end: Some(FiscalYearEnd::from_str(fiscal_year_end).expect(
                "Given a hardcoded month and day, the parse of a fiscal year end should always succeed",
            )),
            ..CompanyAttributes::default()
        },
    }
}
