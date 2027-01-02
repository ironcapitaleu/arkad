//! # Finding
//!
//! Provides [`Finding`], a fact about the data that a step reports without failing the run.

use std::fmt;

use jiff::civil::Date;

use super::candidate::SeriesKey;
use super::concept::NamespaceFamily;
use super::confidence::Confidence;
use super::elements::{CanonicalElementKind, GroupName};
use super::fact::{Dimensions, FactKey};
use super::filing::{EntityId, FilingId};
use super::fiscal_period::FiscalPeriod;
use super::invalid_value::InvalidValue;
use super::period::Period;
use super::unit::Unit;

/// A fact about the data that a step reports without failing the run.
///
/// A parser returns findings next to its facts. Later steps add their own variants.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finding {
    /// The filing holds facts of a namespace family that no plug-in declares. The parser keeps the
    /// facts with the full Notes `version` or URI as family and version. Such facts do not join
    /// between sources or across releases until a plug-in declares the family.
    UndeclaredFamily {
        /// The filing.
        filing: FilingId,
        /// The family, for example `xyz/2027`.
        family: NamespaceFamily,
    },
    /// The parser could not map a row of the source into a fact, so it dropped the row.
    UnmappedRow {
        /// The filing.
        filing: FilingId,
        /// The table and the primary key of the row.
        row: String,
        /// The rule the row breaks.
        reason: InvalidValue,
    },
    /// The label file `lab.xml` of the filing is not UTF-8 or not XML, so the filing has no member
    /// label and no line label. The facts of the filing stay. A payment for productive assets then counts by its name.
    InvalidLabelFile {
        /// The filing.
        filing: FilingId,
        /// The error of the UTF-8 decoder or of the XML parser.
        reason: String,
    },
    /// The calculation file `cal.xml` of the filing is not UTF-8, is not XML, or has a link, a
    /// locator, or an arc that breaks a rule, so the filing has no filed sum and no line label. If the
    /// filing has no label file and this file is not UTF-8 or not XML, it also has no member label. The facts of the filing
    /// stay.
    InvalidCalculationFile {
        /// The filing.
        filing: FilingId,
        /// The error of the UTF-8 decoder or of the XML parser, or the broken rule.
        reason: String,
    },
    /// The filing proves that it reports no line for a standard concept, so the empty value is right. See
    /// [`find_unreported_lines`](crate::core::unreported_line::find_unreported_lines),
    /// [`find_unreported_per_share`](crate::core::unreported_per_share::find_unreported_per_share), and
    /// [`find_unreported_cash`](crate::core::unreported_cash::find_unreported_cash).
    NotReported {
        /// The filing.
        filing: FilingId,
        /// The standard concept without a line.
        concept: CanonicalElementKind,
    },
    /// At least one copy rank of a value key conflicts with rank 0: a copy disagrees with it, or a
    /// rank with another exact start lies nearer to a whole number of quarters than rank 0.
    /// `core/dedup/more-precise@1` keeps every rank and reports the conflict.
    Conflict {
        /// The entity the facts are about.
        entity: EntityId,
        /// The value key of rank 0. It names the filing, the as-is concept, and the period.
        key: FactKey,
        /// The ranks that conflict with rank 0, in ascending order.
        ranks: Vec<u16>,
        /// The standard concept of the as-is concept, if a plug-in maps it. If two alias lists of
        /// the plug-in name the concept, this holds the first one, in the order of `aliases()`.
        standard_concept: Option<CanonicalElementKind>,
    },
    /// The series has no value for an expected period between its first and its last value.
    Gap {
        /// The entity the series is about.
        entity: EntityId,
        /// The standard concept of the series. For the deposits of a bank, inside or outside its cash, it is
        /// `InterestBearingDepositsInBanks`.
        concept: CanonicalElementKind,
        /// The unit of the series.
        unit: Unit,
        /// The axis and member pairs of the series.
        dimensions: Dimensions,
        /// The end of the expected period.
        period_end: Date,
        /// The expected fiscal period, for example `Q2`, if it is known.
        fiscal_period: Option<FiscalPeriod>,
        /// The length of the expected period in quarters, as in the value key. A gap of a timeline
        /// of instants has 0.
        quarters: u16,
        /// Why the value is missing, if the reason is known.
        reason: Option<GapReason>,
    },
    /// A required standard concept has no value without dimensions for the period of report of an
    /// annual or a quarterly report.
    MissingRequired {
        /// The entity the filing is about.
        entity: EntityId,
        /// The filing whose period of report has no value.
        filing: FilingId,
        /// The required standard concept.
        concept: CanonicalElementKind,
        /// The period of report of the filing.
        period_end: Date,
        /// Why the value is missing, if a rule can tell it.
        reason: Option<MissingReason>,
    },
    /// No periodic report covers an expected end of the calendar of the entity. See
    /// [`check_chronology`](crate::core::chronology::check_chronology).
    MissingReport {
        /// The entity that owes the report.
        entity: EntityId,
        /// The expected end.
        period_end: Date,
        /// `FY` at a fiscal year end, otherwise `Q1`, `Q2`, or `Q3`.
        fiscal_period: FiscalPeriod,
        /// Why the report is missing, if the reason is known.
        reason: Option<MissingReportReason>,
    },
    /// Two values of one series have the same length, and their periods overlap without being
    /// the same period.
    Overlap {
        /// The key of the value with the earlier end.
        first: SeriesKey,
        /// The key of the value with the later end.
        second: SeriesKey,
    },
    /// An older filing reported another value for the standardized value of this key or for one
    /// of its inputs.
    Restatement {
        /// The key of the restated value.
        key: SeriesKey,
    },
    /// A product value of a filing equals the sum of a set of other product values of its group,
    /// so a reader that lists the product values leaves it out. `core/segment/product-level@1` of
    /// [`product_level`](super::product_level) gives it.
    ProductTotal {
        /// The key of the product value: entity, standard concept, period, unit, and dimensions.
        key: SeriesKey,
        /// The filing of the value.
        filing: FilingId,
    },
    /// The period of a standardized value hits a [`PeriodSignal`]. In the measured Notes files,
    /// such a period is a typo of the filer. The value keeps its period as filed.
    SuspiciousPeriod {
        /// The entity the value is about.
        entity: EntityId,
        /// The value key of the as-is fact. It names the filing, the as-is concept, and the period.
        key: FactKey,
        /// The standard concept of the value.
        standard_concept: CanonicalElementKind,
        /// The signals the period hits, in the order of [`PeriodSignal`]. Never empty.
        signals: Vec<PeriodSignal>,
        /// The newest other filing that reports the same value for a plausible period, or `None`.
        confirmed_by: Option<FilingId>,
    },
    /// The members of a closed group of the roll-up tree do not sum to the parent, `Assets` differs
    /// from `LiabilitiesAndEquity`, or a check of an industry template fails. The difference exceeds
    /// 0.1% of the largest absolute value of the check.
    RollUpMismatch {
        /// The entity the values are about.
        entity: EntityId,
        /// The period of the first value. The values share the end, the length in quarters,
        /// and the period type.
        period: Period,
        /// The unit of the values.
        unit: Unit,
        /// The axis and member pairs of the values.
        dimensions: Dimensions,
        /// The concepts with a value: the parent, then the start of a step, then the children in
        /// the order of their enum. For the balance sheet identity, `Assets`, then
        /// `LiabilitiesAndEquity`. For a template check, the terms, then the whole.
        concepts: Vec<CanonicalElementKind>,
        /// The check that failed.
        reason: RollUpCheck,
        /// The weakest confidence of the values.
        confidence: Confidence,
    },
    /// The other line of a breakdown of parts falls below zero by more than 0.1% of the largest
    /// absolute value of the group. Two children overlap, or an alias list holds a wider concept.
    NegativeOther {
        /// The entity the values are about.
        entity: EntityId,
        /// The period of the first value. The values share the end, the length in quarters,
        /// and the period type.
        period: Period,
        /// The unit of the values.
        unit: Unit,
        /// The axis and member pairs of the values.
        dimensions: Dimensions,
        /// The concepts with a value: the parent, then the children in the order of their enum.
        concepts: Vec<CanonicalElementKind>,
        /// The group whose other line falls below zero.
        reason: GroupName,
        /// The weakest confidence of the values.
        confidence: Confidence,
    },
    /// Two facts that the statement counts in one group of the roll-up tree have different exact
    /// starts, such as a quarter and a 4-month stub. The group gets no check, no derived value,
    /// and no other line.
    MixedStarts {
        /// The entity the values are about.
        entity: EntityId,
        /// The period of the first value of the slot. The values share the end, the length in
        /// quarters, and the period type.
        period: Period,
        /// The unit of the values.
        unit: Unit,
        /// The axis and member pairs of the values.
        dimensions: Dimensions,
        /// The concepts with a value: the parent, then the start of a step, then the children in
        /// the order of their enum. A member with no value gives way to the members of the group
        /// that makes it, in the order of their own table.
        concepts: Vec<CanonicalElementKind>,
        /// The group that mixes the starts.
        reason: GroupName,
    },
    /// Two members of a closed group of the roll-up tree differ in scope, such as a
    /// `NetChangeInCash` with no scope and an `ExchangeRateEffect` that leaves out restricted cash.
    /// The group gets no check and no derived value.
    MixedScopes {
        /// The entity the values are about.
        entity: EntityId,
        /// The period of the first value of the slot. The values share the end, the length in
        /// quarters, and the period type.
        period: Period,
        /// The unit of the values.
        unit: Unit,
        /// The axis and member pairs of the values.
        dimensions: Dimensions,
        /// The concepts with a value: the parent, then the start of a step, then the children in
        /// the order of their enum.
        concepts: Vec<CanonicalElementKind>,
        /// The group that mixes the scopes.
        reason: GroupName,
    },
    /// The opening balance plus the change of a period does not equal the closing balance. The
    /// difference exceeds 0.1% of the largest absolute value of the three. The opening balance
    /// sits at the day before the exact start of the change.
    RollForwardMismatch {
        /// The entity the values are about.
        entity: EntityId,
        /// The period of the change.
        period: Period,
        /// The unit of the values.
        unit: Unit,
        /// The axis and member pairs of the values.
        dimensions: Dimensions,
        /// The balance concept, then the change, such as `CashAndRestrictedCash`, then
        /// `NetChangeInCash`.
        concepts: Vec<CanonicalElementKind>,
        /// The roll forward that failed.
        reason: RollForward,
        /// The weakest confidence of the opening balance, the change, and the closing balance.
        confidence: Confidence,
    },
    /// The parts of a sum of a disclosure do not add up to its total. The difference exceeds the
    /// tolerance of the sum. The tolerance is in basis points of the largest absolute value of the
    /// check.
    SumMismatch {
        /// The entity the values are about.
        entity: EntityId,
        /// The period of the total, such as the instant of a maturity ladder.
        period: Period,
        /// The unit of the values.
        unit: Unit,
        /// The axis and member pairs of the values.
        dimensions: Dimensions,
        /// The total, then the parts in the order of their enum.
        concepts: Vec<CanonicalElementKind>,
        /// The name of the sum, such as `debt-maturities`.
        reason: &'static str,
        /// The weakest confidence of the values.
        confidence: Confidence,
    },
}

