//! Golden test of `content_digest`: pins the byte form to `TRANSFORM_VERSION`.
//!
//! The fixture unit holds every column type of the byte form. If a print rule, the sort order, or
//! the frame changes, the digest of the fixture changes. Then the test fails until
//! `TRANSFORM_VERSION` changes and the table holds the new digest for the new version. Keep the
//! rows of the old versions in the table.
//!
//! The unit tests of each row type pin the digest of the fixture rows of its dataset.

use std::str::FromStr;

use bigdecimal::BigDecimal;
use jiff::Timestamp;
use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use pretty_assertions::assert_eq;

use sec::shared::row_digest::{ByteForm, DigestRow, content_digest, group_hashes};
use sec::shared::transform_version::TRANSFORM_VERSION;

/// The expected `content_digest` of the fixture unit, by `transform_version`.
const GOLDEN_DIGESTS: [(u32, &str); 99] = [
    (
        1,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        2,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        3,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        4,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        5,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        6,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        7,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        8,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        9,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        10,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        11,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        12,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        13,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        14,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        15,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        16,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        17,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        18,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        19,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        20,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        21,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        22,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        23,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        24,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        25,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        26,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        27,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        28,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        29,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        30,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        31,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        32,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        33,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        34,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        35,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        36,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        37,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        38,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        39,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        40,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        41,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        42,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        43,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        44,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        45,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        46,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        47,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        48,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        49,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        50,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        51,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        52,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        53,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        54,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        55,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        56,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        57,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        58,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        59,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        60,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        61,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        62,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        63,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        64,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        65,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        66,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        67,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        68,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        69,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        70,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        71,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        72,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        73,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        74,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        75,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        76,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        77,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        78,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        79,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        80,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        81,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        82,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        83,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        84,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        85,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        86,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        87,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        88,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        89,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        90,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        91,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        92,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        93,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        94,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        95,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        96,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        97,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        98,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
    (
        99,
        "512cb2e35253c41117e31412379e1b7013e0933b15d7c0fb5810e11f03d548b2",
    ),
];

/// One dimension of a fixture row: an axis and a member, which can be null.
struct Dimension {
    axis: &'static str,
    member: Option<&'static str>,
}

/// A fixture row with one column of each type of the byte form.
struct FixtureRow {
    filing_id: &'static str,
    concept: &'static str,
    dimensions: Vec<Dimension>,
    period_end: Date,
    quarters: u16,
    value: Option<BigDecimal>,
    is_custom: bool,
    accepted_at: Timestamp,
}

impl DigestRow for FixtureRow {
    fn write_group_id(&self, byte_form: &mut ByteForm) {
        byte_form.utf8(self.filing_id);
    }

    fn write_row_key(&self, byte_form: &mut ByteForm) {
        byte_form.utf8(self.concept);
        write_dimensions(byte_form, &self.dimensions);
    }

    fn write_row(&self, byte_form: &mut ByteForm) {
        byte_form.utf8(self.filing_id).utf8(self.concept);
        write_dimensions(byte_form, &self.dimensions);
        byte_form.date(self.period_end).integer(self.quarters);
        match &self.value {
            Some(value) => byte_form.decimal(value),
            None => byte_form.null(),
        };
        byte_form.bool(self.is_custom).timestamp(self.accepted_at);
    }
}

fn write_dimensions(byte_form: &mut ByteForm, dimensions: &[Dimension]) {
    byte_form.list(dimensions.len());
    for dimension in dimensions {
        byte_form.struct_(2).utf8(dimension.axis);
        match dimension.member {
            Some(member) => byte_form.utf8(member),
            None => byte_form.null(),
        };
    }
}

fn decimal(text: &str) -> BigDecimal {
    BigDecimal::from_str(text)
        .expect("Given a hardcoded decimal string, the parse should always succeed")
}

fn accepted_at(hour: i8, minute: i8) -> Timestamp {
    TimeZone::UTC
        .to_timestamp(date(2024, 2, 2).at(hour, minute, 0, 0))
        .expect(
            "Given a hardcoded UTC time in the range of jiff, the conversion should always succeed",
        )
}

/// The fixture unit: two filings, a null value, a null member, a negative decimal, and a decimal
/// with trailing zeros.
fn fixture_unit() -> Vec<FixtureRow> {
    vec![
        FixtureRow {
            filing_id: "0000789019-24-000010",
            concept: "Revenues",
            dimensions: vec![Dimension {
                axis: "srt:ProductOrServiceAxis",
                member: Some("msft:CloudMember"),
            }],
            period_end: date(2023, 12, 31),
            quarters: 1,
            value: Some(decimal("25880000000.00")),
            is_custom: false,
            accepted_at: accepted_at(21, 30),
        },
        FixtureRow {
            filing_id: "0000320193-24-000006",
            concept: "Assets",
            dimensions: Vec::new(),
            period_end: date(2023, 12, 30),
            quarters: 0,
            value: Some(decimal("353514000000")),
            is_custom: false,
            accepted_at: accepted_at(18, 3),
        },
        FixtureRow {
            filing_id: "0000320193-24-000006",
            concept: "EarningsPerShareDiluted",
            dimensions: Vec::new(),
            period_end: date(2023, 12, 30),
            quarters: 1,
            value: Some(decimal("2.180")),
            is_custom: false,
            accepted_at: accepted_at(18, 3),
        },
        FixtureRow {
            filing_id: "0000320193-24-000006",
            concept: "aapl:OtherIncomeExpenseNet",
            dimensions: vec![Dimension {
                axis: "us-gaap:StatementBusinessSegmentsAxis",
                member: None,
            }],
            period_end: date(2023, 12, 30),
            quarters: 4007,
            value: Some(decimal("-0.25")),
            is_custom: true,
            accepted_at: accepted_at(18, 3),
        },
        FixtureRow {
            filing_id: "0000320193-24-000006",
            concept: "Liabilities",
            dimensions: Vec::new(),
            period_end: date(2023, 12, 30),
            quarters: 0,
            value: None,
            is_custom: false,
            accepted_at: accepted_at(18, 3),
        },
    ]
}

#[test]
fn should_match_the_golden_digest_for_the_current_transform_version() {
    let rows = fixture_unit();

    let expected_result = GOLDEN_DIGESTS
        .iter()
        .find(|(version, _)| *version == TRANSFORM_VERSION)
        .map(|(_, digest)| (*digest).to_string());

    let result = content_digest(group_hashes(&rows))
        .ok()
        .map(|digest| digest.to_string());

    assert_eq!(result, expected_result);
}
