//! # Values of a Company File
//!
//! Provides the readers of the arrays of a company file that the plausibility checks share.

use serde_json::Value;

/// Returns the entries of an array, or nothing for another value.
pub(super) fn items(array: &Value) -> impl Iterator<Item = &Value> {
    array.as_array().into_iter().flatten()
}

/// Returns each date with its number, or with `None` where the file has no number. If the file
/// has no array of numbers, each date has `None`.
pub(super) fn numbers_by_date<'a>(
    dates: &'a Value,
    numbers: &'a Value,
) -> impl Iterator<Item = (&'a str, Option<f64>)> {
    items(dates)
        .enumerate()
        .filter_map(|(index, date)| Some((date.as_str()?, numbers[index].as_f64())))
}
