//! # US-GAAP Concept Mappings
//!
//! Rule IDs, alias lists, part lists, and line totals that map US GAAP concept names to standard
//! concepts.
//!
//! An alias list holds only concepts that equal the whole standard concept, such as the names of
//! one total across releases. It holds no part of the total. `DebtChange`, `StockIssued`, and
//! `ReinsuranceRecoverables` are the exceptions: each later concept of their lists is a part, and a
//! sibling that no other concept maps lands in the other line. The part rule would drop the filed
//! part next to a sibling, such as the commercial paper next to other short-term debt.
//!
//! `InterestExpense` in the list of `OperatingInterestExpense` is another exception. It can also hold
//! interest outside operations, and it names no scope.
//!
//! A later concept that is no part can still be narrower than the first. The comment of its list
//! then says so, as for `PolicyholderBenefitsAndClaims`.
//!
//! A concept that covers another scope than the total, such as cash without restricted cash or debt
//! with finance leases, names its [`Scope`] in `with_scopes`. `HeldToMaturitySecurities`,
//! `PremiumsReceivable`, and `PolicyholderFunds` are the exceptions: the second concept of each list is wider, and it
//! names no scope. The second concepts of `PolicyholderDeposits` and `PolicyholderWithdrawals` are
//! separate lines.
//!
//! If no concept equals the whole standard concept, the list is empty. Then only the line total
//! gives a value, as for `DebtIssued`.
//!
//! Each definition names the ID of its alias rule. The rule name is the kebab case of its
//! standard concept, at version 1, for example `us-gaap/alias/operating-cash-flow@1`.
//!
//! ## Required Concepts
//!
//! The flag `required` of a definition marks the 11 roll-ups that each annual and quarterly report
//! needs. If a filing leaves one without a value,
//! [`check_required`](crate::core::required_check::check_required) reports it. The flag does not
//! follow the two arrays: [`REQUIRED_CONCEPTS`] holds the concepts that the parse of the `sec`
//! crate checks over all years of a company, and [`OPTIONAL_CONCEPTS`] holds the others.

use crate::core::elements::{
    AverageSharesConcept, BalanceSheetConcept, CanonicalElementKind, CashFlowConcept,
    DebtMaturityConcept, IncomeStatementConcept, PerShareConcept, ShareCountConcept,
};
use crate::core::scope::Scope;
use crate::core::taxonomy::filed_sum::LineWords;
use crate::core::taxonomy::reference::{LineTotalOrder, NeededLines};

/// A mapping from one or more XBRL concept names to a standard concept.
///
/// The `xbrl_keys` array is ordered by priority: the first key that matches
/// in the SEC JSON wins. This handles taxonomy version changes over time.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConceptDefinition {
    /// The standard concept this definition maps to.
    canonical_element: CanonicalElementKind,
    /// XBRL concept names to search for, in priority order.
    xbrl_keys: &'static [&'static str],
    /// The ID of the alias rule, for example `us-gaap/alias/revenue@1`.
    alias_rule: &'static str,
    /// Whether a filing without a value of this concept gets a finding.
    required: bool,
    /// The scope of each XBRL concept that covers less or more than the standard concept.
    scopes: &'static [(&'static str, Scope)],
}

impl ConceptDefinition {
    /// Creates a new [`ConceptDefinition`].
    #[must_use]
    pub const fn new(
        canonical_element: CanonicalElementKind,
        xbrl_keys: &'static [&'static str],
        alias_rule: &'static str,
        required: bool,
    ) -> Self {
        Self {
            canonical_element,
            xbrl_keys,
            alias_rule,
            required,
            scopes: &[],
        }
    }

    /// Returns the definition with the scope of each XBRL concept that covers less or more than
    /// the standard concept.
    #[must_use]
    pub const fn with_scopes(self, scopes: &'static [(&'static str, Scope)]) -> Self {
        Self { scopes, ..self }
    }

    /// Returns the standard concept this definition maps to.
    #[must_use]
    pub const fn canonical_element(&self) -> CanonicalElementKind {
        self.canonical_element
    }

    /// Returns the XBRL concept keys in priority order.
    #[must_use]
    pub const fn xbrl_keys(&self) -> &'static [&'static str] {
        self.xbrl_keys
    }

    /// Returns the ID of the alias rule, for example `us-gaap/alias/revenue@1`.
    #[must_use]
    pub const fn alias_rule(&self) -> &'static str {
        self.alias_rule
    }

    /// Returns `true` if a filing without a value of this concept gets a
    /// [`Finding::MissingRequired`](crate::core::finding::Finding::MissingRequired).
    #[must_use]
    pub const fn required(&self) -> bool {
        self.required
    }

    /// Returns the scope of each XBRL concept that covers less or more than the standard concept.
    #[must_use]
    pub const fn scopes(&self) -> &'static [(&'static str, Scope)] {
        self.scopes
    }
}

/// The parts of a standard concept that stand for the whole when a filing reports no other part.
///
/// The part rule picks a part only if no concept of the alias list resolves. The filing must also report
/// none of its other parts in the period. The other parts of a part are the other parts of all
/// parts and its own other parts. A part never blocks itself, so two parts can each be an other
/// part of the other. [`resolve_aliases`](crate::core::alias::resolve_aliases) gives the full rule.
/// [`add_proven_parts`](crate::core::proven_part::add_proven_parts) gives the exceptions for a part that the calculation
/// linkbase of the filer proves.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PartDefinition {
    /// The standard concept the parts stand for.
    canonical_element: CanonicalElementKind,
    /// The parts, in priority order.
    parts: &'static [&'static str],
    /// The other parts that count alone, without the concepts below them.
    other_parts: &'static [&'static str],
    /// The other parts that also count with each concept below them in the 2026 calculation tree.
    other_part_trees: &'static [&'static str],
    /// The totals of other parts that block only if the filing reports none of the other parts.
    other_part_totals: &'static [&'static str],
    /// Each part with the other parts of that part only.
    own_other_parts: &'static [(&'static str, &'static [&'static str])],
    /// The parts that give a segment value only if the filing shows that the part is the whole.
    parts_checked_for_segments: &'static [&'static str],
    /// Each part that counts only with a proof on an axis, with the axis.
    parts_proven_on_axis: &'static [(&'static str, &'static str)],
    /// Each part that counts only if the filing does not report some concepts, with those concepts.
    parts_only_without: &'static [(&'static str, &'static [&'static str])],
    /// The axes whose members hold only a detail of the company, each with the members that are no
    /// detail on any axis.
    detail_axes: &'static [(&'static str, &'static [&'static str])],
    /// The parts that do not replace a higher filed total of an older filing.
    narrow_parts: &'static [&'static str],
    /// The parts that count only if the calculation linkbase of the filer proves them.
    parts_only_proven: &'static [&'static str],
    /// The ID of the part rule, for example `us-gaap/part/equity@1`.
    part_rule: &'static str,
    /// The scope of each part that covers less or more than the standard concept.
    scopes: &'static [(&'static str, Scope)],
}

impl PartDefinition {
    /// Creates a new [`PartDefinition`].
    #[must_use]
    pub const fn new(
        canonical_element: CanonicalElementKind,
        parts: &'static [&'static str],
        other_parts: &'static [&'static str],
        other_part_trees: &'static [&'static str],
        part_rule: &'static str,
    ) -> Self {
        Self {
            canonical_element,
            parts,
            other_parts,
            other_part_trees,
            other_part_totals: &[],
            own_other_parts: &[],
            parts_checked_for_segments: &[],
            parts_proven_on_axis: &[],
            parts_only_without: &[],
            detail_axes: &[],
            narrow_parts: &[],
            parts_only_proven: &[],
            part_rule,
            scopes: &[],
        }
    }

    /// Returns the definition with the scope of each part that covers less or more than the
    /// standard concept.
    #[must_use]
    pub const fn with_scopes(self, scopes: &'static [(&'static str, Scope)]) -> Self {
        Self { scopes, ..self }
    }

    /// Returns the definition with `other_part_totals`, the totals of other parts. A total blocks
    /// the part only if the filing reports none of the other parts in the period.
    #[must_use]
    pub const fn with_other_part_totals(self, other_part_totals: &'static [&'static str]) -> Self {
        Self {
            other_part_totals,
            ..self
        }
    }

    /// Returns the definition with `parts_only_proven`. The part rule never picks such a part. It counts only if the
    /// calculation linkbase of the filer proves that it is the whole.
    #[must_use]
    pub const fn with_parts_only_proven(self, parts_only_proven: &'static [&'static str]) -> Self {
        Self {
            parts_only_proven,
            ..self
        }
    }

    /// Returns the definition with `own_other_parts`. Each entry names a part and the other parts
    /// of that part only. They count alone, next to the other parts of all parts.
    #[must_use]
    pub const fn with_own_other_parts(
        self,
        own_other_parts: &'static [(&'static str, &'static [&'static str])],
    ) -> Self {
        Self {
            own_other_parts,
            ..self
        }
    }

    /// Returns the definition with `parts_checked_for_segments`. Such a part gives a segment value
    /// only if the filing reports the part without dimensions in the same span, within 0.5% of the
    /// value of the standard concept without dimensions. The list can also name an alias.
    #[must_use]
    pub const fn with_parts_checked_for_segments(
        self,
        parts_checked_for_segments: &'static [&'static str],
    ) -> Self {
        Self {
            parts_checked_for_segments,
            ..self
        }
    }

    /// Returns the definition with `narrow_parts`, the parts that do not replace a higher filed
    /// total of an older filing. [`newest_filing`](crate::core::dedup::newest_filing) gives the
    /// rule.
    #[must_use]
    pub const fn with_narrow_parts(self, narrow_parts: &'static [&'static str]) -> Self {
        Self {
            narrow_parts,
            ..self
        }
    }

    /// Returns the definition with `parts_proven_on_axis`. Each entry names a part and an axis. Such
    /// a part counts only if it is above zero and the filing reports the same value for one member
    /// of the axis in the same span.
    #[must_use]
    pub const fn with_parts_proven_on_axis(
        self,
        parts_proven_on_axis: &'static [(&'static str, &'static str)],
    ) -> Self {
        Self {
            parts_proven_on_axis,
            ..self
        }
    }

    /// Returns the definition with `parts_only_without`. Each entry names a part and some concepts.
    /// Such a part counts only if the filing reports none of these concepts in any period.
    #[must_use]
    pub const fn with_parts_only_without(
        self,
        parts_only_without: &'static [(&'static str, &'static [&'static str])],
    ) -> Self {
        Self {
            parts_only_without,
            ..self
        }
    }

    /// Returns the definition with `detail_axes`. Each entry names an axis, as written in the dimensions of a
    /// fact, and the members that are no detail on any axis. A detail stops no part of `parts_only_without`.
    #[must_use]
    pub const fn with_detail_axes(
        self,
        detail_axes: &'static [(&'static str, &'static [&'static str])],
    ) -> Self {
        Self {
            detail_axes,
            ..self
        }
    }

    /// Returns the standard concept the parts stand for.
    #[must_use]
    pub const fn canonical_element(&self) -> CanonicalElementKind {
        self.canonical_element
    }

    /// Returns the parts in priority order.
    #[must_use]
    pub const fn parts(&self) -> &'static [&'static str] {
        self.parts
    }

    /// Returns the other parts that count alone, without the concepts below them.
    #[must_use]
    pub const fn other_parts(&self) -> &'static [&'static str] {
        self.other_parts
    }

    /// Returns the other parts that also count with each concept below them in the 2026
    /// calculation tree.
    #[must_use]
    pub const fn other_part_trees(&self) -> &'static [&'static str] {
        self.other_part_trees
    }

    /// Returns the totals of other parts that block only if the filing reports none of the other
    /// parts.
    #[must_use]
    pub const fn other_part_totals(&self) -> &'static [&'static str] {
        self.other_part_totals
    }

    /// Returns each part with the other parts of that part only.
    #[must_use]
    pub const fn own_other_parts(&self) -> &'static [(&'static str, &'static [&'static str])] {
        self.own_other_parts
    }

    /// Returns the parts that count only if the calculation linkbase of the filer proves them.
    #[must_use]
    pub const fn parts_only_proven(&self) -> &'static [&'static str] {
        self.parts_only_proven
    }

    /// Returns the parts that give a segment value only if the filing shows that the part is the
    /// whole.
    #[must_use]
    pub const fn parts_checked_for_segments(&self) -> &'static [&'static str] {
        self.parts_checked_for_segments
    }

    /// Returns the parts that do not replace a higher filed total of an older filing.
    #[must_use]
    pub const fn narrow_parts(&self) -> &'static [&'static str] {
        self.narrow_parts
    }

    /// Returns each part that counts only with a proof on an axis, with the axis.
    #[must_use]
    pub const fn parts_proven_on_axis(&self) -> &'static [(&'static str, &'static str)] {
        self.parts_proven_on_axis
    }

    /// Returns each part that counts only if the filing does not report some concepts, with those
    /// concepts.
    #[must_use]
    pub const fn parts_only_without(&self) -> &'static [(&'static str, &'static [&'static str])] {
        self.parts_only_without
    }

    /// Returns the axes whose members hold only a detail of the company, each with the members that are no
    /// detail on any axis.
    #[must_use]
    pub const fn detail_axes(&self) -> &'static [(&'static str, &'static [&'static str])] {
        self.detail_axes
    }

    /// Returns the ID of the part rule, for example `us-gaap/part/equity@1`.
    #[must_use]
    pub const fn part_rule(&self) -> &'static str {
        self.part_rule
    }

    /// Returns the scope of each part that covers less or more than the standard concept.
    #[must_use]
    pub const fn scopes(&self) -> &'static [(&'static str, Scope)] {
        self.scopes
    }
}

/// The ID of the alias rule of [`IncomeStatementConcept::Revenue`].
pub const REVENUE_RULE: &str = "us-gaap/alias/revenue@1";
/// The ID of the alias rule of [`IncomeStatementConcept::OperatingIncome`].
pub const OPERATING_INCOME_RULE: &str = "us-gaap/alias/operating-income@1";
/// The ID of the alias rule of [`IncomeStatementConcept::NetIncome`].
pub const NET_INCOME_RULE: &str = "us-gaap/alias/net-income@1";
/// The ID of the alias rule of [`BalanceSheetConcept::Assets`].
pub const ASSETS_RULE: &str = "us-gaap/alias/assets@1";
/// The ID of the alias rule of [`BalanceSheetConcept::Liabilities`].
pub const LIABILITIES_RULE: &str = "us-gaap/alias/liabilities@1";
/// The ID of the alias rule of [`BalanceSheetConcept::Equity`].
pub const EQUITY_RULE: &str = "us-gaap/alias/equity@1";
/// The ID of the alias rule of [`CashFlowConcept::OperatingCashFlow`].
pub const OPERATING_CASH_FLOW_RULE: &str = "us-gaap/alias/operating-cash-flow@1";
/// The ID of the alias rule of [`CashFlowConcept::InvestingCashFlow`].
pub const INVESTING_CASH_FLOW_RULE: &str = "us-gaap/alias/investing-cash-flow@1";
/// The ID of the alias rule of [`CashFlowConcept::FinancingCashFlow`].
pub const FINANCING_CASH_FLOW_RULE: &str = "us-gaap/alias/financing-cash-flow@1";

/// The definitions whose concept a company must report in some year. The parse of the `sec`
/// crate fails a company if one of them has no fact on an alias or a part.
pub const REQUIRED_CONCEPTS: &[ConceptDefinition] = &[
    // Income Statement backbone
    ConceptDefinition::new(
        IncomeStatementConcept::Revenue.element(),
        // The two `RevenueFromContractWithCustomer` concepts are parts, next to
        // `RevenueNotFromContractWithCustomer`. `PART_CONCEPTS` holds them.
        // `RevenuesNetOfInterestExpense` is the net revenue of a bank. A bank reports it in place
        // of `Revenues`, for example in its 10-Qs.
        // `RegulatedAndUnregulatedOperatingRevenue` is the total of a utility. It comes last, because
        // some filers report it next to `Revenues` for one line only.
        &[
            "Revenues",
            "SalesRevenueNet",
            "RevenuesNetOfInterestExpense",
            "RegulatedAndUnregulatedOperatingRevenue",
        ],
        REVENUE_RULE,
        true,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::OperatingIncome.element(),
        &["OperatingIncomeLoss"],
        OPERATING_INCOME_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::NetIncome.element(),
        // `ProfitLoss` holds the noncontrolling interest, as the equity of the `Equity` list does.
        // `NetIncomeLoss` is the part of the parent. `PART_CONCEPTS` holds it. It is also the
        // alias of `NetIncomeAttributableToParent`.
        &["ProfitLoss"],
        NET_INCOME_RULE,
        true,
    ),
    // Balance Sheet backbone
    ConceptDefinition::new(
        BalanceSheetConcept::Assets.element(),
        &["Assets"],
        ASSETS_RULE,
        true,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::Liabilities.element(),
        &["Liabilities"],
        LIABILITIES_RULE,
        true,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::Equity.element(),
        // The total with the noncontrolling interest is the equity of
        // `Assets = Liabilities + Equity`. `StockholdersEquity` is the part of the parent.
        // `PART_CONCEPTS` holds it.
        &["StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest"],
        EQUITY_RULE,
        true,
    ),
    // Cash Flow backbone. The totals of continuing operations are parts. `PART_CONCEPTS` holds
    // them. `NetCashProvidedByUsedInContinuingOperations` gets no mapping.
    ConceptDefinition::new(
        CashFlowConcept::OperatingCashFlow.element(),
        &["NetCashProvidedByUsedInOperatingActivities"],
        OPERATING_CASH_FLOW_RULE,
        true,
    ),
    ConceptDefinition::new(
        CashFlowConcept::InvestingCashFlow.element(),
        &["NetCashProvidedByUsedInInvestingActivities"],
        INVESTING_CASH_FLOW_RULE,
        true,
    ),
    ConceptDefinition::new(
        CashFlowConcept::FinancingCashFlow.element(),
        &["NetCashProvidedByUsedInFinancingActivities"],
        FINANCING_CASH_FLOW_RULE,
        true,
    ),
];

/// The ID of the alias rule of [`BalanceSheetConcept::CurrentAssets`].
pub const CURRENT_ASSETS_RULE: &str = "us-gaap/alias/current-assets@1";
/// The ID of the alias rule of [`BalanceSheetConcept::NonCurrentAssets`].
pub const NON_CURRENT_ASSETS_RULE: &str = "us-gaap/alias/non-current-assets@1";
/// The ID of the alias rule of [`BalanceSheetConcept::CashAndEquivalents`].
pub const CASH_AND_EQUIVALENTS_RULE: &str = "us-gaap/alias/cash-and-equivalents@1";
/// The ID of the alias rule of [`BalanceSheetConcept::ShortTermInvestments`].
pub const SHORT_TERM_INVESTMENTS_RULE: &str = "us-gaap/alias/short-term-investments@1";
/// The ID of the alias rule of [`BalanceSheetConcept::AccountsReceivable`].
pub const ACCOUNTS_RECEIVABLE_RULE: &str = "us-gaap/alias/accounts-receivable@1";
/// The ID of the alias rule of [`BalanceSheetConcept::Inventory`].
pub const INVENTORY_RULE: &str = "us-gaap/alias/inventory@1";
/// The ID of the alias rule of [`BalanceSheetConcept::PropertyPlantEquipment`].
pub const PROPERTY_PLANT_EQUIPMENT_RULE: &str = "us-gaap/alias/property-plant-equipment@1";
/// The ID of the alias rule of [`BalanceSheetConcept::Goodwill`].
pub const GOODWILL_RULE: &str = "us-gaap/alias/goodwill@1";
/// The ID of the alias rule of [`BalanceSheetConcept::IntangibleAssets`].
pub const INTANGIBLE_ASSETS_RULE: &str = "us-gaap/alias/intangible-assets@1";
/// The ID of the alias rule of [`BalanceSheetConcept::OperatingLeaseAssets`].
pub const OPERATING_LEASE_ASSETS_RULE: &str = "us-gaap/alias/operating-lease-assets@1";
/// The ID of the alias rule of [`BalanceSheetConcept::LiabilitiesAndEquity`].
pub const LIABILITIES_AND_EQUITY_RULE: &str = "us-gaap/alias/liabilities-and-equity@1";
/// The ID of the alias rule of [`BalanceSheetConcept::TemporaryEquity`].
pub const TEMPORARY_EQUITY_RULE: &str = "us-gaap/alias/temporary-equity@1";
/// The ID of the alias rule of [`BalanceSheetConcept::CurrentLiabilities`].
pub const CURRENT_LIABILITIES_RULE: &str = "us-gaap/alias/current-liabilities@1";
/// The ID of the alias rule of [`BalanceSheetConcept::NonCurrentLiabilities`].
pub const NON_CURRENT_LIABILITIES_RULE: &str = "us-gaap/alias/non-current-liabilities@1";
/// The ID of the alias rule of [`BalanceSheetConcept::AccountsPayable`].
pub const ACCOUNTS_PAYABLE_RULE: &str = "us-gaap/alias/accounts-payable@1";
/// The ID of the alias rule of [`BalanceSheetConcept::ShortTermDebt`].
pub const SHORT_TERM_DEBT_RULE: &str = "us-gaap/alias/short-term-debt@1";
/// The ID of the alias rule of [`BalanceSheetConcept::AccruedLiabilities`].
pub const ACCRUED_LIABILITIES_RULE: &str = "us-gaap/alias/accrued-liabilities@1";
/// The ID of the alias rule of [`BalanceSheetConcept::DeferredRevenue`].
pub const DEFERRED_REVENUE_RULE: &str = "us-gaap/alias/deferred-revenue@1";
/// The ID of the alias rule of [`BalanceSheetConcept::OperatingLeaseLiabilitiesCurrent`].
pub const OPERATING_LEASE_LIABILITIES_CURRENT_RULE: &str =
    "us-gaap/alias/operating-lease-liabilities-current@1";
