//! # Postgres Error
//!
//! Provides [`PgError`], the error of a statement, a pool, or a column read of the Postgres
//! client, and its conversion into a [`ReadError`] or a [`WriteError`].

use std::error::Error as _;
use std::io;

use deadpool_postgres::PoolError;
use thiserror::Error;
use tokio_postgres::error::SqlState;

use crate::{BackendError, ReadError, WriteError};

/// The error of a statement, a pool, or a column read of the Postgres client.
///
/// It holds the kind of the failure, taken from the SQLSTATE where Postgres sends one, and a
/// reason. The reason of a database error reads `SQLSTATE <code>: <message>`. It never holds the
/// `detail` field of the database error, because that field holds the values of the row.
///
/// The `?` operator turns it into the [`ReadError`] or the [`WriteError`] of a port.
#[derive(Debug, Error, Clone, PartialEq, Eq, Hash)]
#[error("[FailedPostgresOperation] Postgres operation failed, Reason: '{reason}'")]
pub struct PgError {
    kind: PgErrorKind,
    reason: String,
}

/// The kinds of failure that map to different storage errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum PgErrorKind {
    /// A unique violation, `23505`.
    UniqueViolation,
    /// A failed check, foreign key, or not-null constraint, or bad data such as a value out of
    /// range.
    IntegrityViolation,
    /// The database cannot be reached, or it has no resources left.
    UnreachableDatabase,
    /// The database refused the login or the privilege.
    UnauthorizedAccess,
    /// Any other failure.
    FailedOperation,
}

impl PgError {
    /// Creates a [`PgError`] from an error of `tokio-postgres`.
    pub(super) fn from_driver(error: &tokio_postgres::Error) -> Self {
        if let Some(database_error) = error.as_db_error() {
            let code = database_error.code();
            return Self {
                kind: kind_of_sqlstate(code),
                reason: format!("SQLSTATE {}: {}", code.code(), database_error.message()),
            };
        }
        let lost_connection = error.is_closed()
            || error
                .source()
                .is_some_and(<dyn std::error::Error>::is::<io::Error>);
        let kind = if lost_connection {
            PgErrorKind::UnreachableDatabase
        } else {
            PgErrorKind::FailedOperation
        };
        Self {
            kind,
            reason: error.to_string(),
        }
    }

    /// Creates a [`PgError`] from an error of the pool.
    pub(super) fn from_pool(error: &PoolError) -> Self {
        match error {
            PoolError::Backend(error) => Self::from_driver(error),
            error => Self {
                kind: PgErrorKind::UnreachableDatabase,
                reason: error.to_string(),
            },
        }
    }
}

/// Returns the kind of the failure that the SQLSTATE `code` names.
fn kind_of_sqlstate(code: &SqlState) -> PgErrorKind {
    let code = code.code();
    let class = code.get(..2).unwrap_or_default();
    match (class, code) {
        (_, "23505") => PgErrorKind::UniqueViolation,
        (_, "23514" | "23503" | "23502") | ("22", _) => PgErrorKind::IntegrityViolation,
        (_, "42501") | ("28", _) => PgErrorKind::UnauthorizedAccess,
        ("08" | "53", _) | (_, "57P01" | "57P02" | "57P03") => PgErrorKind::UnreachableDatabase,
        _ => PgErrorKind::FailedOperation,
    }
}

/// Returns the backend error that a failure of `kind` is, if neither a read nor a write gives it
/// a variant of its own.
fn backend_error(kind: PgErrorKind, reason: String) -> BackendError {
    match kind {
        PgErrorKind::UnreachableDatabase => BackendError::unreachable_storage(reason),
        PgErrorKind::UnauthorizedAccess => BackendError::unauthorized_access(reason),
        PgErrorKind::UniqueViolation
        | PgErrorKind::IntegrityViolation
        | PgErrorKind::FailedOperation => BackendError::failed_operation(reason),
    }
}

impl From<PgError> for ReadError {
    /// Turns the failure of a read into a [`ReadError::Backend`].
    fn from(error: PgError) -> Self {
        Self::Backend(backend_error(error.kind, error.reason))
    }
}

