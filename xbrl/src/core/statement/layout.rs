//! # Statement Layout
//!
//! Provides [`statement_layout`], the rows of one statement of an industry template, in their
//! order.
//!
//! A [`Statement`](super::Statement) lays out the facts of one period by the groups of every
//! company. A layout reads no fact: it says which rows a reader shows for a template, and how to
//! compute each other line.

use std::iter;

use super::{StatementKind, Tree};
use crate::core::elements::{
    BalanceSheetConcept, CanonicalElementKind, Group, GroupKind, IncomeStatementConcept, Placement,
    Weight,
};
use crate::core::template::Template;

/// The parents whose breakdown stands above them, because their lines lead to a subtotal.
const TOTALS_BELOW_THEIR_LINES: &[CanonicalElementKind] = &[
    IncomeStatementConcept::NetInterestIncome.element(),
    IncomeStatementConcept::Revenue.element(),
];

/// The parents whose closed breakdown gets an other line, because the group opens for a balance
/// sheet without current subtotals.
const CLOSED_WITH_OTHER_LINE: &[CanonicalElementKind] = &[
    BalanceSheetConcept::Assets.element(),
    BalanceSheetConcept::Liabilities.element(),
];

/// The current and non-current subtotals, which the layout of a bank or an insurer leaves out.
const CURRENT_SUBTOTALS: &[CanonicalElementKind] = &[
    BalanceSheetConcept::CurrentAssets.element(),
    BalanceSheetConcept::NonCurrentAssets.element(),
    BalanceSheetConcept::CurrentLiabilities.element(),
    BalanceSheetConcept::NonCurrentLiabilities.element(),
];

/// One row of a statement layout: its content, its depth, and its weight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutRow {
    line: LayoutLine,
    depth: u8,
    weight: Weight,
}

impl LayoutRow {
    /// Returns the content of the row.
    #[must_use]
    pub const fn line(&self) -> &LayoutLine {
        &self.line
    }

    /// Returns the depth of the row. A top row has depth 0.
    #[must_use]
    pub const fn depth(&self) -> u8 {
        self.depth
    }

    /// Returns the sign with which the row counts in its parent. A top row, an other line, and the
    /// start of a step have [`Weight::Plus`].
    #[must_use]
    pub const fn weight(&self) -> Weight {
        self.weight
    }
}

/// The content of a [`LayoutRow`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutLine {
    /// The line of a standard concept.
    Standard(CanonicalElementKind),
    /// The other line of a parent: the parent less its weighted terms.
    Other {
        /// The concept whose rest the line holds.
        parent: CanonicalElementKind,
        /// The members that the line subtracts from the parent. The start of a step comes first.
        terms: Vec<Term>,
    },
}

/// One member that an other line subtracts from its parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    concept: CanonicalElementKind,
    weight: Weight,
    is_start: bool,
    children: Vec<Self>,
}

impl Term {
    /// Returns the concept of the term.
    #[must_use]
    pub const fn concept(&self) -> CanonicalElementKind {
        self.concept
    }

    /// Returns the sign with which the term counts in the parent, or in the term above it.
    #[must_use]
    pub const fn weight(&self) -> Weight {
        self.weight
    }

    /// Returns `true` if the term is the start of a step, such as `PretaxIncome` for `NetIncome`.
    ///
    /// If a start has no value, the other line has no value either. Any other term with no value
    /// counts as the sum of its children.
    #[must_use]
    pub const fn is_start(&self) -> bool {
        self.is_start
    }

    /// Returns the terms that stand for this term if it has no value. A start has none.
    #[must_use]
    pub fn children(&self) -> &[Self] {
        &self.children
    }
}