/// The ID of the alias rule of [`BalanceSheetConcept::LongTermDebt`].
pub const LONG_TERM_DEBT_RULE: &str = "us-gaap/alias/long-term-debt@1";
/// The ID of the alias rule of [`BalanceSheetConcept::OperatingLeaseLiabilitiesNonCurrent`].
pub const OPERATING_LEASE_LIABILITIES_NON_CURRENT_RULE: &str =
    "us-gaap/alias/operating-lease-liabilities-non-current@1";
/// The ID of the alias rule of [`BalanceSheetConcept::DeferredTaxLiabilities`].
pub const DEFERRED_TAX_LIABILITIES_RULE: &str = "us-gaap/alias/deferred-tax-liabilities@1";
/// The ID of the alias rule of [`BalanceSheetConcept::EquityAttributableToParent`].
pub const EQUITY_ATTRIBUTABLE_TO_PARENT_RULE: &str =
    "us-gaap/alias/equity-attributable-to-parent@1";
/// The ID of the alias rule of [`BalanceSheetConcept::NoncontrollingInterest`].
pub const NONCONTROLLING_INTEREST_RULE: &str = "us-gaap/alias/noncontrolling-interest@1";
/// The ID of the alias rule of [`BalanceSheetConcept::AdditionalPaidInCapital`].
pub const ADDITIONAL_PAID_IN_CAPITAL_RULE: &str = "us-gaap/alias/additional-paid-in-capital@1";
/// The ID of the alias rule of [`BalanceSheetConcept::RetainedEarnings`].
pub const RETAINED_EARNINGS_RULE: &str = "us-gaap/alias/retained-earnings@1";
/// The ID of the alias rule of [`BalanceSheetConcept::TreasuryStock`].
pub const TREASURY_STOCK_RULE: &str = "us-gaap/alias/treasury-stock@1";
/// The ID of the alias rule of [`BalanceSheetConcept::AccumulatedOtherComprehensiveIncome`].
pub const ACCUMULATED_OTHER_COMPREHENSIVE_INCOME_RULE: &str =
    "us-gaap/alias/accumulated-other-comprehensive-income@1";
/// The ID of the alias rule of [`IncomeStatementConcept::CostOfRevenue`].
pub const COST_OF_REVENUE_RULE: &str = "us-gaap/alias/cost-of-revenue@1";
/// The ID of the alias rule of [`IncomeStatementConcept::GrossProfit`].
pub const GROSS_PROFIT_RULE: &str = "us-gaap/alias/gross-profit@1";
/// The ID of the alias rule of [`IncomeStatementConcept::SellingGeneralAdmin`].
pub const SELLING_GENERAL_ADMIN_RULE: &str = "us-gaap/alias/selling-general-admin@1";
/// The ID of the alias rule of [`IncomeStatementConcept::ResearchDevelopment`].
pub const RESEARCH_DEVELOPMENT_RULE: &str = "us-gaap/alias/research-development@1";
/// The ID of the alias rule of [`IncomeStatementConcept::InterestExpense`].
pub const INTEREST_EXPENSE_RULE: &str = "us-gaap/alias/interest-expense@1";
/// The ID of the alias rule of [`IncomeStatementConcept::OperatingExpenses`].
pub const OPERATING_EXPENSES_RULE: &str = "us-gaap/alias/operating-expenses@1";
/// The ID of the alias rule of [`IncomeStatementConcept::PretaxIncome`].
pub const PRETAX_INCOME_RULE: &str = "us-gaap/alias/pretax-income@1";
/// The ID of the alias rule of [`IncomeStatementConcept::IncomeTaxExpense`].
pub const INCOME_TAX_EXPENSE_RULE: &str = "us-gaap/alias/income-tax-expense@1";
/// The ID of the alias rule of [`IncomeStatementConcept::NetIncomeAttributableToParent`].
pub const NET_INCOME_ATTRIBUTABLE_TO_PARENT_RULE: &str =
    "us-gaap/alias/net-income-attributable-to-parent@1";
/// The ID of the alias rule of
/// [`IncomeStatementConcept::NetIncomeAttributableToNoncontrollingInterest`].
pub const NET_INCOME_ATTRIBUTABLE_TO_NONCONTROLLING_INTEREST_RULE: &str =
    "us-gaap/alias/net-income-attributable-to-noncontrolling-interest@1";
/// The ID of the alias rule of [`PerShareConcept::EarningsPerShareBasic`].
pub const EARNINGS_PER_SHARE_BASIC_RULE: &str = "us-gaap/alias/earnings-per-share-basic@1";
/// The ID of the alias rule of [`PerShareConcept::EarningsPerShareDiluted`].
pub const EARNINGS_PER_SHARE_DILUTED_RULE: &str = "us-gaap/alias/earnings-per-share-diluted@1";
/// The elements of [`PerShareConcept::EarningsPerShareBasic`], in priority order.
///
/// A partnership has units in place of shares, so its net income per limited partnership unit comes after the elements for
/// shares. The net income per unit of the general partner alone is not in the list.
pub const EARNINGS_PER_SHARE_BASIC: &[&str] = &[
    "EarningsPerShareBasic",
    "EarningsPerShareBasicAndDiluted",
    "NetIncomeLossPerOutstandingLimitedPartnershipUnitBasicNetOfTax",
    "NetIncomeLossPerOutstandingLimitedPartnershipAndGeneralPartnershipUnitBasic",
    "NetIncomeLossPerOutstandingLimitedPartnershipAndGeneralPartnershipUnitBasicAndDiluted",
];
/// The elements of [`PerShareConcept::EarningsPerShareDiluted`], in priority order.
///
/// The elements for units follow the rule of [`EARNINGS_PER_SHARE_BASIC`].
pub const EARNINGS_PER_SHARE_DILUTED: &[&str] = &[
    "EarningsPerShareDiluted",
    "EarningsPerShareBasicAndDiluted",
    "NetIncomeLossNetOfTaxPerOutstandingLimitedPartnershipUnitDiluted",
    "NetIncomeLossPerOutstandingLimitedPartnershipAndGeneralPartnershipUnitBasicAndDiluted",
];
/// The elements of [`AverageSharesConcept::WeightedAverageSharesBasic`], in priority order.
pub const WEIGHTED_AVERAGE_SHARES_BASIC: &[&str] = &[
    "WeightedAverageNumberOfSharesOutstandingBasic",
    "WeightedAverageNumberOfShareOutstandingBasicAndDiluted",
    "WeightedAverageLimitedPartnershipUnitsOutstanding",
    "WeightedAverageLimitedPartnershipAndGeneralPartnershipUnitsOutstandingBasic",
    "WeightedAverageNumberOfLimitedPartnershipAndGeneralPartnershipUnitOutstandingBasicAndDiluted",
];
/// The elements of [`AverageSharesConcept::WeightedAverageSharesDiluted`], in priority order.
pub const WEIGHTED_AVERAGE_SHARES_DILUTED: &[&str] = &[
    "WeightedAverageNumberOfDilutedSharesOutstanding",
    "WeightedAverageNumberOfShareOutstandingBasicAndDiluted",
    "WeightedAverageLimitedPartnershipUnitsOutstandingDiluted",
    "WeightedAverageNumberOfLimitedPartnershipAndGeneralPartnershipUnitOutstandingBasicAndDiluted",
];
/// The elements of the income that belongs to the common stock. The earnings per share divide it by the average number of
/// shares.
pub const INCOME_OF_THE_COMMON_STOCK: &[&str] = &[
    "NetIncomeLoss",
    "NetIncomeLossAvailableToCommonStockholdersBasic",
    "NetIncomeLossAvailableToCommonStockholdersDiluted",
];
/// The ID of the share class rule of [`PerShareConcept::EarningsPerShareBasic`].
pub const EARNINGS_PER_SHARE_BASIC_CLASS_RULE: &str =
    "us-gaap/share-class/earnings-per-share-basic@2";
/// The ID of the share class rule of [`PerShareConcept::EarningsPerShareDiluted`].
pub const EARNINGS_PER_SHARE_DILUTED_CLASS_RULE: &str =
    "us-gaap/share-class/earnings-per-share-diluted@2";
/// The ID of the rule that adds the two parts of [`PerShareConcept::EarningsPerShareBasic`].
pub const EARNINGS_PER_SHARE_BASIC_SUM_RULE: &str = "us-gaap/proven-sum/earnings-per-share-basic@1";
/// The ID of the rule that adds the two parts of [`PerShareConcept::EarningsPerShareDiluted`].
pub const EARNINGS_PER_SHARE_DILUTED_SUM_RULE: &str =
    "us-gaap/proven-sum/earnings-per-share-diluted@1";
/// The elements of the basic earnings per share of the continuing operations, in priority order.
pub const CONTINUING_EARNINGS_PER_SHARE_BASIC: &[&str] = &[
    "IncomeLossFromContinuingOperationsPerBasicShare",
    "IncomeLossFromContinuingOperationsPerBasicAndDilutedShare",
];
/// The elements of the diluted earnings per share of the continuing operations, in priority order.
pub const CONTINUING_EARNINGS_PER_SHARE_DILUTED: &[&str] = &[
    "IncomeLossFromContinuingOperationsPerDilutedShare",
    "IncomeLossFromContinuingOperationsPerBasicAndDilutedShare",
];
/// The elements of the basic earnings per share of the discontinued operations, in priority order.
pub const DISCONTINUED_EARNINGS_PER_SHARE_BASIC: &[&str] = &[
    "IncomeLossFromDiscontinuedOperationsNetOfTaxPerBasicShare",
    "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTaxPerBasicShare",
    "IncomeLossFromDiscontinuedOperationsNetOfTaxPerBasicAndDilutedShare",
    "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTaxPerBasicAndDilutedShare",
];
/// The elements of the diluted earnings per share of the discontinued operations, in priority order.
pub const DISCONTINUED_EARNINGS_PER_SHARE_DILUTED: &[&str] = &[
    "IncomeLossFromDiscontinuedOperationsNetOfTaxPerDilutedShare",
    "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTaxPerDilutedShare",
    "IncomeLossFromDiscontinuedOperationsNetOfTaxPerBasicAndDilutedShare",
    "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTaxPerBasicAndDilutedShare",
];
/// The elements of the income that the basic earnings per share divide, in priority order.
pub const INCOME_OF_THE_BASIC_EARNINGS_PER_SHARE: &[&str] = &[
    "NetIncomeLossAvailableToCommonStockholdersBasic",
    "NetIncomeLoss",
];
/// The elements of the income that the diluted earnings per share divide, in priority order.
pub const INCOME_OF_THE_DILUTED_EARNINGS_PER_SHARE: &[&str] = &[
    "NetIncomeLossAvailableToCommonStockholdersDiluted",
    "NetIncomeLossAvailableToCommonStockholdersBasic",
    "NetIncomeLoss",
];
/// The elements of the income of the discontinued operations, in any order.
pub const INCOME_OF_THE_DISCONTINUED_OPERATIONS: &[&str] = &[
    "IncomeLossFromDiscontinuedOperationsNetOfTax",
    "IncomeLossFromDiscontinuedOperationsNetOfTaxAttributableToReportingEntity",
    "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTax",
];
/// The ID of the alias rule of [`ShareCountConcept::SharesOutstanding`].
pub const SHARES_OUTSTANDING_RULE: &str = "us-gaap/alias/shares-outstanding@1";
/// The ID of the alias rule of [`ShareCountConcept::CommonSharesIssued`].
pub const COMMON_SHARES_ISSUED_RULE: &str = "us-gaap/alias/common-shares-issued@1";
/// The ID of the alias rule of [`ShareCountConcept::CommonSharesAuthorized`].
pub const COMMON_SHARES_AUTHORIZED_RULE: &str = "us-gaap/alias/common-shares-authorized@1";
/// The ID of the alias rule of [`ShareCountConcept::PreferredSharesOutstanding`].
pub const PREFERRED_SHARES_OUTSTANDING_RULE: &str = "us-gaap/alias/preferred-shares-outstanding@1";
/// The ID of the alias rule of [`ShareCountConcept::PreferredSharesIssued`].
pub const PREFERRED_SHARES_ISSUED_RULE: &str = "us-gaap/alias/preferred-shares-issued@1";
/// The ID of the alias rule of [`ShareCountConcept::PreferredSharesAuthorized`].
pub const PREFERRED_SHARES_AUTHORIZED_RULE: &str = "us-gaap/alias/preferred-shares-authorized@1";
/// The ID of the alias rule of [`ShareCountConcept::RedeemableSharesOutstanding`].
pub const REDEEMABLE_SHARES_OUTSTANDING_RULE: &str =
    "us-gaap/alias/redeemable-shares-outstanding@1";
/// The ID of the alias rule of [`ShareCountConcept::RedeemableSharesIssued`].
pub const REDEEMABLE_SHARES_ISSUED_RULE: &str = "us-gaap/alias/redeemable-shares-issued@1";
/// The ID of the alias rule of [`ShareCountConcept::RedeemableSharesAuthorized`].
pub const REDEEMABLE_SHARES_AUTHORIZED_RULE: &str = "us-gaap/alias/redeemable-shares-authorized@1";
/// The ID of the alias rule of [`ShareCountConcept::UnspecifiedSharesOutstanding`].
pub const UNSPECIFIED_SHARES_OUTSTANDING_RULE: &str =
    "us-gaap/alias/unspecified-shares-outstanding@1";
/// The ID of the alias rule of [`ShareCountConcept::UnspecifiedSharesIssued`].
pub const UNSPECIFIED_SHARES_ISSUED_RULE: &str = "us-gaap/alias/unspecified-shares-issued@1";
/// The ID of the alias rule of [`ShareCountConcept::TreasurySharesHeld`].
pub const TREASURY_SHARES_HELD_RULE: &str = "us-gaap/alias/treasury-shares-held@1";
/// The ID of the alias rule of [`ShareCountConcept::CommonTreasurySharesHeld`].
pub const COMMON_TREASURY_SHARES_HELD_RULE: &str = "us-gaap/alias/common-treasury-shares-held@1";
/// The ID of the alias rule of [`ShareCountConcept::PreferredTreasurySharesHeld`].
pub const PREFERRED_TREASURY_SHARES_HELD_RULE: &str =
    "us-gaap/alias/preferred-treasury-shares-held@1";
/// The ID of the alias rule of [`ShareCountConcept::SharesBoughtIntoTreasury`].
pub const SHARES_BOUGHT_INTO_TREASURY_RULE: &str = "us-gaap/alias/shares-bought-into-treasury@1";
/// The ID of the alias rule of [`ShareCountConcept::SharesBoughtBack`].
pub const SHARES_BOUGHT_BACK_RULE: &str = "us-gaap/alias/shares-bought-back@1";
/// The ID of the alias rule of [`ShareCountConcept::SharesBoughtAndRetired`].
pub const SHARES_BOUGHT_AND_RETIRED_RULE: &str = "us-gaap/alias/shares-bought-and-retired@1";
/// The ID of the alias rule of [`AverageSharesConcept::WeightedAverageSharesBasic`].
pub const WEIGHTED_AVERAGE_SHARES_BASIC_RULE: &str =
    "us-gaap/alias/weighted-average-shares-basic@1";
/// The ID of the alias rule of [`AverageSharesConcept::WeightedAverageSharesDiluted`].
pub const WEIGHTED_AVERAGE_SHARES_DILUTED_RULE: &str =
    "us-gaap/alias/weighted-average-shares-diluted@1";
/// The ID of the alias rule of [`DebtMaturityConcept::LongTermDebtIncludingCurrentMaturities`].
pub const LONG_TERM_DEBT_INCLUDING_CURRENT_MATURITIES_RULE: &str =
    "us-gaap/alias/long-term-debt-including-current-maturities@1";
/// The ID of the alias rule of [`DebtMaturityConcept::DebtDueInYearOne`].
pub const DEBT_DUE_IN_YEAR_ONE_RULE: &str = "us-gaap/alias/debt-due-in-year-one@1";
/// The ID of the alias rule of [`DebtMaturityConcept::DebtDueInYearTwo`].
pub const DEBT_DUE_IN_YEAR_TWO_RULE: &str = "us-gaap/alias/debt-due-in-year-two@1";
/// The ID of the alias rule of [`DebtMaturityConcept::DebtDueInYearThree`].
pub const DEBT_DUE_IN_YEAR_THREE_RULE: &str = "us-gaap/alias/debt-due-in-year-three@1";
/// The ID of the alias rule of [`DebtMaturityConcept::DebtDueInYearFour`].
pub const DEBT_DUE_IN_YEAR_FOUR_RULE: &str = "us-gaap/alias/debt-due-in-year-four@1";
/// The ID of the alias rule of [`DebtMaturityConcept::DebtDueInYearFive`].
pub const DEBT_DUE_IN_YEAR_FIVE_RULE: &str = "us-gaap/alias/debt-due-in-year-five@1";
/// The ID of the alias rule of [`DebtMaturityConcept::DebtDueAfterYearFive`].
pub const DEBT_DUE_AFTER_YEAR_FIVE_RULE: &str = "us-gaap/alias/debt-due-after-year-five@1";
/// The ID of the alias rule of [`CashFlowConcept::DepreciationAmortization`].
pub const DEPRECIATION_AMORTIZATION_RULE: &str = "us-gaap/alias/depreciation-amortization@1";
/// The ID of the alias rule of [`CashFlowConcept::CapitalExpenditures`].
pub const CAPITAL_EXPENDITURES_RULE: &str = "us-gaap/alias/capital-expenditures@1";
/// The ID of the alias rule of [`CashFlowConcept::Acquisitions`].
pub const ACQUISITIONS_RULE: &str = "us-gaap/alias/acquisitions@1";
/// The ID of the alias rule of [`CashFlowConcept::InvestmentPurchases`].
pub const INVESTMENT_PURCHASES_RULE: &str = "us-gaap/alias/investment-purchases@1";
/// The ID of the alias rule of [`CashFlowConcept::InvestmentProceeds`].
pub const INVESTMENT_PROCEEDS_RULE: &str = "us-gaap/alias/investment-proceeds@1";
/// The ID of the alias rule of [`CashFlowConcept::DividendsPaid`].
pub const DIVIDENDS_PAID_RULE: &str = "us-gaap/alias/dividends-paid@1";
/// The ID of the alias rule of [`CashFlowConcept::ShareRepurchases`].
pub const SHARE_REPURCHASES_RULE: &str = "us-gaap/alias/share-repurchases@1";
/// The ID of the alias rule of [`CashFlowConcept::DebtIssued`].
pub const DEBT_ISSUED_RULE: &str = "us-gaap/alias/debt-issued@1";
/// The ID of the alias rule of [`CashFlowConcept::DebtRepaid`].
pub const DEBT_REPAID_RULE: &str = "us-gaap/alias/debt-repaid@1";
/// The ID of the alias rule of [`CashFlowConcept::DebtChange`].
pub const DEBT_CHANGE_RULE: &str = "us-gaap/alias/debt-change@1";
/// The ID of the alias rule of [`CashFlowConcept::StockIssued`].
pub const STOCK_ISSUED_RULE: &str = "us-gaap/alias/stock-issued@1";
/// The ID of the alias rule of [`CashFlowConcept::ShareBasedCompensation`].
pub const SHARE_BASED_COMPENSATION_RULE: &str = "us-gaap/alias/share-based-compensation@1";
/// The ID of the alias rule of [`CashFlowConcept::NetChangeInCash`].
pub const NET_CHANGE_IN_CASH_RULE: &str = "us-gaap/alias/net-change-in-cash@1";
/// The ID of the alias rule of [`CashFlowConcept::ExchangeRateEffect`].
pub const EXCHANGE_RATE_EFFECT_RULE: &str = "us-gaap/alias/exchange-rate-effect@1";
/// The ID of the alias rule of [`CashFlowConcept::CashAndRestrictedCash`].
pub const CASH_AND_RESTRICTED_CASH_RULE: &str = "us-gaap/alias/cash-and-restricted-cash@1";
/// The ID of the alias rule of [`IncomeStatementConcept::OtherComprehensiveIncome`].
pub const OTHER_COMPREHENSIVE_INCOME_RULE: &str = "us-gaap/alias/other-comprehensive-income@1";
/// The ID of the alias rule of [`IncomeStatementConcept::ComprehensiveIncome`].
pub const COMPREHENSIVE_INCOME_RULE: &str = "us-gaap/alias/comprehensive-income@1";
/// The ID of the alias rule of [`BalanceSheetConcept::CashAndDueFromBanks`].
pub const CASH_AND_DUE_FROM_BANKS_RULE: &str = "us-gaap/alias/cash-and-due-from-banks@1";
/// The ID of the alias rule of [`BalanceSheetConcept::InterestBearingDepositsInBanks`].
pub const INTEREST_BEARING_DEPOSITS_IN_BANKS_RULE: &str =
    "us-gaap/alias/interest-bearing-deposits-in-banks@1";
