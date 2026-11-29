//! # Traits
//!
//! Provides [`ArrowRow`], the contract of a row type of one dataset, [`PartOrder`], the order
//! of its rows in a part, and [`SeriesRow`], the row of a series dataset that the compare takes.

pub mod arrow_row;
pub mod part_order;
pub mod series_row;

pub use arrow_row::ArrowRow;
pub use part_order::PartOrder;
pub use series_row::{SeriesChange, SeriesRow};
