//! # Series Row
//!
//! Provides [`SeriesRow`], the trait of a row of a series dataset that
//! [`compare_series()`](crate::datasets::compare_series()) compares, and the [`SeriesChange`] it
//! sets.

use jiff::Timestamp;

use crate::datasets::RunColumns;
use crate::shared::row_digest::{ByteForm, DigestRow};

/// A row of a series dataset. It has a row key, a compared part, and a change against the current
/// row of the key.
///
/// A subtrait of [`DigestRow`], because the compare keys each row by the row key of its dataset,
/// which [`DigestRow::write_row_key`] appends. Each row type of a series dataset implements it.
///
/// # Examples
///
/// ```rust
/// use jiff::Timestamp;
/// use sec::datasets::{RunColumns, SeriesChange, SeriesRow};
/// use sec::shared::row_digest::{ByteForm, DigestRow};
///
/// struct Fact {
///     concept: &'static str,
///     value: i64,
///     computed_at: Timestamp,
///     removed: bool,
/// }
///
/// impl DigestRow for Fact {
///     fn write_group_id(&self, _byte_form: &mut ByteForm) {}
///     fn write_row_key(&self, byte_form: &mut ByteForm) {
///         byte_form.utf8(self.concept);
///     }
///     fn write_row(&self, byte_form: &mut ByteForm) {
///         byte_form.utf8(self.concept).integer(self.value);
///     }
/// }
///
/// impl SeriesRow for Fact {
///     fn write_compared(&self, byte_form: &mut ByteForm) {
///         self.write_row(byte_form);
///     }
///     fn computed_at(&self) -> Option<Timestamp> {
///         Some(self.computed_at)
///     }
///     fn is_closed(&self) -> bool {
///         self.removed
///     }
///     fn with_change(self, change: SeriesChange, computed_at: Timestamp, _run: RunColumns) -> Self {
///         Self { computed_at, removed: change == SeriesChange::Closed, ..self }
///     }
/// }
///
/// let fact = Fact { concept: "Revenue", value: 7, computed_at: Timestamp::UNIX_EPOCH, removed: false };
///
/// let expected_result = true;
///
/// let result = fact.with_change(SeriesChange::Closed, Timestamp::UNIX_EPOCH, sample_run()).is_closed();
///
/// assert_eq!(result, expected_result);
/// # fn sample_run() -> RunColumns {
/// #     RunColumns { transform_version: 1, execution_id: uuid::Uuid::nil(), loaded_at: Timestamp::UNIX_EPOCH }
/// # }
/// ```
pub trait SeriesRow: DigestRow {
    /// Appends the columns that decide whether the row differs from the current row of its key.
    fn write_compared(&self, byte_form: &mut ByteForm);

    /// Returns the start time of the series run that computed the row, or `None` for a row of no
    /// series run.
    fn computed_at(&self) -> Option<Timestamp>;

    /// Returns whether the row ends the current value of its key: a removed fact or a resolved
    /// finding.
    fn is_closed(&self) -> bool;

    /// Returns the row with the change, the start time of the series run, and the run columns.
    #[must_use]
    fn with_change(self, change: SeriesChange, computed_at: Timestamp, run: RunColumns) -> Self;
}

/// The change of a series row against the current row of its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SeriesChange {
    /// The key has no current row.
    New,
    /// The compared part of the row differs from the current row.
    Changed,
    /// The run gives no row for a key that has a current row: `removed` for a fact, `resolved` for
    /// a finding.
    Closed,
}
