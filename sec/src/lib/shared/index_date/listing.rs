//! # Daily-Index Listing
//!
//! Provides [`listed_index_dates`], the parser for the dates in the listing of a daily-index
//! quarter folder, `daily-index/YYYY/QTRn/index.json`, [`index_date_of_file_name`], the
//! parser for the date of one file name, and [`other_daily_files_of_date`], which names the other
//! daily files of one date in a listing.
//!
//! The listing has the shape `{"directory":{"item":[{"name":"index.20261207.json",…},…]}}`. The
//! parser reads the date of each name of the form `index.YYYYMMDD.json`, the daily index that the
//! extract job downloads. It ignores every other name, for example `company.20261207.idx` and
//! `form.20261204.idx`.

use jiff::civil::Date;
use serde_json::Value;

/// Returns the dates of the daily indexes of the form `index.YYYYMMDD.json` in a listing.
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
///     { "name": "company.20261207.idx" },
///     { "name": "index.20261207.json" },
/// ] } });
///
/// let expected_result = vec![date(2026, 12, 7)];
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

/// Returns the names in a listing of the form `<kind>.YYYYMMDD.<extension>` for `date`, other
/// than `index.YYYYMMDD.json`, in listing order.
///
/// Such a name is a daily file of the date in another format, for example `company.20261207.idx`.
/// A listing without the path `directory.item` gives no names.
///
/// # Examples
///
/// ```
/// use jiff::civil::date;
/// use sec::shared::index_date::listing::other_daily_files_of_date;
///
/// let listing = serde_json::json!({ "directory": { "item": [
///     { "name": "company.20261207.idx" },
///     { "name": "index.20261207.json" },
///     { "name": "company.20261208.idx" },
/// ] } });
///
/// let expected_result = vec!["company.20261207.idx".to_string()];
///
/// let result = other_daily_files_of_date(&listing, date(2026, 12, 7));
///
/// assert_eq!(result, expected_result);
/// ```
#[must_use]
pub fn other_daily_files_of_date(listing: &Value, date: Date) -> Vec<String> {
    let digits = date.strftime("%Y%m%d").to_string();
    listing["directory"]["item"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["name"].as_str())
        .filter(|name| {
            let mut parts = name.split('.');
            matches!(
                (parts.next(), parts.next(), parts.next(), parts.next()),
                (Some(kind), Some(day), Some(extension), None)
                    if day == digits && !(kind == "index" && extension == "json")
            )
        })
        .map(str::to_owned)
        .collect()
}

/// Returns the date of a daily index file name of the form `index.YYYYMMDD.json`, or `None` for
/// any other name.
///
/// # Examples
///
/// ```
/// use jiff::civil::date;
/// use sec::shared::index_date::listing::index_date_of_file_name;
///
/// let name = "index.20261207.json";
///
/// let expected_result = Some(date(2026, 12, 7));
///
/// let result = index_date_of_file_name(name);
///
/// assert_eq!(result, expected_result);
/// ```
#[must_use]
pub fn index_date_of_file_name(name: &str) -> Option<Date> {
    let date = name.strip_prefix("index.")?.strip_suffix(".json")?;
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
    fn should_return_the_dates_in_listing_order_when_the_listing_has_json_indexes() {
        let listing = listing(&["index.20261207.json", "index.20261208.json"]);

        let expected_result = vec![date(2026, 12, 7), date(2026, 12, 8)];

        let result = listed_index_dates(&listing);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_dates_when_the_listing_has_only_other_index_types() {
        let listing = listing(&[
            "company.20261207.idx",
            "form.20261204.idx",
            "master.20261204.idx",
            "crawler.20261204.idx",
            "sitemap.20261204.xml",
        ]);

        let expected_result: Vec<Date> = Vec::new();

        let result = listed_index_dates(&listing);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_dates_of_the_json_indexes_when_the_listing_holds_both_formats() {
        let listing = listing(&[
            "form.20261204.idx",
            "index.20261204.json",
            "index.20261207.json",
        ]);

        let expected_result = vec![date(2026, 12, 4), date(2026, 12, 7)];

        let result = listed_index_dates(&listing);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_the_name_when_its_date_has_seven_digits() {
        let listing = listing(&["index.2026120.json"]);

        let expected_result: Vec<Date> = Vec::new();

        let result = listed_index_dates(&listing);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_the_name_when_its_date_has_a_space() {
        let listing = listing(&["index.202612 7.json"]);

        let expected_result: Vec<Date> = Vec::new();

        let result = listed_index_dates(&listing);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_the_name_when_its_date_does_not_exist() {
        let listing = listing(&["index.20260230.json"]);

        let expected_result: Vec<Date> = Vec::new();

        let result = listed_index_dates(&listing);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_other_daily_files_of_the_date_when_the_listing_holds_them() {
        let listing = listing(&[
            "company.20261207.idx",
            "index.20261207.json",
            "sitemap.20261207.xml",
            "index.20261207.xml",
            "company.20261208.idx",
            "index.json",
        ]);

        let expected_result = vec![
            "company.20261207.idx".to_string(),
            "sitemap.20261207.xml".to_string(),
            "index.20261207.xml".to_string(),
        ];

        let result = other_daily_files_of_date(&listing, date(2026, 12, 7));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_other_daily_files_when_the_listing_names_only_the_json_index_of_the_date() {
        let listing = listing(&["index.20261207.json", "company.20261208.idx"]);

        let expected_result: Vec<String> = Vec::new();

        let result = other_daily_files_of_date(&listing, date(2026, 12, 7));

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
