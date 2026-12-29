//! Constraint violations must surface as the same errors on every backend.
mod support;

use chrono::Utc;
use laks_common::{Version, email_address::EmailAddress, user_name::UserName};
use laks_db::{
    RegistryStore, UserStore,
    error::{DatabaseError, ProjectDatabaseError},
    registry::NewRelease,
    users::UserCreate,
};
use sea_orm::SqlErr;
use support::TestDb;
use uuid::Uuid;

async fn assert_duplicate_user_email_is_a_unique_violation(
    db: &TestDb,
) -> Result<(), Box<dyn std::error::Error>> {
    let email = EmailAddress::new_unchecked("duplicate@example.com");
    let user = UserCreate {
        name: UserName::new("First User")?,
        email,
        password: "first-password".to_owned(),
        is_admin: false,
    };
    db.database.create_user(&user).await?;

    let error = db
        .database
        .create_user(&user)
        .await
        .expect_err("inserting a second user with the same email must fail");
    assert!(
        matches!(error, DatabaseError::UniqueViolation(_)),
        "got {error:?}"
    );
    Ok(())
}

async fn assert_duplicate_provider_account_is_a_unique_violation(
    db: &TestDb,
) -> Result<(), Box<dyn std::error::Error>> {
    let user = db
        .database
        .create_user(&UserCreate {
            name: UserName::new("OAuth User")?,
            email: EmailAddress::new_unchecked("oauth-constraint@example.com"),
            password: "password".to_owned(),
            is_admin: false,
        })
        .await?;

    const INSERT: &str =
        "INSERT INTO accounts (id, user_id, account_id, provider_id, created_at, updated_at)
         VALUES ($1, $2, 'same-remote-id', 'github', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)";
    db.execute(INSERT, vec![Uuid::now_v7().into(), user.id.into()])
        .await?;
    let error = db
        .execute(INSERT, vec![Uuid::now_v7().into(), user.id.into()])
        .await
        .expect_err(
            "a second account with the same (provider_id, account_id) pair must be rejected",
        );
    assert!(
        matches!(error.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))),
        "got {error:?}"
    );
    Ok(())
}

async fn assert_release_with_unknown_package_id_is_a_foreign_key_violation(
    db: &TestDb,
) -> Result<(), Box<dyn std::error::Error>> {
    let error = db
        .database
        .add_release(NewRelease::new(999_999, &Version::new("1.0.0")?))
        .await
        .expect_err("a release referencing a nonexistent package must be rejected");
    assert!(
        matches!(
            error,
            ProjectDatabaseError::DatabaseError(DatabaseError::ForeignKeyViolation(_))
        ),
        "got {error:?}"
    );
    Ok(())
}

async fn assert_email_outbox_rejects_an_unknown_status_as_a_check_violation(
    db: &TestDb,
) -> Result<(), Box<dyn std::error::Error>> {
    let error = db
        .execute(
            "INSERT INTO email_outbox
             (id, payload, idempotency_key, status, attempt_count, next_attempt_at, created_at)
             VALUES ($1, '{}', 'contract-test-key', 'not-a-real-status', 0, $2, $3)",
            vec![Uuid::now_v7().into(), Utc::now().into(), Utc::now().into()],
        )
        .await
        .expect_err("an email_outbox row with an invalid status must violate the CHECK constraint")
        .to_string();
    assert!(
        error.contains("CHECK constraint failed") || error.contains("violates check constraint"),
        "got {error}"
    );
    Ok(())
}

async fn sqlite() -> Result<(tempfile::TempDir, TestDb), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let db = support::sqlite(&temp_dir.path().join("constraints.sqlite")).await?;
    Ok((temp_dir, db))
}

#[tokio::test]
async fn duplicate_user_email_is_a_unique_violation() -> Result<(), Box<dyn std::error::Error>> {
    let (_temp_dir, db) = sqlite().await?;
    assert_duplicate_user_email_is_a_unique_violation(&db).await
}

#[tokio::test]
async fn duplicate_provider_account_is_a_unique_violation() -> Result<(), Box<dyn std::error::Error>>
{
    let (_temp_dir, db) = sqlite().await?;
    assert_duplicate_provider_account_is_a_unique_violation(&db).await
}

#[tokio::test]
async fn release_with_unknown_package_id_is_a_foreign_key_violation()
-> Result<(), Box<dyn std::error::Error>> {
    let (_temp_dir, db) = sqlite().await?;
    assert_release_with_unknown_package_id_is_a_foreign_key_violation(&db).await
}

#[tokio::test]
async fn email_outbox_rejects_an_unknown_status_as_a_check_violation()
-> Result<(), Box<dyn std::error::Error>> {
    let (_temp_dir, db) = sqlite().await?;
    assert_email_outbox_rejects_an_unknown_status_as_a_check_violation(&db).await
}

#[tokio::test]
async fn postgres_constraint_mapping_contract() -> Result<(), Box<dyn std::error::Error>> {
    let Some(db) = support::postgres().await? else {
        return Ok(());
    };
    assert_duplicate_user_email_is_a_unique_violation(&db).await?;
    assert_duplicate_provider_account_is_a_unique_violation(&db).await?;
    assert_release_with_unknown_package_id_is_a_foreign_key_violation(&db).await?;
    assert_email_outbox_rejects_an_unknown_status_as_a_check_violation(&db).await
}
