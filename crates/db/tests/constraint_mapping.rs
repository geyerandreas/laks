//! Backend-agnostic constraint-violation mapping tests.
//!
//! sqlx normalizes constraint violations across database backends into
//! [`sqlx::error::ErrorKind`]. These tests assert on that normalized kind
//! (not on backend-specific SQLSTATE/error-code strings), so the exact same
//! assertions run against both backends: individually for SQLite (so a
//! single failing assertion names its backend clearly), and all together
//! against PostgreSQL via [`postgres_constraint_mapping_contract`] (opt-in,
//! see `support::postgres_pool`).
mod support;

use chrono::Utc;
use laks_common::user_name::UserName;
use laks_common::{Version, email_address::EmailAddress};
use laks_db::users::{self, UserCreate};
use laks_settings::database::DbPool;
use sqlx::error::ErrorKind;
use uuid::Uuid;

fn error_kind(error: &sqlx::Error) -> Option<ErrorKind> {
    error
        .as_database_error()
        .map(sqlx::error::DatabaseError::kind)
}

async fn assert_duplicate_user_email_is_a_unique_violation(
    pool: &DbPool,
) -> Result<(), Box<dyn std::error::Error>> {
    let email = EmailAddress::new_unchecked("duplicate@example.com");
    users::create(
        pool,
        &UserCreate {
            name: UserName::new("First User")?,
            email: email.clone(),
            password: "first-password".to_owned(),
            is_admin: false,
        },
    )
    .await?;

    let second = users::create(
        pool,
        &UserCreate {
            name: UserName::new("Second User")?,
            email,
            password: "second-password".to_owned(),
            is_admin: false,
        },
    )
    .await;

    let error = second.expect_err("inserting a second user with the same email must fail");
    let laks_db::error::DatabaseError::DatabaseError(error) = error else {
        panic!("expected a DatabaseError variant wrapping the underlying sqlx::Error");
    };
    assert_eq!(
        error_kind(&error),
        Some(ErrorKind::UniqueViolation),
        "got {error:?}"
    );
    Ok(())
}

#[tokio::test]
async fn duplicate_user_email_is_a_unique_violation() -> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let pool = support::sqlite_pool(&temp_dir.path().join("unique-email.sqlite")).await?;
    assert_duplicate_user_email_is_a_unique_violation(&pool).await
}

async fn insert_duplicate_provider_account(
    pool: &DbPool,
    user_id: Uuid,
) -> Result<sqlx::Error, Box<dyn std::error::Error>> {
    const INSERT: &str =
        "INSERT INTO accounts (id, user_id, account_id, provider_id, created_at, updated_at)
         VALUES ($1, $2, 'same-remote-id', 'github', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)";
    let second: Result<(), sqlx::Error> = match pool {
        DbPool::Sqlite(raw) => {
            sqlx::query(INSERT)
                .bind(Uuid::now_v7())
                .bind(user_id)
                .execute(raw)
                .await?;
            sqlx::query(INSERT)
                .bind(Uuid::now_v7())
                .bind(user_id)
                .execute(raw)
                .await
                .map(|_| ())
        }
        DbPool::Postgres(raw) => {
            sqlx::query(INSERT)
                .bind(Uuid::now_v7())
                .bind(user_id)
                .execute(raw)
                .await?;
            sqlx::query(INSERT)
                .bind(Uuid::now_v7())
                .bind(user_id)
                .execute(raw)
                .await
                .map(|_| ())
        }
    };
    Ok(second.expect_err(
        "a second account with the same (provider_id, account_id) pair must be rejected",
    ))
}

async fn assert_duplicate_provider_account_is_a_unique_violation(
    pool: &DbPool,
) -> Result<(), Box<dyn std::error::Error>> {
    let user = users::create(
        pool,
        &UserCreate {
            name: UserName::new("OAuth User")?,
            email: EmailAddress::new_unchecked("oauth-constraint@example.com"),
            password: "password".to_owned(),
            is_admin: false,
        },
    )
    .await?;

    let error = insert_duplicate_provider_account(pool, user.id).await?;
    assert_eq!(
        error_kind(&error),
        Some(ErrorKind::UniqueViolation),
        "got {error:?}"
    );
    Ok(())
}

