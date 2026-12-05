//! # Implementations
//!
//! Provides the concrete state machine that processes SEC filings, built on the abstractions in
//! [`crate::traits`].
//!
//! Where [`crate::traits`] defines *what* a state, context, and transition are, this module
//! supplies the *real* ETL pipeline: the individual states and the transitions that wire them
//! together. The two concerns are split into separate child modules so a state's logic stays
//! independent of how it connects to its neighbours.
//!
//! ## Modules
//!
//! - [`company_tickers_copy`]: [`copy_company_tickers`](company_tickers_copy::copy_company_tickers), which copies the SEC file `company_tickers.json` to the raw store.
//! - [`extraction`]: The [`Extraction`](extraction::Extraction) entry point, which builds the extract super-states by ingestion mode and source.
//! - [`filing_machine`]: [`run_filing`](filing_machine::run_filing), which runs the states of the filing machine on one filing.
//! - [`series_machine`]: [`run_series_task`](series_machine::run_series_task), which runs the states of the series step on one task.
//! - [`states`]: The Extract, Transform, and Load states, each with its own input, output, and context.
//! - [`transitions`]: The `TryFrom`/`From` conversions that assemble a successor state from a source state's data.
//!
//! ## See Also
//!
//! - [`crate::traits`]: The state-machine traits these types implement.
//! - [`crate::shared`]: The shared domain types (e.g. [`Cik`](crate::shared::cik::Cik)) the states operate on.

pub mod company_tickers_copy;
pub mod extraction;
pub mod filing_machine;
pub mod series_machine;
pub mod states;
pub mod transitions;
