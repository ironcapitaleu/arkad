use crate::tests::fixtures::sample_http_client::sample_sec_client::routing::RoutingSecClient;

/// The daily index of 2026-10-27, cut to its 11 header lines and 19 of its 5,071 rows.
///
/// Downloaded from the SEC on 2026-10-30. The rows keep their order and their bytes. Row 10 is
/// the second filer of a filing with two filers. The last row has a date filed of 2026-09-29.
pub const SAMPLE_DAILY_INDEX: &str = include_str!("form.20261027.idx");

/// The daily index of 2026-09-30, the last day of a quarter, cut to its 11 header lines and 5 of
/// its 3,594 rows.
///
/// Downloaded from the SEC on 2026-11-13. The rows keep their order and their bytes. Four rows
/// hold a selected form.
pub const SAMPLE_DAILY_INDEX_2026_09_30: &str = include_str!("form.20260930.idx");

/// The daily index of 2026-10-01, the first day of a quarter, cut to its 11 header lines and 4 of
/// its 5,527 rows.
///
/// Downloaded from the SEC on 2026-11-13. The rows keep their order and their bytes. Three rows
/// hold a selected form.
pub const SAMPLE_DAILY_INDEX_2026_10_01: &str = include_str!("form.20261001.idx");

/// The rows of [`SAMPLE_DAILY_INDEX`] in the shape of the JSON daily index
/// `index.YYYYMMDD.json`: one entry per row, in row order.
///
/// Built from the text fixture, so both fixtures select the same filings. The `url` field follows
/// the SEC pattern of `index.20261207.json`.
pub const SAMPLE_DAILY_INDEX_JSON: &str = include_str!("index.20261027.json");

/// The rows of [`SAMPLE_DAILY_INDEX_2026_09_30`] in the shape of the JSON daily index, built as
/// [`SAMPLE_DAILY_INDEX_JSON`] is.
pub const SAMPLE_DAILY_INDEX_JSON_2026_09_30: &str = include_str!("index.20260930.json");

/// The rows of [`SAMPLE_DAILY_INDEX_2026_10_01`] in the shape of the JSON daily index, built as
/// [`SAMPLE_DAILY_INDEX_JSON`] is.
pub const SAMPLE_DAILY_INDEX_JSON_2026_10_01: &str = include_str!("index.20261001.json");

/// The URL of the daily index of 2026-09-30.
const DAILY_INDEX_URL_OF_2026_09_30: &str =
    "https://www.sec.gov/Archives/edgar/daily-index/2026/QTR3/index.20260930.json";
/// The URL of the daily index of 2026-10-01.
const DAILY_INDEX_URL_OF_2026_10_01: &str =
    "https://www.sec.gov/Archives/edgar/daily-index/2026/QTR4/index.20261001.json";
/// The URL of the listing of the daily indexes of 2026 Q3.
const DAILY_INDEX_LISTING_URL_OF_2026_Q3: &str =
    "https://www.sec.gov/Archives/edgar/daily-index/2026/QTR3/index.json";
/// The URL of the listing of the daily indexes of 2026 Q4.
const DAILY_INDEX_LISTING_URL_OF_2026_Q4: &str =
    "https://www.sec.gov/Archives/edgar/daily-index/2026/QTR4/index.json";

/// Returns `sec_client` with routes for the daily indexes of 2026 Q3 and Q4.
///
/// The client serves [`SAMPLE_DAILY_INDEX_JSON_2026_09_30`] and
/// [`SAMPLE_DAILY_INDEX_JSON_2026_10_01`]. The listing of Q3 names 2026-09-30, and the listing of
/// Q4 names 2026-12-31. So every other date of the two quarters before those dates counts as a
/// day without filings.
#[must_use]
pub fn with_daily_indexes_of_2026_q3_and_q4(sec_client: RoutingSecClient) -> RoutingSecClient {
    sec_client
        .route(
            DAILY_INDEX_URL_OF_2026_09_30,
            200,
            "application/octet-stream",
            SAMPLE_DAILY_INDEX_JSON_2026_09_30.as_bytes(),
        )
        .route(
            DAILY_INDEX_URL_OF_2026_10_01,
            200,
            "application/octet-stream",
            SAMPLE_DAILY_INDEX_JSON_2026_10_01.as_bytes(),
        )
        .route(
            DAILY_INDEX_LISTING_URL_OF_2026_Q3,
            200,
            "application/json",
            br#"{"directory":{"item":[{"name":"index.20260930.json"}]}}"#,
        )
        .route(
            DAILY_INDEX_LISTING_URL_OF_2026_Q4,
            200,
            "application/json",
            br#"{"directory":{"item":[{"name":"index.20261231.json"}]}}"#,
        )
}