/// The ID of the alias rule of [`BalanceSheetConcept::AvailableForSaleSecurities`].
pub const AVAILABLE_FOR_SALE_SECURITIES_RULE: &str =
    "us-gaap/alias/available-for-sale-securities@1";
/// The ID of the alias rule of [`BalanceSheetConcept::HeldToMaturitySecurities`].
pub const HELD_TO_MATURITY_SECURITIES_RULE: &str = "us-gaap/alias/held-to-maturity-securities@1";
/// The ID of the alias rule of [`BalanceSheetConcept::LoansNet`].
pub const LOANS_NET_RULE: &str = "us-gaap/alias/loans-net@1";
/// The ID of the alias rule of [`BalanceSheetConcept::Deposits`].
pub const DEPOSITS_RULE: &str = "us-gaap/alias/deposits@1";
/// The ID of the alias rule of [`CashFlowConcept::LoansOriginatedNet`].
pub const LOANS_ORIGINATED_NET_RULE: &str = "us-gaap/alias/loans-originated-net@1";
/// The ID of the alias rule of [`CashFlowConcept::DepositsChange`].
pub const DEPOSITS_CHANGE_RULE: &str = "us-gaap/alias/deposits-change@1";
/// The ID of the alias rule of [`IncomeStatementConcept::OperatingInterestIncome`].
pub const OPERATING_INTEREST_INCOME_RULE: &str = "us-gaap/alias/operating-interest-income@1";
/// The ID of the alias rule of [`IncomeStatementConcept::OperatingInterestExpense`].
pub const OPERATING_INTEREST_EXPENSE_RULE: &str = "us-gaap/alias/operating-interest-expense@1";
/// The ID of the alias rule of [`IncomeStatementConcept::NetInterestIncome`].
pub const NET_INTEREST_INCOME_RULE: &str = "us-gaap/alias/net-interest-income@1";
/// The ID of the alias rule of [`IncomeStatementConcept::NoninterestIncome`].
pub const NONINTEREST_INCOME_RULE: &str = "us-gaap/alias/noninterest-income@1";
/// The ID of the alias rule of [`IncomeStatementConcept::ProvisionForCreditLosses`].
pub const PROVISION_FOR_CREDIT_LOSSES_RULE: &str = "us-gaap/alias/provision-for-credit-losses@1";
/// The ID of the alias rule of [`IncomeStatementConcept::NoninterestExpense`].
pub const NONINTEREST_EXPENSE_RULE: &str = "us-gaap/alias/noninterest-expense@1";
/// The ID of the alias rule of [`IncomeStatementConcept::CompensationExpense`].
pub const COMPENSATION_EXPENSE_RULE: &str = "us-gaap/alias/compensation-expense@1";
/// The ID of the alias rule of [`IncomeStatementConcept::OccupancyExpense`].
pub const OCCUPANCY_EXPENSE_RULE: &str = "us-gaap/alias/occupancy-expense@1";
/// The ID of the alias rule of [`IncomeStatementConcept::PremiumsEarned`].
pub const PREMIUMS_EARNED_RULE: &str = "us-gaap/alias/premiums-earned@1";
/// The ID of the alias rule of [`IncomeStatementConcept::NetInvestmentIncome`].
pub const NET_INVESTMENT_INCOME_RULE: &str = "us-gaap/alias/net-investment-income@1";
/// The ID of the alias rule of [`IncomeStatementConcept::CustomerRevenue`].
pub const CUSTOMER_REVENUE_RULE: &str = "us-gaap/alias/customer-revenue@1";
/// The ID of the alias rule of [`IncomeStatementConcept::LeaseIncome`].
pub const LEASE_INCOME_RULE: &str = "us-gaap/alias/lease-income@1";
/// The ID of the alias rule of [`IncomeStatementConcept::BenefitsLossesAndExpenses`].
pub const BENEFITS_LOSSES_AND_EXPENSES_RULE: &str = "us-gaap/alias/benefits-losses-and-expenses@1";
/// The ID of the alias rule of [`IncomeStatementConcept::PolicyholderBenefitsAndClaims`].
pub const POLICYHOLDER_BENEFITS_AND_CLAIMS_RULE: &str =
    "us-gaap/alias/policyholder-benefits-and-claims@1";
/// The ID of the alias rule of [`IncomeStatementConcept::PolicyAcquisitionCostAmortization`].
pub const POLICY_ACQUISITION_COST_AMORTIZATION_RULE: &str =
    "us-gaap/alias/policy-acquisition-cost-amortization@1";
/// The ID of the alias rule of [`IncomeStatementConcept::InterestCreditedToPolicyholders`].
pub const INTEREST_CREDITED_TO_POLICYHOLDERS_RULE: &str =
    "us-gaap/alias/interest-credited-to-policyholders@1";
/// The ID of the alias rule of [`BalanceSheetConcept::Investments`].
pub const INVESTMENTS_RULE: &str = "us-gaap/alias/investments@1";
/// The ID of the alias rule of [`BalanceSheetConcept::PremiumsReceivable`].
pub const PREMIUMS_RECEIVABLE_RULE: &str = "us-gaap/alias/premiums-receivable@1";
/// The ID of the alias rule of [`BalanceSheetConcept::ReinsuranceRecoverables`].
pub const REINSURANCE_RECOVERABLES_RULE: &str = "us-gaap/alias/reinsurance-recoverables@1";
/// The ID of the alias rule of [`BalanceSheetConcept::DeferredPolicyAcquisitionCosts`].
pub const DEFERRED_POLICY_ACQUISITION_COSTS_RULE: &str =
    "us-gaap/alias/deferred-policy-acquisition-costs@1";
/// The ID of the alias rule of [`BalanceSheetConcept::SeparateAccountAssets`].
pub const SEPARATE_ACCOUNT_ASSETS_RULE: &str = "us-gaap/alias/separate-account-assets@1";
/// The ID of the alias rule of [`CashFlowConcept::PolicyholderDeposits`].
pub const POLICYHOLDER_DEPOSITS_RULE: &str = "us-gaap/alias/policyholder-deposits@1";
/// The ID of the alias rule of [`CashFlowConcept::PolicyholderWithdrawals`].
pub const POLICYHOLDER_WITHDRAWALS_RULE: &str = "us-gaap/alias/policyholder-withdrawals@1";
/// The ID of the alias rule of [`BalanceSheetConcept::UnpaidClaims`].
pub const UNPAID_CLAIMS_RULE: &str = "us-gaap/alias/unpaid-claims@1";
/// The ID of the alias rule of [`BalanceSheetConcept::FuturePolicyBenefits`].
pub const FUTURE_POLICY_BENEFITS_RULE: &str = "us-gaap/alias/future-policy-benefits@1";
/// The ID of the alias rule of [`BalanceSheetConcept::UnearnedPremiums`].
pub const UNEARNED_PREMIUMS_RULE: &str = "us-gaap/alias/unearned-premiums@1";
/// The ID of the alias rule of [`BalanceSheetConcept::PolicyholderFunds`].
pub const POLICYHOLDER_FUNDS_RULE: &str = "us-gaap/alias/policyholder-funds@1";
/// The ID of the alias rule of [`BalanceSheetConcept::SeparateAccountLiabilities`].
pub const SEPARATE_ACCOUNT_LIABILITIES_RULE: &str = "us-gaap/alias/separate-account-liabilities@1";