/// The check that a [`Finding::RollUpMismatch`] fails.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RollUpCheck {
    /// The check of a closed group: the start and the weighted children equal the parent.
    Group(GroupName),
    /// The balance sheet identity: `Assets` equals `LiabilitiesAndEquity`.
    BalanceSheet,
    /// The check of an industry template, by the name of its
    /// [`TemplateCheck`](super::template::TemplateCheck), such as `insurer-claims`.
    Template(&'static str),
}

impl RollUpCheck {
    /// Returns the name of the check in findings: the name of the group, such as `liabilities`,
    /// `balance-sheet`, or the name of the template check.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Group(group) => group.as_str(),
            Self::BalanceSheet => "balance-sheet",
            Self::Template(name) => name,
        }
    }
}

impl fmt::Display for RollUpCheck {
    /// Writes the name of the check, such as `liabilities`, `balance-sheet`, or `insurer-claims`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The roll forward that a [`Finding::RollForwardMismatch`] fails.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RollForward {
    /// The cash roll forward: the opening cash plus `NetChangeInCash` equals the closing cash.
    Cash,
}

impl RollForward {
    /// Returns the name of the roll forward in findings, such as `cash`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cash => "cash",
        }
    }
}

impl fmt::Display for RollForward {
    /// Writes the name of the roll forward, such as `cash`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The rule that a [`Finding::SuspiciousPeriod`] hits.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeriodSignal {
    /// The period starts before 1900. For an instant, the date lies before 1900.
    StartBeforeEarliestYear,
    /// The period ends more than 100 years before or after the period of report of its filing.
    EndFarFromReport,
    /// The period lasts 5 to 7 quarters, and its filing reports the concept for the period with
    /// the start one year later or with the end one year earlier. Either the filing reports
    /// exactly one of these two periods and the value is not the sum of two values of the filing
    /// that split its period at one date, or it reports one of them with the same value.
    OneYearShift,
}

