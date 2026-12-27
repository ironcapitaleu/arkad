//! # Company File
//!
//! Provides [`CompanyFile`], the figures of one company as our data files hold them.

use std::collections::BTreeMap;

use jiff::civil::Date;
use serde::Deserialize;
use serde_json::Number;

use crate::shared::cik::Cik;

/// One figure per period, oldest first.
///
/// `None` means that we have no value, never 0. A [`Number`] keeps the figure as the file writes it.
pub type Figures = Vec<Option<Number>>;

/// The figures of one company as our data files hold them.
///
/// It names only the parts of the file that a route reads, so a new key in the file changes nothing.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CompanyFile {
    /// The date of the data.
    pub as_of: Date,
    /// The names and the currency of the company.
    pub company: CompanyProfile,
    /// The lines and the metrics, by year and by quarter.
    pub financials: Financials,
    /// The revenue and the operating income of each segment.
    pub segments: SegmentTable,
}

impl CompanyFile {
    /// Returns `true` if each list of figures has one entry per period of its table.
    ///
    /// If a list is shorter or longer, its figures cannot be matched to their periods.
    #[must_use]
    pub fn has_a_figure_per_period(&self) -> bool {
        let Financials { annual, quarterly } = &self.financials;
        let statements_match = [annual, quarterly].into_iter().all(|table| {
            let mut figures = table.lines.values().chain(table.metrics.values());
            let periods = table.period_ends.len();
            figures.all(|figures| figures.len() == periods)
                && table.derived.values().all(|flags| flags.len() == periods)
        });
        let years = self.segments.fiscal_year_ends.len();
        let mut segments = self.segments.segments.iter();
        statements_match
            && segments.all(|segment| {
                segment.revenue.len() == years && segment.operating_income.len() == years
            })
    }
}

/// The names and the currency of a company.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CompanyProfile {
    /// The CIK of the company.
    pub cik: Cik,
    /// The name of the company.
    pub name: String,
    /// The tickers, the main one first. Empty if the company has none.
    pub tickers: Vec<String>,
    /// The currency of each amount, such as `USD`.
    pub currency: String,
}

/// The statements of a company, by year and by quarter.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Financials {
    /// One entry per fiscal year.
    pub annual: StatementTable,
    /// One entry per fiscal quarter.
    pub quarterly: StatementTable,
}

/// The lines and the metrics of a company over a list of periods.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StatementTable {
    /// The end of each period, oldest first.
    pub period_ends: Vec<Date>,
    /// The figures of each statement line, such as `Revenue`.
    pub lines: BTreeMap<String, Figures>,
    /// For each line with a derived figure: `true` for each period whose figure we computed from
    /// filed figures, such as a fourth quarter.
    pub derived: BTreeMap<String, Vec<bool>>,
    /// The figures of each metric computed from the lines, such as `gross_margin`.
    pub metrics: BTreeMap<String, Figures>,
}

/// The segments of a company over a list of fiscal years.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SegmentTable {
    /// The end of each fiscal year, oldest first.
    pub fiscal_year_ends: Vec<Date>,
    /// The segments, products, and regions.
    pub segments: Vec<Segment>,
}

/// One segment, product, or region of a company.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Segment {
    /// How the entry splits the company. Entries of two axes overlap.
    pub axis: SegmentAxis,
    /// The name of the entry in the filing.
    pub member: String,
    /// A name to show, cut to 24 characters.
    pub name: String,
    /// The name before the cut. A file of an earlier build has none.
    pub full_name: Option<String>,
    /// The `member` of the business segment that holds the entry, if one does.
    pub parent_member: Option<String>,
    /// The revenue of each fiscal year.
    pub revenue: Figures,
    /// The operating income of each fiscal year.
    pub operating_income: Figures,
}

/// The way in which a [`Segment`] splits a company.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentAxis {
    /// A business segment.
    Business,
    /// A country or a region.
    Geographic,
    /// A product or a service.
    Product,
    /// A part of a business segment.
    Subsegment,
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::fake_company_data_source::sample_company_file;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_company_file() {
        implements_auto_traits::<CompanyFile>();
    }

    #[test]
    fn should_return_true_when_each_list_has_one_figure_per_period() {
        let file = sample_company_file();

        let expected_result = true;

        let result = file.has_a_figure_per_period();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_false_when_a_line_lacks_a_period() {
        let mut file = sample_company_file();
        file.financials
            .annual
            .lines
            .insert("Assets".to_owned(), Vec::new());

        let expected_result = false;

        let result = file.has_a_figure_per_period();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_false_when_a_segment_lacks_a_year() {
        let mut file = sample_company_file();
        file.segments.segments[0].operating_income.clear();

        let expected_result = false;

        let result = file.has_a_figure_per_period();

        assert_eq!(result, expected_result);
    }
}