/// The definitions whose concept a company need not report.
pub const OPTIONAL_CONCEPTS: &[ConceptDefinition] = &[
    // Balance Sheet detail
    ConceptDefinition::new(
        BalanceSheetConcept::CurrentAssets.element(),
        &["AssetsCurrent"],
        CURRENT_ASSETS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::NonCurrentAssets.element(),
        // Most filers report no noncurrent total. For them, `core/roll-up/assets@1` derives it
        // as `Assets` less `CurrentAssets`.
        &["AssetsNoncurrent"],
        NON_CURRENT_ASSETS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::CashAndEquivalents.element(),
        // `Cash` is a part, next to the cash equivalents. `PART_CONCEPTS` holds it.
        &["CashAndCashEquivalentsAtCarryingValue"],
        CASH_AND_EQUIVALENTS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::ShortTermInvestments.element(),
        // `MarketableSecuritiesCurrent` is a part, next to debt securities, equity securities,
        // and other short-term investments. `PART_CONCEPTS` holds it.
        &["ShortTermInvestments"],
        SHORT_TERM_INVESTMENTS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::AccountsReceivable.element(),
        // `ReceivablesNetCurrent` is not in the list. It is wider than the standard concept: it
        // also holds receivables that are not from customers, such as notes and receivables from
        // related parties. A filer that shows one line for all receivables gets no value.
        &["AccountsReceivableNetCurrent"],
        ACCOUNTS_RECEIVABLE_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::Inventory.element(),
        &["InventoryNet"],
        INVENTORY_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::PropertyPlantEquipment.element(),
        // `PropertyPlantAndEquipmentAndFinanceLeaseRightOfUseAssetAfterAccumulatedDepreciationAndAmortization`
        // is not in the list. It is wider than the standard concept: it also holds the right-of-use
        // assets of finance leases. A filer that shows both in one line gets no value.
        &["PropertyPlantAndEquipmentNet"],
        PROPERTY_PLANT_EQUIPMENT_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::Goodwill.element(),
        &["Goodwill"],
        GOODWILL_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::IntangibleAssets.element(),
        // `FiniteLivedIntangibleAssetsNet` is a part, next to
        // `IndefiniteLivedIntangibleAssetsExcludingGoodwill`. `PART_CONCEPTS` holds it.
        &["IntangibleAssetsNetExcludingGoodwill"],
        INTANGIBLE_ASSETS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::OperatingLeaseAssets.element(),
        &["OperatingLeaseRightOfUseAsset"],
        OPERATING_LEASE_ASSETS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::LiabilitiesAndEquity.element(),
        &["LiabilitiesAndStockholdersEquity"],
        LIABILITIES_AND_EQUITY_RULE,
        true,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::TemporaryEquity.element(),
        // The total with the redeemable noncontrolling interest. The two parts of the total are in
        // `PART_CONCEPTS`.
        &["TemporaryEquityCarryingAmountIncludingPortionAttributableToNoncontrollingInterests"],
        TEMPORARY_EQUITY_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::CurrentLiabilities.element(),
        &["LiabilitiesCurrent"],
        CURRENT_LIABILITIES_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::NonCurrentLiabilities.element(),
        // Most filers report no noncurrent total. For them, `core/roll-up/liabilities@1` derives
        // it as `Liabilities` less `CurrentLiabilities`.
        &["LiabilitiesNoncurrent"],
        NON_CURRENT_LIABILITIES_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::AccountsPayable.element(),
        // `AccountsPayableAndAccruedLiabilitiesCurrent` is not in the list. It is wider than the
        // standard concept: it also holds accrued liabilities.
        &["AccountsPayableCurrent"],
        ACCOUNTS_PAYABLE_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::ShortTermDebt.element(),
        // `DebtCurrent` holds the current finance lease obligations, so the standard concept holds
        // them too. No US GAAP concept holds current debt without leases. The two parts of the total
        // are in `PART_CONCEPTS`.
        &["DebtCurrent"],
        SHORT_TERM_DEBT_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::AccruedLiabilities.element(),
        // `AccountsPayableAndAccruedLiabilitiesCurrent` is not in the list. It is wider than the
        // standard concept: it also holds accounts payable.
        &["AccruedLiabilitiesCurrent"],
        ACCRUED_LIABILITIES_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::DeferredRevenue.element(),
        // `DeferredRevenueCurrent` is not in the list. It is wider than the standard concept: it also
        // holds `DeferredIncomeCurrent`.
        &["ContractWithCustomerLiabilityCurrent"],
        DEFERRED_REVENUE_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::OperatingLeaseLiabilitiesCurrent.element(),
        &["OperatingLeaseLiabilityCurrent"],
        OPERATING_LEASE_LIABILITIES_CURRENT_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::LongTermDebt.element(),
        // The parent is `NonCurrentLiabilities`, so the list holds the noncurrent part only.
        // Two concepts are not in the list, because they are wider than the standard concept.
        // `LongTermDebt` also holds the current maturities. `LongTermDebtAndCapitalLeaseObligations`
        // also holds finance lease obligations. A filer that shows debt and finance leases in one
        // line gets no value.
        &["LongTermDebtNoncurrent"],
        LONG_TERM_DEBT_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::OperatingLeaseLiabilitiesNonCurrent.element(),
        // `OperatingLeaseLiability` is not in the list. It also holds the current part.
        &["OperatingLeaseLiabilityNoncurrent"],
        OPERATING_LEASE_LIABILITIES_NON_CURRENT_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::DeferredTaxLiabilities.element(),
        &["DeferredIncomeTaxLiabilitiesNet"],
        DEFERRED_TAX_LIABILITIES_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::EquityAttributableToParent.element(),
        // `StockholdersEquity` is also the part of `Equity` in `PART_CONCEPTS`.
        &["StockholdersEquity"],
        EQUITY_ATTRIBUTABLE_TO_PARENT_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::NoncontrollingInterest.element(),
        &["MinorityInterest"],
        NONCONTROLLING_INTEREST_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::AdditionalPaidInCapital.element(),
        // `AdditionalPaidInCapitalCommonStock` is a part. `PART_CONCEPTS` holds it.
        &["AdditionalPaidInCapital"],
        ADDITIONAL_PAID_IN_CAPITAL_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::RetainedEarnings.element(),
        &["RetainedEarningsAccumulatedDeficit"],
        RETAINED_EARNINGS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::TreasuryStock.element(),
        // The value is positive: the parent subtracts it. `TreasuryStockCommonValue` is a part.
        // `PART_CONCEPTS` holds it.
        &["TreasuryStockValue"],
        TREASURY_STOCK_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::AccumulatedOtherComprehensiveIncome.element(),
        &["AccumulatedOtherComprehensiveIncomeLossNetOfTax"],
        ACCUMULATED_OTHER_COMPREHENSIVE_INCOME_RULE,
        false,
    ),
    // Income Statement detail
    ConceptDefinition::new(
        IncomeStatementConcept::CostOfRevenue.element(),
        // `CostOfGoodsAndServicesSold` is a part. `PART_CONCEPTS` holds it.
        &["CostOfRevenue"],
        COST_OF_REVENUE_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::GrossProfit.element(),
        &["GrossProfit"],
        GROSS_PROFIT_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::SellingGeneralAdmin.element(),
        // `GeneralAndAdministrativeExpense` is a part. `PART_CONCEPTS` holds it.
        &["SellingGeneralAndAdministrativeExpense"],
        SELLING_GENERAL_ADMIN_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::ResearchDevelopment.element(),
        // `ResearchAndDevelopmentExpenseExcludingAcquiredInProcessCost` is a part.
        // `PART_CONCEPTS` holds it.
        &["ResearchAndDevelopmentExpense"],
        RESEARCH_DEVELOPMENT_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::InterestExpense.element(),
        // `PART_CONCEPTS` holds the parts.
        &["InterestExpense"],
        INTEREST_EXPENSE_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::OperatingExpenses.element(),
        // `CostsAndExpenses` is not in the list. It is wider than the standard concept: it also
        // holds the cost of revenue.
        &["OperatingExpenses"],
        OPERATING_EXPENSES_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::PretaxIncome.element(),
        // `IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments`
        // is a part, next to the income of equity method investments. The domestic pretax income is a
        // part, next to the foreign one. `PART_CONCEPTS` holds both.
        &[
            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest",
        ],
        PRETAX_INCOME_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::IncomeTaxExpense.element(),
        &["IncomeTaxExpenseBenefit"],
        INCOME_TAX_EXPENSE_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::NetIncomeAttributableToParent.element(),
        // `NetIncomeLoss` is also the part of `NetIncome`. `PART_CONCEPTS` holds it.
        &["NetIncomeLoss"],
        NET_INCOME_ATTRIBUTABLE_TO_PARENT_RULE,
        true,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::NetIncomeAttributableToNoncontrollingInterest.element(),
        &["NetIncomeLossAttributableToNoncontrollingInterest"],
        NET_INCOME_ATTRIBUTABLE_TO_NONCONTROLLING_INTEREST_RULE,
        false,
    ),
    ConceptDefinition::new(
        PerShareConcept::EarningsPerShareBasic.element(),
        // `EarningsPerShareBasicAndDiluted` is one value for both, so it equals the basic value.
        // The 2026 schema no longer holds it, but older filings report it.
        EARNINGS_PER_SHARE_BASIC,
        EARNINGS_PER_SHARE_BASIC_RULE,
        false,
    ),
    ConceptDefinition::new(
        PerShareConcept::EarningsPerShareDiluted.element(),
        // `EarningsPerShareBasicAndDiluted` is one value for both, so it equals the diluted value.
        // The 2026 schema no longer holds it, but older filings report it.
        EARNINGS_PER_SHARE_DILUTED,
        EARNINGS_PER_SHARE_DILUTED_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::SharesOutstanding.element(),
        // `dei:EntityCommonStockSharesOutstanding` is not in the list. It holds the count at the
        // date of the cover page, not at the end of the period.
        &["CommonStockSharesOutstanding"],
        SHARES_OUTSTANDING_RULE,
        false,
    ),
    // Each other share count lists one element. A filing can report two of the buyback elements for
    // one period with different values, and a list keeps only the first.
    ConceptDefinition::new(
        ShareCountConcept::CommonSharesIssued.element(),
        &["CommonStockSharesIssued"],
        COMMON_SHARES_ISSUED_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::CommonSharesAuthorized.element(),
        &["CommonStockSharesAuthorized"],
        COMMON_SHARES_AUTHORIZED_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::PreferredSharesOutstanding.element(),
        &["PreferredStockSharesOutstanding"],
        PREFERRED_SHARES_OUTSTANDING_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::PreferredSharesIssued.element(),
        &["PreferredStockSharesIssued"],
        PREFERRED_SHARES_ISSUED_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::PreferredSharesAuthorized.element(),
        &["PreferredStockSharesAuthorized"],
        PREFERRED_SHARES_AUTHORIZED_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::RedeemableSharesOutstanding.element(),
        &["TemporaryEquitySharesOutstanding"],
        REDEEMABLE_SHARES_OUTSTANDING_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::RedeemableSharesIssued.element(),
        &["TemporaryEquitySharesIssued"],
        REDEEMABLE_SHARES_ISSUED_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::RedeemableSharesAuthorized.element(),
        &["TemporaryEquitySharesAuthorized"],
        REDEEMABLE_SHARES_AUTHORIZED_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::UnspecifiedSharesOutstanding.element(),
        &["SharesOutstanding"],
        UNSPECIFIED_SHARES_OUTSTANDING_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::UnspecifiedSharesIssued.element(),
        &["SharesIssued"],
        UNSPECIFIED_SHARES_ISSUED_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::TreasurySharesHeld.element(),
        // The 2026 schema no longer holds it, but older filings report it.
        &["TreasuryStockShares"],
        TREASURY_SHARES_HELD_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::CommonTreasurySharesHeld.element(),
        &["TreasuryStockCommonShares"],
        COMMON_TREASURY_SHARES_HELD_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::PreferredTreasurySharesHeld.element(),
        &["TreasuryStockPreferredShares"],
        PREFERRED_TREASURY_SHARES_HELD_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::SharesBoughtIntoTreasury.element(),
        &["TreasuryStockSharesAcquired"],
        SHARES_BOUGHT_INTO_TREASURY_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::SharesBoughtBack.element(),
        &["StockRepurchasedDuringPeriodShares"],
        SHARES_BOUGHT_BACK_RULE,
        false,
    ),
    ConceptDefinition::new(
        ShareCountConcept::SharesBoughtAndRetired.element(),
        &["StockRepurchasedAndRetiredDuringPeriodShares"],
        SHARES_BOUGHT_AND_RETIRED_RULE,
        false,
    ),
    // `WeightedAverageNumberOfShareOutstandingBasicAndDiluted` is one value for both, as for
    // earnings per share. The units of a partnership come after the shares, also as for earnings per share.
    ConceptDefinition::new(
        AverageSharesConcept::WeightedAverageSharesBasic.element(),
        WEIGHTED_AVERAGE_SHARES_BASIC,
        WEIGHTED_AVERAGE_SHARES_BASIC_RULE,
        false,
    ),
    ConceptDefinition::new(
        AverageSharesConcept::WeightedAverageSharesDiluted.element(),
        WEIGHTED_AVERAGE_SHARES_DILUTED,
        WEIGHTED_AVERAGE_SHARES_DILUTED_RULE,
        false,
    ),
    // Debt maturities. The ladder of `LongTermDebtAndCapitalLeaseObligations` holds finance
    // leases, and a concept that covers two buckets, such as
    // `LongTermDebtMaturingInYearsTwoAndThree`, equals no bucket. Both stay as-is facts.
    ConceptDefinition::new(
        DebtMaturityConcept::LongTermDebtIncludingCurrentMaturities.element(),
        // The total of the ladder, current maturities included. `BalanceSheetConcept::LongTermDebt`
        // takes `LongTermDebtNoncurrent`, which leaves them out.
        // The wide concept also holds finance leases, so it comes last and names its scope.
        &[
            "LongTermDebt",
            "LongTermDebtAndCapitalLeaseObligationsIncludingCurrentMaturities",
        ],
        LONG_TERM_DEBT_INCLUDING_CURRENT_MATURITIES_RULE,
        false,
    )
    .with_scopes(&[(
        "LongTermDebtAndCapitalLeaseObligationsIncludingCurrentMaturities",
        Scope::IncludesFinanceLeases,
    )]),
    // A bucket lists the concept in fiscal years first and the rolling concept second. At a fiscal
    // year end, the two hold the same amount.
    ConceptDefinition::new(
        DebtMaturityConcept::DebtDueInYearOne.element(),
        &[
            "LongTermDebtMaturitiesRepaymentsOfPrincipalInNextTwelveMonths",
            "LongTermDebtMaturitiesRepaymentsOfPrincipalInNextRollingTwelveMonths",
        ],
        DEBT_DUE_IN_YEAR_ONE_RULE,
        false,
    ),
    ConceptDefinition::new(
        DebtMaturityConcept::DebtDueInYearTwo.element(),
        &[
            "LongTermDebtMaturitiesRepaymentsOfPrincipalInYearTwo",
            "LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearTwo",
        ],
        DEBT_DUE_IN_YEAR_TWO_RULE,
        false,
    ),
    ConceptDefinition::new(
        DebtMaturityConcept::DebtDueInYearThree.element(),
        &[
            "LongTermDebtMaturitiesRepaymentsOfPrincipalInYearThree",
            "LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearThree",
        ],
        DEBT_DUE_IN_YEAR_THREE_RULE,
        false,
    ),
    ConceptDefinition::new(
        DebtMaturityConcept::DebtDueInYearFour.element(),
        &[
            "LongTermDebtMaturitiesRepaymentsOfPrincipalInYearFour",
            "LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearFour",
        ],
        DEBT_DUE_IN_YEAR_FOUR_RULE,
        false,
    ),
    ConceptDefinition::new(
        DebtMaturityConcept::DebtDueInYearFive.element(),
        &[
            "LongTermDebtMaturitiesRepaymentsOfPrincipalInYearFive",
            "LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearFive",
        ],
        DEBT_DUE_IN_YEAR_FIVE_RULE,
        false,
    ),
    ConceptDefinition::new(
        DebtMaturityConcept::DebtDueAfterYearFive.element(),
        &[
            "LongTermDebtMaturitiesRepaymentsOfPrincipalAfterYearFive",
            "LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingAfterYearFive",
        ],
        DEBT_DUE_AFTER_YEAR_FIVE_RULE,
        false,
    ),
    // Cash Flow detail
    ConceptDefinition::new(
        CashFlowConcept::DepreciationAmortization.element(),
        // The add-back of the cash flow statement. `DepreciationAndAmortization` of the income
        // statement is not in the list, because it can leave out the part in cost of revenue.
        // `DepreciationAmortizationAndAccretionNet` is wider: it also holds accretion.
        // `Depreciation` is a part. `PART_CONCEPTS` holds it.
        &["DepreciationDepletionAndAmortization"],
        DEPRECIATION_AMORTIZATION_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::CapitalExpenditures.element(),
        // The payments for every productive asset, intangible assets and software included.
        // `PaymentsToAcquirePropertyPlantAndEquipment` is a line. `LINE_TOTAL_CONCEPTS` holds it.
        &["PaymentsToAcquireProductiveAssets"],
        CAPITAL_EXPENDITURES_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::Acquisitions.element(),
        &["PaymentsToAcquireBusinessesNetOfCashAcquired"],
        ACQUISITIONS_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::InvestmentPurchases.element(),
        // `LINE_TOTAL_CONCEPTS` holds the lines that count if the filing does not report this total.
        // Some of them, such as the short-term investments, are not below it in the calculation
        // tree. If the filing reports the total, they land in the other line.
        &["PaymentsToAcquireInvestments"],
        INVESTMENT_PURCHASES_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::InvestmentProceeds.element(),
        // `LINE_TOTAL_CONCEPTS` holds the lines that count if the filing does not report this total.
        // Some of them, such as the short-term investments, are not below it in the calculation
        // tree. If the filing reports the total, they land in the other line.
        &["ProceedsFromSaleMaturityAndCollectionsOfInvestments"],
        INVESTMENT_PROCEEDS_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::DividendsPaid.element(),
        // `PaymentsOfOrdinaryDividends` and `PaymentsOfDividendsCommonStock` are parts.
        // `PART_CONCEPTS` holds them.
        &["PaymentsOfDividends"],
        DIVIDENDS_PAID_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::ShareRepurchases.element(),
        // `PaymentsForRepurchaseOfCommonStock` and the cost of the treasury shares are parts.
        // `PART_CONCEPTS` holds them.
        &["PaymentsForRepurchaseOfEquity"],
        SHARE_REPURCHASES_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::DebtIssued.element(),
        // No concept equals the whole, so the list is empty. `LINE_TOTAL_CONCEPTS` holds the lines.
        &[],
        DEBT_ISSUED_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::DebtRepaid.element(),
        // No concept equals the whole, so the list is empty. `LINE_TOTAL_CONCEPTS` holds the lines.
        &[],
        DEBT_REPAID_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::DebtChange.element(),
        // The net flows. `DebtIssued` and `DebtRepaid` hold the gross flows.
        &[
            "ProceedsFromRepaymentsOfDebt",
            "ProceedsFromRepaymentsOfShortTermDebt",
            "ProceedsFromRepaymentsOfCommercialPaper",
        ],
        DEBT_CHANGE_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::StockIssued.element(),
        &["ProceedsFromIssuanceOrSaleOfEquity", "ProceedsFromIssuanceOfCommonStock"],
        STOCK_ISSUED_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::ShareBasedCompensation.element(),
        // The add-back of the cash flow statement. `AllocatedShareBasedCompensationExpense` is
        // not in the list, because it differs when a filer capitalizes part of the cost.
        &["ShareBasedCompensation"],
        SHARE_BASED_COMPENSATION_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::NetChangeInCash.element(),
        // `CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseExcludingExchangeRateEffect`
        // is a part, next to the effect of exchange rates. `PART_CONCEPTS` holds it.
        // The two concepts of filings before 2018 leave out restricted cash.
        &[
            "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseIncludingExchangeRateEffect",
            "CashAndCashEquivalentsPeriodIncreaseDecrease",
            "CashPeriodIncreaseDecrease",
        ],
        NET_CHANGE_IN_CASH_RULE,
        true,
    )
    .with_scopes(&[
        (
            "CashAndCashEquivalentsPeriodIncreaseDecrease",
            Scope::ExcludesRestrictedCash,
        ),
        ("CashPeriodIncreaseDecrease", Scope::ExcludesRestrictedCash),
    ]),
    ConceptDefinition::new(
        CashFlowConcept::ExchangeRateEffect.element(),
        // `EffectOfExchangeRateOnCashAndCashEquivalents` of filings before 2018 leaves out
        // restricted cash.
        // `EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents`
        // is a part, next to the effect on disposal groups. `PART_CONCEPTS` holds it.
        &[
            "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations",
            "EffectOfExchangeRateOnCashAndCashEquivalents",
        ],
        EXCHANGE_RATE_EFFECT_RULE,
        false,
    )
    .with_scopes(&[(
        "EffectOfExchangeRateOnCashAndCashEquivalents",
        Scope::ExcludesRestrictedCash,
    )]),
    ConceptDefinition::new(
        CashFlowConcept::CashAndRestrictedCash.element(),
        // `CashAndCashEquivalentsAtCarryingValue` is not in the list, because it leaves out
        // restricted cash. It is the alias of `CashAndEquivalents`.
        // `CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents` is a part, next to the
        // cash of disposal groups. `PART_CONCEPTS` holds it.
        &[
            "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations",
        ],
        CASH_AND_RESTRICTED_CASH_RULE,
        false,
    ),
    // Comprehensive income. Many filers present no other comprehensive income, so these lists
    // are optional.
    ConceptDefinition::new(
        IncomeStatementConcept::OtherComprehensiveIncome.element(),
        // The total with the noncontrolling interest, as `NetIncome` and `Equity` hold it.
        // `OtherComprehensiveIncomeLossNetOfTaxPortionAttributableToParent` is a part.
        // `PART_CONCEPTS` holds it.
        &["OtherComprehensiveIncomeLossNetOfTax"],
        OTHER_COMPREHENSIVE_INCOME_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::ComprehensiveIncome.element(),
        // The total with the noncontrolling interest, as `NetIncome` and `Equity` hold it.
        // `ComprehensiveIncomeNetOfTax` is the part of the parent. `PART_CONCEPTS` holds it.
        &["ComprehensiveIncomeNetOfTaxIncludingPortionAttributableToNoncontrollingInterest"],
        COMPREHENSIVE_INCOME_RULE,
        false,
    ),
    // Lines of the bank. Their groups are not in `statement::groups()`, so no line of another
    // company changes.
    ConceptDefinition::new(
        BalanceSheetConcept::CashAndDueFromBanks.element(),
        // The element is also a part and a line of `CashAndEquivalents`.
        &["CashAndDueFromBanks"],
        CASH_AND_DUE_FROM_BANKS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::InterestBearingDepositsInBanks.element(),
        &["InterestBearingDepositsInBanks"],
        INTEREST_BEARING_DEPOSITS_IN_BANKS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::AvailableForSaleSecurities.element(),
        &[
            "DebtSecuritiesAvailableForSaleExcludingAccruedInterest",
            "AvailableForSaleSecuritiesDebtSecurities",
        ],
        AVAILABLE_FOR_SALE_SECURITIES_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::HeldToMaturitySecurities.element(),
        &[
            "DebtSecuritiesHeldToMaturityExcludingAccruedInterestAfterAllowanceForCreditLoss",
            // The amount before the allowance. It names no scope: `xbrl/DESIGN.md`, "Lines of the
            // Bank", lists it as a known limit.
            "HeldToMaturitySecurities",
        ],
        HELD_TO_MATURITY_SECURITIES_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::LoansNet.element(),
        &[
            "FinancingReceivableExcludingAccruedInterestAfterAllowanceForCreditLoss",
            "LoansAndLeasesReceivableNetReportedAmount",
            "NotesReceivableNet",
        ],
        LOANS_NET_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::Deposits.element(),
        // `DepositsDomestic` is a part, next to `DepositsForeign`. `PART_CONCEPTS` holds it.
        &["Deposits"],
        DEPOSITS_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::LoansOriginatedNet.element(),
        // The second concept names loans only, so it can leave out leases. It is no part: the 2026
        // calculation tree has no arc between the two.
        &["PaymentsForProceedsFromLoansAndLeases", "PaymentsForProceedsFromLoansReceivable"],
        LOANS_ORIGINATED_NET_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::DepositsChange.element(),
        &["IncreaseDecreaseInDeposits"],
        DEPOSITS_CHANGE_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::OperatingInterestIncome.element(),
        &["InterestAndDividendIncomeOperating", "InterestIncomeOperating"],
        OPERATING_INTEREST_INCOME_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::OperatingInterestExpense.element(),
        // `InterestExpense` is also the alias of the standard concept of that name, and
        // `InterestExpenseOperating` is a part of it.
        &["InterestExpenseOperating", "InterestExpense"],
        OPERATING_INTEREST_EXPENSE_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::NetInterestIncome.element(),
        &["InterestIncomeExpenseNet"],
        NET_INTEREST_INCOME_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::NoninterestIncome.element(),
        // `NoninterestIncomeOtherOperatingIncome` is not in the list, because most banks report it as
        // one line of the total.
        &["NoninterestIncome"],
        NONINTEREST_INCOME_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::ProvisionForCreditLosses.element(),
        // `LINE_TOTAL_CONCEPTS` holds the difference that comes before this list. Elements for loans
        // only, such as `ProvisionForLoanLossesExpensed`, are not in the list, because they leave
        // out other credit losses.
        &["ProvisionForLoanLeaseAndOtherLosses"],
        PROVISION_FOR_CREDIT_LOSSES_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::NoninterestExpense.element(),
        &["NoninterestExpense"],
        NONINTEREST_EXPENSE_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::CompensationExpense.element(),
        &["LaborAndRelatedExpense"],
        COMPENSATION_EXPENSE_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::OccupancyExpense.element(),
        &["OccupancyNet"],
        OCCUPANCY_EXPENSE_RULE,
        false,
    ),
    // Lines of the insurer. Their groups are not in `statement::groups()` either.
    ConceptDefinition::new(
        IncomeStatementConcept::PremiumsEarned.element(),
        &["PremiumsEarnedNet"],
        PREMIUMS_EARNED_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::NetInvestmentIncome.element(),
        // An insurer can report both concepts with two amounts. The first is the line of its income
        // statement. Neither is a part: the 2026 calculation tree has no arc between the two.
        &["NetInvestmentIncome", "InvestmentIncomeNet"],
        NET_INVESTMENT_INCOME_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::CustomerRevenue.element(),
        // Both are also parts of `Revenue`.
        &[
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "RevenueFromContractWithCustomerIncludingAssessedTax",
        ],
        CUSTOMER_REVENUE_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::LeaseIncome.element(),
        &["LeaseIncome"],
        LEASE_INCOME_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::BenefitsLossesAndExpenses.element(),
        // `OperatingExpenses` is no alias, because it can leave out the claims.
        &["BenefitsLossesAndExpenses", "CostsAndExpenses"],
        BENEFITS_LOSSES_AND_EXPENSES_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::PolicyholderBenefitsAndClaims.element(),
        // The second concept is the row of the incurred claims in the roll-forward of the liability.
        // It can leave out other benefits, so the value can be too low. It is no part: the 2026
        // calculation tree has no arc between the two.
        &[
            "PolicyholderBenefitsAndClaimsIncurredNet",
            "LiabilityForUnpaidClaimsAndClaimsAdjustmentExpenseIncurredClaims1",
        ],
        POLICYHOLDER_BENEFITS_AND_CLAIMS_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::PolicyAcquisitionCostAmortization.element(),
        // An insurer can report both with two amounts. If its income statement shows one of them, it is the
        // first. The first also holds the amortization of the value of acquired insurance contracts.
        &[
            "DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1",
            "DeferredPolicyAcquisitionCostAmortizationExpense",
        ],
        POLICY_ACQUISITION_COST_AMORTIZATION_RULE,
        false,
    ),
    ConceptDefinition::new(
        IncomeStatementConcept::InterestCreditedToPolicyholders.element(),
        &["InterestCreditedToPolicyholdersAccountBalances"],
        INTEREST_CREDITED_TO_POLICYHOLDERS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::Investments.element(),
        &["Investments"],
        INVESTMENTS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::PremiumsReceivable.element(),
        // The second concept is wider: it also holds other receivables. It names no scope.
        &["PremiumsReceivableAtCarryingValue", "PremiumsAndOtherReceivablesNet"],
        PREMIUMS_RECEIVABLE_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::ReinsuranceRecoverables.element(),
        // The second concept is a part of the first, next to `PrepaidReinsurancePremiums`. The part
        // rule would drop it for most filers, because they report the prepaid premiums too.
        &["ReinsuranceRecoverables", "ReinsuranceRecoverablesOnPaidAndUnpaidLosses"],
        REINSURANCE_RECOVERABLES_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::DeferredPolicyAcquisitionCosts.element(),
        &["DeferredPolicyAcquisitionCosts"],
        DEFERRED_POLICY_ACQUISITION_COSTS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::SeparateAccountAssets.element(),
        &["SeparateAccountAssets"],
        SEPARATE_ACCOUNT_ASSETS_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::PolicyholderDeposits.element(),
        // The second concept is a separate line in the calculation tree. If a filing reports both,
        // the value leaves out the second.
        &["AdditionsToContractHoldersFunds", "ProceedsFromAnnuitiesAndInvestmentCertificates"],
        POLICYHOLDER_DEPOSITS_RULE,
        false,
    ),
    ConceptDefinition::new(
        CashFlowConcept::PolicyholderWithdrawals.element(),
        // The second concept is a separate line, as for `PolicyholderDeposits`.
        &["WithdrawalFromContractHoldersFunds", "RepaymentsOfAnnuitiesAndInvestmentCertificates"],
        POLICYHOLDER_WITHDRAWALS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::UnpaidClaims.element(),
        &["LiabilityForClaimsAndClaimsAdjustmentExpense"],
        UNPAID_CLAIMS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::FuturePolicyBenefits.element(),
        &["LiabilityForFuturePolicyBenefits"],
        FUTURE_POLICY_BENEFITS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::UnearnedPremiums.element(),
        &["UnearnedPremiums"],
        UNEARNED_PREMIUMS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::PolicyholderFunds.element(),
        // The second concept is wider: it also holds other policyholder funds and the dividends payable
        // to policyholders. It names no scope.
        &["PolicyholderContractDeposits", "PolicyholderFunds"],
        POLICYHOLDER_FUNDS_RULE,
        false,
    ),
    ConceptDefinition::new(
        BalanceSheetConcept::SeparateAccountLiabilities.element(),
        &["SeparateAccountsLiability"],
        SEPARATE_ACCOUNT_LIABILITIES_RULE,
        false,
    ),
];

