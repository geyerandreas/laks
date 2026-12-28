//! Shared, backend-agnostic repository contract tests.
//!
//! `run_full_contract` exercises the public repository API
//! (`laks_db::users`, `laks_db::tokens`, `laks_db::email_verification`,
//! `laks_db::registry`) end-to-end against whatever `DbPool` it is given. It
//! does not know or care which backend produced the pool.
//!
//! * [`sqlite_repository_contract`] runs it against a SQLite `DbPool`
//!   (always runs; this is the regression-safety half of the suite).
//! * [`postgres_repository_contract`] runs the *exact same* contract against
//!   a PostgreSQL `DbPool`. It is opt-in: it no-ops unless `TEST_DATABASE_URL`
//!   points at a real PostgreSQL instance (see `support::postgres_pool`).
mod support;

use chrono::Utc;
use laks_common::email_address::EmailAddress;
use laks_common::user_name::UserName;
use laks_common::{Version, VersionSpecifier};
use laks_db::email_verification;
use laks_db::tokens::{self, CreateToken};
use laks_db::users::{self, UserCreate, UserUpdate};
use laks_email::outbox::PayloadCipher;
use laks_settings::database::DbPool;

#[tokio::test]
async fn version_types_sqlite_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    let pool = sqlx::SqlitePool::connect("sqlite::memory:").await?;
    let version = Version::new("v1.0RC1")?;
    let specifier = VersionSpecifier::new("== 1.*")?;
    let (decoded_version, decoded_specifier): (Version, VersionSpecifier) =
        sqlx::query_as("SELECT ?, ?")
            .bind(&version)
            .bind(&specifier)
            .fetch_one(&pool)
            .await?;
    assert_eq!(decoded_version.to_string(), "1.0rc1");
    assert_eq!(decoded_specifier, specifier);
    let (version_text, specifier_text): (String, String) = sqlx::query_as("SELECT ?, ?")
        .bind(&version)
        .bind(&specifier)
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        (version_text.as_str(), specifier_text.as_str()),
        ("1.0rc1", "==1.*")
    );
    let (normalized,): (Version,) = sqlx::query_as("SELECT 'v1.0RC1'").fetch_one(&pool).await?;
    assert_eq!(normalized.to_string(), "1.0rc1");
    assert!(
        sqlx::query_as::<_, (Version,)>("SELECT 'invalid'")
            .fetch_one(&pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query_as::<_, (VersionSpecifier,)>("SELECT 'invalid'")
            .fetch_one(&pool)
            .await
            .is_err()
    );

    fn supports_postgres<
        T: sqlx::Type<sqlx::Postgres>
            + for<'q> sqlx::Encode<'q, sqlx::Postgres>
            + for<'r> sqlx::Decode<'r, sqlx::Postgres>,
    >() {
    }
    supports_postgres::<Version>();
    supports_postgres::<VersionSpecifier>();
    Ok(())
}

