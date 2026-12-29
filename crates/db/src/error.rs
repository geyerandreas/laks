use laks_auth::error::AuthError;
use sea_orm::{DbErr, SqlErr};

pub type Result<T, E = DatabaseError> = std::result::Result<T, E>;

#[derive(thiserror::Error, Debug)]
pub enum DatabaseError {
    #[error("record not found")]
    NotFound,
    #[error("unique constraint violation: {0}")]
    UniqueViolation(String),
    #[error("foreign key constraint violation: {0}")]
    ForeignKeyViolation(String),
    #[error("Database error: {0}")]
    Backend(String),
    #[error("password hashing failed: {0}")]
    PasswordHash(#[from] AuthError),
}

impl From<DbErr> for DatabaseError {
    fn from(error: DbErr) -> Self {
        match error.sql_err() {
            Some(SqlErr::UniqueConstraintViolation(message)) => Self::UniqueViolation(message),
            Some(SqlErr::ForeignKeyConstraintViolation(message)) => {
                Self::ForeignKeyViolation(message)
            }
            // `SqlErr` is non-exhaustive.
            _ => Self::Backend(error.to_string()),
        }
    }
}

#[derive(thiserror::Error, Debug)]
pub enum ProjectDatabaseError {
    #[error("Invalid project name: {0}")]
    InvalidProjectName(#[from] laks_common::normalized_name::NormalizedNameError),
    #[error("Project {0} not found")]
    ProjectNotFound(String),
    #[error("No package files found")]
    NoPackageFilesFound,
    #[error("No packages found")]
    NoPackagesFound,
    #[error("Database error: {0}")]
    DatabaseError(#[from] DatabaseError),
}

impl From<DbErr> for ProjectDatabaseError {
    fn from(error: DbErr) -> Self {
        Self::DatabaseError(error.into())
    }
}