impl From<PgError> for WriteError {
    /// Turns a unique violation into a [`WriteError::ConflictingWrite`], a failed constraint or
    /// bad data into a [`WriteError::FailedIntegrityCheck`], and every other failure into a
    /// [`WriteError::Backend`].
    fn from(error: PgError) -> Self {
        match error.kind {
            PgErrorKind::UniqueViolation => Self::conflicting_write(error.reason),
            PgErrorKind::IntegrityViolation => Self::failed_integrity_check(error.reason),
            kind => Self::Backend(backend_error(kind, error.reason)),
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_pg_error() {
        implements_auto_traits::<PgError>();
    }

    fn pg_error(kind: PgErrorKind) -> PgError {
        PgError {
            kind,
            reason: "SQLSTATE 00000: made-up message".to_owned(),
        }
    }

    #[test]
    fn should_return_a_unique_violation_for_sqlstate_23505() {
        let code = SqlState::UNIQUE_VIOLATION;

        let expected_result = PgErrorKind::UniqueViolation;

        let result = kind_of_sqlstate(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_integrity_violation_for_a_failed_check() {
        let code = SqlState::CHECK_VIOLATION;

        let expected_result = PgErrorKind::IntegrityViolation;

        let result = kind_of_sqlstate(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_integrity_violation_for_a_failed_foreign_key() {
        let code = SqlState::FOREIGN_KEY_VIOLATION;

        let expected_result = PgErrorKind::IntegrityViolation;

        let result = kind_of_sqlstate(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_integrity_violation_for_a_null_in_a_not_null_column() {
        let code = SqlState::NOT_NULL_VIOLATION;

        let expected_result = PgErrorKind::IntegrityViolation;

        let result = kind_of_sqlstate(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_integrity_violation_for_a_value_out_of_range() {
        let code = SqlState::NUMERIC_VALUE_OUT_OF_RANGE;

        let expected_result = PgErrorKind::IntegrityViolation;

        let result = kind_of_sqlstate(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_failed_operation_for_a_serialization_failure() {
        let code = SqlState::T_R_SERIALIZATION_FAILURE;

        let expected_result = PgErrorKind::FailedOperation;

        let result = kind_of_sqlstate(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_failed_operation_for_a_deadlock() {
        let code = SqlState::T_R_DEADLOCK_DETECTED;

        let expected_result = PgErrorKind::FailedOperation;

        let result = kind_of_sqlstate(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_unreachable_database_for_too_many_connections() {
        let code = SqlState::TOO_MANY_CONNECTIONS;

        let expected_result = PgErrorKind::UnreachableDatabase;

        let result = kind_of_sqlstate(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_unreachable_database_for_a_lost_connection() {
        let code = SqlState::CONNECTION_FAILURE;

        let expected_result = PgErrorKind::UnreachableDatabase;

        let result = kind_of_sqlstate(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_unreachable_database_for_a_server_shutdown() {
        let code = SqlState::ADMIN_SHUTDOWN;

        let expected_result = PgErrorKind::UnreachableDatabase;

        let result = kind_of_sqlstate(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_unauthorized_access_for_a_missing_privilege() {
        let code = SqlState::INSUFFICIENT_PRIVILEGE;

        let expected_result = PgErrorKind::UnauthorizedAccess;

        let result = kind_of_sqlstate(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_unauthorized_access_for_a_failed_login() {
        let code = SqlState::INVALID_PASSWORD;

        let expected_result = PgErrorKind::UnauthorizedAccess;

        let result = kind_of_sqlstate(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_failed_operation_for_an_unknown_table() {
        let code = SqlState::UNDEFINED_TABLE;

        let expected_result = PgErrorKind::FailedOperation;

        let result = kind_of_sqlstate(&code);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_conflicting_write_when_a_write_meets_a_unique_violation() {
        let error = pg_error(PgErrorKind::UniqueViolation);

        let expected_result = WriteError::conflicting_write("SQLSTATE 00000: made-up message");

        let result = WriteError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_failed_integrity_check_when_a_write_meets_an_integrity_violation() {
        let error = pg_error(PgErrorKind::IntegrityViolation);

        let expected_result = WriteError::failed_integrity_check("SQLSTATE 00000: made-up message");

        let result = WriteError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_unreachable_storage_when_a_write_meets_an_unreachable_database() {
        let error = pg_error(PgErrorKind::UnreachableDatabase);

        let expected_result = WriteError::Backend(BackendError::unreachable_storage(
            "SQLSTATE 00000: made-up message",
        ));

        let result = WriteError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_unauthorized_access_when_a_write_meets_an_unauthorized_access() {
        let error = pg_error(PgErrorKind::UnauthorizedAccess);

        let expected_result = WriteError::Backend(BackendError::unauthorized_access(
            "SQLSTATE 00000: made-up message",
        ));

        let result = WriteError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_failed_operation_when_a_write_meets_a_failed_operation() {
        let error = pg_error(PgErrorKind::FailedOperation);

        let expected_result = WriteError::Backend(BackendError::failed_operation(
            "SQLSTATE 00000: made-up message",
        ));

        let result = WriteError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_failed_operation_when_a_read_meets_a_unique_violation() {
        let error = pg_error(PgErrorKind::UniqueViolation);

        let expected_result = ReadError::Backend(BackendError::failed_operation(
            "SQLSTATE 00000: made-up message",
        ));

        let result = ReadError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_failed_operation_when_a_read_meets_an_integrity_violation() {
        let error = pg_error(PgErrorKind::IntegrityViolation);

        let expected_result = ReadError::Backend(BackendError::failed_operation(
            "SQLSTATE 00000: made-up message",
        ));

        let result = ReadError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_unreachable_storage_when_a_read_meets_an_unreachable_database() {
        let error = pg_error(PgErrorKind::UnreachableDatabase);

        let expected_result = ReadError::Backend(BackendError::unreachable_storage(
            "SQLSTATE 00000: made-up message",
        ));

        let result = ReadError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_an_unauthorized_access_when_a_read_meets_an_unauthorized_access() {
        let error = pg_error(PgErrorKind::UnauthorizedAccess);

        let expected_result = ReadError::Backend(BackendError::unauthorized_access(
            "SQLSTATE 00000: made-up message",
        ));

        let result = ReadError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_reason_when_displaying_the_error() {
        let error = pg_error(PgErrorKind::FailedOperation);

        let expected_result = "[FailedPostgresOperation] Postgres operation failed, Reason: 'SQLSTATE 00000: made-up message'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}