/// End-to-end contract shared by every backend: user lifecycle, sessions,
/// API tokens, email verification, and the package registry catalog.
///
/// # Errors
/// Returns an error (failing the calling test) if any step of the contract
/// is violated.
async fn run_full_contract(pool: &DbPool) -> Result<(), Box<dyn std::error::Error>> {
    // --- users -------------------------------------------------------
    let email = EmailAddress::new_unchecked("contract-user@example.com");
    let name = UserName::new("Contract User")?;
    let created = users::create(
        pool,
        &UserCreate {
            name: name.clone(),
            email: email.clone(),
            password: "initial-password".to_owned(),
            is_admin: false,
        },
    )
    .await?;
    assert!(!created.email_verified, "new users start unverified");
    assert!(!created.is_admin);

    let fetched = users::get(pool, &created.id).await?;
    assert_eq!(fetched.email.as_ref(), email.as_ref());

    let by_email = users::get_by_email(pool, &email).await?;
    assert_eq!(by_email.map(|user| user.id), Some(created.id));

    let all_users = users::get_all(pool).await?;
    assert!(all_users.iter().any(|user| user.id == created.id));

    // Changing the email resets verification and must not affect other users.
    let new_email = EmailAddress::new_unchecked("contract-user-changed@example.com");
    let updated = users::update(
        pool,
        &created.id,
        &UserUpdate {
            name: None,
            email: Some(new_email.clone()),
            is_admin: None,
        },
    )
    .await?;
    assert_eq!(updated.email.as_ref(), new_email.as_ref());
    assert!(
        !updated.email_verified,
        "changing the address must reset email_verified"
    );

    // --- sessions ------------------------------------------------------
    let session = users::create_session(
        pool,
        &created.id,
        "contract-session-token",
        Utc::now() + chrono::Duration::hours(1),
        Some("127.0.0.1"),
        Some("contract-test-agent"),
    )
    .await?;
    assert!(
        users::get_session_by_token(pool, "contract-session-token")
            .await?
            .is_some()
    );

    let credentials = users::get_auth_credentials_by_id(pool, &created.id)
        .await?
        .ok_or("expected credential account for the new user")?;
    assert_eq!(credentials.password_hash, {
        // the stored hash must not equal the plaintext password
        let hash = credentials.password_hash.clone();
        assert_ne!(hash, "initial-password");
        hash
    });

    let wrong_current = users::update_password_and_revoke_sessions(
        pool,
        &created.id,
        &credentials.account_id,
        "not-the-current-hash",
        "new-hash",
    )
    .await?;
    assert!(
        !wrong_current,
        "password update must reject a mismatched current hash"
    );
    assert!(
        users::get_session_by_token(pool, "contract-session-token")
            .await?
            .is_some(),
        "a rejected password update must not revoke sessions"
    );

    let correct_update = users::update_password_and_revoke_sessions(
        pool,
        &created.id,
        &credentials.account_id,
        &credentials.password_hash,
        "brand-new-hash",
    )
    .await?;
    assert!(correct_update);
    assert!(
        users::get_session_by_token(pool, "contract-session-token")
            .await?
            .is_none(),
        "a successful password change must revoke every existing session"
    );
    assert!(!users::delete_session(pool, &session.id).await?);

    // --- API tokens ------------------------------------------------------
    let token = tokens::create(
        pool,
        CreateToken {
            user_id: &created.id,
            name: "contract token",
            token_prefix: "pypi_tok_cc",
            token_hash: "contract-token-digest",
            scopes: vec!["packages:publish".to_owned()],
            allowed_packages: Some(vec!["example-package".to_owned()]),
            expires_at: Some(Utc::now() + chrono::Duration::days(1)),
        },
    )
    .await?;
    assert_eq!(
        tokens::get_by_hash(pool, "contract-token-digest")
            .await?
            .map(|found| found.id),
        Some(token.id)
    );
    assert_eq!(tokens::list_by_user(pool, &created.id).await?.len(), 1);

    // --- email verification ------------------------------------------------------
    let cipher = PayloadCipher::generate();
    let (raw_token, issued) = email_verification::issue_and_enqueue(
        pool,
        created.id,
        &new_email,
        Utc::now() + chrono::Duration::hours(24),
        "https://app.example.com",
        &cipher,
    )
    .await?;
    assert_ne!(issued.token_hash, raw_token, "only the hash may be stored");
    assert!(email_verification::verify(pool, &raw_token).await?);
    assert!(
        !email_verification::verify(pool, &raw_token).await?,
        "a verification token must not be redeemable twice"
    );

    // --- registry catalog ------------------------------------------------------
    let package = laks_db::registry::add_package(pool, "Contract_Package").await?;
    assert_eq!(package.normalized_name.as_str(), "contract-package");
    // Re-adding the same (normalized) package name must update, not duplicate.
    let package_again = laks_db::registry::add_package(pool, "contract-package").await?;
    assert_eq!(package_again.id, package.id);

    let release = laks_db::registry::add_release(
        pool,
        package.id,
        &Version::new("1.0.0")?,
        Some("summary"),
        None,
        None,
        None,
        None,
        None,
        Some(">=3.10"),
    )
    .await?;
    laks_db::registry::add_release_file(
        pool,
        release.id,
        "contract_package-1.0.0-py3-none-any.whl",
        "bdist_wheel",
        "py3",
        None,
        None,
        1024,
        "0".repeat(64).as_str(),
        None,
        "contract-package/contract_package-1.0.0-py3-none-any.whl",
        false,
        None,
    )
    .await?;

    let summaries = laks_db::registry::get_package_summaries(pool).await?;
    let summary = summaries
        .iter()
        .find(|summary| summary.name == "contract-package")
        .ok_or("expected the contract package to be listed")?;
    assert_eq!(summary.latest_version.as_deref(), Some("1.0.0"));

    assert!(
        laks_db::registry::set_release_yanked(pool, package.id, "1.0.0", true, Some("test"))
            .await?
    );
    let files = laks_db::registry::get_package_files(pool, package.id).await?;
    let file = files.first().ok_or("expected at least one release file")?;
    assert!(file.is_yanked);
    assert_eq!(file.yanked_reason.as_deref(), Some("test"));

    // Un-yanking without a reason must clear the stored reason.
    assert!(laks_db::registry::set_release_yanked(pool, package.id, "1.0.0", false, None).await?);
    let files = laks_db::registry::get_package_files(pool, package.id).await?;
    let file = files.first().ok_or("expected at least one release file")?;
    assert!(!file.is_yanked);
    assert!(file.yanked_reason.is_none());

    assert!(laks_db::registry::delete_release(pool, package.id, "1.0.0").await?);
    assert!(
        laks_db::registry::get_package_files(pool, package.id)
            .await?
            .is_empty(),
        "deleting the only release must leave no release files behind"
    );

    Ok(())
}