/// The ID of the part rule of [`IncomeStatementConcept::Revenue`].
pub const REVENUE_PART_RULE: &str = "us-gaap/part/revenue@2";
/// The ID of the part rule of [`IncomeStatementConcept::NetIncome`].
pub const NET_INCOME_PART_RULE: &str = "us-gaap/part/net-income@1";
/// The ID of the part rule of [`BalanceSheetConcept::Equity`].
pub const EQUITY_PART_RULE: &str = "us-gaap/part/equity@1";
/// The ID of the part rule of [`BalanceSheetConcept::TemporaryEquity`].
pub const TEMPORARY_EQUITY_PART_RULE: &str = "us-gaap/part/temporary-equity@1";
/// The ID of the part rule of [`BalanceSheetConcept::CashAndEquivalents`].
pub const CASH_AND_EQUIVALENTS_PART_RULE: &str = "us-gaap/part/cash-and-equivalents@2";
/// The ID of the part rule of [`BalanceSheetConcept::ShortTermInvestments`].
pub const SHORT_TERM_INVESTMENTS_PART_RULE: &str = "us-gaap/part/short-term-investments@1";
/// The ID of the part rule of [`BalanceSheetConcept::IntangibleAssets`].
pub const INTANGIBLE_ASSETS_PART_RULE: &str = "us-gaap/part/intangible-assets@1";
/// The ID of the part rule of [`BalanceSheetConcept::ShortTermDebt`].
pub const SHORT_TERM_DEBT_PART_RULE: &str = "us-gaap/part/short-term-debt@1";
/// The ID of the part rule of [`BalanceSheetConcept::AdditionalPaidInCapital`].
pub const ADDITIONAL_PAID_IN_CAPITAL_PART_RULE: &str = "us-gaap/part/additional-paid-in-capital@1";
/// The ID of the part rule of [`BalanceSheetConcept::TreasuryStock`].
pub const TREASURY_STOCK_PART_RULE: &str = "us-gaap/part/treasury-stock@1";
/// The ID of the part rule of [`IncomeStatementConcept::CostOfRevenue`].
pub const COST_OF_REVENUE_PART_RULE: &str = "us-gaap/part/cost-of-revenue@1";
/// The ID of the part rule of [`IncomeStatementConcept::SellingGeneralAdmin`].
pub const SELLING_GENERAL_ADMIN_PART_RULE: &str = "us-gaap/part/selling-general-admin@1";
/// The ID of the part rule of [`IncomeStatementConcept::ResearchDevelopment`].
pub const RESEARCH_DEVELOPMENT_PART_RULE: &str = "us-gaap/part/research-development@1";
/// The ID of the part rule of [`IncomeStatementConcept::InterestExpense`].
pub const INTEREST_EXPENSE_PART_RULE: &str = "us-gaap/part/interest-expense@2";
/// The ID of the part rule of [`IncomeStatementConcept::LeaseIncome`].
pub const LEASE_INCOME_PART_RULE: &str = "us-gaap/part/lease-income@1";
/// The ID of the part rule of [`IncomeStatementConcept::PretaxIncome`].
pub const PRETAX_INCOME_PART_RULE: &str = "us-gaap/part/pretax-income@2";
/// The ID of the part rule of [`PerShareConcept::EarningsPerShareBasic`].
pub const EARNINGS_PER_SHARE_BASIC_PART_RULE: &str = "us-gaap/part/earnings-per-share-basic@1";
/// The ID of the part rule of [`PerShareConcept::EarningsPerShareDiluted`].
pub const EARNINGS_PER_SHARE_DILUTED_PART_RULE: &str = "us-gaap/part/earnings-per-share-diluted@1";
/// The ID of the part rule of [`CashFlowConcept::DepreciationAmortization`].
pub const DEPRECIATION_AMORTIZATION_PART_RULE: &str = "us-gaap/part/depreciation-amortization@1";
/// The ID of the part rule of [`CashFlowConcept::DividendsPaid`].
pub const DIVIDENDS_PAID_PART_RULE: &str = "us-gaap/part/dividends-paid@2";
/// The ID of the part rule of [`CashFlowConcept::ShareRepurchases`].
pub const SHARE_REPURCHASES_PART_RULE: &str = "us-gaap/part/share-repurchases@3";
/// The ID of the part rule of [`CashFlowConcept::NetChangeInCash`].
pub const NET_CHANGE_IN_CASH_PART_RULE: &str = "us-gaap/part/net-change-in-cash@1";
/// The ID of the part rule of [`CashFlowConcept::ExchangeRateEffect`].
pub const EXCHANGE_RATE_EFFECT_PART_RULE: &str = "us-gaap/part/exchange-rate-effect@1";
/// The ID of the part rule of [`CashFlowConcept::OperatingCashFlow`].
pub const OPERATING_CASH_FLOW_PART_RULE: &str = "us-gaap/part/operating-cash-flow@1";
/// The ID of the part rule of [`CashFlowConcept::InvestingCashFlow`].
pub const INVESTING_CASH_FLOW_PART_RULE: &str = "us-gaap/part/investing-cash-flow@1";
/// The ID of the part rule of [`CashFlowConcept::FinancingCashFlow`].
pub const FINANCING_CASH_FLOW_PART_RULE: &str = "us-gaap/part/financing-cash-flow@1";
/// The ID of the part rule of [`CashFlowConcept::CashAndRestrictedCash`].
pub const CASH_AND_RESTRICTED_CASH_PART_RULE: &str = "us-gaap/part/cash-and-restricted-cash@1";
/// The ID of the part rule of [`IncomeStatementConcept::OtherComprehensiveIncome`].
pub const OTHER_COMPREHENSIVE_INCOME_PART_RULE: &str = "us-gaap/part/other-comprehensive-income@1";
/// The ID of the part rule of [`IncomeStatementConcept::ComprehensiveIncome`].
pub const COMPREHENSIVE_INCOME_PART_RULE: &str = "us-gaap/part/comprehensive-income@1";
/// The ID of the part rule of [`IncomeStatementConcept::NetIncomeAttributableToParent`].
pub const NET_INCOME_ATTRIBUTABLE_TO_PARENT_PART_RULE: &str =
    "us-gaap/part/net-income-attributable-to-parent@1";
/// The ID of the part rule of [`BalanceSheetConcept::EquityAttributableToParent`].
pub const EQUITY_ATTRIBUTABLE_TO_PARENT_PART_RULE: &str =
    "us-gaap/part/equity-attributable-to-parent@1";
/// The ID of the part rule of [`BalanceSheetConcept::Deposits`].
pub const DEPOSITS_PART_RULE: &str = "us-gaap/part/deposits@1";
/// The ID of the part rule of [`BalanceSheetConcept::FuturePolicyBenefits`].
pub const FUTURE_POLICY_BENEFITS_PART_RULE: &str = "us-gaap/part/future-policy-benefits@1";

/// Builds the own other parts of a revenue line below `SalesRevenueNet`. The list holds the given
/// concepts first. Then it holds the siblings that the revenue lines share below
/// `SalesRevenueNet`, and the siblings of `SalesRevenueNet` below `Revenues`. The marker
/// `below_oil_and_gas_revenue` adds each concept below `OilAndGasRevenue` after the given
/// concepts, and the marker `below_utility_revenue` adds each concept below `UtilityRevenue`. A
/// list can name both markers, `below_oil_and_gas_revenue` first. The concepts come from the role
/// `StatementOfIncome` of the calculation trees of 2011 to 2017.
macro_rules! revenue_line_siblings {
    [below_utility_revenue $(, $own:literal)*] => {
        revenue_line_siblings![
            $($own,)*
            "CompetitiveEnergyRevenue",
            "ElectricBundledRevenue",
            "ElectricDomesticRegulatedRevenue",
            "ElectricUtilityRevenue",
            "ElectricWorldwideUnregulatedRevenue",
            "ElectricalDistributionRevenue",
            "ElectricalGenerationRevenue",
            "ElectricalTransmissionAndDistributionRevenue",
            "ElectricalTransmissionRevenue",
            "GasDomesticRegulatedRevenue"
        ]
    };
    [below_oil_and_gas_revenue $(, $rest:tt)*] => {
        revenue_line_siblings![
            $($rest,)*
            "BinderSalesRevenue",
            "BrokeredNaturalGasMarginRevenue",
            "ExplorationAndProductionRevenue",
            "FractionationRevenue",
            "GasGatheringTransportationMarketingAndProcessingRevenue",
            "MarineServicesRevenue",
            "NaturalGasMidstreamRevenue",
            "NaturalGasProductionRevenue",
            "NaturalGasStorageRevenue",
            "OilAndCondensateRevenue",
            "OilAndGasSalesRevenue",
            "OtherAlternativeEnergySalesRevenue",
            "PropaneRevenue",
            "RefiningAndMarketingRevenue",
            "RevenueFromPurchasedOilAndGas",
            "SyntheticFuelSalesRevenue"
        ]
    };
    [$($own:literal),*] => {
        &[
            $($own,)*
            "AdmissionsRevenue",
            "AdvertisingRevenue",
            "CargoAndFreightRevenue",
            "ClearingFeesRevenue",
            "ConstructionMaterialsRevenue",
            "FranchiseRevenue",
            "FranchisorRevenue",
            "HealthCareOrganizationRevenue",
            "LicensesRevenue",
            "MembershipDuesRevenueOnGoing",
            "OperatingLeasesIncomeStatementLeaseRevenue",
            "OtherSalesRevenueNet",
            "PassengerRevenue",
            "RealEstateRevenueNet",
            "RecyclingRevenue",
            "ReimbursementRevenue",
            "RevenueFromEnrollmentAndRegistrationFeesExcludingHospitalityEnterprises",
            "RevenueFromGrants",
            "RevenueFromLeasedAndOwnedHotels",
            "RevenueMineralSales",
            "RevenueOtherManufacturedProducts",
            "RevenueSteamProductsAndServices",
            "RoyaltyRevenue",
            "SalesOfOilAndGasProspects",
            "SalesRevenueFromEnergyCommoditiesAndServices",
            "SalesRevenueGoodsNet",
            "SalesRevenueServicesNet",
            "SecondaryProcessingRevenue",
            "SubscriptionRevenue",
            "TimberRevenue",
            "VehicleTollRevenue",
            "FinancialServicesRevenue",
            "InvestmentBankingRevenue",
            "MarketDataRevenue",
            "UnderwritingIncomeLoss",
        ]
    };
}

/// The own other parts of `SalesRevenueGoodsNet` and `SalesRevenueServicesNet`.
const GOODS_AND_SERVICES_REVENUE_SIBLINGS: &[&str] = revenue_line_siblings![
    below_oil_and_gas_revenue,
    below_utility_revenue,
    "OilAndGasRevenue",
    "UtilityRevenue"
];

/// Builds the own other parts of a part of `InterestExpense` that is not the interest of a bank. The
/// list holds the given concepts first. Then it holds the bank lines below
/// `InterestExpenseOperating`, with each concept below `InterestExpenseDeposits`.
macro_rules! with_bank_interest_lines {
    [$($own:literal),*] => {
        &[
            $($own,)*
            "InterestExpenseBeneficialInterestsIssuedByConsolidatedVariableInterestEntities",
            "InterestExpenseTradingLiabilities",
            "InterestExpenseTrustPreferredSecurities",
            "InterestExpenseDeposits",
            "InterestExpenseDemandDepositAccounts",
            "InterestExpenseDomesticDeposits",
            "InterestExpenseForeignDeposits",
            "InterestExpenseMoneyMarketDeposits",
            "InterestExpenseNOWAccountsMoneyMarketAccountsAndSavingsDeposits",
            "InterestExpenseNegotiableOrderOfWithdrawalNOWDeposits",
            "InterestExpenseOtherDomesticDeposits",
            "InterestExpenseSavingsDeposits",
            "InterestExpenseTimeDeposits",
            "InterestExpenseTimeDeposits100000OrMore",
            "InterestExpenseTimeDepositsLessThan100000",
        ]
    };
}

