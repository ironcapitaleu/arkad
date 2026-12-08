//! # Postgres Row
//!
//! Provides [`PgRow`], one row of the result of a statement.

use tokio_postgres::Row;
use tokio_postgres::types::FromSql;

use super::FailedPostgresOperation;

/// One row of the result of a statement.
#[derive(Debug)]
pub struct PgRow(Row);

impl PgRow {
    /// Returns the value of the column named `column`, as a `T`.
    ///
    /// # Errors
    ///
    /// Returns a [`FailedPostgresOperation`] if the row has no column of the name, or if its value does not fit
    /// `T`.
    pub fn get<'row, T: FromSql<'row>>(
        &'row self,
        column: &str,
    ) -> Result<T, FailedPostgresOperation> {
        self.0
            .try_get(column)
            .map_err(|error| FailedPostgresOperation::from_driver(&error))
    }
}

impl From<Row> for PgRow {
    /// Wraps a row of `tokio-postgres`.
    fn from(row: Row) -> Self {
        Self(row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_pg_row() {
        implements_auto_traits::<PgRow>();
    }
}