/// Sets up a user with a session, an API token, and a pending email
/// verification token, so cascade behavior can be exercised from a known
/// starting point. Returns the created user.
async fn seed_user_with_dependents(
    pool: &DbPool,
    email_local_part: &str,
) -> Result<users::User, Box<dyn std::error::Error>> {
    let email = EmailAddress::new_unchecked(format!("{email_local_part}@example.com"));
    let name = UserName::new("Cascade User")?;
    let user = users::create(
        pool,
        &UserCreate {
            name,
            email: email.clone(),
            password: "cascade-password".to_owned(),
            is_admin: false,
        },
    )
    .await?;
    users::create_session(
        pool,
        &user.id,
        &format!("{email_local_part}-session-token"),
        Utc::now() + chrono::Duration::hours(1),
        None,
        None,
    )
    .await?;
    tokens::create(
        pool,
        CreateToken {
            user_id: &user.id,
            name: "cascade token",
            token_prefix: "pypi_tok_dd",
            token_hash: &format!("{email_local_part}-token-digest"),
            scopes: vec!["packages:publish".to_owned()],
            allowed_packages: None,
            expires_at: None,
        },
    )
    .await?;
    let cipher = PayloadCipher::generate();
    email_verification::issue_and_enqueue(
        pool,
        user.id,
        &email,
        Utc::now() + chrono::Duration::hours(1),
        "https://app.example.com",
        &cipher,
    )
    .await?;
    Ok(user)
}

/// `users::delete` used to take `id: &str`, which sqlx encoded as SQLite
/// TEXT, while every other lookup (`get`, `update`, `create_session`, ...)
/// binds the same column as `&Uuid`, which sqlx-sqlite encodes as a raw
/// 16-byte BLOB. SQLite never considers a BLOB and a TEXT value equal
/// regardless of content, so `DELETE FROM users WHERE id = $1` with a
/// string id could never match an existing row, and the
/// `DELETE /api/v1/users/{id}` HTTP route (crates/laks/src/routes/user.rs)
/// always responded 404 even for a real, existing user id.
///
/// `users::delete` now takes `id: &Uuid` like every sibling function, so
/// this test verifies the fixed behavior.
#[tokio::test]
async fn sqlite_users_delete_removes_an_existing_user() -> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let pool = support::sqlite_pool(&temp_dir.path().join("delete-bug.sqlite")).await?;
    let user = seed_user_with_dependents(&pool, "delete-bug-user").await?;

    assert!(
        users::delete(&pool, &user.id).await?,
        "deleting an existing user id must report that a row was removed"
    );
    Ok(())
}