/// The parts of the standard concepts. Each element has an alias list in [`REQUIRED_CONCEPTS`] or
/// [`OPTIONAL_CONCEPTS`].
///
/// The other parts are the concepts that sum to the total with the part: the siblings of the part,
/// and the siblings of each concept between the part and the total, in the 2026 calculation tree.
/// An other part in `other_part_trees` also counts with each concept below it, because filers
/// often report the concepts below it instead. A sibling that filers also report outside the
/// total is left out, because its fact does not show a second part of the total. A comment names
/// each sibling that is left out. `IncomeLossFromEquityMethodInvestments` of `PretaxIncome` is the
/// one exception, and its comment says why. The two parts of `PretaxIncome` are not siblings. The
/// first blocks the second, and the foreign amount also blocks the second, although the tree holds
/// no split by country. If two parts of one list are siblings, each is an
/// other part of the other.
///
/// The part of `FuturePolicyBenefits` is wider than its standard concept. It is one line for the
/// benefits and the unpaid claims, and the claims block it. It has the scope
/// [`Scope::IncludesUnpaidClaims`].
pub const PART_CONCEPTS: &[PartDefinition] = &[
    PartDefinition::new(
        IncomeStatementConcept::Revenue.element(),
        &[
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "RevenueFromContractWithCustomerIncludingAssessedTax",
            "SalesRevenueGoodsNet",
            "SalesRevenueServicesNet",
            "UtilityRevenue",
            "ElectricUtilityRevenue",
            "OilAndGasRevenue",
        ],
        // The revenue lines below `Revenues` of banks, insurers, lessors, and servicers. Left out,
        // because filers also report them outside revenue: `GainsLossesOnSalesOfAssets`,
        // `OtherIncome`, `OtherOperatingIncome`, `RealizedInvestmentGainsLosses`, and
        // `SubleaseIncome`. In two roles, `NoninterestIncome` is the parent of a part. Of the
        // concepts below `NoninterestIncome`, `NetInvestmentIncome`, and
        // `InterestIncomeExpenseAfterProvisionForLoanLoss`, only the sibling of both parts counts.
        // The rest holds interest expense and gains that most filers report outside revenue.
        &[
            "ContractuallySpecifiedServicingFeesLateFeesAndAncillaryFeesEarnedInExchangeForServicingFinancialAssets",
            "DirectFinancingLeaseInterestIncome",
            "DirectFinancingLeaseRevenue",
            "DirectFinancingLeaseVariableLeaseIncome",
            "FeeIncome",
            "InsuranceAgencyManagementFee",
            "InsuranceCommissionsAndFees",
            "InterestIncomeExpenseAfterProvisionForLoanLoss",
            "NetInvestmentIncome",
            "NoninterestIncome",
            "RevenueNotFromContractWithCustomer",
            "RevenueNotFromContractWithCustomerExcludingInterestIncome",
            "RevenuesExcludingInterestAndDividends",
            "SaleOfTrustAssetsToPayExpenses",
            "SalesTypeLeaseInterestIncome",
            "SalesTypeLeaseRevenue",
            "SalesTypeLeaseVariableLeaseIncome",
        ],
        &["OperatingLeaseLeaseIncome", "PremiumsEarnedNet"],
        REVENUE_PART_RULE,
    )
    // The 2026 release does not hold the parts below `SalesRevenueNet`: `SalesRevenueGoodsNet`,
    // `SalesRevenueServicesNet`, `UtilityRevenue`, `ElectricUtilityRevenue`, and
    // `OilAndGasRevenue`. Their own other parts are their siblings, and the siblings of each
    // concept between them and `Revenues`, in the role `StatementOfIncome` of the calculation
    // trees of 2011 to 2017. Each concept below another of these parts also counts. A part never
    // blocks itself, so goods and services share one list. Of the siblings of
    // `ElectricUtilityRevenue`, only `GasDomesticRegulatedRevenue` exists.
    // Left out, because filers also report them outside revenue or as a subset of revenue:
    // `OtherIncome`, `OtherOperatingIncome`, `RealizedInvestmentGainsLosses`,
    // `RevenueFromRelatedParties`, `ShippingAndHandlingRevenue`, and
    // `PhaseInPlanAmountOfCapitalizedCostsRecovered`.
    // `NetInvestmentIncome`, `RevenuesExcludingInterestAndDividends`, and
    // `SaleOfTrustAssetsToPayExpenses` are other parts of all parts, so no own list holds them.
    .with_own_other_parts(&[
        ("SalesRevenueGoodsNet", GOODS_AND_SERVICES_REVENUE_SIBLINGS),
        ("SalesRevenueServicesNet", GOODS_AND_SERVICES_REVENUE_SIBLINGS),
        (
            "UtilityRevenue",
            revenue_line_siblings![below_oil_and_gas_revenue, "OilAndGasRevenue"],
        ),
        (
            "ElectricUtilityRevenue",
            revenue_line_siblings![
                below_oil_and_gas_revenue,
                "GasDomesticRegulatedRevenue",
                "OilAndGasRevenue"
            ],
        ),
        (
            "OilAndGasRevenue",
            revenue_line_siblings![below_utility_revenue, "UtilityRevenue"],
        ),
    ])
    // The check covers the parts below `SalesRevenueNet`. A filing can tag one of these lines for a
    // segment and the rest of its revenue under a concept that no list holds, such as
    // `ContractsRevenue`. Such a line is the whole of each segment only if it is the whole of the
    // company. The last alias of the list has the same check, because Oncor reports it for one line of
    // a product.
    .with_parts_checked_for_segments(&[
        "RegulatedAndUnregulatedOperatingRevenue",
        "SalesRevenueGoodsNet",
        "SalesRevenueServicesNet",
        "UtilityRevenue",
        "ElectricUtilityRevenue",
        "OilAndGasRevenue",
    ])
    // The whole revenue of a regulated utility, such as Southwest Gas since the sale of its other business. A
    // utility with other businesses reports it for one of them, so only the calculation of the filer decides.
    .with_parts_only_proven(&["RegulatedOperatingRevenue"]),
    PartDefinition::new(
        IncomeStatementConcept::NetIncome.element(),
        &["NetIncomeLoss"],
        // `NetIncomeLoss` is `ProfitLoss` minus the share of the noncontrolling interest.
        // `ProfitLoss` is the total. As an other part it blocks the part if the filing reports the
        // total only with a member, such as the noncontrolling interest.
        &["ProfitLoss"],
        &["NetIncomeLossAttributableToNoncontrollingInterest"],
        NET_INCOME_PART_RULE,
    ),
    PartDefinition::new(
        IncomeStatementConcept::NetIncomeAttributableToParent.element(),
        &[],
        &[],
        &[],
        NET_INCOME_ATTRIBUTABLE_TO_PARENT_PART_RULE,
    )
    // The first one is the net income of the parent only if the parent pays no preferred dividends. The second one can also
    // add back the dividends of dilutive securities. Only the calculation of the filer shows this.
    .with_parts_only_proven(&[
        "NetIncomeLossAvailableToCommonStockholdersBasic",
        "NetIncomeLossAttributableToParentDiluted",
    ]),
    // The US GAAP elements have no part of this equity. Only a line that the filer named itself can count, if its
    // calculation proves it.
    PartDefinition::new(
        BalanceSheetConcept::EquityAttributableToParent.element(),
        &[],
        &[],
        &[],
        EQUITY_ATTRIBUTABLE_TO_PARENT_PART_RULE,
    ),
    PartDefinition::new(
        BalanceSheetConcept::Equity.element(),
        &["StockholdersEquity"],
        // The total blocks the part if the filing reports it only with a member, such as the
        // noncontrolling interest on the equity components axis.
        &["StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest"],
        &["MinorityInterest"],
        EQUITY_PART_RULE,
    ),
    PartDefinition::new(
        BalanceSheetConcept::TemporaryEquity.element(),
        &[
            "TemporaryEquityCarryingAmountAttributableToParent",
            "RedeemableNoncontrollingInterestEquityCarryingAmount",
            // Below the second part in the 2026 tree. If two of them appear without the second
            // part, the first counts alone.
            "RedeemableNoncontrollingInterestEquityCommonCarryingAmount",
            "RedeemableNoncontrollingInterestEquityOtherCarryingAmount",
            "RedeemableNoncontrollingInterestEquityPreferredCarryingAmount",
            // No calculation arc places this fair value below temporary equity. It stands for the
            // carrying amount, which equals the fair value if the interest is redeemable at fair
            // value and the redemption value is above the ASC 810 amount. It comes last, so each
            // carrying amount wins.
            "RedeemableNoncontrollingInterestEquityOtherFairValue",
        ],
        // The first two parts are each an other part of the other. The parts after them block
        // nothing, because filers report them next to the first two, and they would block them.
        // The six `TemporaryEquityMaturity` siblings are left out, because they split the same
        // total by maturity.
        &[
            "TemporaryEquityCarryingAmountAttributableToParent",
            "RedeemableNoncontrollingInterestEquityCarryingAmount",
        ],
        &[],
        TEMPORARY_EQUITY_PART_RULE,
    ),
    PartDefinition::new(
        BalanceSheetConcept::CashAndEquivalents.element(),
        &["CashAndDueFromBanks", "Cash"],
        // The cash equivalents and the deposits in banks are siblings of `CashAndDueFromBanks`. The
        // calculation tree has no arc from cash to `FederalFundsSold`, but many banks hold it in
        // their cash as a line next to `CashAndDueFromBanks`.
        &["InterestBearingDepositsInBanks", "FederalFundsSold"],
        &["CashEquivalentsAtCarryingValue"],
        CASH_AND_EQUIVALENTS_PART_RULE,
    )
    // `Cash` sits below `CashAndDueFromBanks`, next to `DueFromBanks`. The two must not block the
    // part above them. A bank that reports one of the two wider totals holds more cash than
    // `CashAndDueFromBanks`, often under an element of its own.
    .with_own_other_parts(&[
        (
            "CashAndDueFromBanks",
            &[
                "CashCashEquivalentsAndFederalFundsSold",
                "CashCashEquivalentsAndShortTermInvestments",
            ],
        ),
        ("Cash", &["CashAndDueFromBanks", "DueFromBanks"]),
    ])
    .with_narrow_parts(&["CashAndDueFromBanks", "Cash"]),
    PartDefinition::new(
        BalanceSheetConcept::ShortTermInvestments.element(),
        &["MarketableSecuritiesCurrent"],
        &["EquitySecuritiesFvNi", "OtherShortTermInvestments"],
        &["DebtSecuritiesCurrent"],
        SHORT_TERM_INVESTMENTS_PART_RULE,
    ),
    PartDefinition::new(
        BalanceSheetConcept::IntangibleAssets.element(),
        &["FiniteLivedIntangibleAssetsNet"],
        // `CapitalizedComputerSoftwareNet` is a sibling of the part, but it is left out, because
        // filers also report internal-use software in property, plant, and equipment.
        &[],
        &["IndefiniteLivedIntangibleAssetsExcludingGoodwill"],
        INTANGIBLE_ASSETS_PART_RULE,
    ),
    PartDefinition::new(
        BalanceSheetConcept::ShortTermDebt.element(),
        &[
            "LongTermDebtAndCapitalLeaseObligationsCurrent",
            "ShortTermBorrowings",
        ],
        // The two parts are each an other part of the other. The concepts below them, such as
        // `LongTermDebtCurrent` and `CommercialPaper`, are left out, because filers report them in
        // the debt note next to the part, and they would stop it.
        &[
            "LongTermDebtAndCapitalLeaseObligationsCurrent",
            "ShortTermBorrowings",
        ],
        &[],
        SHORT_TERM_DEBT_PART_RULE,
    ),
    PartDefinition::new(
        BalanceSheetConcept::AdditionalPaidInCapital.element(),
        &["AdditionalPaidInCapitalCommonStock"],
        &["AdditionalPaidInCapitalPreferredStock"],
        &[],
        ADDITIONAL_PAID_IN_CAPITAL_PART_RULE,
    ),
    PartDefinition::new(
        BalanceSheetConcept::TreasuryStock.element(),
        &["TreasuryStockCommonValue"],
        &["TreasuryStockPreferredValue"],
        &[],
        TREASURY_STOCK_PART_RULE,
    ),
    PartDefinition::new(
        IncomeStatementConcept::CostOfRevenue.element(),
        &["CostOfGoodsAndServicesSold"],
        // The cost lines below `CostOfRevenue` of insurers, lenders, and servicers. Left out:
        // `ProvisionForLoanLeaseAndOtherLosses`, because banks report it outside cost of revenue.
        // No calculation arc places `DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1`
        // below `CostOfRevenue`. It counts, because it holds the amortization of two lines that are below it.
        &[
            "AmortizationOfMortgageServicingRightsMSRs",
            "AmortizationOfValueOfBusinessAcquiredVOBA",
            "DeferredPolicyAcquisitionCostAmortizationExpense",
            "DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1",
            "DeferredSalesInducementsAmortizationExpense",
            "FinancingInterestExpense",
            "InterestCreditedToPolicyholdersAccountBalances",
            "MerchantMarineOperatingDifferentialSubsidy",
            "OtherCostOfOperatingRevenue",
            "PolicyholderBenefitsAndClaimsIncurredNet",
            "PolicyholderDividends",
            "PresentValueOfFutureInsuranceProfitsAmortizationExpense1",
        ],
        &[],
        COST_OF_REVENUE_PART_RULE,
    ),
    PartDefinition::new(
        IncomeStatementConcept::SellingGeneralAdmin.element(),
        &["GeneralAndAdministrativeExpense"],
        // A filer with no selling expense reports only `GeneralAndAdministrativeExpense`. Most
        // concepts below `SellingAndMarketingExpense` do not count, because filers disclose
        // advertising and warranty expense in the notes, whatever line holds it.
        // `SellingExpense` and `MarketingExpense` count, because filers report them as a line of
        // the statement.
        &[
            "MarketingExpense",
            "OtherSellingGeneralAndAdministrativeExpense",
            "SellingAndMarketingExpense",
            "SellingExpense",
        ],
        &[],
        SELLING_GENERAL_ADMIN_PART_RULE,
    ),
    PartDefinition::new(
        IncomeStatementConcept::ResearchDevelopment.element(),
        &["ResearchAndDevelopmentExpenseExcludingAcquiredInProcessCost"],
        &[
            "ResearchAndDevelopmentAssetAcquiredOtherThanThroughBusinessCombinationWrittenOff",
            "ResearchAndDevelopmentExpenseSoftwareExcludingAcquiredInProcessCost",
        ],
        &[],
        RESEARCH_DEVELOPMENT_PART_RULE,
    ),
    PartDefinition::new(
        IncomeStatementConcept::InterestExpense.element(),
        &[
            "InterestExpenseNonoperating",
            "InterestExpenseOperating",
            "InterestExpenseDebt",
        ],
        // The 2026 calculation tree has no arc from `InterestExpense` to these. Its label,
        // "Interest Expense, Operating and Nonoperating", names the first two parts. A commercial
        // filer reports its interest expense as `InterestExpenseNonoperating`, and a bank reports
        // it as `InterestExpenseOperating`. `InterestExpenseDebt` sits below
        // `InterestExpenseNonoperating`. It blocks neither of the two, because filers report it in
        // the debt note as a detail of them.
        &["InterestExpenseNonoperating", "InterestExpenseOperating"],
        &[],
        INTEREST_EXPENSE_PART_RULE,
    )
    // The bank lines sit below `InterestExpenseOperating`, so they must not block it.
    // `InterestExpenseBorrowings` does not count. Commercial filers report its children, the
    // interest on long-term debt and on short-term borrowings, in the debt note as parts of
    // `InterestExpenseNonoperating`.
    // The first two own other parts of `InterestExpenseDebt` are its siblings. The next one is the
    // total that holds it. The last four lie outside this branch of the tree, but filers report them
    // next to `InterestExpenseDebt` as further interest. Left out:
    // `FinanceLeaseInterestExpense`, because filers disclose it in the lease note.
    .with_own_other_parts(&[
        ("InterestExpenseNonoperating", with_bank_interest_lines![]),
        (
            "InterestExpenseDebt",
            with_bank_interest_lines![
                "DebtRelatedCommitmentFeesAndDebtIssuanceCosts",
                "InterestExpenseCustomerDeposits",
                "InterestAndDebtExpense",
                "InterestExpenseCapitalSecurities",
                "InterestExpenseJuniorSubordinatedDebentures",
                "InterestExpenseOther",
                "InterestExpenseSubordinatedNotesAndDebentures"
            ],
        ),
    ])
    // A segment can report the interest on its debt only, while the company reports a wider total.
    .with_parts_checked_for_segments(&["InterestExpenseDebt"])
    // The first two parts are no narrow parts. Filers use them as the new name of
    // `InterestExpense`, so a lower value of a newer filing is a restatement.
    .with_narrow_parts(&["InterestExpenseDebt"]),
    PartDefinition::new(
        IncomeStatementConcept::PretaxIncome.element(),
        &[
            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
            // Pretax income by country, of the tax note. It is the whole if no part is foreign.
            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic",
        ],
        &[],
        &[],
        PRETAX_INCOME_PART_RULE,
    )
    // `IncomeLossFromEquityMethodInvestments` counts with the income of affordable housing projects
    // below it, although some filers report this income after income tax. Such a filer gets a value
    // from the first part only if its calculation proves the part. Without this block, a filer that reports the income of equity method investments
    // before income tax gets a value that leaves it out. The first part also blocks the domestic
    // part, because a split by country often leaves that income out. A filer that reports only the
    // domestic amount usually includes the income, so the income does not block the domestic part.
    // The domestic part is no narrow part, although filers also report it next to the total. It counts
    // only if the filing reports no foreign amount, so it is usually the whole. As a narrow part, it
    // would give no fourth quarter next to nine months of the alias.
    .with_own_other_parts(&[
        (
            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
            &[
                "IncomeLossFromEquityMethodInvestments",
                "IncomeLossFromAffordableHousingProjectsEquityMethodInvestments",
            ],
        ),
        (
            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic",
            &[
                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesForeign",
                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
            ],
        ),
    ]),
    // The total of continuing operations is the part of each cash flow total. The flow of
    // discontinued operations is its other part. Neither carries a scope. A filer can report the
    // discontinued operations of all activities as one line,
    // `NetCashProvidedByUsedInDiscontinuedOperations`. It blocks the part only if the filing
    // reports no flow of discontinued operations for the activity, because a filer that reports
    // the flows reports the line as their sum.
    PartDefinition::new(
        CashFlowConcept::OperatingCashFlow.element(),
        &["NetCashProvidedByUsedInOperatingActivitiesContinuingOperations"],
        &["CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations"],
        &[],
        OPERATING_CASH_FLOW_PART_RULE,
    )
    .with_other_part_totals(&["NetCashProvidedByUsedInDiscontinuedOperations"]),
    PartDefinition::new(
        CashFlowConcept::InvestingCashFlow.element(),
        &["NetCashProvidedByUsedInInvestingActivitiesContinuingOperations"],
        &[DISCONTINUED_INVESTING_CASH_FLOW],
        &[],
        INVESTING_CASH_FLOW_PART_RULE,
    )
    .with_other_part_totals(&["NetCashProvidedByUsedInDiscontinuedOperations"]),
    PartDefinition::new(
        CashFlowConcept::FinancingCashFlow.element(),
        &["NetCashProvidedByUsedInFinancingActivitiesContinuingOperations"],
        &["CashProvidedByUsedInFinancingActivitiesDiscontinuedOperations"],
        &[],
        FINANCING_CASH_FLOW_PART_RULE,
    )
    .with_other_part_totals(&["NetCashProvidedByUsedInDiscontinuedOperations"]),
    PartDefinition::new(
        CashFlowConcept::DepreciationAmortization.element(),
        &["Depreciation"],
        // `AdjustmentForAmortization` counts, and so does each concept below it that amortizes an
        // operating asset, because filers report those in its place. Left out, because filers
        // report them outside D&A as their own add-back:
        // `AccretionAmortizationOfDiscountsAndPremiumsInvestments`,
        // `AmortizationOfDeferredHedgeGains`, `AmortizationOfDeferredLoanOriginationFeesNet`, and
        // `AmortizationOfFinancingCostsAndDiscounts`.
        // No calculation arc places `DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1`
        // below `AdjustmentForAmortization`. It counts, because it holds the amortization of two lines that are below it.
        &[
            "AdjustmentForAmortization",
            "AmortizationAndDepreciationOfDecontaminatingAndDecommissioningAssets",
            "AmortizationOfAcquisitionCosts",
            "AmortizationOfAdvanceRoyalty",
            "AmortizationOfDeferredPropertyTaxes",
            "AmortizationOfDeferredSalesCommissions",
            "AmortizationOfIntangibleAssets",
            "AmortizationOfMortgageServicingRightsMSRs",
            "AmortizationOfNuclearFuelLease",
            "AmortizationOfPowerContractsEmissionCredits",
            "AmortizationOfRateDeferral",
            "AmortizationOfRegulatoryAsset",
            "AmortizationOfValueOfBusinessAcquiredVOBA",
            "CostOfGoodsAndServicesSoldAmortization",
            "DeferredPolicyAcquisitionCostAmortizationExpense",
            "DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1",
            "DeferredSalesInducementsAmortizationExpense",
            "FinanceLeaseRightOfUseAssetAmortization",
            "OtherAmortizationOfDeferredCharges",
            "PresentValueOfFutureInsuranceProfitsAmortizationExpense1",
            "OtherDepreciationAndAmortization",
        ],
        &["Depletion"],
        DEPRECIATION_AMORTIZATION_PART_RULE,
    ),
    PartDefinition::new(
        CashFlowConcept::DividendsPaid.element(),
        &["PaymentsOfOrdinaryDividends", "PaymentsOfDividendsCommonStock"],
        // The capital distributions are the sibling of `PaymentsOfOrdinaryDividends`. That part
        // holds `PaymentsOfDividendsCommonStock`, but it does not block it. If the filing reports
        // it for the whole company, it wins as the first part. Filers also report it with a member,
        // for the dividends of one subsidiary, and those say nothing about the whole company.
        &["PaymentsOfCapitalDistribution"],
        &[],
        DIVIDENDS_PAID_PART_RULE,
    )
    // The dividends of preferred stock and of the noncontrolling interest also sit below
    // `PaymentsOfOrdinaryDividends`, so they must not block it.
    .with_own_other_parts(&[(
        "PaymentsOfDividendsCommonStock",
        &[
            "PaymentsOfDividendsMinorityInterest",
            "PaymentsOfDividendsPreferredStockAndPreferenceStock",
        ],
    )])
    .with_narrow_parts(&["PaymentsOfOrdinaryDividends", "PaymentsOfDividendsCommonStock"]),
    PartDefinition::new(
        CashFlowConcept::ShareRepurchases.element(),
        // The cost stands in for the cash if a filer reports the cash with an element of its own, as
        // Fiserv does.
        &[
            "PaymentsForRepurchaseOfCommonStock",
            "TreasuryStockValueAcquiredCostMethod",
        ],
        &[
            "PaymentsForRepurchaseOfConvertiblePreferredStock",
            "PaymentsForRepurchaseOfInitialPublicOffering",
            "PaymentsForRepurchaseOfOtherEquity",
            "PaymentsForRepurchaseOfPreferredStockAndPreferenceStock",
            "PaymentsForRepurchaseOfPrivatePlacement",
            "PaymentsForRepurchaseOfWarrants",
        ],
        &[],
        SHARE_REPURCHASES_PART_RULE,
    )
    // A 10-Q can report the cash only for the year to date. The cost of one quarter must not stand next
    // to it. Next to another element for repurchased shares, the cost can hold only the shares withheld
    // for taxes.
    .with_parts_only_without(&[(
        "TreasuryStockValueAcquiredCostMethod",
        &[
            "PaymentsForRepurchaseOfEquity",
            "PaymentsForRepurchaseOfCommonStock",
            "PaymentsForRepurchaseOfConvertiblePreferredStock",
            "PaymentsForRepurchaseOfInitialPublicOffering",
            "PaymentsForRepurchaseOfOtherEquity",
            "PaymentsForRepurchaseOfPreferredStockAndPreferenceStock",
            "PaymentsForRepurchaseOfPrivatePlacement",
            "PaymentsForRepurchaseOfWarrants",
            "StockRepurchasedAndRetiredDuringPeriodValue",
            "StockRepurchasedDuringPeriodValue",
        ],
    )])
    // Fiserv reports the shares that it bought from one shareholder on such an axis. The member
    // `NonrelatedParty` holds the ordinary buybacks.
    .with_detail_axes(&[
        ("RelatedPartyTransaction", &[]),
        (
            "RelatedPartyTransactionsByRelatedParty",
            &["NonrelatedParty"],
        ),
    ])
    // A note can hold the cost since the start of a program. A line of the statement of equity cannot.
    .with_parts_proven_on_axis(&[(
        "TreasuryStockValueAcquiredCostMethod",
        "EquityComponents",
    )])
    .with_narrow_parts(&["TreasuryStockValueAcquiredCostMethod"])
    .with_scopes(&[(
        "TreasuryStockValueAcquiredCostMethod",
        Scope::CostOfTreasuryShares,
    )]),
    PartDefinition::new(
        CashFlowConcept::NetChangeInCash.element(),
        &[
            "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseExcludingExchangeRateEffect",
        ],
        &[],
        // The alias of `ExchangeRateEffect` counts with its two children, because more filers
        // report its child `EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents`.
        &[
            "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations",
        ],
        NET_CHANGE_IN_CASH_PART_RULE,
    ),
    // The other parts are the effect on disposal groups, and before 2018 the effect on
    // discontinued operations. Both parts share one list, so a filing that mixes the eras gets
    // no value, not a part without its discontinued operations.
    PartDefinition::new(
        CashFlowConcept::ExchangeRateEffect.element(),
        &[
            "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
            "EffectOfExchangeRateOnCashAndCashEquivalentsContinuingOperations",
        ],
        &[
            "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsDisposalGroupIncludingDiscontinuedOperations",
            "EffectOfExchangeRateOnCashAndCashEquivalentsDiscontinuedOperations",
        ],
        &[],
        EXCHANGE_RATE_EFFECT_PART_RULE,
    )
    .with_scopes(&[(
        "EffectOfExchangeRateOnCashAndCashEquivalentsContinuingOperations",
        Scope::ExcludesRestrictedCash,
    )]),
    PartDefinition::new(
        CashFlowConcept::CashAndRestrictedCash.element(),
        &["CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents"],
        &[
            "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsDisposalGroupIncludingDiscontinuedOperations",
        ],
        &[],
        CASH_AND_RESTRICTED_CASH_PART_RULE,
    ),
    PartDefinition::new(
        IncomeStatementConcept::OtherComprehensiveIncome.element(),
        &["OtherComprehensiveIncomeLossNetOfTaxPortionAttributableToParent"],
        // The part of the parent is the total minus the share of the noncontrolling interest.
        // The total blocks the part if the filing reports it only with a member.
        &["OtherComprehensiveIncomeLossNetOfTax"],
        &["OtherComprehensiveIncomeLossNetOfTaxPortionAttributableToNoncontrollingInterest"],
        OTHER_COMPREHENSIVE_INCOME_PART_RULE,
    ),
    PartDefinition::new(
        IncomeStatementConcept::ComprehensiveIncome.element(),
        &["ComprehensiveIncomeNetOfTax"],
        // `ComprehensiveIncomeNetOfTax` is the total minus the share of the noncontrolling
        // interest. The total blocks the part if the filing reports it only with a member.
        // `NetIncomeLossAttributableToNoncontrollingInterest` sits below the share, so it blocks.
        &["ComprehensiveIncomeNetOfTaxIncludingPortionAttributableToNoncontrollingInterest"],
        &["ComprehensiveIncomeNetOfTaxAttributableToNoncontrollingInterest"],
        COMPREHENSIVE_INCOME_PART_RULE,
    ),
    PartDefinition::new(
        BalanceSheetConcept::Deposits.element(),
        &["DepositsDomestic"],
        &[],
        // The deposits in foreign offices are the other child of `Deposits`. Each concept below it
        // is also a foreign deposit.
        &["DepositsForeign"],
        DEPOSITS_PART_RULE,
    ),
    PartDefinition::new(
        BalanceSheetConcept::FuturePolicyBenefits.element(),
        // One line for the future policy benefits and the unpaid claims, so it is wider than the
        // standard concept. If the filing also reports the claims, with or without a member, the
        // line would count them twice.
        &["LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense"],
        &["LiabilityForClaimsAndClaimsAdjustmentExpense"],
        &[],
        FUTURE_POLICY_BENEFITS_PART_RULE,
    )
    // A segment can report the line while the company reports the narrower benefits.
    .with_parts_checked_for_segments(&[
        "LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense",
    ])
    // The scope also lets the line give way to a better value of another filing.
    .with_scopes(&[(
        "LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense",
        Scope::IncludesUnpaidClaims,
    )]),
    PartDefinition::new(
        IncomeStatementConcept::LeaseIncome.element(),
        &["OperatingLeaseLeaseIncome"],
        // The income of the other two kinds of lease. The tree also splits the total by another rule, into
        // fixed payments, interest, and variable income. Those lines are left out, because they hold
        // income of an operating lease.
        &["DirectFinancingLeaseLeaseIncome", "SalesTypeLeaseLeaseIncome"],
        &[],
        LEASE_INCOME_PART_RULE,
    )
    // Filers also report the income of operating leases next to the total.
    .with_narrow_parts(&["OperatingLeaseLeaseIncome"])
    // A segment can report only its operating leases, while the company reports the total.
    .with_parts_checked_for_segments(&["OperatingLeaseLeaseIncome"])
    // An insurer such as MetLife holds the rent of its real estate in the investment income.
    .with_parts_only_without(&[(
        "OperatingLeaseLeaseIncome",
        &["NetInvestmentIncome", "InvestmentIncomeNet"],
    )]),
    // A filer without discontinued operations can report its earnings per share only as those of the continuing
    // operations. If the filing reports an income outside the continuing operations, the value can leave out a part of the net income.
    PartDefinition::new(
        PerShareConcept::EarningsPerShareBasic.element(),
        &[
            "IncomeLossFromContinuingOperationsPerBasicShare",
            "IncomeLossFromContinuingOperationsPerBasicAndDilutedShare",
        ],
        &[
            "IncomeLossFromDiscontinuedOperationsNetOfTaxPerBasicAndDilutedShare",
            "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTaxPerBasicAndDilutedShare",
            "DiscontinuedOperationGainLossOnDisposalOfDiscontinuedOperationNetOfTaxPerBasicAndDilutedShare",
            "IncomeLossFromExtraordinaryItemsNetOfTaxPerBasicAndDilutedShare",
            "IncomeLossFromExtraordinaryItemsNetOfTaxPerBasicShare",
            "CumulativeEffectOfChangeInAccountingPrincipleNetOfTaxPerBasicShare",
        ],
        &["IncomeLossFromDiscontinuedOperationsNetOfTaxPerBasicShare"],
        EARNINGS_PER_SHARE_BASIC_PART_RULE,
    )
    .with_parts_only_without(&[
        (
            "IncomeLossFromContinuingOperationsPerBasicShare",
            INCOME_OUTSIDE_CONTINUING_OPERATIONS,
        ),
        (
            "IncomeLossFromContinuingOperationsPerBasicAndDilutedShare",
            INCOME_OUTSIDE_CONTINUING_OPERATIONS,
        ),
    ]),
    PartDefinition::new(
        PerShareConcept::EarningsPerShareDiluted.element(),
        &[
            "IncomeLossFromContinuingOperationsPerDilutedShare",
            "IncomeLossFromContinuingOperationsPerBasicAndDilutedShare",
        ],
        &[
            "IncomeLossFromDiscontinuedOperationsNetOfTaxPerBasicAndDilutedShare",
            "DiscontinuedOperationIncomeLossFromDiscontinuedOperationNetOfTaxPerBasicAndDilutedShare",
            "DiscontinuedOperationGainLossOnDisposalOfDiscontinuedOperationNetOfTaxPerBasicAndDilutedShare",
            "IncomeLossFromExtraordinaryItemsNetOfTaxPerBasicAndDilutedShare",
            "IncomeLossFromExtraordinaryItemsNetOfTaxPerDilutedShare",
            "CumulativeEffectOfChangeInAccountingPrincipleNetOfTaxPerDilutedShare",
        ],
        &["IncomeLossFromDiscontinuedOperationsNetOfTaxPerDilutedShare"],
        EARNINGS_PER_SHARE_DILUTED_PART_RULE,
    )
    .with_parts_only_without(&[
        (
            "IncomeLossFromContinuingOperationsPerDilutedShare",
            INCOME_OUTSIDE_CONTINUING_OPERATIONS,
        ),
        (
            "IncomeLossFromContinuingOperationsPerBasicAndDilutedShare",
            INCOME_OUTSIDE_CONTINUING_OPERATIONS,
        ),
    ]),
];