impl PeriodSignal {
    /// Returns the name of the signal in findings, such as `OneYearShift`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StartBeforeEarliestYear => "StartBeforeEarliestYear",
            Self::EndFarFromReport => "EndFarFromReport",
            Self::OneYearShift => "OneYearShift",
        }
    }
}

/// The known reason of a [`Finding::Gap`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapReason {
    /// The copy ranks of the newest filing disagree, so dedup blocks the value. A
    /// [`Finding::Conflict`] names the ranks.
    Conflict,
    /// The expected period lies in the 12 months after the latest period of report under the old
    /// fiscal year end.
    FiscalYearChange,
}

impl GapReason {
    /// Returns the name of the reason in findings, such as `Conflict`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Conflict => "Conflict",
            Self::FiscalYearChange => "FiscalYearChange",
        }
    }
}

/// The known reason of a [`Finding::MissingRequired`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingReason {
    /// The copy ranks of the newest filing disagree, so dedup blocks the value. A
    /// [`Finding::Conflict`] names the ranks.
    Conflict,
    /// The filing has no value of the concept without dimensions, on any alias or part, for any
    /// period.
    Untagged,
}

impl MissingReason {
    /// Returns the name of the reason in findings, such as `Untagged`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Conflict => "Conflict",
            Self::Untagged => "Untagged",
        }
    }
}