/// The schema's `ON DELETE CASCADE` foreign keys must remove every row that
/// references a deleted user: sessions, the credential account, API tokens,
/// and pending email-verification tokens. Shared across backends; the
/// pre/post account count uses raw SQL since there is no dedicated
/// `laks_db` accessor for it.
async fn assert_user_deletion_cascades_to_dependents(
    pool: &DbPool,
    email_local_part: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let user = seed_user_with_dependents(pool, email_local_part).await?;

    let credential_account_before = count_accounts_for_user(pool, user.id).await?;
    assert_eq!(credential_account_before, 1);

    assert!(
        users::delete(pool, &user.id).await?,
        "deleting an existing user id must report that a row was removed"
    );

    assert!(
        users::get_session_by_token(pool, &format!("{email_local_part}-session-token"))
            .await?
            .is_none(),
        "sessions must cascade"
    );
    assert!(
        tokens::get_by_hash(pool, &format!("{email_local_part}-token-digest"))
            .await?
            .is_none(),
        "API tokens must cascade"
    );
    let accounts_after = count_accounts_for_user(pool, user.id).await?;
    assert_eq!(accounts_after, 0, "the credential account must cascade");
    let verification_tokens_after = count_verification_tokens_for_user(pool, user.id).await?;
    assert_eq!(
        verification_tokens_after, 0,
        "pending verification tokens must cascade"
    );

    Ok(())
}

async fn count_accounts_for_user(pool: &DbPool, user_id: uuid::Uuid) -> Result<i64, sqlx::Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_scalar("SELECT COUNT(*) FROM accounts WHERE user_id = $1")
                .bind(user_id)
                .fetch_one(pool)
                .await
        }
        DbPool::Postgres(pool) => {
            sqlx::query_scalar("SELECT COUNT(*) FROM accounts WHERE user_id = $1")
                .bind(user_id)
                .fetch_one(pool)
                .await
        }
    }
}

async fn count_verification_tokens_for_user(
    pool: &DbPool,
    user_id: uuid::Uuid,
) -> Result<i64, sqlx::Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_scalar("SELECT COUNT(*) FROM email_verification_tokens WHERE user_id = $1")
                .bind(user_id)
                .fetch_one(pool)
                .await
        }
        DbPool::Postgres(pool) => {
            sqlx::query_scalar("SELECT COUNT(*) FROM email_verification_tokens WHERE user_id = $1")
                .bind(user_id)
                .fetch_one(pool)
                .await
        }
    }
}

#[tokio::test]
async fn sqlite_user_deletion_cascades_to_dependents() -> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let pool = support::sqlite_pool(&temp_dir.path().join("cascade.sqlite")).await?;
    assert_user_deletion_cascades_to_dependents(&pool, "cascade-user").await
}

#[tokio::test]
async fn postgres_user_deletion_cascades_to_dependents() -> Result<(), Box<dyn std::error::Error>> {
    let Some(pool) = support::postgres_pool().await? else {
        return Ok(());
    };
    assert_user_deletion_cascades_to_dependents(&pool, "pg-cascade-user").await
}

#[tokio::test]
async fn sqlite_repository_contract() -> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let pool = support::sqlite_pool(&temp_dir.path().join("contract.sqlite")).await?;
    run_full_contract(&pool).await?;
    Ok(())
}

#[tokio::test]
async fn postgres_repository_contract() -> Result<(), Box<dyn std::error::Error>> {
    let Some(pool) = support::postgres_pool().await? else {
        return Ok(());
    };
    run_full_contract(&pool).await
}
