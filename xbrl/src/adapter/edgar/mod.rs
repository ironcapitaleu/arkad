//! # EDGAR
//!
//! Maps the rows of the SEC Notes data set, XBRL instance documents, and the JSON body of the Company
//! Facts API into as-is facts and filings. Maps the label file of a filing into the labels of its
//! members and of the totals and lines of its filed sums, and its calculation file into calculation arcs.
//!
//! EDGAR is the filing system of the SEC. The `sec` crate fetches the documents and the transform
//! splits them, so this module reads no file and has no network dependency.
//!
//! ## Modules
//!
//! - `as_is`: The rules that both filing parsers apply to the as-is facts of one filing.
//! - [`calculations`]: The calculation arcs of the calculation file `cal.xml` of one filing.
//! - [`company_facts`]: The Company Facts API.
//! - [`notes`]: The rows of one filing of the Notes data set.
//! - [`instance`]: One XBRL instance document.
//! - [`labels`]: The labels of the members and of the totals and lines of the filed sums, from the label file `lab.xml` or the schema of one filing.
//! - `linkbase`: The `XLink` attributes of a linkbase, and the parts of a locator `href`.
//! - [`frame`]: The `frame` field of a data point.
//! - [`quarter`]: The calendar quarter of a frame.
//! - [`registrant`]: The facts of the filer in a combined report of two or more registrants.

pub(crate) mod as_is;
pub mod calculations;
pub mod company_facts;
pub mod frame;
pub mod instance;
pub mod labels;
mod linkbase;
pub mod notes;
pub mod quarter;
pub mod registrant;
