//! # EDGAR
//!
//! Maps the rows of the SEC Notes data set, XBRL instance documents, and the JSON body of the Company
//! Facts API into as-is facts and filings, and the label file of a filing into member labels.
//!
//! EDGAR is the filing system of the SEC. The `sec` crate fetches the documents and the transform
//! splits them, so this module reads no file and has no network dependency.
//!
//! ## Modules
//!
//! - `as_is`: The rules that both filing parsers apply to the as-is facts of one filing.
//! - [`company_facts`]: The Company Facts API.
//! - [`notes`]: The rows of one filing of the Notes data set.
//! - [`instance`]: One XBRL instance document.
//! - [`labels`]: The member labels of the label file `lab.xml` of one filing.
//! - [`frame`]: The `frame` field of a data point.
//! - [`quarter`]: The calendar quarter of a frame.

pub(crate) mod as_is;
pub mod company_facts;
pub mod frame;
pub mod instance;
pub mod labels;
pub mod notes;
pub mod quarter;