/// Returns the rows of the statement `kind` for a company with the industry template `template`.
///
/// The rows join the groups of every company with the groups of the template. A template without
/// groups of its own has the layout of [`Template::Industrial`], and so has a company with no
/// template.
///
/// # Examples
///
/// ```rust
/// use xbrl::core::elements::IncomeStatementConcept;
/// use xbrl::core::statement::StatementKind;
/// use xbrl::core::statement::layout::{LayoutLine, statement_layout};
/// use xbrl::core::template::Template;
///
/// let kind = StatementKind::IncomeStatement;
/// let template = Template::Bank;
///
/// let expected_result = Some(LayoutLine::Standard(
///     IncomeStatementConcept::OperatingInterestIncome.element(),
/// ));
///
/// let rows = statement_layout(kind, template);
/// let result = rows.first().map(|row| row.line().clone());
///
/// assert_eq!(result, expected_result);
/// ```
#[must_use]
pub fn statement_layout(kind: StatementKind, template: Template) -> Vec<LayoutRow> {
    let mut builder = Builder::new(kind, template);
    let tops: Vec<CanonicalElementKind> = builder
        .tree
        .placements
        .iter()
        .filter(|(concept, placement)| {
            *placement == Placement::Top && !builder.left_out.contains(concept)
        })
        .map(|(concept, _)| *concept)
        .collect();
    for concept in tops {
        builder.concept(concept, Weight::Plus, 0);
    }
    builder.rows
}

/// The rows of a layout while [`statement_layout`] joins the groups.
struct Builder {
    /// The tree of the statement. The groups of the template stand before those of every company,
    /// so their step wins and their children come first.
    tree: Tree,
    /// The concepts that are no row and no term.
    left_out: Vec<CanonicalElementKind>,
    /// The concepts whose children take their place.
    dissolved: &'static [CanonicalElementKind],
    rows: Vec<LayoutRow>,
}

impl Builder {
    /// Creates a [`Builder`] with no row.
    fn new(kind: StatementKind, template: Template) -> Self {
        let mut tree = Tree::of(kind);
        let own: Vec<Group> = template
            .own_groups()
            .filter(|group| StatementKind::of_group(group.name) == kind)
            .copied()
            .collect();
        let mut left_out = template.concepts_without_row().to_vec();
        for group in &own {
            left_out.extend(spanned_subtotals(*group, &tree));
        }
        tree.groups.splice(0..0, own);
        Self {
            tree,
            left_out,
            dissolved: match template {
                Template::Bank | Template::Insurer => CURRENT_SUBTOTALS,
                Template::Industrial | Template::BrokerDealer | Template::RealEstate => &[],
            },
            rows: Vec::new(),
        }
    }

    /// Adds the row of `concept`, with the rows of the groups whose parent it is.
    fn concept(&mut self, concept: CanonicalElementKind, weight: Weight, depth: u8) {
        self.step(concept, depth);
        let is_total_below = TOTALS_BELOW_THEIR_LINES.contains(&concept);
        if is_total_below {
            self.breakdown(concept, depth + 1);
        }
        self.push(LayoutLine::Standard(concept), weight, depth);
        if !is_total_below {
            self.breakdown(concept, depth + 1);
        }
    }

    /// Adds the rows of the step that makes `parent`, one level below `depth`. If the start belongs
    /// to another statement, its row comes first, at `depth`.
    fn step(&mut self, parent: CanonicalElementKind, depth: u8) {
        let Some((group, start)) = step_of(parent, &self.tree) else {
            return;
        };
        if !self.tree.places(start) {
            self.push(LayoutLine::Standard(start), Weight::Plus, depth);
        }
        let items: Vec<_> = self
            .tree
            .children(group.name)
            .filter(|(item, _)| !self.left_out.contains(item))
            .collect();
        for (item, weight) in &items {
            self.concept(*item, *weight, depth + 1);
        }
        if !group.closed {
            let start = Term {
                concept: start,
                weight: Weight::Plus,
                is_start: true,
                children: Vec::new(),
            };
            let terms = iter::once(start).chain(self.terms(items)).collect();
            self.push(LayoutLine::Other { parent, terms }, Weight::Plus, depth + 1);
        }
    }

    /// Adds the rows of the breakdowns of `parent` at `depth`, joined to one list with one other
    /// line.
    fn breakdown(&mut self, parent: CanonicalElementKind, depth: u8) {
        let children = self.breakdown_children(parent);
        for (child, weight) in &children {
            self.concept(*child, *weight, depth);
        }
        let is_open = self.breakdowns_of(parent).any(|group| !group.closed);
        if is_open || CLOSED_WITH_OTHER_LINE.contains(&parent) {
            let terms = self.terms(children);
            self.push(LayoutLine::Other { parent, terms }, Weight::Plus, depth);
        }
    }