#[tokio::test]
async fn duplicate_provider_account_is_a_unique_violation() -> Result<(), Box<dyn std::error::Error>>
{
    let temp_dir = tempfile::TempDir::new()?;
    let pool = support::sqlite_pool(&temp_dir.path().join("unique-account.sqlite")).await?;
    assert_duplicate_provider_account_is_a_unique_violation(&pool).await
}

async fn assert_release_with_unknown_package_id_is_a_foreign_key_violation(
    pool: &DbPool,
) -> Result<(), Box<dyn std::error::Error>> {
    let result = laks_db::registry::add_release(
        pool,
        999_999,
        &Version::new_unchecked("1.0.0"),
        None,
        None,
        None,
        None,
        None,
        None,
        None,
    )
    .await;

    let laks_db::error::ProjectDatabaseError::DatabaseError(error) =
        result.expect_err("a release referencing a nonexistent package must be rejected")
    else {
        panic!("expected a DatabaseError variant wrapping the underlying sqlx::Error");
    };
    assert_eq!(
        error_kind(&error),
        Some(ErrorKind::ForeignKeyViolation),
        "got {error:?}"
    );
    Ok(())
}

#[tokio::test]
async fn release_with_unknown_package_id_is_a_foreign_key_violation()
-> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let pool = support::sqlite_pool(&temp_dir.path().join("fk-violation.sqlite")).await?;
    assert_release_with_unknown_package_id_is_a_foreign_key_violation(&pool).await
}

async fn insert_invalid_email_outbox_status(pool: &DbPool) -> Result<sqlx::Error, sqlx::Error> {
    const INSERT: &str = "INSERT INTO email_outbox
         (id, payload, idempotency_key, status, attempt_count, next_attempt_at, created_at)
         VALUES ($1, '{}', 'contract-test-key', 'not-a-real-status', 0, $2, $2)";
    let result: Result<(), sqlx::Error> = match pool {
        DbPool::Sqlite(raw) => sqlx::query(INSERT)
            .bind(Uuid::now_v7())
            .bind(Utc::now())
            .execute(raw)
            .await
            .map(|_| ()),
        DbPool::Postgres(raw) => sqlx::query(INSERT)
            .bind(Uuid::now_v7())
            .bind(Utc::now())
            .execute(raw)
            .await
            .map(|_| ()),
    };
    Ok(result
        .expect_err("an email_outbox row with an invalid status must violate the CHECK constraint"))
}

async fn assert_email_outbox_rejects_an_unknown_status_as_a_check_violation(
    pool: &DbPool,
) -> Result<(), Box<dyn std::error::Error>> {
    let error = insert_invalid_email_outbox_status(pool).await?;
    assert_eq!(
        error_kind(&error),
        Some(ErrorKind::CheckViolation),
        "got {error:?}"
    );
    Ok(())
}

#[tokio::test]
async fn email_outbox_rejects_an_unknown_status_as_a_check_violation()
-> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let pool = support::sqlite_pool(&temp_dir.path().join("check-violation.sqlite")).await?;
    assert_email_outbox_rejects_an_unknown_status_as_a_check_violation(&pool).await
}

/// Runs every constraint-mapping assertion above against a PostgreSQL
/// `DbPool`, proving the normalized `ErrorKind` mapping sqlx provides is
/// identical across backends. Opt-in: no-ops with setup guidance when
/// `TEST_DATABASE_URL` is unset, exactly like the other PostgreSQL tests in
/// this crate.
#[tokio::test]
async fn postgres_constraint_mapping_contract() -> Result<(), Box<dyn std::error::Error>> {
    let Some(pool) = support::postgres_pool().await? else {
        return Ok(());
    };
    assert_duplicate_user_email_is_a_unique_violation(&pool).await?;
    assert_duplicate_provider_account_is_a_unique_violation(&pool).await?;
    assert_release_with_unknown_package_id_is_a_foreign_key_violation(&pool).await?;
    assert_email_outbox_rejects_an_unknown_status_as_a_check_violation(&pool).await?;
    Ok(())
}
