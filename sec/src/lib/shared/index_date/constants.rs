//! # Index Date Constants
//!
//! The first date that an [`IndexDate`](super::IndexDate) accepts.

use jiff::civil::{Date, date};

/// The first date with a daily index named with a four-digit year, the first date that an
/// [`IndexDate`](super::IndexDate) accepts.
///
/// The daily index starts on 1994-07-01. Until 1998-05-17, the SEC named the files with a
/// two-digit year, as in `form.YYMMDD.idx`. From 1998-05-18 to 1998-12-31, both names exist. From
/// 1999 on, only the `YYYYMMDD` name exists. The SEC quarter listings showed this on 2026-10-30.
pub const FIRST_INDEX_DATE: Date = date(1998, 5, 18);