    /// Returns the breakdown groups of `parent`, those of the template first.
    fn breakdowns_of(&self, parent: CanonicalElementKind) -> impl Iterator<Item = Group> {
        self.tree
            .groups_of(parent)
            .filter(|group| group.kind == GroupKind::Breakdown)
    }

    /// Returns the children of all breakdowns of `parent`. `CashAndEquivalents` comes first. The
    /// children of a dissolved child take its place and keep their own weight, because each
    /// dissolved subtotal has [`Weight::Plus`].
    fn breakdown_children(
        &self,
        parent: CanonicalElementKind,
    ) -> Vec<(CanonicalElementKind, Weight)> {
        let mut children: Vec<_> = self
            .breakdowns_of(parent)
            .flat_map(|group| self.tree.children(group.name))
            .filter(|(child, _)| !self.left_out.contains(child))
            .flat_map(|(child, weight)| {
                if self.dissolved.contains(&child) {
                    self.breakdown_children(child)
                } else {
                    vec![(child, weight)]
                }
            })
            .collect();
        children
            .sort_by_key(|(child, _)| *child != BalanceSheetConcept::CashAndEquivalents.element());
        children
    }

    /// Returns the terms of `members`, each with the children of its breakdowns.
    fn terms(&self, members: Vec<(CanonicalElementKind, Weight)>) -> Vec<Term> {
        members
            .into_iter()
            .map(|(concept, weight)| Term {
                concept,
                weight,
                is_start: false,
                children: self.terms(self.breakdown_children(concept)),
            })
            .collect()
    }

    /// Adds one row.
    fn push(&mut self, line: LayoutLine, weight: Weight, depth: u8) {
        self.rows.push(LayoutRow {
            line,
            depth,
            weight,
        });
    }
}

/// Returns the first step of `tree` that makes `parent`, with its start.
fn step_of(parent: CanonicalElementKind, tree: &Tree) -> Option<(Group, CanonicalElementKind)> {
    tree.groups_of(parent).find_map(|group| match group.kind {
        GroupKind::Step { start } => Some((group, start)),
        GroupKind::Breakdown => None,
    })
}

