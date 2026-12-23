//! # Builders
//!
//! Provides helpers that build an [`AsIsFact`] for a period and a [`TemplateAssignment`] of a
//! filing, and the [`Registry`] of the US GAAP plug-in with its template rules.

use std::str::FromStr;
use std::sync::LazyLock;

use jiff::civil::Date;

use crate::core::fact::{AsIsFact, Dimensions};
use crate::core::filing::Filing;
use crate::core::period::{Duration, Period};
use crate::core::rule::RuleId;
use crate::core::taxonomy::registry::Registry;
use crate::core::template::{Template, TemplateAssignment};
use crate::tests::fixtures::sample_fact::{date, fact, filing, source, standardized};
use crate::us_gaap::UsGaap;

/// The period of report and the balance sheet date of the template tests.
pub const QUARTER_END: Date = date(2026, 9, 30);

/// The US GAAP plug-in of [`us_gaap_registry`].
pub static US_GAAP: LazyLock<UsGaap> = LazyLock::new(UsGaap::new);

/// Returns `name` = `value` in USD for `period`.
///
/// # Panics
///
/// Panics if `name` is not a local name, or `value` is not a decimal number.
#[must_use]
pub fn over(period: Period, name: &str, value: &str) -> AsIsFact {
    let mut fact = fact(&source("0000000001-26-000001", QUARTER_END), name, value);
    fact.context.period = period;
    fact
}

/// Returns `name` = `value` in USD on [`QUARTER_END`].
///
/// # Panics
///
/// Panics if `name` is not a local name, or `value` is not a decimal number.
#[must_use]
pub fn instant(name: &str, value: &str) -> AsIsFact {
    over(Period::Instant { end: QUARTER_END }, name, value)
}

/// Returns `name` = `value` in USD from the first day of `month` in 2026 to [`QUARTER_END`].
///
/// # Panics
///
/// Panics if `month` does not exist or starts after [`QUARTER_END`], `name` is not a local name, or
/// `value` is not a decimal number.
#[must_use]
pub fn since(month: i8, name: &str, value: &str) -> AsIsFact {
    let duration = Duration::from_dates(date(2026, month, 1), QUARTER_END)
        .expect("Given an end after the start, the creation should always succeed");
    over(Period::Duration(duration), name, value)
}

/// Returns a registry of [`US_GAAP`] and its template rules.
///
/// # Panics
///
/// Panics if the registry refuses the plug-in or its rules. It accepts both.
#[must_use]
pub fn us_gaap_registry() -> Registry<'static> {
    Registry::new(vec![&*US_GAAP])
        .expect("Given one plug-in with distinct families, the registry should always start")
        .with_template_rules(&*US_GAAP)
        .expect("Given the rules of the one plug-in, the registry should always take them")
}

/// Returns the assignment of `template` to the consolidated company of `filing`, with the flag
/// `classified`. The rule, the reason, and the inputs are placeholders.
///
/// # Panics
///
/// Panics if the hardcoded rule ID breaks its form. It does not.
#[must_use]
pub fn assignment(filing: &Filing, template: Template, classified: bool) -> TemplateAssignment {
    let assets = standardized(Period::Instant { end: QUARTER_END }, "0");
    TemplateAssignment {
        filing: filing.id.clone(),
        entity: filing.entity.clone(),
        dimensions: Dimensions::default(),
        template,
        classified,
        rule: RuleId::from_str("us-gaap/template/default@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        ),
        release: assets.release,
        reason: "No rule matched".to_owned(),
        inputs: assets.inputs,
    }
}

/// Returns the 10-Q for [`QUARTER_END`], and its [`assignment`] of `template` with the flag
/// `classified`.
///
/// # Panics
///
/// Panics if the hardcoded filing breaks its form. It does not.
#[must_use]
pub fn quarterly_report(
    template: Template,
    classified: bool,
) -> ([Filing; 1], [TemplateAssignment; 1]) {
    let filing = filing("10-Q", QUARTER_END, "1231");
    let assignment = assignment(&filing, template, classified);
    ([filing], [assignment])
}
