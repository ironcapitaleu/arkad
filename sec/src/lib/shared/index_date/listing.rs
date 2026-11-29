//! # Daily-Index Listing
//!
//! Provides [`listed_index_dates`], the parser for the dates in the listing of a daily-index
//! quarter folder, `daily-index/YYYY/QTRn/index.json`, and [`index_date_of_file_name`], the
//! parser for the date of one file name.
//!
//! The listing has the shape `{"directory":{"item":[{"name":"form.20261027.idx",…},…]}}`. The
//! parser reads the date of each name of the form `form.YYYYMMDD.idx`. It ignores every other
//! name, for example `company.20261027.idx`. It also ignores the two-digit-year name
//! `form.981027.idx`, which the SEC listings of 1998 show beside `form.19981027.idx`.

use jiff::civil::Date;
use serde_json::Value;

/// Returns the dates of the daily indexes of the form `form.YYYYMMDD.idx` in a listing.
///
/// A listing without the path `directory.item` gives no dates.
///
/// # Examples
///
/// ```
/// use jiff::civil::date;
/// use sec::shared::index_date::listing::listed_index_dates;
///
/// let listing = serde_json::json!({ "directory": { "item": [
///     { "name": "company.20261027.idx" },
///     { "name": "form.20261027.idx" },
/// ] } });
///
/// let expected_result = vec![date(2026, 10, 27)];
///
/// let result = listed_index_dates(&listing);
///
/// assert_eq!(result, expected_result);
/// ```
#[must_use]
pub fn listed_index_dates(listing: &Value) -> Vec<Date> {
    listing["directory"]["item"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["name"].as_str())
        .filter_map(index_date_of_file_name)
        .collect()
}

/// Returns the date of a daily index file name of the form `form.YYYYMMDD.idx`, or `None` for any
/// other name.
///
/// # Examples
///
/// ```
/// use jiff::civil::date;
/// use sec::shared::index_date::listing::index_date_of_file_name;
///
/// let name = "form.20261027.idx";
///
/// let expected_result = Some(date(2026, 10, 27));
///
/// let result = index_date_of_file_name(name);
///
/// assert_eq!(result, expected_result);
/// ```
#[must_use]
pub fn index_date_of_file_name(name: &str) -> Option<Date> {
    let date = name.strip_prefix("form.")?.strip_suffix(".idx")?;
    if date.len() != 8 || !date.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Date::strptime("%Y%m%d", date).ok()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    fn listing(names: &[&str]) -> Value {
        let items: Vec<Value> = names.iter().map(|name| json!({ "name": name })).collect();
        json!({ "directory": { "item": items } })
    }

    #[test]
    fn should_return_the_dates_in_listing_order_when_the_listing_has_form_indexes() {
        let listing = listing(&["form.20261027.idx", "form.20261028.idx"]);

        let expected_result = vec![date(2026, 10, 27), date(2026, 10, 28)];

        let result = listed_index_dates(&listing);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_dates_when_the_listing_has_only_other_index_types() {
        let listing = listing(&[
            "company.20261027.idx",
            "master.20261027.idx",
            "crawler.20261027.idx",
            "sitemap.20261027.xml",
        ]);

        let expected_result: Vec<Date> = Vec::new();

        let result = listed_index_dates(&listing);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_the_name_when_its_year_has_two_digits() {
        let listing = listing(&["form.981027.idx", "form.19981027.idx"]);

        let expected_result = vec![date(1998, 10, 27)];

        let result = listed_index_dates(&listing);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_the_name_when_its_date_has_seven_digits() {
        let listing = listing(&["form.2026102.idx"]);

        let expected_result: Vec<Date> = Vec::new();

        let result = listed_index_dates(&listing);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_the_name_when_its_date_has_a_space() {
        let listing = listing(&["form.202610 2.idx"]);

        let expected_result: Vec<Date> = Vec::new();

        let result = listed_index_dates(&listing);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_the_name_when_its_date_does_not_exist() {
        let listing = listing(&["form.20260230.idx"]);

        let expected_result: Vec<Date> = Vec::new();

        let result = listed_index_dates(&listing);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_dates_when_the_listing_has_no_item_array() {
        let listing = json!({ "directory": {} });

        let expected_result: Vec<Date> = Vec::new();

        let result = listed_index_dates(&listing);

        assert_eq!(result, expected_result);
    }
}