/// Returns the subtotals of `tree` between the start and the parent of `group`, such as
/// `OperatingIncome` and `GrossProfit` for `bank-pretax-income`. A breakdown spans none. The steps
/// of `tree` must lead from the start to the parent.
fn spanned_subtotals(group: Group, tree: &Tree) -> Vec<CanonicalElementKind> {
    let GroupKind::Step { start } = group.kind else {
        return Vec::new();
    };
    let start_of = |parent: &CanonicalElementKind| step_of(*parent, tree).map(|(_, start)| start);
    iter::successors(start_of(&group.parent), start_of)
        .take_while(|subtotal| *subtotal != start)
        .collect()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::elements::{CashFlowConcept, GroupName};

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    /// Writes one line per row: two spaces per depth, `-` for a negative weight, and the
    /// label of the concept, or `Other of` and the label of the parent.
    fn outline(rows: &[LayoutRow]) -> String {
        rows.iter()
            .map(|row| {
                let indent = "  ".repeat(usize::from(row.depth()));
                let sign = sign(row.weight());
                match row.line() {
                    LayoutLine::Standard(concept) => format!("{indent}{sign}{concept}\n"),
                    LayoutLine::Other { parent, .. } => {
                        format!("{indent}{sign}Other of {parent}\n")
                    }
                }
            })
            .collect()
    }

    /// Writes the terms of the other line of `parent`: `*` marks a start, and brackets hold
    /// the children.
    fn terms_of(rows: &[LayoutRow], parent: CanonicalElementKind) -> String {
        let terms = rows.iter().find_map(|row| match row.line() {
            LayoutLine::Other { parent: of, terms } if *of == parent => Some(terms),
            _ => None,
        });
        written(terms.expect("Given a parent with an open group, the layout has its other line"))
    }

    fn written(terms: &[Term]) -> String {
        let written: Vec<String> = terms
            .iter()
            .map(|term| {
                let start = if term.is_start() { "*" } else { "" };
                let children = if term.children().is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", self::written(term.children()))
                };
                format!("{start}{}{}{children}", sign(term.weight()), term.concept())
            })
            .collect();
        written.join("; ")
    }

    const fn sign(weight: Weight) -> &'static str {
        match weight {
            Weight::Minus => "-",
            _ => "",
        }
    }

    #[test]
    const fn should_implement_auto_traits_for_layout_row() {
        implements_auto_traits::<LayoutRow>();
    }

    #[test]
    const fn should_implement_auto_traits_for_layout_line() {
        implements_auto_traits::<LayoutLine>();
    }

    #[test]
    const fn should_implement_auto_traits_for_term() {
        implements_auto_traits::<Term>();
    }

    #[test]
    fn should_lead_from_interest_income_to_net_income_for_bank() {
        let kind = StatementKind::IncomeStatement;
        let template = Template::Bank;

        let expected_result = "\
\x20   Operating Interest Income
    -Operating Interest Expense
  Net Interest Income
  Noninterest Income
Revenue
  -Provision for Credit Losses
  -Noninterest Expense
    Compensation Expense
    Occupancy Expense
    Other of Noninterest Expense
Pretax Income
  -Income Tax Expense
  Other of Net Income
Net Income
  Net Income Attributable to Parent
  Net Income Attributable to Noncontrolling Interest
  Other Comprehensive Income
Comprehensive Income
";

        let rows = statement_layout(kind, template);
        let result = outline(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_lead_from_premiums_to_net_income_for_insurer() {
        let kind = StatementKind::IncomeStatement;
        let template = Template::Insurer;

        let expected_result = "\
\x20 Premiums Earned
  Net Investment Income
  Revenue From Customers
  Lease Income
  Other of Revenue
Revenue
  -Benefits, Losses, and Expenses
    Benefits and Claims
    Amortization of Policy Acquisition Costs
    Interest Credited to Policyholders
    Other of Benefits, Losses, and Expenses
  Other of Pretax Income
Pretax Income
  -Income Tax Expense
  Other of Net Income
Net Income
  Net Income Attributable to Parent
  Net Income Attributable to Noncontrolling Interest
  Other Comprehensive Income
Comprehensive Income
";

        let rows = statement_layout(kind, template);
        let result = outline(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_every_step_of_the_cascade_for_industrial_company() {
        let kind = StatementKind::IncomeStatement;
        let template = Template::Industrial;

        let expected_result = "\
Revenue
  -Cost of Revenue
Gross Profit
  -Operating Expenses
    SG&A
    R&D
    Other of Operating Expenses
  Other of Operating Income
Operating Income
  -Interest Expense
  Other of Pretax Income
Pretax Income
  -Income Tax Expense
  Other of Net Income
Net Income
  Net Income Attributable to Parent
  Net Income Attributable to Noncontrolling Interest
  Other Comprehensive Income
Comprehensive Income
";

        let rows = statement_layout(kind, template);
        let result = outline(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_put_the_children_of_the_current_subtotals_in_their_place_for_bank() {
        let kind = StatementKind::BalanceSheet;
        let template = Template::Bank;

        let expected_result = "\
Assets
  Cash and Equivalents
    Cash and Due from Banks
    Interest-Bearing Deposits in Banks
    Other of Cash and Equivalents
  Interest-Bearing Deposits Outside Cash
  Securities Available for Sale
  Securities Held to Maturity
  Loans, Net of the Allowance
  Short-Term Investments
  Accounts Receivable
  Inventory
  Property, Plant & Equipment
  Goodwill
  Intangible Assets
  Operating Lease Assets
  Other of Assets
Liabilities and Equity
  Liabilities
    Deposits
    Accounts Payable
    Short-Term Debt
    Accrued Liabilities
    Deferred Revenue
    Operating Lease Liabilities (Current)
    Long-Term Debt
    Operating Lease Liabilities (Non-Current)
    Deferred Tax Liabilities
    Other of Liabilities
  Temporary Equity
  Equity
    Equity Attributable to Parent
      Additional Paid-In Capital
      Retained Earnings
      -Treasury Stock
      Accumulated Other Comprehensive Income
      Other of Equity Attributable to Parent
    Noncontrolling Interest
";

        let rows = statement_layout(kind, template);
        let result = outline(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_short_term_investments_for_insurer() {
        let kind = StatementKind::BalanceSheet;
        let template = Template::Insurer;

        let expected_result = "\
Assets
  Cash and Equivalents
  Total Investments
  Premiums Receivable
  Reinsurance Recoverables
  Deferred Policy Acquisition Costs
  Separate Account Assets
  Accounts Receivable
  Inventory
  Property, Plant & Equipment
  Goodwill
  Intangible Assets
  Operating Lease Assets
  Other of Assets
Liabilities and Equity
  Liabilities
    Unpaid Claims and Claim Expenses
    Future Policy Benefits
    Unearned Premiums
    Policyholder Account Balances
    Separate Account Liabilities
    Accounts Payable
    Short-Term Debt
    Accrued Liabilities
    Deferred Revenue
    Operating Lease Liabilities (Current)
    Long-Term Debt
    Operating Lease Liabilities (Non-Current)
    Deferred Tax Liabilities
    Other of Liabilities
  Temporary Equity
  Equity
    Equity Attributable to Parent
      Additional Paid-In Capital
      Retained Earnings
      -Treasury Stock
      Accumulated Other Comprehensive Income
      Other of Equity Attributable to Parent
    Noncontrolling Interest
";

        let rows = statement_layout(kind, template);
        let result = outline(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_current_subtotals_for_industrial_company() {
        let kind = StatementKind::BalanceSheet;
        let template = Template::Industrial;

        let expected_result = "\
Assets
  Current Assets
    Cash and Equivalents
    Short-Term Investments
    Accounts Receivable
    Inventory
    Other of Current Assets
  Non-Current Assets
    Property, Plant & Equipment
    Goodwill
    Intangible Assets
    Operating Lease Assets
    Other of Non-Current Assets
  Other of Assets
Liabilities and Equity
  Liabilities
    Current Liabilities
      Accounts Payable
      Short-Term Debt
      Accrued Liabilities
      Deferred Revenue
      Operating Lease Liabilities (Current)
      Other of Current Liabilities
    Non-Current Liabilities
      Long-Term Debt
      Operating Lease Liabilities (Non-Current)
      Deferred Tax Liabilities
      Other of Non-Current Liabilities
    Other of Liabilities
  Temporary Equity
  Equity
    Equity Attributable to Parent
      Additional Paid-In Capital
      Retained Earnings
      -Treasury Stock
      Accumulated Other Comprehensive Income
      Other of Equity Attributable to Parent
    Noncontrolling Interest
";

        let rows = statement_layout(kind, template);
        let result = outline(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_join_the_cash_flow_groups_for_bank() {
        let kind = StatementKind::CashFlow;
        let template = Template::Bank;

        let expected_result = "\
Net Change in Cash
  Net Income
    Depreciation & Amortization
    Share-Based Compensation
    Other of Operating Cash Flow
  Operating Cash Flow
  Investing Cash Flow
    -Net Change in Loans
    -Capital Expenditures
    -Acquisitions
    -Investment Purchases
    Investment Proceeds
    Other of Investing Cash Flow
  Financing Cash Flow
    Net Change in Deposits
    -Dividends Paid
    -Share Repurchases
    Debt Issued
    -Debt Repaid
    Debt Change
    Stock Issued
    Other of Financing Cash Flow
  Exchange Rate Effect
Cash and Restricted Cash
";

        let rows = statement_layout(kind, template);
        let result = outline(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_join_the_cash_flow_groups_for_insurer() {
        let kind = StatementKind::CashFlow;
        let template = Template::Insurer;

        let expected_result = "\
Net Change in Cash
  Net Income
    Depreciation & Amortization
    Share-Based Compensation
    Other of Operating Cash Flow
  Operating Cash Flow
  Investing Cash Flow
    -Capital Expenditures
    -Acquisitions
    -Investment Purchases
    Investment Proceeds
    Other of Investing Cash Flow
  Financing Cash Flow
    Policyholder Deposits
    -Policyholder Withdrawals
    -Dividends Paid
    -Share Repurchases
    Debt Issued
    -Debt Repaid
    Debt Change
    Stock Issued
    Other of Financing Cash Flow
  Exchange Rate Effect
Cash and Restricted Cash
";

        let rows = statement_layout(kind, template);
        let result = outline(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_start_the_other_line_of_operating_cash_flow_from_net_income_for_industrial_company() {
        let kind = StatementKind::CashFlow;
        let template = Template::Industrial;
        let parent = CashFlowConcept::OperatingCashFlow.element();

        let expected_result = "*Net Income; Depreciation & Amortization; Share-Based Compensation";

        let rows = statement_layout(kind, template);
        let result = terms_of(&rows, parent);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_an_item_of_a_step_when_the_layout_hides_its_concept() {
        let mut builder = Builder::new(StatementKind::IncomeStatement, Template::Industrial);
        let hidden = IncomeStatementConcept::InterestExpense.element();
        let parent = IncomeStatementConcept::PretaxIncome.element();
        builder.left_out.push(hidden);

        let expected_result = "*Operating Income";

        builder.step(parent, 0);
        let result = terms_of(&builder.rows, parent);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_never_span_revenue_for_a_step_of_a_template() {
        let tree = Tree::of(StatementKind::IncomeStatement);
        let revenue = IncomeStatementConcept::Revenue.element();
        let steps = Template::ALL
            .iter()
            .flat_map(|template| template.own_groups())
            .filter(|group| matches!(group.kind, GroupKind::Step { .. }));

        let expected_result = Vec::<GroupName>::new();

        let result: Vec<GroupName> = steps
            .filter(|step| spanned_subtotals(**step, &tree).contains(&revenue))
            .map(|step| step.name)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_current_subtotal_in_the_other_line_of_assets_for_bank() {
        let kind = StatementKind::BalanceSheet;
        let template = Template::Bank;
        let parent = BalanceSheetConcept::Assets.element();

        let expected_result = "Cash and Equivalents \
            [Cash and Due from Banks; Interest-Bearing Deposits in Banks]; \
            Interest-Bearing Deposits Outside Cash; Securities Available for Sale; Securities Held to Maturity; \
            Loans, Net of the Allowance; Short-Term Investments; Accounts Receivable; Inventory; \
            Property, Plant & Equipment; Goodwill; Intangible Assets; Operating Lease Assets";

        let rows = statement_layout(kind, template);
        let result = terms_of(&rows, parent);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_short_term_investments_in_the_other_line_of_assets_for_insurer() {
        let kind = StatementKind::BalanceSheet;
        let template = Template::Insurer;
        let parent = BalanceSheetConcept::Assets.element();

        let expected_result = "Cash and Equivalents; Total Investments; Premiums Receivable; \
            Reinsurance Recoverables; Deferred Policy Acquisition Costs; Separate Account Assets; \
            Accounts Receivable; Inventory; Property, Plant & Equipment; Goodwill; \
            Intangible Assets; Operating Lease Assets";

        let rows = statement_layout(kind, template);
        let result = terms_of(&rows, parent);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_each_current_subtotal_its_children_in_the_other_line_for_industrial_company() {
        let kind = StatementKind::BalanceSheet;
        let template = Template::Industrial;
        let parent = BalanceSheetConcept::Assets.element();

        let expected_result = "Current Assets [Cash and Equivalents; Short-Term Investments; \
            Accounts Receivable; Inventory]; Non-Current Assets [Property, Plant & Equipment; \
            Goodwill; Intangible Assets; Operating Lease Assets]";

        let rows = statement_layout(kind, template);
        let result = terms_of(&rows, parent);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_the_start_of_a_step_in_its_other_line_for_insurer() {
        let kind = StatementKind::IncomeStatement;
        let template = Template::Insurer;
        let parent = IncomeStatementConcept::PretaxIncome.element();

        let expected_result = "*Revenue; -Benefits, Losses, and Expenses [Benefits and Claims; \
            Amortization of Policy Acquisition Costs; Interest Credited to Policyholders]";

        let rows = statement_layout(kind, template);
        let result = terms_of(&rows, parent);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_have_the_industrial_layout_when_the_template_has_no_groups_of_its_own() {
        let kinds = [
            StatementKind::BalanceSheet,
            StatementKind::IncomeStatement,
            StatementKind::CashFlow,
        ];

        let industrial = kinds.map(|kind| statement_layout(kind, Template::Industrial));
        let expected_result = [industrial.clone(), industrial];

        let result = [Template::BrokerDealer, Template::RealEstate]
            .map(|template| kinds.map(|kind| statement_layout(kind, template)));

        assert_eq!(result, expected_result);
    }
}