/// The income that the income of continuing operations leaves out: discontinued operations, extraordinary items, and the
/// effect of a change in an accounting principle. The list holds the totals and their lines, after or before tax.
///
/// `DiscontinuedOperationGainLossFromDisposalOfDiscontinuedOperationBeforeIncomeTax` is not in the list. Filers such as Kimco
/// Realty also use it for a sale of property that is no discontinued operation.
const INCOME_OUTSIDE_CONTINUING_OPERATIONS: &[&str] = &[
    "IncomeLossFromDiscontinuedOperationsNetOfTax",
    "IncomeLossFromDiscontinuedOperationsNetOfTaxAttributableToReportingEntity",
    "NetIncomeLossFromDiscontinuedOperationsAvailableToCommonShareholdersBasic",
    "NetIncomeLossFromDiscontinuedOperationsAvailableToCommonShareholdersDiluted",
    "DiscontinuedOperationIncomeLossFromDiscontinuedOperationDuringPhaseOutPeriodNetOfTax",
    "DiscontinuedOperationGainLossOnDisposalOfDiscontinuedOperationNetOfTax",
    "DiscontinuedOperationProvisionForLossGainOnDisposalNetOfTax",
    "DiscontinuedOperationAmountOfAdjustmentToPriorPeriodGainLossOnDisposalNetOfTax",
    "DiscontinuedOperationIncomeLossFromDiscontinuedOperationBeforeIncomeTax",
    "DiscontinuedOperationIncomeLossFromDiscontinuedOperationDuringPhaseOutPeriodBeforeIncomeTax",
    "DiscontinuedOperationProvisionForLossGainOnDisposalBeforeIncomeTax",
    "DiscontinuedOperationAmountOfAdjustmentToPriorPeriodGainLossOnDisposalBeforeIncomeTax",
    "IncomeLossFromDiscontinuedOperationsNetOfTaxAttributableToNoncontrollingInterest",
    "DiscontinuedOperationIncomeLossFromDiscontinuedOperationDuringPhaseOutPeriodBeforeIncomeTaxAttributableToParent",
    "GainLossOnDispositionOfRealEstateDiscontinuedOperations",
    // Only filings under an older release can hold these.
    "DiscontinuedOperationAmountOfOtherIncomeLossFromDispositionOfDiscontinuedOperationNetOfTax",
    "DiscontinuedOperationAmountOfOtherIncomeLossFromDispositionOfDiscontinuedOperationsBeforeIncomeTax",
    "ExtraordinaryItemNetOfTax",
    "ExtraordinaryItemGainOrLossNetOfTaxAttributableToReportingEntity",
    "ExtraordinaryItemsGross",
    "CumulativeEffectOfChangeInAccountingPrinciplePresentedOnIncomeStatementNetOfTax",
    "CumulativeEffectOfChangeInAccountingPrinciplePresentedOnIncomeStatementNetOfTaxAttributableToReportingEntity",
    "CumulativeEffectOfChangeInAccountingPrinciplePresentedOnIncomeStatementBeforeTax",
];

/// An extension concept of one company that stands for a standard concept.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ExtensionDefinition {
    /// The standard concept.
    pub canonical_element: CanonicalElementKind,
    /// The CIK of the company, with 10 digits.
    pub cik: &'static str,
    /// The local name that the company gives the concept.
    pub local_name: &'static str,
    /// The ID of the rule, for example `us-gaap/extension/net-investment-income@1`.
    pub rule: &'static str,
}

/// The ID of the extension rule of [`IncomeStatementConcept::NetInvestmentIncome`].
pub const NET_INVESTMENT_INCOME_EXTENSION_RULE: &str = "us-gaap/extension/net-investment-income@1";

/// The approved extension concepts.
///
/// Never add an entry without the approval of the project owner. An extension concept has no
/// published definition, and its company can change what it holds. Look for a US GAAP concept or a
/// general rule first.
pub const EXTENSION_CONCEPTS: &[ExtensionDefinition] = &[
    // Berkshire Hathaway: "Interest, dividend and other investment income" of its income statement.
    // The company reports no US GAAP concept for the line.
    ExtensionDefinition {
        canonical_element: IncomeStatementConcept::NetInvestmentIncome.element(),
        cik: "0001067983",
        local_name: "InvestmentIncomeInterestDividendAndOther",
        rule: NET_INVESTMENT_INCOME_EXTENSION_RULE,
    },
];

/// The lines that a filing reports in place of the total of a standard concept.
///
/// A new definition adds its lines, needs a value of each, and counts only if no concept of the alias
/// list and no part resolves. The `with_` methods change these forms. A blocking line in the period
/// stops the sum. [`resolve_aliases`](crate::core::alias::resolve_aliases) gives the full rule.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LineTotalDefinition {
    /// The standard concept the lines add up to.
    canonical_element: CanonicalElementKind,
    /// The US GAAP local names of the lines that the sum adds.
    lines: &'static [&'static str],
    /// The US GAAP local names of the lines that the sum subtracts.
    subtracted_lines: &'static [&'static str],
    /// The lines that must have a value.
    needed_lines: NeededLines,
    /// Each upper line with the parts that it replaces.
    replaced_parts: &'static [(&'static str, &'static [&'static str])],
    /// The blocking lines that count alone, without the concepts below them.
    blocking_lines: &'static [&'static str],
    /// The blocking lines that also count with each concept below them in the 2026 calculation tree.
    blocking_line_trees: &'static [&'static str],
    /// The concepts that stop the sum if the filing reports one of them without
    /// dimensions in any period.
    only_without: &'static [&'static str],
    /// The words that mark another purchase under an element of the filer.
    own_payment_words: &'static [&'static str],
    /// The place of the sum in the order of the resolution.
    order: LineTotalOrder,
    /// The ID of the line total rule, for example `us-gaap/total/revenue@1`.
    total_rule: &'static str,
}

impl LineTotalDefinition {
    /// Creates a new [`LineTotalDefinition`].
    #[must_use]
    pub const fn new(
        canonical_element: CanonicalElementKind,
        lines: &'static [&'static str],
        total_rule: &'static str,
    ) -> Self {
        Self {
            canonical_element,
            lines,
            subtracted_lines: &[],
            needed_lines: NeededLines::Each,
            replaced_parts: &[],
            blocking_lines: &[],
            blocking_line_trees: &[],
            only_without: &[],
            own_payment_words: &[],
            order: LineTotalOrder::AfterParts,
            total_rule,
        }
    }

    /// Returns the definition with the lines that the sum subtracts.
    #[must_use]
    pub const fn with_subtracted_lines(self, subtracted_lines: &'static [&'static str]) -> Self {
        Self {
            subtracted_lines,
            ..self
        }
    }

    /// Returns the definition with the lines that must have a value.
    #[must_use]
    pub const fn with_needed_lines(self, needed_lines: NeededLines) -> Self {
        Self {
            needed_lines,
            ..self
        }
    }

    /// Returns the definition with the replaced parts. Each entry names an upper line and its parts.
    /// If a filing reports the upper line with a value other than zero, the sum leaves out the parts.
    /// The form does not work with [`NeededLines::Each`], because the parts must count without the
    /// upper line.
    #[must_use]
    pub const fn with_replaced_parts(
        self,
        replaced_parts: &'static [(&'static str, &'static [&'static str])],
    ) -> Self {
        Self {
            replaced_parts,
            ..self
        }
    }

    /// Returns the definition with the place of the sum in the order of the resolution.
    #[must_use]
    pub const fn with_order(self, order: LineTotalOrder) -> Self {
        Self { order, ..self }
    }

    /// Returns the definition with the blocking lines of the total. If a filing reports one of them,
    /// the sum of the lines is not the whole. `blocking_lines` count alone, and `blocking_line_trees`
    /// count with each concept below them in the 2026 calculation tree.
    #[must_use]
    pub const fn with_blocking_lines(
        self,
        blocking_lines: &'static [&'static str],
        blocking_line_trees: &'static [&'static str],
    ) -> Self {
        Self {
            blocking_lines,
            blocking_line_trees,
            ..self
        }
    }

    /// Returns the definition with the concepts that stop the sum if the filing reports one of them
    /// without dimensions in any period.
    #[must_use]
    pub const fn with_only_without(self, only_without: &'static [&'static str]) -> Self {
        Self {
            only_without,
            ..self
        }
    }

    /// Returns the concepts that stop the sum if the filing reports one of them without
    /// dimensions in any period.
    #[must_use]
    pub const fn only_without(&self) -> &'static [&'static str] {
        self.only_without
    }

    /// Returns the definition with the words that mark another purchase under an element of the filer.
    #[must_use]
    pub const fn with_own_payment_words(self, own_payment_words: &'static [&'static str]) -> Self {
        Self {
            own_payment_words,
            ..self
        }
    }

    /// Returns the words that mark another purchase under an element of the filer.
    #[must_use]
    pub const fn own_payment_words(&self) -> &'static [&'static str] {
        self.own_payment_words
    }

    /// Returns the standard concept the lines add up to.
    #[must_use]
    pub const fn canonical_element(&self) -> CanonicalElementKind {
        self.canonical_element
    }

    /// Returns the US GAAP local names of the lines that the sum adds.
    #[must_use]
    pub const fn lines(&self) -> &'static [&'static str] {
        self.lines
    }

    /// Returns the US GAAP local names of the lines that the sum subtracts.
    #[must_use]
    pub const fn subtracted_lines(&self) -> &'static [&'static str] {
        self.subtracted_lines
    }

    /// Returns the lines that must have a value.
    #[must_use]
    pub const fn needed_lines(&self) -> NeededLines {
        self.needed_lines
    }

    /// Returns each upper line with the parts that it replaces.
    #[must_use]
    pub const fn replaced_parts(&self) -> &'static [(&'static str, &'static [&'static str])] {
        self.replaced_parts
    }

    /// Returns the place of the sum in the order of the resolution.
    #[must_use]
    pub const fn order(&self) -> LineTotalOrder {
        self.order
    }

    /// Returns the blocking lines that count alone, without the concepts below them.
    #[must_use]
    pub const fn blocking_lines(&self) -> &'static [&'static str] {
        self.blocking_lines
    }

    /// Returns the blocking lines that also count with each concept below them in the 2026
    /// calculation tree.
    #[must_use]
    pub const fn blocking_line_trees(&self) -> &'static [&'static str] {
        self.blocking_line_trees
    }

    /// Returns the ID of the line total rule, for example `us-gaap/total/revenue@1`.
    #[must_use]
    pub const fn total_rule(&self) -> &'static str {
        self.total_rule
    }
}

/// The ID of the line total rule of [`IncomeStatementConcept::Revenue`].
pub const REVENUE_TOTAL_RULE: &str = "us-gaap/total/revenue@1";
/// The ID of the line total rule of [`BalanceSheetConcept::CashAndEquivalents`].
pub const CASH_AND_EQUIVALENTS_TOTAL_RULE: &str = "us-gaap/total/cash-and-equivalents@1";
/// The ID of the line total rule of [`BalanceSheetConcept::IntangibleAssets`].
pub const INTANGIBLE_ASSETS_TOTAL_RULE: &str = "us-gaap/total/intangible-assets@1";
/// The ID of the line total rule of [`CashFlowConcept::DividendsPaid`].
pub const DIVIDENDS_PAID_TOTAL_RULE: &str = "us-gaap/total/dividends-paid@1";
/// The ID of the line total rule of [`CashFlowConcept::CapitalExpenditures`].
pub const CAPITAL_EXPENDITURES_TOTAL_RULE: &str = "us-gaap/total/capital-expenditures@1";
/// The ID of the parts total rule of [`CashFlowConcept::CapitalExpenditures`].
pub const CAPITAL_EXPENDITURES_PARTS_TOTAL_RULE: &str =
    "us-gaap/parts-total/capital-expenditures@1";
/// The ID of the filed sum rule of [`CashFlowConcept::CapitalExpenditures`].
pub const CAPITAL_EXPENDITURES_FILED_SUM_RULE: &str = "us-gaap/filed-sum/capital-expenditures@1";
/// The ID of the rule that gives [`CashFlowConcept::CapitalExpenditures`] the value zero.
pub const CAPITAL_EXPENDITURES_NONE_REPORTED_RULE: &str =
    "us-gaap/none-reported/capital-expenditures@1";
/// The ID of the line total rule of [`CashFlowConcept::InvestmentPurchases`].
pub const INVESTMENT_PURCHASES_TOTAL_RULE: &str = "us-gaap/total/investment-purchases@1";
/// The ID of the line total rule of [`CashFlowConcept::InvestmentProceeds`].
pub const INVESTMENT_PROCEEDS_TOTAL_RULE: &str = "us-gaap/total/investment-proceeds@1";
/// The ID of the line total rule of [`CashFlowConcept::DebtIssued`].
pub const DEBT_ISSUED_TOTAL_RULE: &str = "us-gaap/total/debt-issued@1";
/// The ID of the line total rule of [`CashFlowConcept::DebtRepaid`].
pub const DEBT_REPAID_TOTAL_RULE: &str = "us-gaap/total/debt-repaid@1";
/// The ID of the line total rule of [`IncomeStatementConcept::ProvisionForCreditLosses`].
pub const PROVISION_FOR_CREDIT_LOSSES_TOTAL_RULE: &str =
    "us-gaap/total/provision-for-credit-losses@1";

/// The ID of the rule that takes the cash line of the balance sheet, if the filer reports it with another
/// element than the one for cash and cash equivalents.
pub const CASH_AND_EQUIVALENTS_BALANCE_LINE_RULE: &str =
    "us-gaap/balance-line/cash-and-equivalents@3";

/// The ID of the rule that takes the cash line of the balance sheet less the filed restricted cash, if each label of the line
/// names restricted cash.
pub const CASH_AND_EQUIVALENTS_NET_BALANCE_LINE_RULE: &str =
    "us-gaap/net-balance-line/cash-and-equivalents@1";

/// The elements that hold cash with restricted cash and that a filer uses for the cash line of its balance sheet.
///
/// The element with the cash of disposal groups is not in the list, because it holds two extra amounts.
pub const CASH_WITH_RESTRICTED_CASH: &[&str] = &[
    "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
    "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsContinuingOperations",
];

/// The totals of the balance sheet that can hold the cash line.
pub const TOTALS_WITH_CASH: &[&str] = &["AssetsCurrent", "Assets"];

/// The elements that hold a share of the cash next to another line of cash.
pub const SHARES_OF_CASH: &[&str] = &[
    "Cash",
    "CashAndDueFromBanks",
    "CashEquivalentsAtCarryingValue",
    "InterestBearingDepositsInBanks",
    "FederalFundsSold",
];

/// The starts of the names of elements that hold cash with restricted cash, so they report no restricted cash alone.
///
/// The second start covers elements of filers, for example
/// `CashAndCashEquivalentsRestrictedCashAndRestrictedCashEquivalents`.
pub const CASH_WITH_RESTRICTED_CASH_STARTS: &[&str] = &[
    "CashCashEquivalentsRestrictedCash",
    "CashAndCashEquivalentsRestrictedCashAnd",
];

/// The elements of restricted cash alone that the cash line of the balance sheet can hold.
///
/// An element of only the noncurrent restricted cash is not in the list, because a line of the current assets cannot hold it.
/// The rule does not check which total holds the line.
pub const RESTRICTED_CASH_OF_THE_CASH_LINE: &[&str] = &[
    "RestrictedCash",
    "RestrictedCashAndCashEquivalents",
    "RestrictedCashAndCashEquivalentsAtCarryingValue",
    "RestrictedCashCurrent",
];

/// The ID of the rule that takes the cash of one group of entities, if the filing proves that it is the cash line.
pub const CASH_AND_EQUIVALENTS_ENTITY_SPLIT_RULE: &str =
    "us-gaap/entity-split/cash-and-equivalents@2";

/// The ID of the rule that takes the closing cash of a bank, if its cash lines add up to it.
pub const CASH_AND_EQUIVALENTS_CLOSING_BALANCE_RULE: &str =
    "us-gaap/closing-balance/cash-and-equivalents@1";

/// The ID of the rule that places the deposits in banks next to the cash, if the cash leaves them out.
pub const DEPOSITS_OUTSIDE_CASH_RULE: &str = "us-gaap/outside-line/deposits-outside-cash@1";

/// The lines of the balance sheet that some banks count as cash next to `CashAndDueFromBanks`.
pub const OTHER_CASH_LINES_OF_A_BANK: &[&str] = &[
    "InterestBearingDepositsInBanks",
    "FederalFundsSold",
    "SecuritiesPurchasedUnderAgreementsToResell",
    "FederalFundsSoldAndSecuritiesPurchasedUnderAgreementsToResell",
    "FederalFundsSoldAndSecuritiesBorrowedOrPurchasedUnderAgreementsToResell",
];

/// The elements of the closing cash of the cash flow statement, in priority order.
pub const CLOSING_CASH: &[&str] = &[
    "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
    "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations",
];

/// The ID of the rule that adds the cash of the groups of a filer, if the filer reports it only per group.
pub const CASH_AND_EQUIVALENTS_ENTITY_SUM_RULE: &str = "us-gaap/entity-sum/cash-and-equivalents@1";

/// The groups of entities whose cash adds up to the cash line of a filer.
///
/// Textron reports its cash for these two groups (0000217346-26-000006). A group needs the proof of a filing to enter the list,
/// because an unknown name can stand for consolidated funds.
pub const GROUPS_OF_THE_CASH_LINE: &[&str] = &["ManufacturingGroup", "FinanceGroup"];

/// The words in the name of a group of entities whose cash many filers show apart from their cash line.
///
/// For example, `ConsolidatedFunds` and `VariableInterestEntityPrimaryBeneficiary` are such names.
pub const ENTITIES_APART_FROM_THE_CASH_LINE: &[&str] = &["Consolidated", "InterestEntit"];

/// The elements of all restricted or segregated cash of a filer, in priority order.
///
/// The last one is a line of a broker, and it can also hold securities. An element of only the current or the noncurrent
/// restricted cash is not in the list, because it can be a part.
pub const CASH_NEXT_TO_THE_CASH_LINE: &[&str] = &[
    "RestrictedCashAndCashEquivalentsAtCarryingValue",
    "RestrictedCashAndCashEquivalents",
    "RestrictedCash",
    "CashAndSecuritiesSegregatedUnderFederalAndOtherRegulations",
];