/// The known reason of a [`Finding::MissingReport`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingReportReason {
    /// The expected end lies in the 12 months after the latest period of report under the old
    /// fiscal year end.
    FiscalYearChange,
}

impl MissingReportReason {
    /// Returns the name of the reason in findings, such as `FiscalYearChange`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FiscalYearChange => "FiscalYearChange",
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::elements::statement::balance_sheet::BalanceSheetGroup;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_finding() {
        implements_auto_traits::<Finding>();
    }

    #[test]
    const fn should_implement_auto_traits_for_gap_reason() {
        implements_auto_traits::<GapReason>();
    }

    #[test]
    const fn should_implement_auto_traits_for_missing_reason() {
        implements_auto_traits::<MissingReason>();
    }

    #[test]
    const fn should_implement_auto_traits_for_missing_report_reason() {
        implements_auto_traits::<MissingReportReason>();
    }

    #[test]
    const fn should_implement_auto_traits_for_period_signal() {
        implements_auto_traits::<PeriodSignal>();
    }

    #[test]
    const fn should_implement_auto_traits_for_roll_up_check() {
        implements_auto_traits::<RollUpCheck>();
    }

    #[test]
    const fn should_implement_auto_traits_for_roll_forward() {
        implements_auto_traits::<RollForward>();
    }

    #[test]
    fn should_write_cash_for_the_cash_roll_forward() {
        let roll_forward = RollForward::Cash;

        let expected_result = "cash";

        let result = roll_forward.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_variant_name_for_a_one_year_shift() {
        let signal = PeriodSignal::OneYearShift;

        let expected_result = "OneYearShift";

        let result = signal.as_str();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_variant_name_for_a_gap_reason_of_a_conflict() {
        let reason = GapReason::Conflict;

        let expected_result = "Conflict";

        let result = reason.as_str();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_variant_name_for_an_untagged_required_concept() {
        let reason = MissingReason::Untagged;

        let expected_result = "Untagged";

        let result = reason.as_str();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_variant_name_for_a_fiscal_year_change() {
        let reason = MissingReportReason::FiscalYearChange;

        let expected_result = "FiscalYearChange";

        let result = reason.as_str();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_group_name_when_the_check_is_a_closed_group() {
        let check = RollUpCheck::Group(BalanceSheetGroup::Liabilities.name());

        let expected_result = "liabilities";

        let result = check.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_balance_sheet_when_the_check_is_the_balance_sheet_identity() {
        let check = RollUpCheck::BalanceSheet;

        let expected_result = "balance-sheet";

        let result = check.to_string();

        assert_eq!(result, expected_result);
    }
}