/// The line totals of the standard concepts. Each element has an alias list in
/// [`REQUIRED_CONCEPTS`] or [`OPTIONAL_CONCEPTS`].
pub const LINE_TOTAL_CONCEPTS: &[LineTotalDefinition] = &[
    LineTotalDefinition::new(
        IncomeStatementConcept::Revenue.element(),
        // The net revenue of a bank with no total: net interest income plus noninterest income,
        // before the provision for credit losses. `InterestRevenueExpenseNet` is not a line, because
        // it also holds the interest outside operations. Source: `xbrl/DESIGN.md`, "Revenue of Banks,
        // Utilities, and Producers".
        &["InterestIncomeExpenseNet", "NoninterestIncome"],
        REVENUE_TOTAL_RULE,
    ),
    // The blocking lines are the remaining child of `CashAndCashEquivalentsAtCarryingValue`, and
    // `FederalFundsSold`, as in the part rule. The wider totals of the part rule do not block the
    // sum, because most of the sums they would stop are right.
    LineTotalDefinition::new(
        BalanceSheetConcept::CashAndEquivalents.element(),
        &["CashAndDueFromBanks", "InterestBearingDepositsInBanks"],
        CASH_AND_EQUIVALENTS_TOTAL_RULE,
    )
    .with_blocking_lines(&["FederalFundsSold"], &["CashEquivalentsAtCarryingValue"]),
    // The blocking line holds the finite-lived line and the software to sell, so the sum is too low
    // next to it. `CapitalizedComputerSoftwareNet` alone is no blocking line, for the reason that the
    // part rule gives.
    LineTotalDefinition::new(
        BalanceSheetConcept::IntangibleAssets.element(),
        &[
            "FiniteLivedIntangibleAssetsNet",
            "IndefiniteLivedIntangibleAssetsExcludingGoodwill",
        ],
        INTANGIBLE_ASSETS_TOTAL_RULE,
    )
    .with_blocking_lines(
        &[
            "IntangibleAssetFiniteLivedAndCapitalizedCostSoftwareToBeSoldLeasedOrMarketedAfterAccumulatedAmortization",
        ],
        &[],
    ),
    // `PaymentsOfOrdinaryDividends` holds both lines. It is no blocking line, for the reason that the
    // part rule gives.
    LineTotalDefinition::new(
        CashFlowConcept::DividendsPaid.element(),
        &[
            "PaymentsOfDividendsCommonStock",
            "PaymentsOfDividendsPreferredStockAndPreferenceStock",
        ],
        DIVIDENDS_PAID_TOTAL_RULE,
    )
    .with_blocking_lines(
        &[
            "PaymentsOfCapitalDistribution",
            "PaymentsOfDividendsMinorityInterest",
        ],
        &[],
    ),
    // Property and equipment is the needed line. Without it, the filing often reports the capital
    // expenditures with a concept outside the list, and the other lines alone are too low.
    // `PaymentsToAcquireIntangibleAssets` and `PaymentForAcquisitionCryptoAsset` are children of the
    // total in the calculation tree. They are no lines and no blocking lines. Filers buy crypto assets as
    // an investment, and they report licenses, crypto assets, and whole businesses as intangible assets.
    LineTotalDefinition::new(
        CashFlowConcept::CapitalExpenditures.element(),
        &[
            "PaymentsToAcquirePropertyPlantAndEquipment",
            "PaymentsForSoftware",
            "PaymentsToDevelopSoftware",
            "PaymentsToAcquireSoftware",
            "PaymentsToAcquireEquipmentOnLease",
            "PaymentsToAcquireMineralRights",
            "PaymentsToAcquireOtherProductiveAssets",
        ],
        CAPITAL_EXPENDITURES_TOTAL_RULE,
    )
    .with_needed_lines(NeededLines::First)
    .with_replaced_parts(&[(
        "PaymentsForSoftware",
        &["PaymentsToDevelopSoftware", "PaymentsToAcquireSoftware"],
    )])
    .with_blocking_lines(&["PaymentsForDelayedTaxExemptExchange"], &[]),
    // Filers split each of the next four flows over several concepts, and no filer reports all of
    // them. Some lines hold others in the calculation tree, such as `RepaymentsOfLongTermDebt`. The
    // sum still fits the filings better than the upper line alone, except for the replaced parts.
    // Source: `xbrl/DESIGN.md`, "Lines of Every Template".
    LineTotalDefinition::new(
        CashFlowConcept::InvestmentPurchases.element(),
        &[
            "PaymentsToAcquireAvailableForSaleSecuritiesDebt",
            "PaymentsToAcquireHeldToMaturitySecurities",
            "PaymentsToAcquireMarketableSecurities",
            "PaymentsToAcquireShortTermInvestments",
            "PaymentsToAcquireEquitySecuritiesFvNi",
            "PaymentsToAcquireOtherInvestments",
            "PaymentsToAcquireMortgageNotesReceivable",
            "PaymentsToAcquireEquityMethodInvestments",
        ],
        INVESTMENT_PURCHASES_TOTAL_RULE,
    )
    .with_needed_lines(NeededLines::AtLeastOne),
    LineTotalDefinition::new(
        CashFlowConcept::InvestmentProceeds.element(),
        &[
            "ProceedsFromSaleOfAvailableForSaleSecuritiesDebt",
            "ProceedsFromMaturitiesPrepaymentsAndCallsOfAvailableForSaleSecurities",
            "ProceedsFromSaleAndMaturityOfAvailableForSaleSecurities",
            "ProceedsFromMaturitiesPrepaymentsAndCallsOfHeldToMaturitySecurities",
            "ProceedsFromSaleAndMaturityOfMarketableSecurities",
            "ProceedsFromSaleMaturityAndCollectionOfShorttermInvestments",
            "ProceedsFromSaleOfEquitySecuritiesFvNi",
            "ProceedsFromSaleAndCollectionOfMortgageNotesReceivable",
            "ProceedsFromSaleAndMaturityOfOtherInvestments",
        ],
        INVESTMENT_PROCEEDS_TOTAL_RULE,
    )
    .with_needed_lines(NeededLines::AtLeastOne)
    .with_replaced_parts(&[(
        "ProceedsFromSaleAndMaturityOfAvailableForSaleSecurities",
        &[
            "ProceedsFromSaleOfAvailableForSaleSecuritiesDebt",
            "ProceedsFromMaturitiesPrepaymentsAndCallsOfAvailableForSaleSecurities",
        ],
    )]),
    LineTotalDefinition::new(
        CashFlowConcept::DebtIssued.element(),
        &[
            "ProceedsFromIssuanceOfDebt",
            "ProceedsFromIssuanceOfLongTermDebt",
            "ProceedsFromLinesOfCredit",
            "ProceedsFromLongTermLinesOfCredit",
            "ProceedsFromIssuanceOfUnsecuredDebt",
            "ProceedsFromIssuanceOfSecuredDebt",
            "ProceedsFromIssuanceOfSeniorLongTermDebt",
            "ProceedsFromIssuanceOfSubordinatedLongTermDebt",
            "ProceedsFromNotesPayable",
            "ProceedsFromFederalHomeLoanBankBorrowings",
            "ProceedsFromShortTermDebt",
        ],
        DEBT_ISSUED_TOTAL_RULE,
    )
    .with_needed_lines(NeededLines::AtLeastOne),
    LineTotalDefinition::new(
        CashFlowConcept::DebtRepaid.element(),
        &[
            "RepaymentsOfDebt",
            "RepaymentsOfLongTermDebt",
            "RepaymentsOfLinesOfCredit",
            "RepaymentsOfLongTermLinesOfCredit",
            "RepaymentsOfUnsecuredDebt",
            "RepaymentsOfSecuredDebt",
            "RepaymentsOfSeniorDebt",
            "RepaymentsOfConvertibleDebt",
            "RepaymentsOfSubordinatedDebt",
            "RepaymentsOfNotesPayable",
            "RepaymentsOfFederalHomeLoanBankBorrowings",
            "RepaymentsOfShortTermDebt",
        ],
        DEBT_REPAID_TOTAL_RULE,
    )
    .with_needed_lines(NeededLines::AtLeastOne),
    // Net interest income before and after the provision. The difference is what the filing takes from
    // its income, so it comes before the alias list. The filed element can cover another amount.
    LineTotalDefinition::new(
        IncomeStatementConcept::ProvisionForCreditLosses.element(),
        &["InterestIncomeExpenseNet"],
        PROVISION_FOR_CREDIT_LOSSES_TOTAL_RULE,
    )
    .with_subtracted_lines(&["InterestIncomeExpenseAfterProvisionForLoanLoss"])
    .with_order(LineTotalOrder::BeforeAliases),
];

/// The parts totals of the standard concepts. A parts total runs only if every other rule of the
/// concept gives no value, so it needs no order.
pub const PARTS_TOTAL_CONCEPTS: &[LineTotalDefinition] = &[
    // Some filers report their whole property and equipment with one of its children in the calculation
    // tree. The first five lines are these children. The others are the lines next to property and
    // equipment, as in the line total.
    //
    // The total or property and equipment in any period of the filing stops the sum. A part next to it is
    // then a detail, such as an amount of a note for one quarter.
    //
    // The blocking lines are purchases that this sum leaves out: oil and gas, mines, aircraft, land,
    // buildings, and real estate. The net of the payments and the proceeds also blocks, because it
    // holds the same payments.
    //
    // The words name a purchase that a filer reports with its own element. For example, Mattel reports
    // its tools, dies, and molds next to its other property and equipment (0001628280-26-010716), and
    // Globalstar reports the payments for its satellites as payments for services agreements
    // (0001366868-26-000012).
    LineTotalDefinition::new(
        CashFlowConcept::CapitalExpenditures.element(),
        &[
            "PaymentsToAcquireOtherPropertyPlantAndEquipment",
            "PaymentsToAcquireMachineryAndEquipment",
            "PaymentsForCapitalImprovements",
            "PaymentsToAcquireFurnitureAndFixtures",
            "PaymentsForConstructionInProcess",
            "PaymentsForSoftware",
            "PaymentsToDevelopSoftware",
            "PaymentsToAcquireSoftware",
            "PaymentsToAcquireEquipmentOnLease",
            "PaymentsToAcquireMineralRights",
            "PaymentsToAcquireOtherProductiveAssets",
        ],
        CAPITAL_EXPENDITURES_PARTS_TOTAL_RULE,
    )
    .with_needed_lines(NeededLines::OneOfTheFirst(5))
    .with_only_without(&[
        "PaymentsToAcquireProductiveAssets",
        "PaymentsToAcquirePropertyPlantAndEquipment",
    ])
    .with_own_payment_words(&[
        "CapitalExpenditure",
        "Equipment",
        "FixedAsset",
        "Leasehold",
        "Property",
        "Satellite",
        "ServicesAgreement",
        "Software",
        "Tools",
    ])
    .with_replaced_parts(&[(
        "PaymentsForSoftware",
        &["PaymentsToDevelopSoftware", "PaymentsToAcquireSoftware"],
    )])
    .with_blocking_lines(
        &[
            "PaymentsForProceedsFromProductiveAssets",
            "PaymentsForDelayedTaxExemptExchange",
            "PaymentsForFlightEquipment",
            "PaymentsToExploreAndDevelopOilAndGasProperties",
            "PaymentsToAcquireMiningAssets",
            "PaymentsToAcquireTimberlands",
            "PaymentsToAcquireAndDevelopRealEstate",
            "PaymentsToDevelopRealEstateAssets",
            "PaymentsToAcquireRealEstate",
            "PaymentsForDepositsOnRealEstateAcquisitions",
            "PaymentsToAcquireBuildings",
            "PaymentsToAcquireCommercialRealEstate",
            "PaymentsToAcquireHeldForSaleRealEstate",
            "PaymentsToAcquireLand",
            "PaymentsToAcquireLandHeldForUse",
            "PaymentsToAcquireOtherRealEstate",
            "PaymentsToAcquireResidentialRealEstate",
            "PaymentsToAcquireRealEstateHeldForInvestment",
            "PaymentsForProceedsFromRealEstateHeldforinvestment",
            "PaymentsToAcquireRealEstateAndRealEstateJointVentures",
        ],
        &[
            "PaymentsToAcquireOilAndGasPropertyAndEquipment",
            "PaymentsToAcquireWaterAndWasteWaterSystems",
        ],
    ),
];

/// The totals of the investing cash flow.
pub const INVESTING_CASH_FLOW_TOTALS: &[&str] = &[
    "NetCashProvidedByUsedInInvestingActivities",
    "NetCashProvidedByUsedInInvestingActivitiesContinuingOperations",
];

/// The investing cash flow of the discontinued operations.
pub const DISCONTINUED_INVESTING_CASH_FLOW: &str =
    "CashProvidedByUsedInInvestingActivitiesDiscontinuedOperations";

/// The totals of the operating cash flow. The sum of the whole cash flow statement holds one of them.
pub const OPERATING_CASH_FLOW_TOTALS: &[&str] = &[
    "NetCashProvidedByUsedInOperatingActivities",
    "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
];

/// The two parts of one cash flow total, and the IDs of the rules that read them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FlowPartDefinition {
    /// The cash flow total.
    pub total: CashFlowConcept,
    /// The flow of the continuing operations.
    pub continuing: &'static str,
    /// The flow of the discontinued operations.
    pub discontinued: &'static str,
    /// The word that names the activity in a label.
    pub activity: &'static str,
    /// The ID of the rule that adds the two flows.
    pub sum_rule: &'static str,
    /// The ID of the rule for a continuing flow that already holds the discontinued flow.
    pub part_rule: &'static str,
}

/// The two parts of each cash flow total. [`PART_CONCEPTS`] covers a filing without a discontinued flow.
pub const FLOW_PARTS: &[FlowPartDefinition] = &[
    FlowPartDefinition {
        total: CashFlowConcept::OperatingCashFlow,
        continuing: "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
        discontinued: "CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations",
        activity: "operating",
        sum_rule: "us-gaap/proven-sum/operating-cash-flow@1",
        part_rule: "us-gaap/proven-part/operating-cash-flow@1",
    },
    FlowPartDefinition {
        total: CashFlowConcept::InvestingCashFlow,
        continuing: "NetCashProvidedByUsedInInvestingActivitiesContinuingOperations",
        discontinued: DISCONTINUED_INVESTING_CASH_FLOW,
        activity: "investing",
        sum_rule: "us-gaap/proven-sum/investing-cash-flow@1",
        part_rule: "us-gaap/proven-part/investing-cash-flow@1",
    },
    FlowPartDefinition {
        total: CashFlowConcept::FinancingCashFlow,
        continuing: "NetCashProvidedByUsedInFinancingActivitiesContinuingOperations",
        discontinued: "CashProvidedByUsedInFinancingActivitiesDiscontinuedOperations",
        activity: "financing",
        sum_rule: "us-gaap/proven-sum/financing-cash-flow@1",
        part_rule: "us-gaap/proven-part/financing-cash-flow@1",
    },
];

/// The words that sort the lines of the investing cash flow for
/// [`CashFlowConcept::CapitalExpenditures`].
///
/// The counted lines are the purchases of property, plant, equipment, real estate, and software. A purchase of
/// intangible assets does not count and does not stop the zero. If the filer has a line "Capital expenditures" or
/// "Capital expenditures, net", the purchases of real estate, its development, and the deposits on it do not count.
///
/// Source: the lines of the annual reports in the Notes file `2024q1`. The words for labels come from the Notes files
/// `2025_10` to `2026_11`. The words for power plants, for energy systems, for mine development, and for the labels of an
/// unclear name come from the Notes files of 2026.
pub const CAPITAL_EXPENDITURES_WORDS: LineWords = LineWords {
    ignored: &[
        "excludingacquisition",
        "includingdiscontinuedoperations",
        "investingactivities",
        "investingactivity",
        "preacquisition",
    ],
    left_out_starts: &["excludes", "excluding", "netof"],
    payment_starts: &[
        "acqui",
        "addition",
        "capitalexpenditure",
        "capitalizedcomputersoftwareaddition",
        "cashpaid",
        "deposit",
        "expenditure",
        "paid",
        "payment",
        "propertyplantandequipmentaddition",
        "purchase",
    ],
    other_sections: &[
        "effectofexchange",
        "exchangerate",
        "financingactivities",
        "operatingactivities",
    ],
    cash_in_starts: &["proceeds"],
    net_starts: &["proceedsfrompayments", "proceedspayments"],
    counted: &[
        "acquireland",
        "aircraft",
        "building",
        "capitaladdition",
        "capitalasset",
        "capitalexpenditure",
        "capitalimprovement",
        "capitalizedcost",
        "capitalizedsoftware",
        "construction",
        "drillingrig",
        "drydock",
        "energystorage",
        "energysystem",
        "equipment",
        "fixedasset",
        "furniture",
        "hotel",
        "independentpower",
        "landandland",
        "landcontract",
        "landheld",
        "landpurchase",
        "leasehold",
        "machinery",
        "minedevelopment",
        "mineral",
        "mining",
        "newbuild",
        "nuclearfuel",
        "ofland",
        "oilandgas",
        "oilandnaturalgas",
        "plantand",
        "premises",
        "productiveasset",
        "properties",
        "property",
        "railcar",
        "realestate",
        "rentalasset",
        "rollingstock",
        "satellite",
        "software",
        "solarpower",
        "tenantimprovement",
        "timberland",
        "tools",
        "vehicle",
        "vendingmachine",
        "vessel",
        "watersystem",
        "website",
    ],
    not_counted: &[
        "accrued",
        "affiliate",
        "business",
        "contribution",
        "customeradvance",
        "debt",
        "discontinued",
        "dispos",
        "distribution",
        "divest",
        "equityinvest",
        "equitymethod",
        "foreclos",
        "grant",
        "insurance",
        "intellectual",
        "interest",
        "investmentvehicle",
        "loan",
        "mortgage",
        "partnership",
        "payable",
        "realestatefund",
        "receivable",
        "refund",
        "reimburs",
        "repaymentofadvance",
        "repaymentsofadvance",
        "sale",
        "securit",
        "sold",
        "subsidiar",
        "trust",
        "unconsolidated",
        "venture",
    ],
    unclear: &[
        "acquireassets",
        "acquisitionofasset",
        "assetacquisition",
        "assetsacquired",
        "assetsnetof",
        "breedingstock",
        "livestock",
        "longlivedasset",
        "longtermasset",
        "miscellaneous",
        "otherasset",
        "otherdeposit",
        "projects",
        "purchaseofassets",
        "purchasesofassets",
    ],
    known: &[
        "advance",
        "affiliate",
        "bitcoin",
        "bond",
        "business",
        "cashacquired",
        "certificate",
        "collateral",
        "companies",
        "company",
        "consideration",
        "contingent",
        "crypto",
        "debt",
        "decommissioning",
        "deconsolid",
        "deposit",
        "derivative",
        "digital",
        "discontinued",
        "distribution",
        "divest",
        "dividend",
        "equity",
        "escrow",
        "federalfunds",
        "fund",
        "hedg",
        "insurance",
        "intangible",
        "intellectual",
        "interest",
        "investedasset",
        "investments",
        "licens",
        "loan",
        "maturit",
        "merger",
        "note",
        "partnership",
        "patent",
        "receivable",
        "redemption",
        "relatedpart",
        "repurchase",
        "resale",
        "researchanddev",
        "resell",
        "restricted",
        "royalt",
        "sale",
        "securit",
        "servicing",
        "settle",
        "share",
        "stock",
        "subsidiar",
        "swap",
        "trademark",
        "treasury",
        "trust",
        "venture",
        "warrant",
    ],
    general: &["productiveasset"],
    other_purchases: &[
        "acquisition",
        "assetsacquired",
        "business",
        "cablesystem",
        "cashacquired",
        "contingentconsideration",
        "cryptoasset",
        "digitalasset",
        "intangible",
        "intellectualproperty",
        "licens",
        "merger",
        "patent",
    ],
    counted_labels: &[
        "capitalandintangible",
        "fixedandintangible",
        "intangibleandtangible",
        "longlived",
        "pp&e",
        "tangibleandintangible",
    ],
    counted_unclear_labels: &[
        "campus",
        "capitalizeddevelopment",
        "capitalizedproject",
        "drilling",
        "explorationanddevelopment",
        "projectinprogress",
        "renovation",
    ],
    other_labels: &[
        "businesses",
        "cashacquired",
        "cashassumed",
        "coveredcall",
        "crypto",
        "currency",
        "deferredcompensation",
        "digitalasset",
        "escrow",
        "financialasset",
        "financialinstrument",
        "goldheld",
        "intangible",
        "intellectualproperty",
        "investmentsheld",
        "licens",
        "milestone",
        "patent",
        "preferredunit",
        "promissorynote",
        "propertyloan",
        "purchaseofinvestments",
        "purchasesofinvestments",
        "realestatejointventure",
        "realestateloan",
        "realestatesecurities",
        "refundabledeposit",
        "securitydeposit",
        "shortterminvestments",
        "stablecoin",
        "timedeposit",
        "trustaccount",
        "upfront",
        "usdc",
        "jointventure",
        "loan",
        "securities",
    ],
    unclear_labels: &[
        "capitalinvestment",
        "leasedvehicle",
        "miners",
        "miscellaneous",
        "nonrealestate",
        "other",
        "removalcost",
        "ships",
    ],
    vague_labels: &["miscellaneous", "other"],
    possible_purchases: &[
        "computer",
        "infrastructure",
        "pipeline",
        "productiveasset",
        "server",
        "tangible",
    ],
    own_total_labels: &["capitalexpenditures", "capitalexpendituresnet"],
    beside_own_total: &["realestateproperties", "realestateproperty", "realestate"],
};
